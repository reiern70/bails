//! A page sends the browser to another page instead of showing itself (#296), as Wicket's `RestartResponseException`:
//! from a fresh visit's `init`, and from `load` on a fresh visit or a version shown again, with a `303` that keeps
//! nothing of the page but what it changed in the session; never to the page itself with the parameters of its visit,
//! and nowhere from a `load` that does not show the page.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::cookie::Cookie;
use bails::lifecycle::{MappedUrl, PageInfo, PageListener, PageStart, Rendered, RequestInfo, RequestListener};
use bails::{
    App, AppBuilder, BoxFuture, Component, ComponentExt, DataPage, Error, ErrorKind, Handle, Label, Link, Loaded,
    MemoryStore, Mode, Page, PageContext, RenderKey, Result, SessionId, Spend, StateKey, StateStore, StateToken,
    StoredState, Texts, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CACHE_CONTROL, CONTENT_TYPE, LOCATION};
use http::{Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();

/// What the session keeps: whether the visitor saw an order.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    seen: bool,
}

/// What the order page does as it is about to be shown, in its `init` or its `load`.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// Sends the browser to the order's receipt.
    Receipt,
    /// Sends the browser to the list of orders.
    List,
    /// Sends the browser to the home page.
    Home,
    /// Sends the browser to the page itself, with the parameters it was given.
    Itself,
    /// Sends the browser to the next order, the same page with other parameters.
    Next,
    /// Reads the home page's URL.
    HomeUrl,
    /// Notes in the session that the visitor saw the order.
    Note,
    /// Sets a cookie.
    Cookie,
    /// Fails, as for an order deleted since.
    Fail,
}

/// What the tests have the order page do, and what it saw.
#[derive(Clone, Default)]
struct World(Arc<Mutex<Script>>);

#[derive(Default)]
struct Script {
    init: Vec<Act>,
    load: Vec<Act>,
    /// What each redirect answered, in order.
    answers: Vec<bool>,
    /// What each `home_url` gave.
    homes: Vec<Option<String>>,
    loads: u32,
}

impl World {
    fn init(&self, acts: &[Act]) -> &Self {
        self.0.lock().unwrap().init = acts.to_vec();
        self
    }

    fn load(&self, acts: &[Act]) -> &Self {
        self.0.lock().unwrap().load = acts.to_vec();
        self
    }

    fn answers(&self) -> Vec<bool> {
        std::mem::take(&mut self.0.lock().unwrap().answers)
    }

    fn homes(&self) -> Vec<Option<String>> {
        std::mem::take(&mut self.0.lock().unwrap().homes)
    }

    fn loads(&self) -> u32 {
        self.0.lock().unwrap().loads
    }
}

/// Does what the tests have the page do in its `init`, or its `load` when `loading`.
fn act(cx: &PageContext<'_>, order: &Order, loading: bool) -> Result<()> {
    let world = cx.extension::<World>().expect("the tests give the world");
    let acts = {
        let mut script = world.0.lock().unwrap();
        if loading {
            script.loads += 1;
            script.load.clone()
        } else {
            script.init.clone()
        }
    };
    for act in acts {
        let answer = match act {
            Act::Receipt => cx.redirect::<ReceiptPage>(ReceiptId { id: order.id })?,
            Act::List => cx.redirect::<ListPage>(())?,
            Act::Home => cx.redirect_home()?,
            Act::Itself => cx.redirect::<OrderPage>(OrderId {
                id: order.id,
                tab: order.tab.clone(),
            })?,
            Act::Next => cx.redirect::<OrderPage>(OrderId {
                id: order.id + 1,
                tab: None,
            })?,
            Act::HomeUrl => {
                let home = cx.home_url()?;
                world.0.lock().unwrap().homes.push(home);
                continue;
            }
            Act::Note => {
                cx.session::<Visit>()?.seen = true;
                continue;
            }
            Act::Cookie => {
                cx.set_cookie(Cookie::new("seen", "1"))?;
                continue;
            }
            Act::Fail => return Err(Error::new(ErrorKind::NotFound, "the order is gone")),
        };
        world.0.lock().unwrap().answers.push(answer);
    }
    Ok(())
}

