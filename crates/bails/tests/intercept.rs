//! Intercepts (#270): a refused page sends the browser to sign in, and the login page sends it on to where it was
//! going, the page's URL with its query, never an event's URL nor a resource's; kept in the session alone, checked when
//! remembered and again when followed, and forgotten once followed, at a logout, or when the login page is left.

use std::sync::Arc;
use std::time::Duration;

use bails::lifecycle::{
    EventInfo, FailureInfo, Mapped, PageInfo, PageListener, PageStart, RequestInfo, RequestListener,
};
use bails::push::TopicOf;
use bails::{
    Answer, App, AppBuilder, BoxFuture, Component, ComponentExt, Error, ErrorKind, EventContext, Handle, Label, Link,
    Markup, MemorySessionStore, Mode, Page, PageContext, Params, RenderContext, Resource, ResourceContext, Result,
    SessionStore, current, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::{HeaderName, StatusCode};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const NEWS_HANDLE: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

/// What the session keeps: who signed in.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

// An order, for members only.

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
    news: u32,
}

#[template("templates/intercept_orders.html")]
struct OrderView;

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = Order;

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            id: params.id,
            tab: params.tab,
            count: 0,
            news: 0,
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            id: Label::new(|order: &Order| order.id),
            tab: Label::new(|order: &Order| order.tab.clone().unwrap_or_else(|| "-".to_owned())),
            count: Label::new(|order: &Order| order.count).handle(COUNT),
            // A page with a push has a socket (#14).
            news: Label::new(|order: &Order| order.news)
                .on_topic(NEWS, |order: &mut Order, cx, ()| {
                    order.news += 1;
                    cx.add(&NEWS_HANDLE);
                })
                .handle(NEWS_HANDLE),
            export: Export,
            add: Link::new(|order: &mut Order, cx| {
                order.count += 1;
                cx.add(&COUNT);
            }),
            // The user signs out, and the session and the page stay: the page's next event is refused.
            forget: Link::new(|_: &mut Order, cx| {
                set_user(cx, None);
                cx.keep_page();
            }),
        })
    }
}

/// The order's lines as a component's resource (#27).
struct Export;

impl Component<Order> for Export {
    fn render(&self, markup: &Markup, order: &Order, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("csv");
        cx.set_attribute("data-url", &url);
        cx.render_element(markup, &(), order)
    }

    fn on_resource<'a>(
        &'a self,
        _name: &'a str,
        _params: &'a Params,
        order: &'a mut Order,
        _cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move { Ok(Answer::text(format!("order {}", order.id))) })
    }
}

// The login page, which sends the browser on.

#[template("templates/intercept_login.html")]
struct LoginView;

struct LoginPage;

impl Page for LoginPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<()> {
        // A user who signed in already goes on at once.
        let signed_in = cx.session::<Visit>()?.user.is_some();
        if signed_in {
            cx.continue_to_destination()?;
        }
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LoginView {
            sign_in: Link::new(|_: &mut (), cx| {
                cx.renew_session();
                set_user(cx, Some("ana"));
                if !cx.continue_to_destination() {
                    home(cx);
                }
            }),
            leave: Link::new(|_: &mut (), cx| {
                cx.clear_destination();
                home(cx);
            }),
            again: Link::new(|_: &mut (), cx| {
                if let Err(error) = cx.intercept::<LoginPage>(()) {
                    cx.fail(error);
                }
            }),
            detour: Link::new(|_: &mut (), cx| {
                if let Err(error) = cx.intercept::<HomePage>(()) {
                    cx.fail(error);
                }
            }),
            log_out: Link::new(|_: &mut (), cx| {
                cx.end_session();
                home(cx);
            }),
        })
    }
}

fn set_user(cx: &mut EventContext<'_>, user: Option<&str>) {
    let set = cx
        .session::<Visit>()
        .map(|mut visit| visit.user = user.map(str::to_owned));
    if let Err(error) = set {
        cx.fail(error);
    }
}

