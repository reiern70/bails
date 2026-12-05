//! Server push (#13): components subscribe the page to topics, signed for the page and its session; a push that fires a
//! topic runs the handlers of its components as Ajax events; handlers push once their events are handled, through the
//! application's bus, as anything else does with its pusher.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::push::{
    Audience, Deliver, MemoryPushBus, PUSH_ATTRIBUTE, PUSH_PATH, Push, PushBus, Pushed, Pusher, TOKEN_PARAM, Timer,
    Topic,
};
use bails::state::SESSION_COOKIE;
use bails::{
    App, Body, Button, Component, ComponentExt, Container, Form, Label, Link, MemorySessionStore, Mode, Page,
    PageContext, Result, SessionId, SessionStore, TextField, lens, template,
};
use bails_test::Tester;
use http::header::HOST;
use http::{HeaderMap, Method, Request, StatusCode};
use http_body::Body as _;
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_service::Service;

#[template("templates/board.html")]
struct BoardView;

/// What the session keeps.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Board {
    count: u32,
    last: String,
    locked: bool,
    text: String,
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Board> {
        assert!(cx.extension::<Pusher>().is_some(), "every request has the pusher");
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(BoardView {
            notes: Container::new(board_view::Notes {
                count: Label::new(|board: &Board| board.count),
                last: Label::new(|board: &Board| board.last.clone()),
            })
            .on_push("notes", |board: &mut Board, cx, data| {
                board.count += 1;
                board.last = data["from"].as_str().unwrap_or("someone").to_owned();
                cx.add("notes");
            })
            .subscribe("news")
            .enabled_when(|board: &Board| !board.locked),
            badge: Container::empty().subscribe("news").subscribe("user:42"),
            post: Link::new(|_: &mut Board, cx| {
                let page = cx.page_key();
                cx.push(
                    Audience::topic("notes"),
                    Push::new().fire("notes", json!({ "from": "Ana" })),
                );
                cx.push(page, Push::new().call("posted", Vec::new()));
                cx.keep_page();
            }),
            lock: Link::new(|board: &mut Board, cx| {
                board.locked = true;
                cx.add("notes");
            }),
            login: Link::new(|_: &mut Board, cx| {
                cx.renew_session();
                cx.session::<Visit>().expect("the session").user = Some("ana".into());
            }),
            logout: Link::new(|_: &mut Board, cx| cx.end_session()),
            hello: Link::new(|_: &mut Board, cx| {
                let session = cx.page_context().session_key().expect("the session");
                cx.push(session, Push::new().call("hello", Vec::new()));
                cx.keep_page();
            }),
            form: Form::new(board_view::Form {
                text: TextField::new(lens!(Board => text)).required(),
                send: Button::new(|board: &mut Board, cx| {
                    cx.push(Audience::topic("notes"), Push::new().message(json!(board.text)));
                    cx.add("form");
                }),
            })
            .on_error(|_: &mut Board, cx| cx.add("form")),
        })
    }
}

/// A bus that keeps what is published, and brings it on as the memory bus does.
#[derive(Default)]
struct Recording {
    bus: MemoryPushBus,
    published: Mutex<Vec<Arc<Pushed>>>,
}

impl PushBus for Recording {
    fn publish(&self, pushed: Arc<Pushed>) {
        self.published.lock().unwrap().push(Arc::clone(&pushed));
        self.bus.publish(pushed);
    }

    fn listen(&self, deliver: Deliver) {
        self.bus.listen(deliver);
    }
}

impl Recording {
    fn taken(&self) -> Vec<Arc<Pushed>> {
        std::mem::take(&mut *self.published.lock().unwrap())
    }
}

fn app(bus: Arc<Recording>) -> App {
    App::builder()
        .mount::<BoardPage>("/board")
        .mode(Mode::Development)
        .session::<Visit>()
        .push_bus(bus)
        .build()
}

