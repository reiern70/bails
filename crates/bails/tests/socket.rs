//! WebSockets (#14): a page of an application that takes them connects by socket, checked as a connection of
//! server-sent events is and with `Origin`; it gets its pushes over it, and sends its events, which the application
//! answers as it answers them by Ajax; the cookies an answer sets reach the browser through the cookie path, sealed for
//! the browser's session.

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bails::ajax::{AJAX_HEADER, STATE_FIELD, TOKEN_FIELD};
use bails::push::{MARK_META, MARK_PARAM, PUSH_ATTRIBUTE, Push, TOKEN_PARAM, Timer, TopicOf};
use bails::session::SESSION_DATA_COOKIE;
use bails::socket::{
    Accepted, COOKIE_FIELD, COOKIE_PATH, Close, Outgoing, SOCKET_HEADER, SOCKET_META, SOCKET_PATH, Socket, Upgrades,
};
use bails::state::{SESSION_COOKIE, SealingKey};
use bails::{
    App, Body, Component, ComponentExt, Container, Handle, Label, Link, MemorySessionStore, Mode, Page, PageContext,
    Result, SealedSessionStore, SealedStore, SessionStore, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{COOKIE, HOST, ORIGIN, SET_COOKIE};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body::Frame;
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower_service::Service;

const MESSAGES: Handle = Handle::new();
const OPEN: Handle = Handle::new();

const CHAT: TopicOf<()> = TopicOf::new("chat");
const OTHER: TopicOf<()> = TopicOf::new("other");

#[template("templates/chat.html")]
struct ChatView;

/// What the session keeps.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Chat {
    count: u32,
    /// Whether the page had an open socket when asked last.
    socket: bool,
}

struct ChatPage;

impl Page for ChatPage {
    type Params = ();
    type State = Chat;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Chat> {
        Ok(Chat::default())
    }

    fn build(_chat: &Chat) -> Box<dyn Component<Chat>> {
        Box::new(ChatView {
            messages: Container::new(chat_view::Messages {
                count: Label::new(|chat: &Chat| chat.count),
            })
            .on_topic(CHAT, |chat: &mut Chat, cx, ()| {
                chat.count += 1;
                cx.add(&MESSAGES);
            })
            .handle(MESSAGES),
            send: Link::new(|chat: &mut Chat, cx| {
                chat.count += 1;
                cx.push(CHAT, Push::new().message(json!("sent")));
                cx.add(&MESSAGES);
            }),
            note: Link::new(|_: &mut Chat, cx| {
                cx.session::<Visit>().expect("the session").user = Some("bea".into());
                cx.add(&MESSAGES);
            }),
            login: Link::new(|_: &mut Chat, cx| {
                cx.renew_session();
                cx.session::<Visit>().expect("the session").user = Some("ana".into());
            }),
            logout: Link::new(|_: &mut Chat, cx| cx.end_session()),
            fail: Link::new(|chat: &mut Chat, cx| {
                chat.count += 100;
                cx.push(CHAT, Push::new().message(json!("lost")));
                panic!("the chat failed");
            }),
            ask: Link::new(|chat: &mut Chat, cx| {
                chat.socket = cx.has_open_socket();
                cx.add(&OPEN);
            }),
            open: Label::new(|chat: &Chat| chat.socket).handle(OPEN),
        })
    }
}

fn builder() -> bails::AppBuilder {
    App::builder()
        .mount::<ChatPage>("/chat")
        .mode(Mode::Development)
        .session::<Visit>()
}

fn app() -> App {
    builder().websockets().build()
}

/// A page the tester opened, and what a browser would read of it.
struct Opened {
    tester: Tester,
}

impl Opened {
    async fn new(app: &App) -> Self {
        let mut tester = Tester::new(app.clone());
        tester.start::<ChatPage>(()).await;
        Self { tester }
    }

    fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let html = self.tester.html();
        let at = html.find(&start).unwrap_or_else(|| panic!("no meta {name}")) + start.len();
        html[at..at + html[at..].find('"').unwrap()].to_owned()
    }

    /// The query of the page's connection, with its mark (#139).
    fn query(&self) -> String {
        let tokens = self
            .tester
            .element("messages")
            .and_then(|element| element.attribute(PUSH_ATTRIBUTE).map(str::to_owned))
            .expect("a subscribed element");
        let mut query = form_urlencoded::Serializer::new(String::new());
        for token in tokens.split(' ') {
            query.append_pair(TOKEN_PARAM, token);
        }
        query.append_pair(MARK_PARAM, &self.meta(MARK_META));
        query.finish()
    }

    /// The `Cookie` header of the page's session.
    fn cookie(&self) -> String {
        let mut cookie = format!(
            "{SESSION_COOKIE}={}",
            self.tester.cookie(SESSION_COOKIE).expect("a session")
        );
        if let Some(data) = self.tester.cookie(SESSION_DATA_COOKIE) {
            cookie.push_str(&format!("; {SESSION_DATA_COOKIE}={data}"));
        }
        cookie
    }

    /// The frame of the click on the link at `path`, with the page's tokens.
    fn click(&self, re: u64, path: &str, state: &str) -> String {
        let url = self.tester.event_url(path, "click");
        event(re, &url, state, &self.meta(TOKEN_FIELD))
    }

    /// Opens the page's socket, as a browser does through an adapter that upgrades.
    async fn socket(&self, app: &App) -> Socket {
        upgrade(app, &self.query(), &self.handshake(), true)
            .await
            .unwrap_or_else(|status| panic!("the socket was refused: {status}"))
    }

    fn handshake(&self) -> Vec<(String, String)> {
        vec![
            ("origin".into(), "http://bails.test".into()),
            ("cookie".into(), self.cookie()),
        ]
    }
}

/// The frame of an event to `url`, with the state token `state` and the request token `token`.
fn event(re: u64, url: &str, state: &str, token: &str) -> String {
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair(STATE_FIELD, state)
        .append_pair(TOKEN_FIELD, token)
        .finish();
    json!({ "event": re, "url": url, "body": body }).to_string()
}

/// Asks `app` for a socket with `query` and `headers`, through an adapter that upgrades when `adapter`.
async fn upgrade(
    app: &App,
    query: &str,
    headers: &[(String, String)],
    adapter: bool,
) -> std::result::Result<Socket, StatusCode> {
    let mut request = Request::builder()
        .uri(format!("{SOCKET_PATH}?{query}"))
        .header(HOST, "bails.test")
        .header("upgrade", "websocket")
        .header("connection", "Upgrade")
        .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
        .header("sec-websocket-version", "13");
    for (name, value) in headers {
        request = request.header(name.as_str(), value.as_str());
    }
    let mut request = request.body(Body::empty()).unwrap();
    if adapter {
        request.extensions_mut().insert(Upgrades);
    }
    let response = app.clone().call(request).await.unwrap();
    if response.status() != StatusCode::SWITCHING_PROTOCOLS {
        return Err(response.status());
    }
    assert_eq!(response.headers()["upgrade"], "websocket");
    let accepted = response.extensions().get::<Accepted>().expect("the socket").clone();
    let socket = accepted.take().expect("a socket");
    assert!(accepted.take().is_none(), "taken once");
    Ok(socket)
}

/// The next frame, at most five seconds away.
async fn next(socket: &mut Socket) -> Option<Outgoing> {
    tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("a frame in time")
}

/// The next text frame, as JSON.
async fn frame(socket: &mut Socket) -> Value {
    match next(socket).await {
        Some(Outgoing::Text(text)) => serde_json::from_str(&text).expect("a frame is JSON"),
        other => panic!("not a text frame: {other:?}"),
    }
}

/// Whether the socket has nothing to send now.
fn quiet(socket: &mut Socket) -> bool {
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    socket.poll_next(&mut cx).is_pending()
}

