//! Panics (#156): a page's `init`, `load` or `build`, a handler, an `on_topic` handler, a form's submit, an Ajax request
//! listener and a resource that panic are answered with a `500`, as an internal error, by Ajax with the text the
//! client turns into `bails:error`, and without the client with the error page; the page goes on from the state it
//! had, the session the request changed is not kept, and what its handler pushed is not sent. Each panic is logged
//! once, with the page, the component and the event, and never with the session, the state, the cookies or the form's
//! values. The socket's side is in `socket.rs`.
//!
//! The tests of this binary set a panic hook of their own, which notes what it sees, before any application is
//! built, so the hook of Bails comes before it.

mod capture;

use std::fmt;
use std::panic::{AssertUnwindSafe, PanicHookInfo};
use std::sync::{Arc, Mutex, Once, PoisonError};

use bails::form::{Button, Form, TextField};
use bails::lens;
use bails::push::{PUSH_EVENT, Push, TOPIC_FIELD, TopicOf};
use bails::state::SESSION_COOKIE;
use bails::{
    AjaxAnswerContext, Answer, App, AppBuilder, BoxFuture, Component, ComponentExt, Container, DataPage, ErrorPage,
    Handle, Label, Link, Loaded, Markup, Mode, Page, PageContext, Params, RenderContext, Resource, ResourceContext,
    Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use http::header::{ACCEPT, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::field::{self, Field};
use tracing::span;
use tracing::{Event, Level, Metadata};

const COUNT: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

#[template("templates/panics.html")]
struct PanicsView;

#[template("templates/loaded.html")]
struct LoadedView;

/// What the session keeps.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

/// How the page starts: where it panics, and the text of its panic, which each test makes its own.
#[derive(Default, Serialize, Deserialize)]
struct Start {
    panic: Option<String>,
    spawn: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    count: u32,
    heard: u32,
    text: String,
    build_panics: Option<String>,
}

struct PanicsPage;

impl Page for PanicsPage {
    type Params = Start;
    type State = Tally;

    async fn init(start: Start, _cx: &PageContext<'_>) -> Result<Tally> {
        if let Some(why) = start.spawn {
            // A task of the application's own: its panic is not the request's.
            let spawned = tokio::spawn(async move { panic!("a spawned task failed: {why}") });
            assert!(spawned.await.unwrap_err().is_panic());
        }
        let panic = start.panic.unwrap_or_default();
        if panic.starts_with("init") {
            panic!("the page failed to start: {panic}");
        }
        Ok(Tally {
            build_panics: panic.starts_with("build").then_some(panic),
            ..Tally::default()
        })
    }

    fn build(tally: &Tally) -> Box<dyn Component<Tally>> {
        if let Some(why) = &tally.build_panics {
            panic!("the page failed to build: {why}");
        }
        Box::new(PanicsView {
            count: Label::new(|tally: &Tally| tally.count).handle(COUNT),
            news: Container::new(panics_view::News {
                heard: Label::new(|tally: &Tally| tally.heard),
            })
            .on_topic(NEWS, |tally: &mut Tally, _cx, ()| {
                tally.heard += 1;
                panic!("the push handler failed");
            }),
            files: Files,
            more: Link::new(|tally: &mut Tally, cx| {
                tally.count += 1;
                cx.add(&COUNT);
            }),
            boom: Link::new(|tally: &mut Tally, cx| {
                tally.count += 100;
                cx.session::<Visit>().expect("the session").user = Some("eve".into());
                cx.push(NEWS, Push::new().message(json!("lost")));
                panic!("boom <b>{}</b>", tally.count);
            }),
            tell: Link::new(|_: &mut Tally, cx| {
                cx.push(NEWS, Push::new().message(json!("told")));
                cx.keep_page();
            }),
            who: Link::new(|tally: &mut Tally, cx| {
                cx.session::<Visit>().expect("the session").user = Some("ana".into());
                tally.count += 1;
                cx.add(&COUNT);
            }),
            // The application's listener panics for its answers.
            listened: Link::new(|tally: &mut Tally, cx| {
                tally.count += 1;
                cx.add(&COUNT);
            }),
            form: Form::new(panics_view::Form {
                text: TextField::new(lens!(Tally => text)),
                send: Button::new(|_: &mut Tally, _cx| panic!("the submit failed")),
            }),
        })
    }
}

/// A component whose resource panics; its element has the resource's URL.
struct Files;

impl Component<Tally> for Files {
    fn render(&self, markup: &Markup, state: &Tally, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("list");
        cx.set_attribute("data-list", &url);
        cx.render_element(markup, &(), state)
    }

    fn on_resource<'a>(
        &'a self,
        _name: &'a str,
        _params: &'a Params,
        _state: &'a mut Tally,
        _cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        panic!("the component's resource failed")
    }
}

/// A page whose data is the session's user.
struct LoadedPage;

#[derive(Default, Serialize, Deserialize)]
struct LoadStart {
    panic: Option<String>,
}

impl DataPage for LoadedPage {
    type Params = LoadStart;
    type State = Option<String>;
    type Data = String;

    async fn init(start: LoadStart, _cx: &PageContext<'_>) -> Result<Option<String>> {
        Ok(start.panic)
    }

    async fn load(panic: &Option<String>, cx: &PageContext<'_>) -> Result<String> {
        if let Some(why) = panic {
            panic!("the page failed to load: {why}");
        }
        Ok(cx.session::<Visit>()?.user.clone().unwrap_or_default())
    }

    fn build(_page: &Loaded<Option<String>, String>) -> Box<dyn Component<Loaded<Option<String>, String>>> {
        Box::new(LoadedView {
            user: Label::new(|page: &Loaded<Option<String>, String>| page.data().clone()),
        })
    }
}

/// A mounted resource that panics.
struct Exploding;

impl Resource for Exploding {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        panic!("the resource failed")
    }
}

