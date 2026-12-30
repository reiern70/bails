//! The access rule asks about a page's connection for pushes (#297): as it opens, as it opens again, and at a check each
//! heartbeat interval, whatever was pushed meanwhile; a refusal is a push that reloads the page and ends the
//! connection, which opens for it alone when it is refused at once, so that the browser logs no error (#1882). `Pusher::end_session` closes a session's connections at once,
//! and they open again, asked anew.

use std::any::type_name;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::access::{Access, AccessContext, AccessRule, Requested};
use bails::push::{MARK_META, MARK_PARAM, MemoryPushBus, PUSH_ATTRIBUTE, PUSH_PATH, Push, TOKEN_PARAM, Timer, TopicOf};
use bails::session::SESSION_DATA_COOKIE;
use bails::socket::{Accepted, Outgoing, SOCKET_PATH, Socket, Upgrades};
use bails::state::SESSION_COOKIE;
use bails::{
    App, AppBuilder, Body, BoxFuture, Component, ComponentExt, Container, Error, ErrorKind, Label, Link,
    MemorySessionStore, Mode, Page, PageContext, Replaced, Result, SealedSessionStore, SealingKey, SessionId,
    SessionKey, SessionStore, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{HOST, ORIGIN};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::Instant;
use tower_service::Service;

const ORDERS: TopicOf<()> = TopicOf::new("orders");

/// What the session keeps: whether a request took the user's right away.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    demoted: bool,
}

#[template("templates/push_access.html")]
struct OrdersView;

fn orders() -> Box<dyn Component<()>> {
    Box::new(OrdersView {
        orders: Container::empty().subscribe_to(ORDERS),
        demote: Link::new(|_: &mut (), cx| {
            cx.session::<Visit>().expect("the session").demoted = true;
        }),
    })
}

/// The keys of the sessions that opened a page, in order.
#[derive(Clone, Default)]
struct Keys(Arc<Mutex<Vec<SessionKey>>>);

impl Keys {
    fn last(&self) -> SessionKey {
        self.0.lock().unwrap().last().cloned().expect("a page was opened")
    }
}

/// The page the rule guards, whose session is kept by the keys.
struct OrdersPage;

impl Page for OrdersPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<()> {
        let keys = cx.extension::<Keys>().expect("the keys");
        keys.0.lock().unwrap().push(cx.session_key().expect("a page's session"));
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        orders()
    }
}

/// A page that refuses its own connections, and is given no parameters for them, as it gives none for its state.
struct GuardedPage;

impl Page for GuardedPage {
    type Params = ();
    type State = ();

    fn access(params: Option<&()>, cx: &AccessContext<'_>) -> Access {
        if cx.requested() == Requested::Push {
            assert!(params.is_none(), "a connection has no state to give parameters from");
            Access::Deny
        } else {
            Access::Allow
        }
    }

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        orders()
    }
}

/// What a shelf page keeps, and its parameters: the shelf, and the tab it shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Shelf {
    id: String,
    tab: Option<String>,
}

/// The parameters the shelf page's access was given for connections, in order.
#[derive(Clone, Default)]
struct Shelves(Arc<Mutex<Vec<Option<Shelf>>>>);

impl Shelves {
    fn take(&self) -> Vec<Option<Shelf>> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// A page that gives its parameters from its state, which shows the tab `first` when the URL names none; its access
/// refuses the connections of the tab `closed`, which its link goes to.
struct ShelfPage;

impl Page for ShelfPage {
    type Params = Shelf;
    type State = Shelf;

    fn access(params: Option<&Shelf>, cx: &AccessContext<'_>) -> Access {
        if cx.requested() != Requested::Push {
            return Access::Allow;
        }
        let shelves = cx.extension::<Shelves>().expect("the shelves");
        shelves.0.lock().unwrap().push(params.cloned());
        match params {
            Some(shelf) if shelf.tab.as_deref() != Some("closed") => Access::Allow,
            _ => Access::Deny,
        }
    }

    async fn init(params: Shelf, _cx: &PageContext<'_>) -> Result<Shelf> {
        let tab = params.tab.unwrap_or_else(|| "first".to_owned());
        Ok(Shelf {
            id: params.id,
            tab: Some(tab),
        })
    }

