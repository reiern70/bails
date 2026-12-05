//! Events on tasks of their own (#176): an event whose browser stops waiting for it runs to its end once the
//! application detached it, so the second click finds what it made, as many at once as the application allows; past
//! that, it is cancelled with its connection, as any request. On its task, a handler that panics is answered as the
//! application answers a panic, and its request is the current one (#187). That what it logs is in the request's span
//! is tested in `tests/spans.rs`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN};
use axum::http::{Request, StatusCode};
use bails::{
    App, BoxFuture, Component, Label, Link, MemoryStore, Mode, Page, PageContext, RenderKey, Result, SessionId, Spend,
    StateKey, StateStore, StateToken, StoredState, template,
};
use bails_axum::RouterExt;
use hyper::client::conn::http1::SendRequest;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use crate::browser::Browser;
use crate::pages::{Counter, CounterPage};

/// A store in memory whose next save, once armed, takes a while: an event that takes long.
#[derive(Clone, Default)]
struct SlowSave {
    store: Arc<MemoryStore>,
    armed: Arc<AtomicBool>,
}

impl StateStore for SlowSave {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            if self.armed.swap(false, Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            self.store.save(key, state, ttl).await
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.store.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.store.spend(render, ttl)
    }
}

/// A browser of the server at `address`, over a new connection, with its driver.
async fn connect(address: SocketAddr) -> (SendRequest<axum::body::Body>, JoinHandle<()>) {
    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    let driver = tokio::spawn(async move {
        let _ = driver.await;
    });
    (connection, driver)
}

/// Serves the counter with `detached` events at most detached at once, clicks it on a connection that drops while the
/// click's version is being saved, then clicks it again from the same page: the page the second click goes to.
async fn click_dropped_then_again(detached: usize) -> String {
    let store = SlowSave::default();
    let app = App::builder()
        .mount::<CounterPage>("/counter")
        .store(store.clone())
        .stale_wait(Duration::from_secs(1))
        .detached_events(detached)
        .build();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, Router::new().bails(app)).await });
    let (connection, _driver) = connect(address).await;
    let mut browser = Browser::over(connection, address.to_string());
    let page = browser.get("/counter").await;
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
    let form = form_urlencoded::Serializer::new(String::new())
        .extend_pairs([("bails-state", &state), ("bails-token", &token)])
        .finish();

    // The first click, on a connection of its own, which the browser closes while the event is being saved, as when the
    // user clicks again and the browser drops the first request.
    store.armed.store(true, Ordering::SeqCst);
    let (mut first, driver) = connect(address).await;
    let request = Request::post("/counter?e=increment.click")
        .header(HOST, address.to_string())
        .header(ORIGIN, format!("http://{address}"))
        .header(COOKIE, browser.cookie().unwrap())
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(axum::body::Body::from(form))
        .unwrap();
    first.ready().await.unwrap();
    let sent = tokio::time::timeout(Duration::from_millis(100), first.send_request(request)).await;
    assert!(sent.is_err(), "the first is still being saved");
    drop(first);
    driver.abort();

    let again = browser.click(&page, "/counter", "increment").await;
    assert_eq!(again.status, StatusCode::SEE_OTHER, "{}", again.text());
    let page = browser.get(again.location()).await;
    server.abort();
    page.text().to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_event_runs_to_its_end_when_the_browser_stops_waiting_for_it() {
    // The second click finds what the first made, rather than a copy after the wait.
    let shown = click_dropped_then_again(1).await;
    assert!(shown.contains(">1</span>"), "{shown}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn past_the_detached_events_allowed_an_event_stops_with_its_connection() {
    // With no place free, the first click ran attached, and was cancelled with its connection before it saved its
    // version: the second waits for it in vain, and goes to a copy of the page as it was.
    let shown = click_dropped_then_again(0).await;
    assert!(shown.contains(">0</span>"), "{shown}");
}

#[template("counter.html")]
struct ClickView;

/// A counter whose click panics.
struct ClickPage;

impl Page for ClickPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(ClickView {
            count: Label::new(|_: &Counter| 0),
            increment: Link::new(|_: &mut Counter, cx| {
                if cx.extension::<Panics>().is_some() {
                    panic!("the handler failed");
                }
            }),
        })
    }
}

/// Makes the click panic.
#[derive(Clone)]
struct Panics;

#[tokio::test]
async fn an_event_that_panics_on_its_task_is_answered_as_a_panic() {
    let app = App::builder()
        .mount::<ClickPage>("/click")
        .extension(Panics)
        .mode(Mode::Production)
        .build();
    let mut browser = Browser::new(Router::new().bails(app));
    let page = browser.get("/click").await;

    let answer = browser.click(&page, "/click", "increment").await;

    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", answer.text());
    assert!(answer.text().contains("Something went wrong"), "{}", answer.text());
}

/// What the click saw of the current request (#187).
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Seen {
    route: String,
}

/// A page whose click notes the route of the current request, on the event's own task.
struct WherePage;

impl Page for WherePage {
    type Params = ();
    type State = Seen;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Seen> {
        Ok(Seen::default())
    }

    fn build(_state: &Seen) -> Box<dyn Component<Seen>> {
        Box::new(ClickView {
            count: Label::new(|seen: &Seen| seen.route.clone()),
            increment: Link::new(|seen: &mut Seen, _cx| {
                seen.route = bails::current::request()
                    .and_then(|request| request.route().map(str::to_owned))
                    .unwrap_or_else(|| "none".to_owned());
            }),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_event_on_its_own_task_has_its_request_as_the_current_one() {
    let app = App::builder().mount::<WherePage>("/where").build();
    let mut browser = Browser::new(Router::new().bails(app));
    let page = browser.get("/where").await;

    let answer = browser.click(&page, "/where", "increment").await;

    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">/where</span>"), "{}", page.text());
}