/// The tokens of the subscriptions of the element at `path`.
fn tokens(tester: &Tester, path: &str) -> Vec<String> {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at `{path}`"));
    element
        .attribute(PUSH_ATTRIBUTE)
        .unwrap_or_default()
        .split(' ')
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn a_subscribed_component_writes_its_topics_tokens_signed_for_the_page_and_its_session() {
    let mut tester = Tester::new(app(Arc::default()));
    tester.start::<BoardPage>(()).await;

    let notes = tokens(&tester, "notes");
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].starts_with("notes~"), "{notes:?}");
    assert!(notes[1].starts_with("news~"), "{notes:?}");
    let page = |token: &str| token.split('~').nth(1).unwrap().to_owned();
    assert_eq!(page(&notes[0]), page(&notes[1]), "the same page");
    assert_eq!(notes[0].split('~').count(), 3);
    tester.assert_attribute("notes", "data-bails-on-push", "/board?e=notes.push");

    let badge = tokens(&tester, "badge");
    assert!(
        badge[0].starts_with("news~") && badge[1].starts_with("user:42~"),
        "{badge:?}"
    );
    assert_eq!(badge[0], notes[1], "the same topic of the same page");
    tester.assert_no_attribute("badge", "data-bails-on-push");

    // Another page, and another session, have tokens of their own.
    let first = notes[0].clone();
    tester.start::<BoardPage>(()).await;
    assert_ne!(tokens(&tester, "notes")[0], first, "another page");
    let mut other = Tester::new(tester.app().clone());
    other.start::<BoardPage>(()).await;
    assert_ne!(
        tokens(&other, "notes")[0],
        tokens(&tester, "notes")[0],
        "another session"
    );
}

#[tokio::test]
async fn a_push_that_fires_a_topic_runs_its_components_handler_with_its_data_by_ajax() {
    let mut tester = Tester::new(app(Arc::default()));
    tester.start::<BoardPage>(()).await;

    tester
        .fire_with("notes", "push", &[("topic", "notes"), ("data", r#"{"from":"Bea"}"#)])
        .await;
    tester
        .assert_updated("notes")
        .assert_text("notes:count", "1")
        .assert_text("notes:last", "Bea");

    tester.fire_with("notes", "push", &[("topic", "notes")]).await;
    tester
        .assert_text("notes:count", "2")
        .assert_text("notes:last", "someone");

    // A topic the component subscribes to without a handler asks for nothing, and keeps the page.
    tester.fire_with("notes", "push", &[("topic", "news")]).await;
    tester.assert_status(StatusCode::OK).assert_not_updated("notes");
    assert!(tester.ajax_answer().unwrap().updates.is_empty());

    // Its state is the page's: reloaded, it shows what the pushes did.
    tester.reload().await;
    tester.assert_text("notes:count", "2");
}

#[tokio::test]
async fn a_push_event_names_one_of_the_components_topics_and_brings_json() {
    let mut tester = Tester::new(app(Arc::default()));
    tester.start::<BoardPage>(()).await;

    tester.fire_with("notes", "push", &[("topic", "user:42")]).await;
    tester.assert_status(StatusCode::NOT_FOUND);

    tester.start::<BoardPage>(()).await;
    tester
        .fire_with("notes", "push", &[("topic", "notes"), ("data", "{not json")])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);

    tester.start::<BoardPage>(()).await;
    tester.fire_with("notes", "push", &[("topic", "no topic")]).await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_disabled_component_stays_subscribed_but_sends_no_events() {
    let mut tester = Tester::new(app(Arc::default()));
    tester.start::<BoardPage>(()).await;
    let subscribed = tokens(&tester, "notes");

    tester.click("lock").await;

    tester
        .assert_updated("notes")
        .assert_no_attribute("notes", "data-bails-on-push");
    assert_eq!(tokens(&tester, "notes"), subscribed);
}

#[tokio::test]
async fn a_handler_pushes_once_its_event_is_handled() {
    let bus = Arc::new(Recording::default());
    let mut tester = Tester::new(app(Arc::clone(&bus)));
    tester.start::<BoardPage>(()).await;
    assert!(bus.taken().is_empty());

    tester.click("post").await;

    let pushed = bus.taken();
    assert_eq!(pushed.len(), 2, "{pushed:?}");
    assert_eq!(pushed[0].to, Audience::Topic(Topic::new("notes")));
    assert_eq!(
        serde_json::to_value(&pushed[0].push).unwrap(),
        json!({ "v": 1, "fire": [{ "topic": "notes", "data": { "from": "Ana" } }] })
    );
    let Audience::Page(page) = &pushed[1].to else {
        panic!("pushed to the page: {:?}", pushed[1].to);
    };
    assert_eq!(page.as_str().len(), 22);
    assert_ne!(pushed[0].id, pushed[1].id);

    // The same page has the same key, after each event; another page has another.
    tester.click("post").await;
    assert_eq!(bus.taken()[1].to, Audience::Page(page.clone()));
    tester.start::<BoardPage>(()).await;
    tester.click("post").await;
    assert_ne!(bus.taken()[1].to, Audience::Page(page.clone()));
}

#[tokio::test]
async fn a_form_that_refuses_its_input_pushes_nothing() {
    let bus = Arc::new(Recording::default());
    let mut tester = Tester::new(app(Arc::clone(&bus)));
    tester.start::<BoardPage>(()).await;

    tester.form("form").submit_with("send").await;
    assert!(bus.taken().is_empty(), "refused");

    tester.form("form").fill("text", "Hello").submit_with("send").await;
    let pushed = bus.taken();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].push.messages, [json!("Hello")]);
}

#[tokio::test]
async fn the_pusher_sends_through_the_applications_bus() {
    let bus = Arc::new(Recording::default());
    let app = app(Arc::clone(&bus));
    let got = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&got);
    bus.listen(Arc::new(move |pushed: Arc<Pushed>| {
        seen.lock().unwrap().push(pushed.id.clone());
    }));

    app.pusher().send(Topic::new("news"), Push::reload());

    let pushed = bus.taken();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].to, Audience::topic("news"));
    assert_eq!(pushed[0].push, Push::reload());
    assert_eq!(*got.lock().unwrap(), [pushed[0].id.clone()]);
}