    fn params(shelf: &Shelf) -> Option<Shelf> {
        Some(shelf.clone())
    }

    fn build(_state: &Shelf) -> Box<dyn Component<Shelf>> {
        Box::new(OrdersView {
            orders: Container::empty().subscribe_to(ORDERS),
            demote: Link::new(|shelf: &mut Shelf, _cx| shelf.tab = Some("closed".to_owned())),
        })
    }
}

#[template("templates/authz_plain.html")]
struct PlainView;

struct SignInPage;

impl Page for SignInPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(PlainView {
            title: Label::new(|_: &()| "Sign in"),
        })
    }
}

/// A value of the application's in every request's extensions.
#[derive(Clone)]
struct Marker;

/// What the rule read of a connection.
#[derive(Clone, Debug)]
struct Seen {
    page: Option<&'static str>,
    route: String,
    method: Method,
    ajax: bool,
    credentials: bool,
    trace: Option<String>,
    marker: bool,
    session: bool,
    sign_in: bool,
}

const ALLOW: u8 = 0;
const SIGN_IN: u8 = 1;
const DENY: u8 = 2;
const PANIC: u8 = 3;

/// The application's rule: it answers as the test sets it, and denies a session a request demoted; it keeps what it
/// read of the connections.
#[derive(Clone, Default)]
struct Gate(Arc<GateState>);

#[derive(Default)]
struct GateState {
    answer: AtomicU8,
    seen: Mutex<Vec<Seen>>,
}

impl Gate {
    fn set(&self, answer: u8) {
        self.0.answer.store(answer, Ordering::Relaxed);
    }

    fn seen(&self) -> Vec<Seen> {
        self.0.seen.lock().unwrap().clone()
    }
}

impl AccessRule for Gate {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        let answer = self.0.answer.load(Ordering::Relaxed);
        if cx.requested() == Requested::Push {
            let credentials = ["cookie", "authorization"].iter().any(|name| cx.header(name).is_some())
                || cx
                    .headers()
                    .any(|(name, _)| name == "cookie" || name == "authorization");
            self.0.seen.lock().unwrap().push(Seen {
                page: cx.page(),
                route: cx.route().to_owned(),
                method: cx.method().clone(),
                ajax: cx.is_ajax(),
                credentials,
                trace: cx.header("x-trace").map(|value| value.to_str().unwrap().to_owned()),
                marker: cx.extension::<Marker>().is_some(),
                session: cx.session::<Visit>().is_ok(),
                sign_in: cx.is_sign_in_page(),
            });
            if answer == PANIC {
                panic!("the rule cannot tell");
            }
        }
        if cx.is_sign_in_page() {
            return Access::Allow;
        }
        let Ok(visit) = cx.session::<Visit>() else {
            return Access::Deny;
        };
        match answer {
            _ if visit.demoted => Access::Deny,
            SIGN_IN => Access::SignIn,
            DENY => Access::Deny,
            _ => Access::Allow,
        }
    }
}

fn builder(gate: &Gate, keys: &Keys) -> AppBuilder {
    App::builder()
        .mount::<OrdersPage>("/orders")
        .mount::<GuardedPage>("/guarded")
        .mount::<ShelfPage>("/shelves/{id}")
        .mount::<SignInPage>("/sign-in")
        .mode(Mode::Development)
        .session::<Visit>()
        .access_rule(gate.clone())
        .sign_in_page::<SignInPage>(())
        .extension(keys.clone())
        .extension(Marker)
        .push_heartbeat(Duration::from_secs(30))
}

fn timer() -> Timer {
    Timer::new(|duration| Box::pin(tokio::time::sleep(duration)))
}

/// The query of the connection of `tester`'s page: its tokens, and its mark.
fn query(tester: &Tester) -> String {
    let mut query = form_urlencoded::Serializer::new(String::new());
    for token in tokens(tester) {
        query.append_pair(TOKEN_PARAM, &token);
    }
    query.append_pair(MARK_PARAM, &meta(tester, MARK_META));
    query.finish()
}