fn home(cx: &mut EventContext<'_>) {
    if let Err(error) = cx.redirect::<HomePage>(()) {
        cx.fail(error);
    }
}

// The pages anyone sees.

#[template("templates/intercept_home.html")]
struct HomeView;

struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(HomeView {
            // Signs in without the login page, so nothing sends the browser on.
            quietly: Link::new(|_: &mut (), cx| {
                cx.renew_session();
                set_user(cx, Some("ana"));
            }),
        })
    }
}

#[template("templates/intercept_shop.html")]
struct ShopView;

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(ShopView {
            // Buying needs a user: the handler sends the browser to sign in, and back here.
            buy: Link::new(|_: &mut (), cx| {
                let signed_in = cx.session::<Visit>().is_ok_and(|visit| visit.user.is_some());
                if !signed_in && let Err(error) = cx.intercept::<LoginPage>(()) {
                    cx.fail(error);
                }
            }),
        })
    }
}

/// The sales of a year, for members only.
struct Report;

#[derive(Serialize, Deserialize)]
struct Year {
    year: u16,
}

impl Resource for Report {
    type Params = Year;

    async fn respond(_params: Year, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Err(Error::forbidden("members only"))
    }
}

// The listeners.

/// Lets only a user who signed in see an order, and act on it.
struct Members;

impl Members {
    fn guard(order: bool) -> Result<()> {
        let signed_in = current::request()
            .and_then(|request| request.session::<Visit>().ok().map(|visit| visit.user.is_some()))
            .unwrap_or(false);
        match order && !signed_in {
            true => Err(Error::forbidden("members only")),
            false => Ok(()),
        }
    }
}

impl PageListener for Members {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        Self::guard(page.is::<OrderPage>())
    }

    fn reopening(&self, page: &PageInfo<'_>) -> Result<()> {
        Self::guard(page.is::<OrderPage>())
    }

    fn handling(&self, page: &PageInfo<'_>, _event: &EventInfo<'_>) -> Result<()> {
        Self::guard(page.is::<OrderPage>())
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

fn builder() -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/home")
        .mount::<ShopPage>("/shop")
        .mount::<OrderPage>("/orders/{id}")
        .mount::<LoginPage>("/login")
        .mount_resource::<Report>("/reports/{year}")
        .session::<Visit>()
        .mode(Mode::Development)
        .page_listener(Members)
        .request_listener(SignIn)
}

/// A tester that signed in through the login page, and is on order 7's lines.
async fn on_the_order(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.get("/orders/7?tab=lines").await;
    tester.assert_page::<LoginPage>();
    tester.click("sign_in").await;
    tester.assert_page::<OrderPage>();
    tester
}

/// Signs in on the login page, and checks where the browser went: back to `to`, or home when nothing was remembered.
async fn signs_in_to(tester: &mut Tester, to: Option<&str>) {
    if !tester.url().starts_with("/login") {
        tester.get("/login").await;
    }
    tester.assert_page::<LoginPage>();
    tester.click("sign_in").await;
    match to {
        Some(to) => assert!(tester.url().starts_with(to), "went to {}, not {to}", tester.url()),
        None => {
            tester.assert_page::<HomePage>();
        }
    }
}

#[tokio::test]
async fn a_refused_page_sends_the_browser_to_sign_in_and_back_to_its_url_with_the_query() {
    let mut tester = Tester::new(builder().build());

    tester.get("/orders/7?tab=lines").await;

    tester.assert_page::<LoginPage>();
    let before = tester
        .session_id()
        .expect("the session is kept for the destination alone");
    tester.click("sign_in").await;
    tester
        .assert_page::<OrderPage>()
        .assert_text("id", "7")
        .assert_text("tab", "lines");
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
    assert_ne!(
        tester.session_id(),
        Some(before),
        "the login renewed the session, which kept the destination"
    );

    // Followed once, it is forgotten: the login page of a user who signed in shows, and sends nowhere.
    tester.get("/login").await;
    tester.assert_page::<LoginPage>();
    signs_in_to(&mut tester, None).await;
}

