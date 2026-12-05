//! Server push (#13): components subscribe the page to topics, signed for the page and its session; a push that fires a
//! topic runs the handlers of its components as Ajax events; handlers push once their events are handled, through the
//! application's bus, as anything else does with its pusher.

use std::sync::{Arc, Mutex};

use bails::push::{Audience, Deliver, MemoryPushBus, PUSH_ATTRIBUTE, Push, PushBus, Pushed, Pusher, Topic};
use bails::{
    App, Button, Component, ComponentExt, Container, Form, Label, Link, Mode, Page, PageContext, Result, TextField,
    lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[template("templates/board.html")]
struct BoardView;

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