// An order, which sends the browser elsewhere as the tests say.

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

#[template("templates/init_redirect_order.html")]
struct OrderView;

struct OrderPage;

impl DataPage for OrderPage {
    type Params = OrderId;
    type State = Order;
    type Data = ();

    async fn init(params: OrderId, cx: &PageContext<'_>) -> Result<Order> {
        let order = Order {
            id: params.id,
            tab: params.tab,
            count: 0,
        };
        act(cx, &order, false)?;
        Ok(order)
    }

    async fn load(order: &Order, cx: &PageContext<'_>) -> Result<()> {
        act(cx, order, true)
    }

    fn build(_page: &Loaded<Order, ()>) -> Box<dyn Component<Loaded<Order, ()>>> {
        Box::new(OrderView {
            id: Label::new(|page: &Loaded<Order, ()>| page.id),
            count: Label::new(|page: &Loaded<Order, ()>| page.count).handle(COUNT),
            add: Link::new(|page: &mut Loaded<Order, ()>, _cx| page.count += 1),
            keep: Link::new(|page: &mut Loaded<Order, ()>, cx| {
                page.count += 1;
                cx.keep_page();
                cx.add(&COUNT);
            }),
        })
    }
}

// The pages it sends the browser to.

#[template("templates/init_redirect_plain.html")]
struct PlainView;

fn plain() -> Box<dyn Component<String>> {
    Box::new(PlainView {
        title: Label::new(|title: &String| title.clone()),
    })
}

#[derive(Serialize, Deserialize)]
struct ReceiptId {
    id: u32,
}

/// The receipt of an order, which tells whether the session noted the order seen.
struct ReceiptPage;

impl Page for ReceiptPage {
    type Params = ReceiptId;
    type State = String;

    async fn init(params: ReceiptId, cx: &PageContext<'_>) -> Result<String> {
        let seen = if cx.session::<Visit>()?.seen { ", seen" } else { "" };
        Ok(format!("Receipt {}{seen}", params.id))
    }

    fn build(_title: &String) -> Box<dyn Component<String>> {
        plain()
    }
}

/// The list of orders, the home page.
struct ListPage;

impl Page for ListPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<String> {
        Ok("Orders".to_owned())
    }

    fn build(_title: &String) -> Box<dyn Component<String>> {
        plain()
    }
}

// Two pages that send the browser to each other.

struct PingPage;

impl Page for PingPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<String> {
        let _ = cx.redirect::<PongPage>(())?;
        Ok("Ping".to_owned())
    }

    fn build(_title: &String) -> Box<dyn Component<String>> {
        plain()
    }
}

struct PongPage;

impl Page for PongPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<String> {
        let _ = cx.redirect::<PingPage>(())?;
        Ok("Pong".to_owned())
    }

    fn build(_title: &String) -> Box<dyn Component<String>> {
        plain()
    }
}

// What the application did, as its listeners and its store hear it.

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn push(&self, heard: impl Into<String>) {
        self.0.lock().unwrap().push(heard.into());
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

fn short(page: &str) -> &str {
    page.rsplit("::").next().unwrap_or(page)
}

impl PageListener for Heard {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        self.push(format!("making {}", short(page.page())));
        Ok(())
    }

    fn made(&self, page: &PageInfo<'_>) {
        self.push(format!("made {}", short(page.page())));
    }

    fn reopening(&self, page: &PageInfo<'_>) -> Result<()> {
        self.push(format!("reopening {}", short(page.page())));
        Ok(())
    }

    fn loaded(&self, page: &PageInfo<'_>) {
        self.push(format!("loaded {}", short(page.page())));
    }

    fn saved(&self, page: &PageInfo<'_>) {
        self.push(format!("saved {}", short(page.page())));
    }

    fn render_started(&self, page: &PageInfo<'_>, _rendered: Rendered) {
        self.push(format!("rendered {}", short(page.page())));
    }
}

