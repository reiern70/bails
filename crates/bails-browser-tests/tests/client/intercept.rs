//! Intercepts in a browser (#270): a page the visitor may not see sends them to sign in, by a redirect or, for an
//! event the client sends, by the Ajax answer it follows; the login page sends them on to the page they were going to,
//! with its query, never to the event's URL.

use axum::Router;
use bails::lifecycle::{
    EventInfo, FailureInfo, Mapped, PageInfo, PageListener, PageStart, RequestInfo, RequestListener,
};
use bails::{
    App, Component, ComponentExt, ErrorKind, EventContext, Handle, Label, Link, Mode, Page, PageContext, Result,
    current, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

fn set_user(cx: &mut EventContext<'_>, user: Option<&str>) {
    let set = cx
        .session::<Visit>()
        .map(|mut visit| visit.user = user.map(str::to_owned));
    if let Err(error) = set {
        cx.fail(error);
    }
}

#[derive(Serialize, Deserialize)]
struct OrderId {
    id: u32,
    tab: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Order {
    id: u32,
    tab: Option<String>,
    count: u32,
}

#[template("intercept_order.html")]
struct OrderView;

/// An order, for a user who signed in.
struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = Order;

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            id: params.id,
            tab: params.tab,
            count: 0,
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            id: Label::new(|order: &Order| order.id),
            tab: Label::new(|order: &Order| order.tab.clone().unwrap_or_default()),
            count: Label::new(|order: &Order| order.count).handle(COUNT),
            add: Link::new(|order: &mut Order, cx| {
                order.count += 1;
                cx.add(&COUNT);
            }),
            // The user signs out, and the page stays: its next event is refused.
            forget: Link::new(|_: &mut Order, cx| {
                set_user(cx, None);
                cx.keep_page();
            }),
        })
    }
}

#[template("intercept_login.html")]
struct LoginView;

struct LoginPage;

impl Page for LoginPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LoginView {
            sign_in: Link::new(|_: &mut (), cx| {
                cx.renew_session();
                set_user(cx, Some("ana"));
                if !cx.continue_to_destination() {
                    cx.fail(bails::Error::new(ErrorKind::Internal, "nothing was remembered"));
                }
            }),
        })
    }
}

/// Lets only a user who signed in see an order, and act on it.
struct Members;

fn members_only(order: bool) -> Result<()> {
    let signed_in = current::request()
        .and_then(|request| request.session::<Visit>().ok().map(|visit| visit.user.is_some()))
        .unwrap_or(false);
    match order && !signed_in {
        true => Err(bails::Error::forbidden("members only")),
        false => Ok(()),
    }
}

impl PageListener for Members {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        members_only(page.is::<OrderPage>())
    }

    fn reopening(&self, page: &PageInfo<'_>) -> Result<()> {
        members_only(page.is::<OrderPage>())
    }

    fn handling(&self, page: &PageInfo<'_>, _event: &EventInfo<'_>) -> Result<()> {
        members_only(page.is::<OrderPage>())
    }
}

/// Sends a refused request to sign in, remembering where it was going.
struct SignIn;

impl RequestListener for SignIn {
    fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
        match failure.kind() {
            ErrorKind::Forbidden => request.intercept::<LoginPage>(&()).ok(),
            _ => None,
        }
    }
}

async fn open(path: &str) -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .mount::<LoginPage>("/login")
        .session::<Visit>()
        .mode(Mode::Development)
        .page_listener(Members)
        .request_listener(SignIn)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url(path)).await;
    (server, browser, tab)
}

async fn address(tab: &Tab) -> String {
    tab.eval("location.pathname + location.search").await
}

/// Waits for the page titled `title`, loaded with the client.
async fn on(tab: &Tab, title: &str) {
    tab.wait_for(&format!(
        "document.title === '{title}' && document.readyState === 'complete' && window.Bails !== undefined"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_visitor_signs_in_and_goes_on_to_the_page_then_to_it_again_after_a_refused_click() {
    let (server, browser, tab) = open("/orders/7?tab=lines").await;

    // The refused visit: a redirect to sign in.
    on(&tab, "Sign in").await;
    assert_eq!(address(&tab).await, "/login");
    tab.click(&by_path("sign_in")).await;
    on(&tab, "Order").await;
    assert!(
        address(&tab).await.starts_with("/orders/7?tab=lines"),
        "{}",
        address(&tab).await
    );
    assert_eq!(tab.text(&by_path("tab")).await, "lines");

    // A click the server refuses: the client follows the answer to sign in, and comes back to the page's URL.
    tab.click(&by_path("forget")).await;
    server.wait_for_answers(2).await;
    tab.click(&by_path("add")).await;
    on(&tab, "Sign in").await;
    let refused = server.wait_for_answers(3).await;
    assert_eq!(
        refused[2].answer,
        Some(serde_json::json!({ "v": 1, "redirect": "/login" })),
        "{:?}",
        refused[2].answer
    );
    tab.click(&by_path("sign_in")).await;
    on(&tab, "Order").await;
    let back = address(&tab).await;
    assert!(back.starts_with("/orders/7?tab=lines"), "{back}");
    assert!(!back.contains("e="), "never the event's URL: {back}");
    assert_eq!(tab.text(&by_path("count")).await, "0");
    browser.close().await;
}