fn builder(mode: Mode) -> AppBuilder {
    setup();
    App::builder()
        .mount::<PanicsPage>("/panics")
        .mount::<LoadedPage>("/loaded")
        .mount_resource::<Exploding>("/exploding")
        .session::<Visit>()
        .mode(mode)
        .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| {
            if cx.path().as_str() == "listened" {
                panic!("the listener failed");
            }
        })
}

fn app(mode: Mode) -> App {
    builder(mode).build()
}

// The hook before Bails'.

/// The messages of the panics the hook before Bails' saw.
static HOOKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Sets the hook that notes the panics it sees, before any application of this binary is built.
fn setup() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        let rust = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info: &PanicHookInfo<'_>| {
            let payload = info.payload();
            let message = payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            HOOKED.lock().unwrap_or_else(PoisonError::into_inner).push(message);
            rust(info);
        }));
    });
}

/// Whether the hook before Bails' saw a panic whose message holds `text`.
fn hooked(text: &str) -> bool {
    HOOKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|message| message.contains(text))
}

// The log.

/// An event logged: its level and its fields, the message among them.
#[derive(Debug)]
struct Logged {
    level: Level,
    fields: Vec<(String, String)>,
}

impl Logged {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(own, _)| own == name)
            .map(|(_, value)| value.as_str())
    }

    fn message(&self) -> &str {
        self.field("message").unwrap_or_default()
    }
}

impl field::Visit for Logged {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields.push((field.name().to_owned(), value.to_owned()));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields.push((field.name().to_owned(), format!("{value:?}")));
    }
}

/// What this thread logs while the test runs, as a subscriber of `tracing` keeps it.
#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<Logged>>>);

impl Logs {
    /// Keeps what this thread logs until the guard goes.
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        let logs = Self::default();
        let guard = capture::set_default(logs.clone());
        (logs, guard)
    }

    /// The errors logged so far, which it forgets.
    fn errors(&self) -> Vec<Logged> {
        let mut all = self.0.lock().unwrap();
        let (errors, others): (Vec<_>, Vec<_>) = all.drain(..).partition(|logged| logged.level == Level::ERROR);
        *all = others;
        errors
    }

    /// Everything logged, as text.
    fn text(&self) -> String {
        format!("{:?}", self.0.lock().unwrap())
    }
}

impl tracing::Subscriber for Logs {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut logged = Logged {
            level: *event.metadata().level(),
            fields: Vec::new(),
        };
        event.record(&mut logged);
        self.0.lock().unwrap().push(logged);
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

/// The content of the page's `<meta name="{name}">`.
fn meta(tester: &Tester, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let html = tester.html();
    let at = html.find(&start).unwrap_or_else(|| panic!("no meta {name}")) + start.len();
    html[at..at + html[at..].find('"').unwrap()].to_owned()
}

// The tests.

#[tokio::test]
async fn a_handler_that_panics_is_answered_with_the_error_page_and_the_page_goes_on_from_its_state_before() {
    let (logs, _guard) = Logs::capture();
    let mut tester = Tester::new(app(Mode::Development));
    tester.set_javascript(false);
    tester.start::<PanicsPage>(Start::default()).await;
    tester.click("more").await;
    tester.assert_text("count", "1");
    let url = tester.url().to_owned();
    let href = tester
        .element("boom")
        .and_then(|element| element.attribute("href").map(str::to_owned))
        .expect("the link's href");
    let link_key = href.rsplit_once('~').expect("the link's key").1.to_owned();
    let (session, state, token) = (
        tester.cookie(SESSION_COOKIE).expect("a session").to_owned(),
        meta(&tester, "bails-state"),
        meta(&tester, "bails-token"),
    );

    tester.click("boom").await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        tester.html().contains("<h1>Something went wrong</h1>"),
        "{}",
        tester.html()
    );
    assert!(
        tester.html().contains("panicked at") && tester.html().contains("boom &lt;b&gt;101&lt;/b&gt;"),
        "development shows the panic, escaped: {}",
        tester.html()
    );
    assert!(!tester.html().contains("<b>101</b>"));

