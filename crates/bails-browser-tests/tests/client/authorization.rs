//! Authorization in a browser (#160): the access rule sends an anonymous visitor to the sign-in page, by a redirect or,
//! for an event the client sends, by the Ajax answer it follows; the sign-in page sends them on to the page they were
//! going to, with its query, never to the event's URL; and a component the rule hides is gone once its right is.

use axum::Router;
use bails::access::{Access, AccessContext, AccessRule, Shown};
use bails::{App, Component, ComponentExt, EventContext, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
    roles: Vec<String>,
}

fn change(cx: &mut EventContext<'_>, change: impl FnOnce(&mut Visit)) {
    let changed = cx.session::<Visit>().map(|mut visit| change(&mut visit));
    if let Err(error) = changed {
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

#[template("authorization_order.html")]
struct OrderView;

/// An order, for a user who signed in.
struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = Order;

    fn access(_params: Option<&OrderId>, cx: &AccessContext<'_>) -> Access {
        match cx.session::<Visit>() {
            Ok(visit) => Access::for_user(visit.user.is_some(), || true),
            Err(_) => Access::Deny,
        }
    }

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
            count: Label::new(|order: &Order| order.count),
            add: Link::new(|order: &mut Order, cx| {
                order.count += 1;
                cx.add("count");
            }),
            purge: Link::new(|order: &mut Order, cx| {
                order.count = 0;
                cx.add("count");
            })
            .needs("admin"),
            demote: Link::new(|_: &mut Order, cx| {
                change(cx, |visit| visit.roles.clear());
                cx.keep_page();
            }),
            // The user signs out, and the page stays: its next event asks to sign in.
            forget: Link::new(|_: &mut Order, cx| {
                change(cx, |visit| *visit = Visit::default());
                cx.keep_page();
            }),
        })
    }
}

#[template("intercept_login.html")]
struct SignInView;

struct SignInPage;

impl Page for SignInPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(SignInView {
            sign_in: Link::new(|_: &mut (), cx| {
                change(cx, |visit| {
                    visit.user = Some("ana".to_owned());
                    visit.roles = vec!["admin".to_owned()];
                });
                cx.renew_session();
                if !cx.continue_to_destination() {
                    cx.fail(bails::Error::new(bails::ErrorKind::Internal, "nothing was remembered"));
                }
            }),
        })
    }
}

/// Shows the components that need a role to the users who have it.
struct Roles;

impl AccessRule for Roles {
    type Need = &'static str;

    fn component(&self, need: &&'static str, cx: &AccessContext<'_>) -> Shown {
        match cx.session::<Visit>() {
            Ok(visit) if visit.roles.iter().any(|role| role == need) => Shown::Visible,
            _ => Shown::Hidden,
        }
    }
}

async fn open(path: &str) -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .mount::<SignInPage>("/sign-in")
        .session::<Visit>()
        .mode(Mode::Development)
        .access_rule(Roles)
        .sign_in_page::<SignInPage>(())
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
async fn the_rule_sends_a_visitor_to_sign_in_and_back_and_hides_what_a_right_taken_away_showed() {
    let (server, browser, tab) = open("/orders/7?tab=lines").await;

    // The anonymous visit: a redirect to sign in, and back once signed in.
    on(&tab, "Sign in").await;
    assert_eq!(address(&tab).await, "/sign-in");
    tab.click(&by_id("bails-sign_in")).await;
    on(&tab, "Order").await;
    let back = address(&tab).await;
    assert!(back.starts_with("/orders/7?tab=lines"), "{back}");
    assert_eq!(tab.text(&by_id("bails-tab")).await, "lines");
    assert!(tab.has(&by_id("bails-purge")).await, "the administrator's");

    // The role is taken away: the next request no longer shows the component that needs it.
    tab.click(&by_id("bails-demote")).await;
    server.wait_for_answers(2).await;
    tab.run("location.reload()").await;
    tab.wait_for(
        "document.readyState === 'complete' && window.Bails !== undefined && !document.getElementById('bails-purge')",
    )
    .await;
    assert_eq!(tab.text(&by_id("bails-id")).await, "7");

    // A click of a visitor who signed out: the client follows the answer to sign in, and comes back to the page's URL.
    tab.click(&by_id("bails-forget")).await;
    server.wait_for_answers(3).await;
    tab.click(&by_id("bails-add")).await;
    on(&tab, "Sign in").await;
    tab.click(&by_id("bails-sign_in")).await;
    on(&tab, "Order").await;
    let back = address(&tab).await;
    assert!(back.starts_with("/orders/7?tab=lines"), "{back}");
    assert!(!back.contains("e="), "never the event's URL: {back}");
    browser.close().await;
}