/// The push tokens of `tester`'s page; none when it has none.
fn tokens(tester: &Tester) -> Vec<String> {
    tester
        .element("orders")
        .expect("the subscribed element")
        .attribute(PUSH_ATTRIBUTE)
        .unwrap_or_default()
        .split(' ')
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The query of a connection with `tokens`, without a mark.
fn tokens_query(tokens: &[String]) -> String {
    let mut query = form_urlencoded::Serializer::new(String::new());
    for token in tokens {
        query.append_pair(TOKEN_PARAM, token);
    }
    query.finish()
}

/// The content of the `<meta>` element `name` of `tester`'s page.
fn meta(tester: &Tester, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let html = tester.html();
    let at = html.find(&start).unwrap_or_else(|| panic!("no meta {name}")) + start.len();
    html[at..at + html[at..].find('"').unwrap()].to_owned()
}

/// The `Cookie` header of `tester`'s session: its id, and its data when the browser carries it.
fn cookie(tester: &Tester) -> String {
    let mut cookie = format!("{SESSION_COOKIE}={}", tester.cookie(SESSION_COOKIE).expect("a session"));
    if let Some(data) = tester.cookie(SESSION_DATA_COOKIE) {
        cookie.push_str(&format!("; {SESSION_DATA_COOKIE}={data}"));
    }
    cookie
}

/// What `app` answers a connection with `query` and `headers`: its status, its headers, and its body, or its first
/// frame when it opened.
async fn open(app: &App, query: &str, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, Bytes) {
    let mut request = Request::builder()
        .uri(format!("{PUSH_PATH}?{query}"))
        .header(HOST, "bails.test");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app.clone().call(request.body(Body::empty()).unwrap()).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = if parts.status == StatusCode::OK {
        let mut body = std::pin::pin!(body);
        let frame = std::future::poll_fn(|cx| http_body::Body::poll_frame(body.as_mut(), cx)).await;
        frame.unwrap().unwrap().into_data().unwrap()
    } else {
        body.collect().await.unwrap().to_bytes()
    };
    (parts.status, parts.headers, bytes)
}

/// Asserts that `app` refuses a connection with `query` and `headers` for its access: it opens, says so, and ends.
async fn assert_refused(app: &App, query: &str, headers: &[(&str, &str)], why: &str) {
    let mut request = Request::builder()
        .uri(format!("{PUSH_PATH}?{query}"))
        .header(HOST, "bails.test");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app.clone().call(request.body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{why}");
    let body = tokio::time::timeout(Duration::from_secs(5), response.into_body().collect());
    let body = body.await.unwrap_or_else(|_| panic!("{why}: it did not end")).unwrap();
    let text = String::from_utf8(body.to_bytes().to_vec()).unwrap();
    let data = text
        .strip_prefix(":\n\ndata: ")
        .unwrap_or_else(|| panic!("{why}: {text}"));
    assert_eq!(serde_json::from_str::<Value>(data).unwrap(), refused(), "{why}");
}

/// The push that says that a connection was refused as it opened.
fn refused() -> Value {
    json!({ "v": 1, "reload": true, "end": true, "refused": true })
}

/// A page of `app` opened by a new browser. With `beats`, in a test whose time is paused, its requests bring the
/// runtime's timer, so its connections beat and are checked; a test whose time runs has none, as a check would come at
/// a moment it cannot tell.
async fn opened(app: &App, beats: bool) -> Tester {
    let mut tester = browser(app, beats);
    tester.start::<OrdersPage>(()).await;
    tester
}

fn browser(app: &App, beats: bool) -> Tester {
    let tester = Tester::new(app.clone());
    if beats { tester.with_extension(timer()) } else { tester }
}

/// Another tab of `tester`'s browser, on a page of its own of the same session.
async fn tab(app: &App, tester: &Tester, beats: bool) -> Tester {
    let mut tab = browser(app, beats);
    tab.set_cookie(SESSION_COOKIE, tester.cookie(SESSION_COOKIE).unwrap());
    tab.start::<OrdersPage>(()).await;
    tab
}

#[tokio::test]
async fn a_connection_the_rule_refuses_only_says_so_and_disturbs_no_other() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).push_limits(1, 100).build();
    let mut ana = opened(&app, false).await;
    let mut tab = tab(&app, &ana, false).await;
    tab.connect().await;
    let (query, cookie) = (query(&ana), cookie(&ana));

    let forged = query.replacen("t=orders", "t=order", 1);
    assert_ne!(forged, query);
    let refusal = open(&app, &forged, &[("cookie", &cookie)]).await;
    assert_eq!(refusal.0, StatusCode::FORBIDDEN);
    for (answer, why) in [(DENY, "denied"), (SIGN_IN, "sent to sign in")] {
        gate.set(answer);
        // The same bytes whatever refused it, never the way to sign in.
        assert_refused(&app, &query, &[("cookie", &cookie)], why).await;
    }
    tab.assert_no_push();
    assert!(
        tab.is_connected(),
        "a refused connection ends none of the session's, though one is all it may have"
    );

    gate.set(ALLOW);
    assert_eq!(open(&app, &query, &[("cookie", &cookie)]).await.0, StatusCode::OK);
    tab.receive().await;
    assert!(tab.pushed().unwrap().end, "an allowed one takes the session's place");

    // The page's own access is asked first, without parameters, as the page gives none.
    ana.start::<GuardedPage>(()).await;
    assert_refused(
        &app,
        &self::query(&ana),
        &[("cookie", &cookie)],
        "the page's own access",
    )
    .await;
}