    tester.get(&url).await;
    tester.assert_status(StatusCode::OK).assert_text("count", "1");
    tester.click("more").await;
    tester.assert_text("count", "2");

    let errors = logs.errors();
    assert_eq!(errors.len(), 1, "logged once: {errors:#?}");
    let logged = &errors[0];
    assert!(logged.field("page").unwrap().ends_with("PanicsPage"), "{logged:?}");
    assert_eq!(logged.field("route"), Some("/panics"));
    assert_eq!(logged.field("component"), Some("boom"));
    assert_eq!(logged.field("event"), Some("click"));
    assert!(logged.field("location").unwrap().contains("panics.rs"), "{logged:?}");
    assert!(logged.message().contains("boom <b>101</b>"), "{logged:?}");
    let text = logs.text() + &format!("{logged:?}");
    for secret in [&session, &state, &token, &link_key] {
        assert!(!text.contains(secret.as_str()), "`{secret}` logged: {text}");
    }
    assert!(!hooked("boom <b>101</b>"), "not forwarded: logged once");
}

#[tokio::test]
async fn an_ajax_event_that_panics_gets_the_500_the_client_turns_into_bails_error() {
    let (logs, _guard) = Logs::capture();
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<PanicsPage>(Start::default()).await;
    tester.click("more").await;
    tester.assert_text("count", "1");
    let url = tester.url().to_owned();

    tester.click("boom").await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(tester.headers()[CONTENT_TYPE], "text/plain; charset=utf-8");
    let text = tester.html();
    assert!(text.starts_with("Internal Server Error: panicked at "), "{text}");
    assert!(text.contains("panics.rs") && text.contains("boom <b>101</b>"), "{text}");

    tester.get(&url).await;
    tester.assert_text("count", "1");
    tester.click("more").await;
    tester.assert_text("count", "2");
    assert_eq!(logs.errors().len(), 1);
}

#[tokio::test]
async fn production_shows_nothing_of_the_panic() {
    let (logs, _guard) = Logs::capture();
    let mut tester = Tester::new(app(Mode::Production));

    tester.get("/panics?panic=init-in-production").await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(tester.html().contains("<h1>Something went wrong</h1>"));
    assert!(!tester.html().contains("init-in-production"), "{}", tester.html());

    tester.set_header(http::HeaderName::from_static("bails-ajax"), "1");
    tester.get("/panics?panic=init-in-production-ajax").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(tester.html(), "Internal Server Error");

    let errors = logs.errors();
    assert_eq!(errors.len(), 2, "the log has it: {errors:#?}");
    assert!(errors[1].message().contains("init-in-production-ajax"));
}

#[tokio::test]
async fn a_page_that_panics_as_it_starts_loads_or_builds_is_answered_with_the_error_page() {
    let (logs, _guard) = Logs::capture();
    let mut tester = Tester::new(app(Mode::Development));

    for (url, page, message) in [
        (
            "/panics?panic=init-start",
            "PanicsPage",
            "the page failed to start: init-start",
        ),
        (
            "/panics?panic=build-start",
            "PanicsPage",
            "the page failed to build: build-start",
        ),
        (
            "/loaded?panic=load-start",
            "LoadedPage",
            "the page failed to load: load-start",
        ),
    ] {
        tester.get(url).await;

        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        assert!(tester.html().contains(message), "{url}: {}", tester.html());
        let errors = logs.errors();
        assert_eq!(errors.len(), 1, "{url}: {errors:#?}");
        assert!(errors[0].field("page").unwrap().ends_with(page), "{url}");
        assert_eq!(errors[0].field("event"), None);
        assert!(!logs.text().contains("start"), "the query's values are not logged");
    }

    tester.get("/panics").await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
async fn the_session_a_request_that_panicked_changed_is_not_kept() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<PanicsPage>(Start::default()).await;
    tester.click("who").await;
    let url = tester.url().to_owned();
    tester.get("/loaded").await;
    tester.assert_text("user", "ana");
    tester.get(&url).await;

    tester.click("boom").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);

    tester.get("/loaded").await;
    tester.assert_text("user", "ana");
}

#[tokio::test]
async fn what_a_handler_pushed_before_it_panicked_is_not_sent() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.set_websocket(false);
    tester.start::<PanicsPage>(Start::default()).await;
    let url = tester.url().to_owned();
    tester.connect().await;

    tester.click("boom").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    tester.assert_no_push();

    tester.get(&url).await;
    tester.connect().await;
    tester.click("tell").await;
    tester.receive().await;
    assert_eq!(
        tester.pushed().unwrap().messages,
        [json!("told")],
        "the push of a handler that did not panic"
    );
}