#[tokio::test]
async fn an_ajax_event_of_a_refused_page_goes_back_to_the_page_never_to_the_event() {
    let mut tester = on_the_order(builder().build()).await;
    tester.click("forget").await;

    tester.click("add").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.redirect.as_deref(), Some("/login"));
    tester.assert_page::<LoginPage>();
    tester.click("sign_in").await;
    tester.assert_page::<OrderPage>().assert_text("count", "0");
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
    assert!(!tester.url().contains("e="), "not the event's URL: {}", tester.url());
}

#[tokio::test]
async fn an_event_without_the_client_goes_back_to_the_page_too() {
    let mut tester = on_the_order(builder().build()).await;
    tester.click("forget").await;
    tester.set_javascript(false);

    tester.click("add").await;

    tester.assert_page::<LoginPage>();
    tester.click("sign_in").await;
    tester.assert_page::<OrderPage>();
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
    assert!(!tester.url().contains("e="), "{}", tester.url());
}

#[tokio::test]
async fn an_event_over_the_socket_goes_back_to_the_page_too() {
    let mut tester = on_the_order(builder().websockets().build()).await;
    tester.connect().await;
    assert!(tester.events_by_socket());
    tester.click("forget").await;

    tester.click("add").await;

    tester.assert_page::<LoginPage>();
    tester.click("sign_in").await;
    tester.assert_page::<OrderPage>();
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
}

#[tokio::test]
async fn a_handler_intercepts_and_its_page_is_remembered() {
    let mut tester = Tester::new(builder().build());
    tester.get("/shop").await;

    tester.click("buy").await;

    tester.assert_page::<LoginPage>();
    tester.click("sign_in").await;
    tester.assert_page::<ShopPage>();
    assert!(tester.url().starts_with("/shop"), "{}", tester.url());
}

#[tokio::test]
async fn a_refused_resource_sends_to_sign_in_and_remembers_nothing() {
    let mut tester = on_the_order(builder().build()).await;
    tester.click("forget").await;
    let url = tester
        .element("export")
        .and_then(|export| export.attribute("data-url").map(str::to_owned))
        .expect("the export's URL");

    // A component's resource.
    let fetched = tester.fetch_url(url).await;
    assert_eq!(fetched.status(), StatusCode::SEE_OTHER);
    assert_eq!(fetched.header(http::header::LOCATION), Some("/login"));
    signs_in_to(&mut tester, None).await;

    // A mounted resource.
    let fetched = tester.fetch::<Report>(Year { year: 2026 }).await;
    assert_eq!(fetched.status(), StatusCode::SEE_OTHER);
    signs_in_to(&mut tester, None).await;
}

#[tokio::test]
async fn a_destination_that_is_not_a_plain_path_of_the_applications_is_not_remembered() {
    let mut tester = Tester::new(builder().build());
    let long = format!("/orders/7?tab={}", "x".repeat(2048));

    for url in [
        "/orders/7?tab=a%0d%0ab",
        "/orders/7?tab=a%00b",
        "/orders/7?tab=a%7Fb",
        long.as_str(),
    ] {
        tester.get(url).await;
        tester.assert_page::<LoginPage>();
        tester.click("log_out").await;
        signs_in_to(&mut tester, None).await;
        tester.click("quietly").await;
        // Signed out again, for the next.
        tester.get("/login").await.click("log_out").await;
    }

    // One of 2 KiB is.
    let longest = format!("/orders/7?tab={}", "x".repeat(2048 - "/orders/7?tab=".len()));
    tester.get(&longest).await;
    signs_in_to(&mut tester, Some(&longest)).await;
    tester.assert_page::<OrderPage>();
}

