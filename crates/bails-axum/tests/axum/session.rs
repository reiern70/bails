//! The application's session read by the router's other routes (#1392).

use std::future::ready;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bails::session::Updated;
use bails::{
    App, BoxFuture, Component, Error, ErrorKind, Label, Link, MemorySessionStore, Mode, Page, PageContext, Result,
    SealedSessionStore, SealingKey, SessionId, SessionRenewal, SessionStore, template,
};
use bails_axum::{RouterExt, Session, SessionLayer};
use serde::{Deserialize, Serialize};

use crate::browser::Browser;

#[template("counter.html")]
struct CounterView;

#[derive(Default, Serialize, Deserialize)]
struct Clicks(u32);

/// A page whose link counts the clicks in the session.
struct ClicksPage;

impl Page for ClicksPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(CounterView {
            count: Label::new(|_: &()| 0),
            increment: Link::new(|_: &mut (), cx| cx.session::<Clicks>().expect("the session").0 += 1),
        })
    }
}

/// A store in memory that fails to load while the test says so.
#[derive(Default)]
struct Failing {
    store: MemorySessionStore,
    failing: AtomicBool,
}

impl SessionStore for Failing {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.store.save(id, session, ttl)
    }

    fn update<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Updated>> {
        self.store.update(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        if self.failing.load(Ordering::Relaxed) {
            return Box::pin(ready(Err(Error::new(ErrorKind::Internal, "the store is down"))));
        }
        self.store.load(id, carried)
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.store.remove(id)
    }
}

async fn clicks(session: Session<Clicks>) -> String {
    session.0.to_string()
}

async fn maybe(session: Option<Session<Clicks>>) -> &'static str {
    if session.is_some() { "a session" } else { "none" }
}

/// Lets only requests with a session through, as before a service of files.
async fn gate(request: Request, next: Next) -> Response {
    match request.extensions().get::<Session<Clicks>>() {
        Some(_) => next.run(request).await,
        None => StatusCode::FORBIDDEN.into_response(),
    }
}

fn router(store: impl SessionStore + 'static) -> Router {
    let app = App::builder()
        .mount::<ClicksPage>("/clicks")
        .session::<Clicks>()
        .session_store(store)
        .session_idle_timeout(Duration::from_secs(2))
        .mode(Mode::Development)
        .build();
    Router::new()
        .route("/file", get(|| async { "the file" }).layer(from_fn(gate)))
        .route("/api/clicks", get(clicks))
        .route("/api/maybe", get(maybe))
        .route_layer(SessionLayer::<Clicks>::new(app.clone(), SessionRenewal::Renew))
        .route("/bare", get(clicks))
        .bails(app)
}

#[tokio::test]
async fn the_other_routes_read_the_session() {
    let store = Arc::new(Failing::default());
    let mut browser = Browser::new(router(Arc::clone(&store)));
    assert_eq!(browser.get("/api/clicks").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(browser.get("/api/maybe").await.text(), "none");
    assert_eq!(browser.get("/file").await.status, StatusCode::FORBIDDEN);

    let page = browser.get("/clicks").await;
    browser.click(&page, "/clicks", "increment").await;
    let answer = browser.get("/api/clicks").await;
    assert_eq!((answer.status, answer.text()), (StatusCode::OK, "1"));
    assert_eq!(browser.get("/api/maybe").await.text(), "a session");
    assert_eq!(browser.get("/file").await.text(), "the file");
    assert_eq!(
        browser.get("/bare").await.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "without the layer"
    );

    store.failing.store(true, Ordering::Relaxed);
    for path in ["/api/clicks", "/api/maybe"] {
        let answer = browser.get(path).await;
        assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
    }
    assert_eq!(browser.get("/file").await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_answer_renews_a_session_kept_in_the_browser() {
    let store = SealedSessionStore::encrypted(vec![SealingKey::new(1, [9; 32])]);
    let router = router(store);
    let mut browser = Browser::new(router.clone());
    let page = browser.get("/clicks").await;
    let answer = browser.click(&page, "/clicks", "increment").await;
    let cookies: Vec<&str> = answer
        .headers
        .get_all(SET_COOKIE)
        .iter()
        .map(|cookie| cookie.to_str().unwrap().split(';').next().unwrap())
        .collect();
    let cookies = cookies.join("; ");

    tokio::time::sleep(Duration::from_millis(1_000)).await;
    let request = Request::get("/api/clicks").header("cookie", &cookies);
    let answer = Browser::new(router).send(request, axum::body::Body::empty()).await;
    assert_eq!(answer.text(), "1");
    let renewed = answer.headers[SET_COOKIE].to_str().unwrap();
    assert!(renewed.starts_with("bails-session-data="), "{renewed}");
}