#[tokio::test]
async fn the_rule_reads_the_page_its_route_and_the_session_but_no_credential() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).build();
    let ana = opened(&app, false).await;

    let headers = [
        ("cookie", cookie(&ana)),
        ("authorization", "Bearer secret".to_owned()),
        ("x-trace", "7".to_owned()),
    ];
    let headers: Vec<(&str, &str)> = headers.iter().map(|(name, value)| (*name, value.as_str())).collect();
    assert_eq!(open(&app, &query(&ana), &headers).await.0, StatusCode::OK);

    let seen = gate.seen();
    assert_eq!(seen.len(), 1, "asked once as it opened: {seen:?}");
    let seen = &seen[0];
    assert_eq!(seen.page, Some(type_name::<OrdersPage>()));
    assert_eq!(seen.route, "/orders");
    assert_eq!(seen.method, Method::GET);
    assert!(!seen.ajax && !seen.sign_in);
    assert!(!seen.credentials, "neither the cookie nor the authorization");
    assert_eq!(seen.trace.as_deref(), Some("7"), "the other headers");
    assert!(seen.marker, "the application's extensions");
    assert!(seen.session, "the session");
}

#[tokio::test]
async fn a_connection_that_opens_again_is_asked_again() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).build();
    let mut ana = opened(&app, false).await;
    ana.connect().await;
    app.pusher().send(ORDERS, Push::new().message(json!("first")));
    ana.receive().await;
    ana.disconnect();
    let (query, cookie) = (query(&ana), cookie(&ana));
    let last = format!("{query}&last=x");

    gate.set(DENY);
    for (query, headers) in [
        (&query, vec![("cookie", cookie.as_str()), ("last-event-id", "x")]),
        (&last, vec![("cookie", cookie.as_str())]),
    ] {
        assert_refused(&app, query, &headers, &format!("{headers:?}")).await;
    }
    gate.set(ALLOW);
    assert_eq!(open(&app, &last, &[("cookie", &cookie)]).await.0, StatusCode::OK);
}

#[tokio::test(start_paused = true)]
async fn a_right_taken_away_stops_the_pushes_within_a_check_however_busy_the_topic() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).build();
    let mut ana = opened(&app, true).await;
    ana.connect().await;
    // A push every 4 seconds: the heartbeat never beats, as something is sent within its interval.
    let pusher = app.pusher();
    let busy = tokio::spawn(async move {
        for n in 0_u32..=u32::MAX {
            tokio::time::sleep(Duration::from_secs(4)).await;
            pusher.send(ORDERS, Push::new().message(json!(n)));
        }
    });
    for n in 0..10 {
        ana.receive().await;
        assert_eq!(ana.pushed().unwrap().messages, [json!(n)]);
    }
    assert!(gate.seen().len() >= 2, "asked as it opened, and at a check since");

    gate.set(DENY);
    let denied = Instant::now();
    while !ana.receive().await.pushed().unwrap().end {}
    assert!(
        denied.elapsed() <= Duration::from_secs(30),
        "within a heartbeat interval: {:?}",
        denied.elapsed()
    );
    let pushed = ana.pushed().unwrap();
    assert!(pushed.answer.reload, "the page reloads");
    assert!(pushed.messages.is_empty(), "with nothing of what waited");
    ana.assert_status(StatusCode::FORBIDDEN);
    assert!(!ana.is_connected());
    busy.abort();
}