/// An application on its own bus, as one server.
fn server() -> App {
    app(Arc::default())
}

/// Two applications on one bus, as two servers behind a load balancer.
fn servers() -> (App, App) {
    let bus = Arc::new(Recording::default());
    (app(Arc::clone(&bus)), app(bus))
}

#[tokio::test]
async fn a_push_to_a_topic_reaches_every_page_subscribed_and_fires_its_handlers() {
    let app = server();
    let (mut ana, mut bea) = (Tester::new(app.clone()), Tester::new(app));
    ana.start::<BoardPage>(()).await;
    bea.start::<BoardPage>(()).await;
    bea.connect().await;
    ana.connect().await;

    ana.click("post").await;

    // Bea's page gets the push to the topic, and its handler renders her page from her page's state.
    bea.receive().await;
    bea.assert_updated("notes")
        .assert_text("notes:count", "1")
        .assert_text("notes:last", "Ana");
    assert_eq!(
        bea.pushed().unwrap().fire[0].topic.as_str(),
        "notes",
        "the push as it came"
    );
    bea.assert_no_push();

    // Ana's page gets it too, and then what was pushed to her page alone.
    ana.receive().await;
    ana.assert_text("notes:count", "1");
    ana.receive().await;
    assert_eq!(ana.pushed().unwrap().answer.calls[0].name, "posted");
    ana.assert_no_push();
    bea.assert_no_push();
}

#[tokio::test]
async fn a_push_from_one_server_reaches_a_page_connected_to_another() {
    let (one, two) = servers();
    let (mut ana, mut bea) = (Tester::new(one), Tester::new(two));
    ana.start::<BoardPage>(()).await;
    bea.start::<BoardPage>(()).await;
    bea.connect().await;

    ana.click("post").await;
    bea.receive().await;
    bea.assert_text("notes:count", "1");

    ana.app()
        .pusher()
        .send(Audience::topic("news"), Push::new().message(json!("hi")));
    bea.receive().await;
    assert_eq!(bea.pushed().unwrap().messages, [json!("hi")]);
}