impl RequestListener for Heard {
    fn completing<'a>(&'a self, request: &'a RequestInfo<'_>) -> BoxFuture<'a, Result<()>> {
        self.push(format!("completing {}", request.method()));
        Box::pin(async { Ok(()) })
    }
}

/// The states the application stores, kept in memory, and what it asks of them.
struct Recording {
    store: MemoryStore,
    heard: Heard,
}

impl StateStore for Recording {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        self.heard.push("store save");
        self.store.save(key, state, ttl)
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.heard.push("store load");
        self.store.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        self.store.spends_renders()
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.heard.push("store spend");
        self.store.spend(render, ttl)
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        self.heard.push("store keep");
        self.store.keep(render, token, ttl)
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .mount::<ReceiptPage>("/receipts/{id}")
        .mount::<ListPage>("/orders")
        .mount::<PingPage>("/ping")
        .mount::<PongPage>("/pong")
        .home::<ListPage>()
        .session::<Visit>()
        .mode(Mode::Development)
}

/// A tester of the application `builder` makes, with the world its order page acts in, and what it heard.
fn tester(builder: AppBuilder, world: &World) -> (Tester, Heard) {
    let heard = Heard::default();
    let app = builder
        .store(Recording {
            store: MemoryStore::new(),
            heard: heard.clone(),
        })
        .page_listener(heard.clone())
        .request_listener(heard.clone())
        .build();
    (Tester::new(app).with_extension(world.clone()), heard)
}

#[tokio::test]
async fn an_init_sends_the_browser_to_another_page_and_nothing_of_its_own_is_kept() {
    let world = World::default();
    world.init(&[Act::Receipt]);
    let (mut tester, heard) = tester(builder(), &world);

    let answer = tester.fetch_url("/orders/7").await;

    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), Some("/receipts/7"));
    // A redirect from a page whose condition changes is never cached.
    assert_eq!(answer.header(CACHE_CONTROL), Some("no-store"));
    assert_eq!(answer.text(), "");
    assert_eq!(world.answers(), [true]);
    // Not loaded, nor made, saved or rendered; the request's work is committed, as any redirect's.
    assert_eq!(world.loads(), 0);
    assert_eq!(heard.take(), ["making OrderPage", "completing GET"]);

    tester.get("/orders/7").await;
    tester.assert_page::<ReceiptPage>().assert_text("title", "Receipt 7");
    assert!(tester.url().starts_with("/receipts/7"), "{}", tester.url());
}

#[tokio::test]
async fn a_head_request_gets_the_same_redirect_without_a_body() {
    let world = World::default();
    world.init(&[Act::Receipt]);
    let app = builder().build();

    let (head, body) = call_in(&app, Method::HEAD, "/orders/7", &world).await;

    assert_eq!(head.status(), StatusCode::SEE_OTHER);
    assert_eq!(head.headers().get(LOCATION).unwrap(), "/receipts/7");
    assert_eq!(head.headers().get(CACHE_CONTROL).unwrap(), "no-store");
    assert_eq!(body, "");
    assert_eq!(world.answers(), [true]);
}