#[tokio::test(start_paused = true)]
async fn a_check_reads_the_session_the_store_keeps_at_that_moment() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).build();
    let mut ana = opened(&app, true).await;
    let mut tab = tab(&app, &ana, true).await;
    ana.connect().await;

    // Another request of the session takes the right away, without a login.
    tab.click("demote").await;
    tokio::time::sleep(Duration::from_secs(31)).await;
    ana.receive().await;
    let pushed = ana.pushed().unwrap();
    assert!(pushed.end && pushed.answer.reload);
    ana.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test(start_paused = true)]
async fn a_session_in_the_cookie_is_the_one_the_connection_opened_with_until_end_session() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys)
        .session_store(SealedSessionStore::signed(vec![SealingKey::generate(1)]))
        .build();
    let mut ana = opened(&app, true).await;
    let mut tab = tab(&app, &ana, true).await;
    ana.connect().await;

    // The request that takes the right away writes it into the tab's cookie: the connection keeps the cookie it opened
    // with, so its checks do not see it.
    tab.click("demote").await;
    assert!(
        tab.cookie(SESSION_DATA_COOKIE).is_some(),
        "the session is in the cookie"
    );
    tokio::time::sleep(Duration::from_secs(61)).await;
    ana.assert_no_push();
    assert!(ana.is_connected(), "still allowed, as far as its cookie says");

    // Ending the session's connections makes the page open its own again, with the browser's cookie as it is now.
    app.pusher().end_session(&keys.last());
    assert!(!ana.is_connected());
    assert!(ana.pushed().is_none(), "closed without a push");
    let (query, cookie) = (query(&ana), cookie(&tab));
    assert_refused(&app, &query, &[("cookie", &cookie)], "with the cookie as it is now").await;
}

#[tokio::test]
async fn end_session_closes_one_session_s_connections_on_every_server_and_they_catch_up() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let bus = Arc::new(MemoryPushBus::new());
    let one = builder(&gate, &keys).push_bus(Arc::clone(&bus)).build();
    let two = builder(&gate, &keys).push_bus(bus).build();
    let mut ana = opened(&two, false).await;
    let key = keys.last();
    let mut bea = opened(&two, false).await;
    ana.connect().await;
    bea.connect().await;

    one.pusher().end_session(&key);
    assert!(!ana.is_connected(), "on the other server too");
    assert!(
        ana.pushed().is_none(),
        "closed without a push, so the page opens it again"
    );
    bea.assert_no_push();
    assert!(bea.is_connected(), "other sessions keep theirs");

    one.pusher().send(ORDERS, Push::new().message(json!("meanwhile")));
    bea.receive().await;
    ana.connect().await.receive().await;
    assert_eq!(ana.pushed().unwrap().messages, [json!("meanwhile")], "what it missed");

    gate.set(DENY);
    one.pusher().end_session(&key);
    assert!(!ana.is_connected());
    assert_refused(
        &two,
        &query(&ana),
        &[("cookie", &cookie(&ana))],
        "asked as it opens again",
    )
    .await;
    assert!(bea.is_connected());
}

#[tokio::test]
async fn a_push_cannot_close_connections_as_end_session_does() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).build();
    let mut ana = opened(&app, false).await;
    ana.connect().await;

    // A push read from JSON that says it, as one that came from elsewhere: a push has no such mark, which is the bus'
    // envelope's, and Bails' own.
    let push: Push = serde_json::from_value(json!({ "v": 1, "reconnect": true, "messages": ["hi"] })).unwrap();
    app.pusher().send(ORDERS, push);
    ana.receive().await;
    assert_eq!(ana.pushed().unwrap().messages, [json!("hi")]);
    let sent = serde_json::to_value(ana.pushed().unwrap()).unwrap();
    assert_eq!(sent, json!({ "v": 1, "messages": ["hi"] }));
    assert!(ana.is_connected());
}

/// A store that fails while the test says so.
#[derive(Default)]
struct Failing {
    store: MemorySessionStore,
    failing: AtomicBool,
}