#[tokio::test]
async fn a_page_that_connects_again_gets_what_it_missed() {
    let app = server();
    let (mut ana, mut bea) = (Tester::new(app.clone()), Tester::new(app));
    ana.start::<BoardPage>(()).await;
    bea.start::<BoardPage>(()).await;
    bea.connect().await;
    ana.click("post").await;
    bea.receive().await;

    bea.disconnect();
    ana.click("post").await;
    ana.click("post").await;
    bea.connect().await;

    bea.receive().await.receive().await;
    bea.assert_text("notes:count", "3");
    bea.assert_no_push();
}

#[tokio::test]
async fn a_push_to_a_session_reaches_its_pages_alone() {
    let app = server();
    let (mut ana, mut bea) = (Tester::new(app.clone()), Tester::new(app.clone()));
    ana.start::<BoardPage>(()).await;
    bea.start::<BoardPage>(()).await;
    // Another tab of Ana's: another page of her session.
    let mut tab = Tester::new(app);
    tab.set_cookie(SESSION_COOKIE, ana.cookie(SESSION_COOKIE).unwrap());
    tab.start::<BoardPage>(()).await;
    for tester in [&mut ana, &mut bea, &mut tab] {
        tester.connect().await;
    }

    tab.click("hello").await;

    ana.receive().await;
    assert_eq!(ana.pushed().unwrap().answer.calls[0].name, "hello");
    tab.receive().await;
    assert_eq!(tab.pushed().unwrap().answer.calls[0].name, "hello");
    bea.assert_no_push();
}

/// Asks `app` for a connection as a browser would, with `query` and `headers`.
async fn open(app: &App, method: Method, query: &str, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("{PUSH_PATH}?{query}"))
        .header(HOST, "bails.test");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app.clone().call(request.body(Body::empty()).unwrap()).await.unwrap();
    let (parts, body) = response.into_parts();
    let text = if parts.status == StatusCode::OK {
        // The connection stays open: what it sent at once is its first frame.
        let mut body = std::pin::pin!(body);
        let frame = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await;
        let bytes = frame.unwrap().unwrap().into_data().unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    } else {
        String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap()
    };
    (parts.status, parts.headers, text)
}

/// The query that opens a connection with `tokens`.
fn query(tokens: &[String]) -> String {
    let mut query = form_urlencoded::Serializer::new(String::new());
    for token in tokens {
        query.append_pair(TOKEN_PARAM, token);
    }
    query.finish()
}

/// The `Cookie` header of `tester`'s session.
fn cookie(tester: &Tester) -> String {
    format!("{SESSION_COOKIE}={}", tester.cookie(SESSION_COOKIE).expect("a session"))
}