#[tokio::test]
async fn a_push_handler_a_submit_a_listener_and_resources_that_panic_are_answered_with_500() {
    let (logs, _guard) = Logs::capture();
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<PanicsPage>(Start::default()).await;
    let url = tester.url().to_owned();
    let files = tester
        .element("files")
        .and_then(|element| element.attribute("data-list").map(str::to_owned))
        .expect("the resource's URL");

    tester.fire_with("news", PUSH_EVENT, &[(TOPIC_FIELD, "news")]).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    tester.get(&url).await;
    tester
        .form("form")
        .fill("text", "kept-secret")
        .submit_with("send")
        .await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    tester.get(&url).await;
    tester.click("listened").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    tester.get(&url).await;
    let fetched = tester.fetch_url(files).await;
    assert_eq!(fetched.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let fetched = tester.fetch::<Exploding>(()).await;
    assert_eq!(fetched.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        fetched.text(),
        "Internal Server Error",
        "plain text to what takes no HTML"
    );
    tester.set_header(ACCEPT, "text/html");
    let fetched = tester.fetch::<Exploding>(()).await;
    assert!(
        fetched.text().contains("<h1>Something went wrong</h1>"),
        "{}",
        fetched.text()
    );

    let errors = logs.errors();
    let seen: Vec<_> = errors
        .iter()
        .map(|logged| {
            (
                logged.field("component"),
                logged.field("event"),
                logged
                    .field("resource")
                    .map(|resource| resource.rsplit("::").next().unwrap()),
                logged.message().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (
                Some("news"),
                Some(PUSH_EVENT),
                None,
                "a panic was answered with 500: the push handler failed".to_owned()
            ),
            (
                Some("form"),
                Some("submit"),
                None,
                "a panic was answered with 500: the submit failed".to_owned()
            ),
            (
                Some("listened"),
                Some("click"),
                None,
                "a panic was answered with 500: the listener failed".to_owned()
            ),
            (
                Some("files"),
                None,
                Some("list"),
                "a panic was answered with 500: the component's resource failed".to_owned()
            ),
            (
                None,
                None,
                Some("Exploding"),
                "a panic was answered with 500: the resource failed".to_owned()
            ),
            (
                None,
                None,
                Some("Exploding"),
                "a panic was answered with 500: the resource failed".to_owned()
            ),
        ]
    );
    assert_eq!(errors[4].field("route"), Some("/exploding"));
    assert_eq!(errors[4].field("page"), None);
    assert!(!logs.text().contains("kept-secret"), "the form's values are not logged");
    assert!(!format!("{errors:?}").contains("kept-secret"));

    tester.get(&url).await;
    tester.click("more").await;
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn forward_panics_hands_the_panic_to_the_hook_before_bails_too() {
    let (logs, _guard) = Logs::capture();
    let mut forwarding = Tester::new(builder(Mode::Development).forward_panics(true).build());
    let mut keeping = Tester::new(app(Mode::Development));

    forwarding.get("/panics?panic=init-forwarded").await;
    keeping.get("/panics?panic=init-kept").await;

    forwarding.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    keeping.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(hooked("the page failed to start: init-forwarded"));
    assert!(!hooked("init-kept"));
    assert_eq!(logs.errors().len(), 2, "logged either way");
}

#[tokio::test]
async fn a_panic_in_a_task_the_request_spawned_is_not_caught() {
    let (logs, _guard) = Logs::capture();
    let mut tester = Tester::new(app(Mode::Development));

    tester.get("/panics?spawn=spawned-alone").await;

    tester.assert_status(StatusCode::OK);
    assert!(
        hooked("a spawned task failed: spawned-alone"),
        "the hook before Bails' has it"
    );
    assert!(logs.errors().is_empty(), "not the request's: {:#?}", logs.errors());

    // The thread polls no catch of Bails any more.
    let caught = std::panic::catch_unwind(AssertUnwindSafe(|| panic!("after the request: spawned-alone")));
    assert!(caught.is_err());
    assert!(hooked("after the request: spawned-alone"));
}

#[tokio::test]
async fn an_error_page_that_panics_gives_way_to_the_default_one() {
    let (logs, _guard) = Logs::capture();
    let app = builder(Mode::Development)
        .error_pages(|_: &ErrorPage<'_>| -> String { panic!("the error page failed") })
        .build();
    let mut tester = Tester::new(app);

    tester.get("/nowhere").await;

    tester.assert_status(StatusCode::NOT_FOUND);
    assert!(tester.html().contains("<h1>Page not found</h1>"), "{}", tester.html());
    let errors = logs.errors();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].message().contains("the error page failed"));
}