impl Failing {
    fn failed(&self) -> Result<()> {
        if self.failing.load(Ordering::Relaxed) {
            Err(Error::new(ErrorKind::Internal, "the store is down"))
        } else {
            Ok(())
        }
    }
}

impl SessionStore for Failing {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.store.save(id, session, ttl)
    }

    fn replace<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Replaced>> {
        self.store.replace(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        match self.failed() {
            Ok(()) => self.store.load(id, carried),
            Err(error) => Box::pin(std::future::ready(Err(error))),
        }
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.store.remove(id)
    }
}

#[tokio::test(start_paused = true)]
async fn a_store_that_cannot_tell_closes_the_connection_and_it_opens_again_once_the_store_answers() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let store = Arc::new(Failing::default());
    let app = builder(&gate, &keys).session_store(Arc::clone(&store)).build();
    let mut ana = opened(&app, true).await;
    ana.connect().await;

    store.failing.store(true, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(31)).await;
    assert!(!ana.is_connected(), "closed at the check");
    assert!(ana.pushed().is_none(), "without a push, so the page opens it again");
    let (status, _, _) = open(&app, &query(&ana), &[("cookie", &cookie(&ana))]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "it tries again later");

    store.failing.store(false, Ordering::Relaxed);
    ana.connect().await;
    assert!(ana.is_connected());
}

#[tokio::test(start_paused = true)]
async fn a_rule_that_panics_closes_the_connection() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).build();
    let mut ana = opened(&app, true).await;
    ana.connect().await;

    gate.set(PANIC);
    tokio::time::sleep(Duration::from_secs(31)).await;
    assert!(!ana.is_connected());
    assert!(ana.pushed().is_none());
    let (status, _, _) = open(&app, &query(&ana), &[("cookie", &cookie(&ana))]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn a_connection_whose_page_is_no_longer_mounted_where_its_tokens_say_is_refused() {
    let secret = [9; 32];
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).secret(secret).build();
    let ana = opened(&app, false).await;
    let (query, cookie) = (query(&ana), cookie(&ana));
    assert_eq!(open(&app, &query, &[("cookie", &cookie)]).await.0, StatusCode::OK);

    // The application after a deploy that moved the page, and after one that mounted another page at its path.
    let moved = App::builder()
        .mount::<OrdersPage>("/shop/orders")
        .mode(Mode::Development)
        .session::<Visit>()
        .secret(secret)
        .build();
    let replaced = App::builder()
        .mount::<GuardedPage>("/orders")
        .mode(Mode::Development)
        .session::<Visit>()
        .secret(secret)
        .build();
    for (app, why) in [(moved, "moved"), (replaced, "replaced")] {
        assert_refused(&app, &query, &[("cookie", &cookie)], why).await;
    }
}

/// Asks `app` for a socket for `tester`'s page, through an adapter that upgrades, with the runtime's timer.
async fn upgrade(app: &App, tester: &Tester) -> std::result::Result<Socket, StatusCode> {
    let mut request = Request::builder()
        .uri(format!("{SOCKET_PATH}?{}", query(tester)))
        .header(HOST, "bails.test")
        .header("upgrade", "websocket")
        .header("connection", "upgrade")
        .header(ORIGIN, "http://bails.test")
        .header("cookie", cookie(tester))
        .body(Body::empty())
        .unwrap();
    request.extensions_mut().insert(Upgrades);
    request.extensions_mut().insert(timer());
    let response = app.clone().call(request).await.unwrap();
    if response.status() != StatusCode::SWITCHING_PROTOCOLS {
        return Err(response.status());
    }
    Ok(response.extensions().get::<Accepted>().unwrap().take().unwrap())
}