#[tokio::test]
async fn a_connection_needs_the_session_of_its_tokens_and_a_page_of_it() {
    let app = server();
    let (mut ana, mut bea) = (Tester::new(app.clone()), Tester::new(app.clone()));
    ana.start::<BoardPage>(()).await;
    bea.start::<BoardPage>(()).await;
    let first = tokens(&ana, "notes");
    let (ana_cookie, bea_cookie) = (cookie(&ana), cookie(&bea));

    let (status, headers, text) = open(&app, Method::GET, &query(&first), &[("cookie", &ana_cookie)]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/event-stream");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(text, ":\n\n", "a comment first, so the headers go at once");

    let refused = [
        (
            Method::GET,
            query(&first),
            vec![],
            StatusCode::FORBIDDEN,
            "without the session",
        ),
        (
            Method::GET,
            query(&first),
            vec![("cookie", bea_cookie.as_str())],
            StatusCode::FORBIDDEN,
            "with another session",
        ),
        (
            Method::GET,
            query(&first),
            vec![("cookie", ana_cookie.as_str()), ("origin", "https://elsewhere.test")],
            StatusCode::FORBIDDEN,
            "from another site",
        ),
        (
            Method::GET,
            query(&["news~0123456789abcdef~AAAAAAAAAAAAAAAAAAAAAA".to_owned()]),
            vec![("cookie", ana_cookie.as_str())],
            StatusCode::FORBIDDEN,
            "with a token not signed",
        ),
        (
            Method::GET,
            String::new(),
            vec![("cookie", ana_cookie.as_str())],
            StatusCode::BAD_REQUEST,
            "without tokens",
        ),
        (
            Method::POST,
            query(&first),
            vec![("cookie", ana_cookie.as_str())],
            StatusCode::METHOD_NOT_ALLOWED,
            "posted",
        ),
    ];
    for (method, query, headers, status, why) in refused {
        let (answered, answer_headers, _) = open(&app, method.clone(), &query, &headers).await;
        assert_eq!(answered, status, "{why}");
        if method == Method::POST {
            assert_eq!(answer_headers["allow"], "GET");
        }
    }

    // A connection is for one page: the tokens of two pages of the session are refused together.
    ana.start::<BoardPage>(()).await;
    let mut both = first.clone();
    both.extend(tokens(&ana, "notes"));
    let (status, _, _) = open(&app, Method::GET, &query(&both), &[("cookie", &ana_cookie)]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_session_past_its_limit_ends_its_oldest_connection_and_a_full_server_takes_none() {
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mode(Mode::Development)
        .session::<Visit>()
        .push_limits(1, 2)
        .build();
    let (mut ana, mut bea, mut cleo) = (
        Tester::new(app.clone()),
        Tester::new(app.clone()),
        Tester::new(app.clone()),
    );
    ana.start::<BoardPage>(()).await;
    let mut tab = Tester::new(app.clone());
    tab.set_cookie(SESSION_COOKIE, ana.cookie(SESSION_COOKIE).unwrap());
    tab.start::<BoardPage>(()).await;
    bea.start::<BoardPage>(()).await;
    cleo.start::<BoardPage>(()).await;

    tab.connect().await;
    ana.connect().await;
    tab.receive().await;
    assert!(tab.pushed().unwrap().end, "the oldest connection of the session ends");
    assert!(!tab.is_connected());
    assert!(ana.is_connected());

    bea.connect().await;
    let (status, _, _) = open(
        &app,
        Method::GET,
        &query(&tokens(&cleo, "notes")),
        &[("cookie", &cookie(&cleo))],
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "the server is full");

    bea.disconnect();
    cleo.connect().await;
    assert!(cleo.is_connected(), "a connection that closed makes room");
}

#[tokio::test]
async fn a_login_or_a_logout_ends_the_connections_of_the_session() {
    let app = server();
    let mut ana = Tester::new(app.clone());
    ana.start::<BoardPage>(()).await;
    ana.click("login").await;
    let mut tab = Tester::new(app.clone());
    tab.set_cookie(SESSION_COOKIE, ana.cookie(SESSION_COOKIE).unwrap());
    tab.start::<BoardPage>(()).await;
    tab.connect().await;
    let mut bea = Tester::new(app);
    bea.start::<BoardPage>(()).await;
    bea.connect().await;

    ana.click("logout").await;

    tab.receive().await;
    assert!(tab.pushed().unwrap().end);
    assert!(!tab.is_connected(), "the page's session ended");
    bea.assert_no_push();
    assert!(bea.is_connected(), "other sessions keep theirs");
}

#[tokio::test(start_paused = true)]
async fn a_quiet_connection_beats_and_ends_once_the_store_lost_its_session() {
    let store = Arc::new(MemorySessionStore::new());
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mode(Mode::Development)
        .session::<Visit>()
        .session_store(Arc::clone(&store))
        .push_heartbeat(Duration::from_secs(30))
        .build();
    let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
    let mut ana = Tester::new(app).with_extension(timer);
    ana.start::<BoardPage>(()).await;
    ana.click("login").await;
    ana.connect().await;

    tokio::time::sleep(Duration::from_secs(31)).await;
    ana.assert_no_push();
    assert!(ana.is_connected(), "a heartbeat, and the session lives");

    let id = SessionId::new(ana.cookie(SESSION_COOKIE).unwrap());
    store.remove(&id).await.unwrap();
    tokio::time::sleep(Duration::from_secs(31)).await;
    ana.receive().await;
    assert!(
        ana.pushed().unwrap().end,
        "the session timed out, or another server ended it"
    );
    assert!(!ana.is_connected());
}