/// The answer of `app` to a `method` of `url`, in `world`, and its body.
async fn call_in(app: &App, method: Method, url: &str, world: &World) -> (http::Response<()>, String) {
    let request = Request::builder()
        .method(method)
        .uri(url)
        .extension(world.clone())
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = app.clone().call(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (http::Response::from_parts(parts, ()), body)
}

#[tokio::test]
async fn an_ajax_request_gets_the_answer_that_sends_the_browser_there() {
    let world = World::default();
    world.init(&[Act::Receipt]);
    let app = builder().build();

    let request = Request::builder()
        .uri("/orders/7")
        .header(bails::ajax::AJAX_HEADER, "1")
        .extension(world.clone())
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = app.clone().call(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers().get(CONTENT_TYPE).unwrap(), "application/json");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let answer: bails::ajax::AjaxResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(answer.redirect.as_deref(), Some("/receipts/7"));
}

#[tokio::test]
async fn a_page_goes_home_and_reads_the_home_page_s_url() {
    let world = World::default();
    world.init(&[Act::HomeUrl, Act::Home]);
    let (mut tester, _) = tester(builder(), &world);

    tester.get("/orders/7").await;

    tester.assert_page::<ListPage>();
    assert_eq!(world.homes(), [Some("/orders".to_owned())]);
    assert_eq!(world.answers(), [true]);
}

#[tokio::test]
async fn without_a_home_page_the_page_shows_itself() {
    let world = World::default();
    world.init(&[Act::HomeUrl, Act::Home]);
    let builder = App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .session::<Visit>()
        .mode(Mode::Development);
    let (mut tester, heard) = tester(builder, &world);

    tester.get("/orders/7").await;

    tester.assert_page::<OrderPage>().assert_text("id", "7");
    assert_eq!(world.homes(), [None]);
    assert_eq!(world.answers(), [false]);
    assert!(heard.take().contains(&"saved OrderPage".to_owned()));
}

#[tokio::test]
async fn a_redirect_to_the_page_itself_with_the_same_parameters_is_dropped() {
    let world = World::default();
    world.init(&[Act::Itself]).load(&[Act::Itself]);
    let (mut tester, _) = tester(builder(), &world);

    tester.get("/orders/7").await;
    tester.assert_page::<OrderPage>().assert_text("id", "7");
    assert_eq!(world.answers(), [false, false]);

    // The parameters compare as the URL they write: a query in another order, or with parameters the page does not
    // take, is the same.
    tester.get("/orders/7?utm=mail&tab=lines").await;
    tester.assert_page::<OrderPage>();
    assert_eq!(world.answers(), [false, false]);
}

#[tokio::test]
async fn the_page_itself_with_other_parameters_goes() {
    let world = World::default();
    world.init(&[Act::Next]);
    let (mut tester, _) = tester(builder(), &world);

    let answer = tester.fetch_url("/orders/7").await;

    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), Some("/orders/8"));
}

#[tokio::test]
async fn the_last_redirect_that_goes_wins() {
    let world = World::default();
    let (mut tester, _) = tester(builder(), &world);

    world.init(&[Act::Receipt, Act::List]);
    let answer = tester.fetch_url("/orders/7").await;
    assert_eq!(answer.header(LOCATION), Some("/orders"));

    // One that is dropped leaves the one before.
    world.init(&[Act::Receipt, Act::Itself]);
    let answer = tester.fetch_url("/orders/7").await;
    assert_eq!(answer.header(LOCATION), Some("/receipts/7"));
    assert_eq!(world.answers(), [true, true, true, false]);
}

#[tokio::test]
async fn an_error_after_a_redirect_wins() {
    let world = World::default();
    world.init(&[Act::Receipt, Act::Fail]);
    let (mut tester, _) = tester(builder(), &world);

    let answer = tester.fetch_url("/orders/7").await;

    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    assert_eq!(answer.header(LOCATION), None);
}

#[tokio::test]
async fn what_the_page_changed_in_the_session_and_its_cookies_are_kept() {
    let world = World::default();
    world.init(&[Act::Note, Act::Cookie, Act::Receipt]);
    let (mut tester, _) = tester(builder(), &world);

    tester.get("/orders/7").await;

    tester
        .assert_page::<ReceiptPage>()
        .assert_text("title", "Receipt 7, seen");
    assert_eq!(tester.cookie("seen"), Some("1"));
}

#[tokio::test]
async fn a_fresh_visit_s_load_sends_the_browser_elsewhere_and_keeps_nothing() {
    let world = World::default();
    world.load(&[Act::List]);
    let (mut tester, heard) = tester(builder(), &world);

    let answer = tester.fetch_url("/orders/7").await;

    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), Some("/orders"));
    assert_eq!(world.loads(), 1);
    assert_eq!(heard.take(), ["making OrderPage", "completing GET"]);
}