/// The next text frame of `socket` within `wait`, as JSON, past the pings; `None` once it is done.
async fn text(socket: &mut Socket, wait: Duration) -> Option<Value> {
    loop {
        match tokio::time::timeout(wait, socket.next())
            .await
            .expect("a frame in time")
        {
            Some(Outgoing::Text(text)) => return Some(serde_json::from_str(&text).unwrap()),
            Some(Outgoing::Ping) => {}
            None => return None,
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_socket_is_asked_as_it_opens_and_at_each_check() {
    let (gate, keys) = (Gate::default(), Keys::default());
    let app = builder(&gate, &keys).websockets().build();
    let ana = opened(&app, true).await;

    gate.set(DENY);
    let mut socket = upgrade(&app, &ana).await.expect("it opens to say so");
    let wait = Duration::from_secs(1);
    assert_eq!(text(&mut socket, wait).await.unwrap()["v"], 1);
    assert_eq!(text(&mut socket, wait).await, Some(json!({ "push": refused() })));
    assert_eq!(text(&mut socket, wait).await, None, "and closes");
    gate.set(ALLOW);
    let mut socket = upgrade(&app, &ana).await.expect("allowed");
    assert_eq!(text(&mut socket, Duration::from_secs(1)).await.unwrap()["v"], 1);

    gate.set(DENY);
    let denied = Instant::now();
    assert_eq!(
        text(&mut socket, Duration::from_secs(31)).await,
        Some(json!({ "push": { "v": 1, "reload": true, "end": true } }))
    );
    assert!(denied.elapsed() <= Duration::from_secs(30));
    assert_eq!(text(&mut socket, Duration::from_secs(1)).await, None, "and it closes");
}

/// A browser that reads its connection's next frame each time it is asked, and nothing in between.
enum Reader {
    Events(Body),
    Socket(Box<Socket>),
}

impl Reader {
    /// The connection of `tester`'s page to `app`, with the runtime's timer, past its first frame.
    async fn open(app: &App, tester: &Tester, socket: bool) -> Self {
        let mut reader = if socket {
            Self::Socket(Box::new(upgrade(app, tester).await.expect("allowed")))
        } else {
            let request = Request::builder()
                .uri(format!("{PUSH_PATH}?{}", query(tester)))
                .header(HOST, "bails.test")
                .header("cookie", cookie(tester))
                .extension(timer())
                .body(Body::empty())
                .unwrap();
            let response = app.clone().call(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            Self::Events(response.into_body())
        };
        // Each poll of a connection gives one frame: the first is its greeting.
        match &mut reader {
            Self::Events(body) => assert_eq!(body.frame().await.unwrap().unwrap().into_data().unwrap(), ":\n\n"),
            Self::Socket(socket) => assert!(matches!(socket.next().await, Some(Outgoing::Text(_)))),
        }
        reader
    }

    /// The next frame, past the heartbeats; `None` once the connection is done.
    async fn next(&mut self) -> Option<String> {
        loop {
            match self {
                Self::Events(body) => {
                    let frame = body.frame().await?.unwrap().into_data().unwrap();
                    if frame != ":\n\n" {
                        return Some(String::from_utf8(frame.to_vec()).unwrap());
                    }
                }
                Self::Socket(socket) => {
                    if let Outgoing::Text(text) = socket.next().await? {
                        return Some(text);
                    }
                }
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_right_taken_away_stops_the_pushes_of_a_page_that_reads_slower_than_they_come() {
    for socket in [false, true] {
        let (gate, keys) = (Gate::default(), Keys::default());
        let app = builder(&gate, &keys).websockets().build();
        let ana = opened(&app, true).await;
        let mut reader = Reader::open(&app, &ana, socket).await;
        let push = |text: &str| {
            app.pusher().send(ORDERS, Push::new().message(json!(text)));
        };

        // Two pushes for each one read, so something always waits.
        for _ in 0..20 {
            push("allowed");
            push("allowed");
            tokio::time::sleep(Duration::from_secs(4)).await;
            assert!(reader.next().await.unwrap().contains("allowed"), "socket: {socket}");
        }

        gate.set(DENY);
        let denied = Instant::now();
        loop {
            push("allowed");
            push("allowed");
            tokio::time::sleep(Duration::from_secs(4)).await;
            let frame = reader.next().await.expect("the push that ends it");
            if frame.contains(r#""end":true"#) {
                assert!(
                    frame.contains(r#""reload":true"#) && !frame.contains("allowed"),
                    "{frame}"
                );
                break;
            }
            assert!(
                denied.elapsed() <= Duration::from_secs(30),
                "socket: {socket}: a push came {:?} after the right was taken away",
                denied.elapsed()
            );
        }
        assert_eq!(reader.next().await, None, "socket: {socket}: and it closes");
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_that_read_nothing_for_long_gets_nothing_that_waited_once_its_right_was_taken_away() {
    for socket in [false, true] {
        let (gate, keys) = (Gate::default(), Keys::default());
        let store = Arc::new(Slow::default());
        let app = builder(&gate, &keys)
            .session_store(Arc::clone(&store))
            .websockets()
            .build();
        let ana = opened(&app, true).await;
        let mut reader = Reader::open(&app, &ana, socket).await;

        gate.set(DENY);
        for n in 0..5 {
            app.pusher()
                .send(ORDERS, Push::new().message(json!(format!("late {n}"))));
        }
        // The browser reads again only after ten minutes, and the store takes its time to answer the check.
        store.slow.store(true, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_secs(600)).await;
        let frame = reader.next().await.expect("the push that ends it");
        assert!(
            frame.contains(r#""end":true"#) && !frame.contains("late"),
            "socket: {socket}: {frame}"
        );
        assert_eq!(reader.next().await, None, "socket: {socket}: and it closes");
    }
}

/// A store that takes two seconds to load a session while the test says so.
#[derive(Default)]
struct Slow {
    store: MemorySessionStore,
    slow: AtomicBool,
}

impl SessionStore for Slow {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.store.save(id, session, ttl)
    }

    fn replace<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Replaced>> {
        self.store.replace(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        Box::pin(async move {
            if self.slow.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            self.store.load(id, carried).await
        })
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.store.remove(id)
    }
}

#[tokio::test]
async fn a_connection_is_asked_with_the_parameters_its_page_gave_for_its_state_never_the_request_s() {
    let (gate, keys, shelves) = (Gate::default(), Keys::default(), Shelves::default());
    let app = builder(&gate, &keys).extension(shelves.clone()).build();
    let mut ana = browser(&app, false);
    // Characters the URL, its query and the token reserve reach the page's access as they were.
    let id = "a~b&c=d e+f%20g?h#i/j\u{fc}".to_owned();
    ana.start::<ShelfPage>(Shelf {
        id: id.clone(),
        tab: None,
    })
    .await;
    let first = Shelf {
        id: id.clone(),
        tab: Some("first".to_owned()),
    };
    ana.connect().await;
    assert_eq!(
        shelves.take(),
        [Some(first.clone())],
        "the state's: the URL named no tab"
    );

    // The connection's own query changes nothing.
    let (query, cookie) = (query(&ana), cookie(&ana));
    let forged = format!("{query}&id=x&tab=closed");
    assert_eq!(open(&app, &forged, &[("cookie", &cookie)]).await.0, StatusCode::OK);
    assert_eq!(shelves.take(), [Some(first.clone())]);

    // A version whose state the access refuses: its tokens are refused, and with them every token of the page.
    let opened = tokens(&ana);
    ana.set_javascript(false);
    ana.click("demote").await;
    let closed = tokens(&ana);
    assert_ne!(closed, opened, "the tokens of the new version's parameters");
    assert_refused(&app, &tokens_query(&closed), &[("cookie", &cookie)], "the closed shelf").await;
    let both: Vec<String> = opened.iter().chain(&closed).cloned().collect();
    assert_refused(&app, &tokens_query(&both), &[("cookie", &cookie)], "both shelves").await;
    let closed_shelf = Shelf {
        id,
        tab: Some("closed".to_owned()),
    };
    assert_eq!(
        shelves.take(),
        [Some(closed_shelf.clone()), Some(first), Some(closed_shelf)],
        "each set of parameters, once, until one is refused"
    );
    assert_eq!(
        open(&app, &tokens_query(&opened), &[("cookie", &cookie)]).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_page_whose_parameters_are_too_long_for_a_token_subscribes_to_nothing() {
    let (gate, keys, shelves) = (Gate::default(), Keys::default(), Shelves::default());
    let app = builder(&gate, &keys).extension(shelves).build();
    let mut ana = browser(&app, false);
    ana.start::<ShelfPage>(Shelf {
        id: "x".repeat(1500),
        tab: None,
    })
    .await;
    assert_eq!(tokens(&ana).len(), 1, "a long URL's");
    ana.start::<ShelfPage>(Shelf {
        id: "x".repeat(1600),
        tab: None,
    })
    .await;
    assert!(
        ana.element("orders").unwrap().attribute(PUSH_ATTRIBUTE).is_none(),
        "no token with more than 2 KiB of parameters: {}",
        ana.html()
    );
}