#[tokio::test]
async fn a_forged_destination_is_never_followed_and_never_splits_a_header() {
    let store = Arc::new(MemorySessionStore::new());
    let app = builder().session_store(Arc::clone(&store)).build();

    let kept = format!("/orders/7?tab={}", "y".repeat(40));
    for forged in [
        // A path of the application's, which is followed: the record was changed as the others are.
        "/orders/8?tab=",
        "/orders/7?tab=a\r\nSet-Cookie:x=1",
        "/orders/7?tab=a%0d%0aSet-Cookie:x=1",
        "/orders/7?tab=a%0D%0ASet-Cookie:x=1",
        "//evil.example/",
        "/\\evil.example/",
        "/%2F%2Fevil.example/",
        "https://evil.example/",
    ] {
        let forged = format!("{forged:z<width$}", width = kept.len());
        let mut tester = Tester::new(app.clone());
        tester.get(&kept).await;
        tester.assert_page::<LoginPage>();
        // The record as the store keeps it, its destination changed for one of the same length.
        let id = tester.session_id().expect("a session");
        let bytes = store.load(&id, None).await.unwrap().expect("the record");
        let at = bytes
            .windows(kept.len())
            .position(|window| window == kept.as_bytes())
            .expect("the destination in the record");
        let mut changed = bytes.to_vec();
        changed[at..at + kept.len()].copy_from_slice(forged.as_bytes());
        store
            .save(&id, Bytes::from(changed), Duration::from_secs(3600))
            .await
            .unwrap();
        tester.take_set_cookies();

        tester.click("sign_in").await;

        if forged.starts_with("/orders/8") {
            tester.assert_page::<OrderPage>().assert_text("id", "8");
            continue;
        }
        tester.assert_page::<HomePage>();
        let cookies = tester.take_set_cookies();
        assert!(
            cookies.iter().all(|cookie| !cookie.starts_with("x=")),
            "{forged:?}: {cookies:?}"
        );
        assert!(tester.cookie("x").is_none(), "{forged:?}");
    }
}

#[tokio::test]
async fn a_followed_left_or_logged_out_destination_is_gone() {
    let mut tester = Tester::new(builder().build());

    // Left: the login page forgets it.
    tester.get("/orders/7").await;
    tester.click("leave").await;
    tester.assert_page::<HomePage>();
    signs_in_to(&mut tester, None).await;
    tester.get("/login").await.click("log_out").await;

    // A logout drops it.
    tester.get("/orders/7").await;
    tester.click("log_out").await;
    signs_in_to(&mut tester, None).await;
}

#[tokio::test]
async fn a_prefetch_remembers_nothing() {
    for name in ["sec-purpose", "purpose"] {
        let mut tester = Tester::new(builder().build());
        tester.set_header(HeaderName::from_static(name), "prefetch");
        tester.get("/orders/7?tab=lines").await;
        tester.assert_page::<LoginPage>();
        tester.set_header(HeaderName::from_static(name), "none");

        signs_in_to(&mut tester, None).await;
    }
}

#[tokio::test]
async fn the_login_pages_init_sends_a_user_who_signed_in_already_on() {
    let mut tester = Tester::new(builder().build());
    tester.get("/orders/7?tab=lines").await;
    tester.get("/home").await.click("quietly").await;

    tester.get("/login").await;

    tester.assert_page::<OrderPage>().assert_text("tab", "lines");
    assert!(tester.url().starts_with("/orders/7?tab=lines"), "{}", tester.url());
}

#[tokio::test]
async fn an_intercept_never_loops() {
    let mut tester = Tester::new(builder().build());

    // An intercept to its own page remembers nothing.
    tester.get("/login").await.click("again").await;
    tester.assert_page::<LoginPage>();
    signs_in_to(&mut tester, None).await;
    tester.get("/login").await.click("log_out").await;

    // A destination that is the page sending the browser on is dropped.
    tester.get("/login").await.click("detour").await;
    tester.assert_page::<HomePage>();
    signs_in_to(&mut tester, None).await;
    tester.get("/login").await;
    tester.assert_page::<LoginPage>();
}

#[tokio::test]
async fn sessions_pinned_to_format_2_remember_nothing() {
    let mut tester = Tester::new(builder().session_format(2).build());

    tester.get("/orders/7?tab=lines").await;

    tester.assert_page::<LoginPage>();
    signs_in_to(&mut tester, None).await;
}