#[tokio::test]
async fn a_version_shown_again_sends_the_browser_elsewhere_and_stays_as_it_was() {
    let world = World::default();
    let (mut tester, heard) = tester(builder(), &world);
    tester.get("/orders/7").await;
    tester.click("add").await;
    tester.assert_text("count", "1");
    let version = tester.url().to_owned();
    heard.take();

    // The order is gone: a reload of its version goes to the list.
    world.load(&[Act::List]);
    let answer = tester.fetch_url(version.clone()).await;
    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), Some("/orders"));
    assert_eq!(answer.header(CACHE_CONTROL), Some("no-store"));
    // The version is read, never saved again, kept longer or spent, nor rendered: no render of it is made.
    assert_eq!(heard.take(), ["store load", "reopening OrderPage", "completing GET"]);

    // The version is as it was.
    world.load(&[]);
    tester.get(&version).await;
    tester.assert_page::<OrderPage>().assert_text("count", "1");
    assert!(heard.take().contains(&"loaded OrderPage".to_owned()));
}

#[tokio::test]
async fn a_version_shown_again_that_sends_the_browser_to_itself_starts_the_page_again() {
    let world = World::default();
    let (mut tester, _) = tester(builder(), &world);
    tester.get("/orders/7").await;
    tester.click("add").await;
    tester.assert_text("count", "1");

    world.load(&[Act::Itself]);
    tester.reload().await;

    // The fresh visit drops the same redirect, and shows the page.
    tester.assert_page::<OrderPage>().assert_text("count", "0");
    assert_eq!(world.answers(), [true, false]);
}

#[tokio::test]
async fn a_load_before_an_event_s_handler_sends_the_browser_nowhere() {
    let world = World::default();
    let (mut tester, _) = tester(builder(), &world);
    tester.get("/orders/7").await;

    // The order is gone: the load before the handler, and the one that renders the kept page again, do nothing.
    world.load(&[Act::List]);
    tester.click("keep").await;
    tester.assert_page::<OrderPage>().assert_text("count", "1");
    assert_eq!(world.answers(), [false, false]);

    // Without the page kept, the browser goes to its new version, whose `load` sends it to the list.
    tester.click("add").await;
    assert_eq!(world.answers(), [false, true]);
    tester.assert_page::<ListPage>();
}

#[tokio::test]
async fn two_pages_that_send_the_browser_to_each_other_loop_until_the_browser_stops() {
    let world = World::default();
    let (mut tester, _) = tester(builder(), &world);

    let ping = tester.fetch_url("/ping").await;
    let pong = tester.fetch_url("/pong").await;

    // Bails sees one hop at a time: the browser stops the loop, after some twenty.
    assert_eq!(ping.header(LOCATION), Some("/pong"));
    assert_eq!(pong.header(LOCATION), Some("/ping"));
}

fn texts() -> Texts {
    Texts::builder()
        .add("en", "greeting = Hello")
        .add("es", "greeting = Hola")
        .default_language("en")
        .build()
        .expect("the texts read")
}

#[tokio::test]
async fn the_urls_carry_the_base_path_and_the_language_and_the_url_listeners_map_them() {
    let world = World::default();
    world.init(&[Act::HomeUrl, Act::Receipt]);
    let builder = builder()
        .base_path("/shop")
        .texts(texts())
        .language_prefix(true)
        .url_listener(|url: &mut MappedUrl<'_>| {
            if url.page().is_some() {
                url.set("tenant", "acme")?;
            }
            Ok(())
        });
    let (mut tester, _) = tester(builder, &world);

    let answer = tester.fetch_url("/shop/es/orders/7").await;

    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), Some("/shop/es/receipts/7?tenant=acme"));
    assert_eq!(world.homes(), [Some("/shop/es/orders?tenant=acme".to_owned())]);
}