/// Posts to the cookie path, as the client does with the cookies an answer brought sealed.
async fn set_cookies(app: &App, headers: &[(&str, &str)], body: &str) -> (StatusCode, HeaderMap) {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(COOKIE_PATH)
        .header(HOST, "bails.test")
        .header("content-type", "application/x-www-form-urlencoded");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .clone()
        .call(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    body.collect().await.unwrap();
    (parts.status, parts.headers)
}

#[tokio::test]
async fn the_pages_of_an_application_that_takes_sockets_name_their_socket() {
    let page = Opened::new(&app()).await;
    assert_eq!(page.meta(SOCKET_META), SOCKET_PATH);

    let off = builder().build();
    let page = Opened::new(&off).await;
    assert!(!page.tester.html().contains(SOCKET_META), "none by default");
    assert_eq!(
        upgrade(&off, &page.query(), &page.handshake(), true).await.unwrap_err(),
        StatusCode::NOT_FOUND
    );
    let (status, _) = set_cookies(&off, &[], "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_socket_opens_once_its_request_passed_the_checks_of_server_sent_events_and_brings_an_origin() {
    let app = app();
    let (ana, bea) = (Opened::new(&app).await, Opened::new(&app).await);
    let header = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    let origin = header("origin", "http://bails.test");
    let cookie = header("cookie", &ana.cookie());

    let refused = [
        (vec![cookie.clone()], StatusCode::FORBIDDEN, "without an origin"),
        (
            vec![header("origin", "https://elsewhere.test"), cookie.clone()],
            StatusCode::FORBIDDEN,
            "from another site",
        ),
        (vec![origin.clone()], StatusCode::FORBIDDEN, "without the session"),
        (
            vec![origin.clone(), header("cookie", &bea.cookie())],
            StatusCode::FORBIDDEN,
            "with another session",
        ),
    ];
    for (headers, status, why) in refused {
        assert_eq!(
            upgrade(&app, &ana.query(), &headers, true).await.unwrap_err(),
            status,
            "{why}"
        );
    }
    let handshake = ana.handshake();
    assert_eq!(
        upgrade(&app, "", &handshake, true).await.unwrap_err(),
        StatusCode::BAD_REQUEST,
        "without tokens"
    );
    assert_eq!(
        upgrade(&app, &ana.query(), &handshake, false).await.unwrap_err(),
        StatusCode::NOT_IMPLEMENTED,
        "without an adapter that upgrades"
    );

    let plain = |method: Method| {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{SOCKET_PATH}?{}", ana.query()))
            .header(HOST, "bails.test")
            .header(ORIGIN, "http://bails.test")
            .header("cookie", ana.cookie())
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(Upgrades);
        app.clone().call(request)
    };
    let response = plain(Method::GET).await.unwrap();
    assert_eq!(response.status(), StatusCode::UPGRADE_REQUIRED, "not an upgrade");
    assert_eq!(response.headers()["upgrade"], "websocket");
    let response = plain(Method::POST).await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers()["allow"], "GET");

    let mut socket = ana.socket(&app).await;
    assert_eq!(frame(&mut socket).await, json!({ "v": 1, "events": true }));
    assert!(quiet(&mut socket));
}

#[tokio::test]
async fn pushes_come_over_the_socket_with_their_ids_and_again_after_the_last_one_the_page_got() {
    let app = app();
    let page = Opened::new(&app).await;
    let mut socket = page.socket(&app).await;
    frame(&mut socket).await;

    app.pusher().send(CHAT, Push::new().message(json!("one")));
    let one = frame(&mut socket).await;
    assert_eq!(one["push"], json!({ "v": 1, "messages": ["one"] }));
    let id = one["id"].as_str().expect("an id").to_owned();
    drop(socket);

    app.pusher().send(CHAT, Push::new().message(json!("two")));
    app.pusher().send(OTHER, Push::new().message(json!("not for it")));
    let query = format!("{}&last={id}", page.query());
    let mut again = upgrade(&app, &query, &page.handshake(), true).await.unwrap();
    frame(&mut again).await;
    assert_eq!(frame(&mut again).await["push"]["messages"], json!(["two"]));
    assert!(quiet(&mut again));
}

#[tokio::test]
async fn a_socket_gets_first_what_was_pushed_to_its_page_since_the_page_rendered() {
    let app = app();
    let page = Opened::new(&app).await;
    app.pusher().send(CHAT, Push::new().message(json!("meanwhile")));

    let mut socket = page.socket(&app).await;
    frame(&mut socket).await;
    assert_eq!(frame(&mut socket).await["push"]["messages"], json!(["meanwhile"]));
    assert!(quiet(&mut socket));
}

#[tokio::test]
async fn an_event_over_the_socket_is_answered_as_by_ajax_while_the_pushes_keep_coming() {
    let app = app();
    let page = Opened::new(&app).await;
    let mut socket = page.socket(&app).await;
    frame(&mut socket).await;

    socket.receive(&page.click(1, "send", &page.meta(STATE_FIELD))).unwrap();

    let mut frames = [frame(&mut socket).await, frame(&mut socket).await];
    frames.sort_by_key(|frame| frame.get("push").is_some());
    let [answer, push] = frames;
    assert_eq!(answer["re"], 1);
    assert!(answer.get("cookie").is_none(), "the answer set no cookie");
    let answer = &answer["answer"];
    assert_eq!(answer["v"], 1);
    let state = answer["state"].as_str().expect("a new state").to_owned();
    assert_eq!(answer["updates"][0]["id"], "bails-messages");
    assert!(answer["updates"][0]["html"].as_str().unwrap().contains(">1<"));
    assert_eq!(
        push["push"]["messages"],
        json!(["sent"]),
        "its own push, over the same socket"
    );

    socket.receive(&page.click(2, "send", &state)).unwrap();
    let mut frames = [frame(&mut socket).await, frame(&mut socket).await];
    frames.sort_by_key(|frame| frame.get("push").is_some());
    assert_eq!(frames[0]["re"], 2);
    assert!(
        frames[0]["answer"]["updates"][0]["html"]
            .as_str()
            .unwrap()
            .contains(">2<")
    );
}

#[tokio::test]
async fn an_event_that_fails_is_answered_with_the_status_ajax_would_have() {
    let app = app();
    let page = Opened::new(&app).await;
    let mut socket = page.socket(&app).await;
    frame(&mut socket).await;
    let state = page.meta(STATE_FIELD);
    let url = page.tester.event_url("send", "click");

    let failing = [
        (event(1, &url, &state, "wrong"), 403, "a wrong request token"),
        (
            event(2, &url, "gone.1", &page.meta(TOKEN_FIELD)),
            200,
            "a state that is gone",
        ),
        (event(3, "/chat", &state, "t"), 400, "not an event"),
        (
            event(4, "https://elsewhere.test/chat?e=send.click", &state, "t"),
            400,
            "another site",
        ),
        (event(5, "/chat?e=send.click&r=x.y", &state, "t"), 400, "a resource"),
        (event(6, "/nowhere?e=send.click", &state, "t"), 404, "no page there"),
        (event(7, "/_bails/push?e=send.click", &state, "t"), 404, "Bails' own"),
    ];
    for (sent, status, why) in failing {
        socket.receive(&sent).unwrap();
        let answer = frame(&mut socket).await;
        if status == 200 {
            assert_eq!(answer["answer"], json!({ "v": 1, "reload": true }), "{why}");
        } else {
            assert_eq!(answer["error"], status, "{why}: {answer}");
            assert!(answer["text"].is_string());
        }
    }

    socket.receive(&page.click(8, "send", &state)).unwrap();
    let answer = frame(&mut socket).await;
    assert_eq!(answer["re"], 8, "the socket stays open");
}

#[tokio::test]
async fn an_event_that_panics_gets_a_failed_call_and_the_socket_stays_open_for_the_next() {
    let app = app();
    let page = Opened::new(&app).await;
    let mut socket = page.socket(&app).await;
    frame(&mut socket).await;
    let state = page.meta(STATE_FIELD);

    socket.receive(&page.click(1, "fail", &state)).unwrap();

    let failed = frame(&mut socket).await;
    assert_eq!(failed["re"], 1);
    assert_eq!(failed["error"], 500);
    let text = failed["text"].as_str().unwrap();
    assert!(
        text.starts_with("Internal Server Error: panicked at ") && text.contains("the chat failed"),
        "development: {text}"
    );
    assert!(quiet(&mut socket), "what the handler pushed is not sent");

    socket.receive(&page.click(2, "send", &state)).unwrap();
    let mut frames = [frame(&mut socket).await, frame(&mut socket).await];
    frames.sort_by_key(|frame| frame.get("push").is_some());
    let [answer, push] = frames;
    assert_eq!(answer["re"], 2, "the socket stays open");
    assert!(
        answer["answer"]["updates"][0]["html"].as_str().unwrap().contains(">1<"),
        "from the state before: {answer}"
    );
    assert_eq!(push["push"]["messages"], json!(["sent"]));
}

#[tokio::test]
async fn frames_that_are_no_events_close_the_socket() {
    let app = app();
    let page = Opened::new(&app).await;
    let mut socket = page.socket(&app).await;

    assert_eq!(socket.receive("not json"), Err(Close::POLICY));
    assert_eq!(socket.receive(r#"{"event":1}"#), Err(Close::POLICY));
    let big = event(1, "/chat?e=send.click", &"x".repeat(socket.max_frame()), "t");
    assert_eq!(socket.receive(&big), Err(Close::TOO_BIG));
    assert_eq!(
        socket.max_frame(),
        1024 * 1024 + 8 * 1024,
        "the body limit, and room for the URL"
    );

    let click = page.click(1, "send", &page.meta(STATE_FIELD));
    for _ in 0..8 {
        socket.receive(&click).unwrap();
    }
    assert_eq!(socket.receive(&click), Err(Close::POLICY), "too many waiting");
}

#[tokio::test]
async fn a_login_over_the_socket_brings_its_cookies_sealed_for_the_page_to_set_before_the_socket_ends() {
    let app = app();
    let (ana, bea) = (Opened::new(&app).await, Opened::new(&app).await);
    let mut socket = ana.socket(&app).await;
    frame(&mut socket).await;

    socket.receive(&ana.click(1, "login", &ana.meta(STATE_FIELD))).unwrap();

    let answer = frame(&mut socket).await;
    assert_eq!(answer["re"], 1);
    assert!(answer["answer"]["redirect"].is_string(), "{answer}");
    let sealed = answer["cookie"].as_str().expect("the cookies, sealed").to_owned();
    assert_eq!(
        frame(&mut socket).await["push"],
        json!({ "v": 1, "end": true }),
        "the session's old id ends its connections, once the answer went"
    );
    assert_eq!(next(&mut socket).await, None);

    let cookie = ana.cookie();
    let token = ana.meta(TOKEN_FIELD);
    let body = |sealed: &str, token: &str| {
        form_urlencoded::Serializer::new(String::new())
            .append_pair(COOKIE_FIELD, sealed)
            .append_pair(TOKEN_FIELD, token)
            .finish()
    };
    let origin = ("origin", "http://bails.test");
    let mut forged = sealed.clone().into_bytes();
    forged[20] = if forged[20] == b'A' { b'B' } else { b'A' };
    let forged = String::from_utf8(forged).unwrap();
    let (bea_cookie, bea_token) = (bea.cookie(), bea.meta(TOKEN_FIELD));
    let refused = [
        (
            vec![origin, ("cookie", bea_cookie.as_str())],
            body(&sealed, &bea_token),
            "from another session",
        ),
        (
            vec![origin, ("cookie", cookie.as_str())],
            body(&forged, &token),
            "forged",
        ),
        (
            vec![origin, ("cookie", cookie.as_str())],
            body(&sealed, "wrong"),
            "without the request token",
        ),
        (
            vec![("origin", "https://elsewhere.test"), ("cookie", cookie.as_str())],
            body(&sealed, &token),
            "from another site",
        ),
        (vec![origin], body(&sealed, &token), "without the session"),
    ];
    for (headers, body, why) in refused {
        let (status, headers) = set_cookies(&app, &headers, &body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{why}");
        assert!(headers.get(SET_COOKIE).is_none(), "{why}");
    }
    let get = Request::get(COOKIE_PATH)
        .header(HOST, "bails.test")
        .header("cookie", &cookie)
        .body(Body::empty())
        .unwrap();
    let response = app.clone().call(get).await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.headers()["allow"], "POST");
    assert!(response.headers().get(SET_COOKIE).is_none());

    let (status, headers) = set_cookies(&app, &[origin, ("cookie", &cookie)], &body(&sealed, &token)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(headers["cache-control"], "no-store");
    let set: Vec<&str> = headers
        .get_all(SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap())
        .collect();
    assert_eq!(set.len(), 1, "{set:?}");
    let id = set[0]
        .strip_prefix(&format!("{SESSION_COOKIE}="))
        .and_then(|rest| rest.split_once(';'))
        .map(|(id, _)| id)
        .expect("the session's new id");
    assert_ne!(Some(id), ana.tester.cookie(SESSION_COOKIE));
    assert!(
        set[0].ends_with("; Path=/; Secure; HttpOnly; SameSite=Lax"),
        "as the answer set it"
    );

    // The browser that has the new id: what was sealed for the old one sets nothing there.
    let mut renewed = Tester::new(app.clone());
    renewed.set_cookie(SESSION_COOKIE, id);
    renewed.start::<ChatPage>(()).await;
    let renewed = Opened { tester: renewed };
    let (status, _) = set_cookies(
        &app,
        &[origin, ("cookie", &renewed.cookie())],
        &body(&sealed, &renewed.meta(TOKEN_FIELD)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the cookies changed since");
}

/// A body that never comes.
struct Silent;

impl http_body::Body for Silent {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, Infallible>>> {
        Poll::Pending
    }
}

#[tokio::test(start_paused = true)]
async fn the_cookie_path_waits_for_a_body_no_longer_than_the_idle_timeout() {
    let app = builder().websockets().body_idle_timeout(Duration::from_secs(5)).build();
    let page = Opened::new(&app).await;
    let request = Request::post(COOKIE_PATH)
        .header(HOST, "bails.test")
        .header(ORIGIN, "http://bails.test")
        .header(COOKIE, page.cookie())
        .header("content-type", "application/x-www-form-urlencoded")
        .extension(Timer::new(|duration| Box::pin(tokio::time::sleep(duration))))
        .body(Silent)
        .unwrap();

    let answer = tokio::time::timeout(Duration::from_secs(60), app.clone().call(request)).await;

    let answer = answer.expect("it does not wait for ever").unwrap();
    assert_eq!(answer.status(), StatusCode::REQUEST_TIMEOUT);
}

#[tokio::test]
async fn a_session_carried_in_a_cookie_sends_its_events_by_ajax() {
    let app = builder()
        .websockets()
        .session_store(SealedSessionStore::signed(vec![SealingKey::generate(1)]))
        .build();

    // A session the store has nothing of yet: the socket takes its events, until one makes it carried.
    let page = Opened::new(&app).await;
    let mut socket = page.socket(&app).await;
    assert_eq!(frame(&mut socket).await["events"], true);
    socket.receive(&page.click(1, "note", &page.meta(STATE_FIELD))).unwrap();
    let answer = frame(&mut socket).await;
    assert_eq!(answer["re"], 1);
    assert!(answer["cookie"].is_string(), "the session's cookie, sealed");
    assert_eq!(frame(&mut socket).await, json!({ "events": false }));
    assert_eq!(
        socket.receive(&page.click(2, "send", "x")),
        Err(Close::POLICY),
        "no more events"
    );

    // A session carried already.
    let mut carried = Opened::new(&app).await;
    carried.tester.click("note").await;
    assert!(carried.tester.cookie(SESSION_DATA_COOKIE).is_some());
    let mut socket = carried.socket(&app).await;
    assert_eq!(frame(&mut socket).await, json!({ "v": 1, "events": false }));
    app.pusher().send(CHAT, Push::new().message(json!("hi")));
    assert_eq!(
        frame(&mut socket).await["push"]["messages"],
        json!(["hi"]),
        "its pushes come"
    );
}

#[tokio::test(start_paused = true)]
async fn a_quiet_socket_pings_and_ends_once_the_store_lost_its_session() {
    let store = Arc::new(MemorySessionStore::new());
    let app = builder()
        .websockets()
        .session_store(Arc::clone(&store))
        .push_heartbeat(Duration::from_secs(30))
        .build();
    let mut page = Opened::new(&app).await;
    page.tester.click("note").await;
    let page = Opened::new_with(page.tester).await;
    let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
    let mut request = Request::builder()
        .uri(format!("{SOCKET_PATH}?{}", page.query()))
        .header(HOST, "bails.test")
        .header("upgrade", "websocket")
        .header("connection", "upgrade")
        .header(ORIGIN, "http://bails.test")
        .header("cookie", page.cookie())
        .body(Body::empty())
        .unwrap();
    request.extensions_mut().insert(Upgrades);
    request.extensions_mut().insert(timer);
    let response = app.clone().call(request).await.unwrap();
    let mut socket = response.extensions().get::<Accepted>().unwrap().take().unwrap();
    frame(&mut socket).await;

    let beat = async |socket: &mut Socket| {
        tokio::time::timeout(Duration::from_secs(31), socket.next())
            .await
            .expect("a heartbeat in time")
    };
    assert_eq!(beat(&mut socket).await, Some(Outgoing::Ping), "a heartbeat");
    assert!(quiet(&mut socket), "and the session lives");

    let id = page.tester.session_id().unwrap();
    store.remove(&id).await.unwrap();
    // The next check finds it gone, within an interval: before the next heartbeat, or after it (#297).
    let ended = loop {
        match beat(&mut socket).await {
            Some(Outgoing::Ping) => {}
            Some(Outgoing::Text(text)) => break serde_json::from_str::<Value>(&text).unwrap(),
            None => panic!("the socket closed before its end"),
        }
    };
    assert_eq!(ended, json!({ "push": { "v": 1, "end": true } }));
    assert_eq!(next(&mut socket).await, None);
}

impl Opened {
    /// The page `tester` shows again, fresh: its tokens name the session as the store keeps it now.
    async fn new_with(mut tester: Tester) -> Self {
        tester.start::<ChatPage>(()).await;
        Self { tester }
    }
}

#[tokio::test]
async fn the_tester_connects_by_socket_and_sends_the_page_s_events_over_it() {
    let app = builder().websockets().body_limit(1024).build();
    let mut ana = Tester::new(app.clone());
    ana.start::<ChatPage>(()).await.connect().await;
    assert!(ana.events_by_socket());

    ana.click("send").await;
    ana.assert_text("messages:count", "1").assert_updated("messages");
    ana.receive().await;
    assert_eq!(ana.pushed().expect("a push").messages, [json!("sent")], "its own push");

    let mut bea = Tester::new(app.clone());
    bea.start::<ChatPage>(()).await;
    bea.set_websocket(false).connect().await;
    assert!(!bea.events_by_socket(), "server-sent events, and Ajax");
    bea.click("send").await;
    bea.assert_text("messages:count", "1");
    bea.receive().await;
    ana.receive().await;
    assert_eq!(ana.pushed().expect("a push").messages, [json!("sent")], "bea's push");
    ana.assert_no_push();

    // An answer that is an error is the status the request would have had: a body past the limit.
    let long = "x".repeat(2_000);
    ana.fire_with("send", "click", &[("text", &long)]).await;
    ana.assert_status(StatusCode::PAYLOAD_TOO_LARGE);
    assert!(ana.is_connected(), "the socket stays open");
    ana.start::<ChatPage>(()).await.connect().await;

    // A login: its cookies reach the browser through the cookie path, before it goes where the answer sends it.
    let before = ana.cookie(SESSION_COOKIE).expect("a session").to_owned();
    ana.click("login").await;
    ana.assert_status(StatusCode::OK);
    let after = ana.cookie(SESSION_COOKIE).expect("the new session").to_owned();
    assert_ne!(after, before, "the session's new id");
    assert!(!ana.is_connected(), "the page went");
    ana.connect().await;
    assert!(ana.events_by_socket(), "the new session's socket");
    ana.click("send").await;
    ana.assert_text("messages:count", "1");
}

#[tokio::test]
async fn the_tester_sends_by_ajax_the_events_of_a_session_carried_in_a_cookie() {
    let app = builder()
        .websockets()
        .session_store(SealedSessionStore::signed(vec![SealingKey::generate(1)]))
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ChatPage>(()).await.connect().await;
    assert!(tester.events_by_socket(), "the store has nothing of the session yet");

    tester.click("note").await;
    assert!(
        tester.cookie(SESSION_DATA_COOKIE).is_some(),
        "the session's cookie, set through the cookie path"
    );
    assert!(!tester.events_by_socket(), "the session is carried now");
    tester.click("ask").await;
    tester.assert_text("open", "true");
    tester.click("send").await;
    tester.assert_text("messages:count", "1");
    tester.receive().await;
    assert_eq!(tester.pushed().expect("a push").messages, [json!("sent")]);

    tester.reload().await.connect().await;
    assert!(tester.is_connected() && !tester.events_by_socket(), "pushes alone");
}

#[tokio::test]
async fn a_handler_knows_whether_its_page_has_an_open_socket() {
    let app = app();
    let mut tester = Tester::new(app.clone());
    tester.start::<ChatPage>(()).await;
    tester.click("ask").await;
    tester.assert_text("open", "false");

    tester.connect().await;
    tester.click("ask").await;
    tester.assert_text("open", "true");

    let mut other = Tester::new(app);
    other.start::<ChatPage>(()).await;
    other.click("ask").await;
    other.assert_text("open", "false");
    other.set_websocket(false).connect().await;
    other.click("ask").await;
    other.assert_text("open", "false");

    tester.disconnect();
    tester.click("ask").await;
    tester.assert_text("open", "false");
}

/// Posts the click on the page's `ask` to `app` by Ajax, saying its socket is open when `said`, and gives what the
/// handler heard.
async fn asked(app: &App, page: &Opened, said: Option<&str>) -> bool {
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair(STATE_FIELD, &page.meta(STATE_FIELD))
        .append_pair(TOKEN_FIELD, &page.meta(TOKEN_FIELD))
        .finish();
    let mut request = Request::post(page.tester.event_url("ask", "click"))
        .header(HOST, "bails.test")
        .header(ORIGIN, "http://bails.test")
        .header("cookie", page.cookie())
        .header("content-type", "application/x-www-form-urlencoded")
        .header(AJAX_HEADER, "1");
    if let Some(said) = said {
        request = request.header(SOCKET_HEADER, said);
    }
    let response = app.clone().call(request.body(Body::from(body)).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let answer = response.into_body().collect().await.unwrap().to_bytes();
    let answer = String::from_utf8(answer.to_vec()).unwrap();
    let heard = [">true<", ">false<"].map(|text| answer.contains(text));
    assert!(heard[0] != heard[1], "{answer}");
    heard[0]
}

#[tokio::test]
async fn a_handler_knows_of_the_socket_its_page_has_open_to_another_server() {
    let sessions = Arc::new(MemorySessionStore::new());
    let key = SealingKey::generate(1);
    let server = || {
        builder()
            .secret([7; 32])
            .session_store(sessions.clone())
            .store(SealedStore::signed(vec![key.clone()]))
    };
    let first = server().websockets().build();
    // A new one for each click: a server answers a render's events once.
    let other = || server().websockets().build();
    let page = Opened::new(&first).await;
    let mut socket = page.socket(&first).await;
    frame(&mut socket).await;

    assert!(asked(&first, &page, None).await, "the server that holds the socket");
    assert!(!asked(&other(), &page, None).await, "the page says nothing");
    assert!(!asked(&other(), &page, Some("0")).await);
    assert!(asked(&other(), &page, Some("1")).await, "the other server");

    let without = server().build();
    assert!(
        !asked(&without, &page, Some("1")).await,
        "an application without sockets"
    );
}

#[tokio::test]
async fn the_tester_says_its_socket_is_open_with_the_events_it_sends_by_ajax() {
    let sessions = || SealedSessionStore::signed(vec![SealingKey::generate(1)]);
    let mut tester = Tester::new(builder().websockets().session_store(sessions()).build());
    tester.start::<ChatPage>(()).await.connect().await;
    tester.click("note").await;
    assert!(!tester.events_by_socket());
    tester.click("ask").await;
    tester.assert_text("open", "true");
    tester.disconnect();
    tester.click("ask").await;
    tester.assert_text("open", "false");
}
