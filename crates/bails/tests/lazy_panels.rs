//! Lazy panels (#771): the page writes a placeholder, and the client's `GET` of its content renders the panel alone,
//! with the page's data, making no version and spending no render.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bails::form::FeedbackPanel;
use bails::lazy::{
    CONTENT_LOADED_EVENT, LAZY_ATTRIBUTE, LAZY_FAILURE_ATTRIBUTE, LAZY_FIELD, LAZY_READY_FIELD, LAZY_READY_PANELS,
    LAZY_READY_RESOURCE, LAZY_RETRY_ATTRIBUTE, LAZY_SPINNER_ATTRIBUTE, LAZY_WAIT_ATTRIBUTE,
};
use bails::load::{Load, Loader};
use bails::{
    App, Button, Component, ComponentExt, Container, Form, Handle, Label, LazyPanel, Mode, Page, PageContext, Result,
    Spinner, TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use http::header::HeaderName;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const COUNT: Handle = Handle::new();
const HEARD: Handle = Handle::new();

#[template("templates/lazy_panels.html")]
struct LazyView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

struct LazyPage;

impl Page for LazyPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_counter: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(LazyView {
            count: Label::new(|counter: &Counter| counter.count).handle(COUNT),
            increment: Container::empty().on("click", |counter: &mut Counter, cx| {
                counter.count += 1;
                cx.add(&COUNT);
            }),
            report: LazyPanel::new(Label::new(|counter: &Counter| format!("Report {} <&>", counter.count)))
                .spinner(Spinner::Dots)
                .loading_text("Loading <the> report")
                .failure_text("Failed \"badly\"")
                .retry_text("Retry"),
        })
    }
}

#[template("templates/lazy_form.html")]
struct LazyFormView;

#[derive(Default, Serialize, Deserialize)]
struct Profile {
    title: String,
    name: String,
    saved: u32,
}

struct LazyFormPage;

impl Page for LazyFormPage {
    type Params = ();
    type State = Profile;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Profile> {
        Ok(Profile {
            title: "Dr".into(),
            name: "Ann".into(),
            saved: 0,
        })
    }

    fn build(_profile: &Profile) -> Box<dyn Component<Profile>> {
        Box::new(LazyFormView {
            shown: Label::new(|profile: &Profile| format!("{} {}", profile.title, profile.name)),
            saved: Label::new(|profile: &Profile| profile.saved),
            form: Form::new(lazy_form_view::Form {
                messages: FeedbackPanel::within_parent(),
                title: TextField::new(lens!(Profile => title)).required(),
                details: LazyPanel::new(Container::new(lazy_form_view::form::Details {
                    name: TextField::new(lens!(Profile => name)).required(),
                })),
                save: Button::new(|profile: &mut Profile, _| profile.saved += 1),
            }),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<LazyPage>("/lazy")
        .mount::<LazyFormPage>("/lazy-form")
        .mode(Mode::Development)
        .build()
}

fn ajax() -> HeaderName {
    HeaderName::from_static("bails-ajax")
}

#[tokio::test]
async fn the_page_writes_a_placeholder_with_its_spinner_veil_and_texts() {
    let mut tester = Tester::new(app());
    tester.start::<LazyPage>(()).await;
    tester
        .assert_attribute("report", "aria-busy", "true")
        .assert_attribute("report", "class", "bails-lazy")
        .assert_attribute("report", LAZY_SPINNER_ATTRIBUTE, "dots")
        .assert_attribute("report", LAZY_FAILURE_ATTRIBUTE, "Failed \"badly\"")
        .assert_attribute("report", LAZY_RETRY_ATTRIBUTE, "Retry");
    let html = tester.html();
    assert!(html.contains(
        r#"<span class="bails-lazy-veil" aria-hidden="true"><span class="bails-lazy-spinner"><span></span><span></span><span></span></span></span><span class="bails-lazy-status" role="status">Loading &lt;the&gt; report</span>"#
    ));
    assert!(!html.contains("Report 0"), "the content waits for its load");
    let url = tester
        .element("report")
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned();
    assert!(
        url.starts_with("/lazy?s=") && url.ends_with("&r=report.bails-lazy"),
        "{url}"
    );
}

#[tokio::test]
async fn the_content_loads_by_ajax_alone_as_often_as_asked_and_makes_no_version() {
    let mut tester = Tester::new(app());
    tester.start::<LazyPage>(()).await;
    let url = tester
        .element("report")
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned();

    // A browser without the client gets nothing.
    assert_eq!(tester.fetch_url(url.clone()).await.status(), StatusCode::BAD_REQUEST);

    tester.set_header(ajax(), "1");
    for _ in 0..2 {
        let loaded = tester.fetch_url(url.clone()).await;
        assert_eq!(loaded.status(), StatusCode::OK);
        let answer: Value = loaded.json();
        assert!(answer.get("state").is_none(), "no version: {answer}");
        let update = &answer["updates"][0];
        assert_eq!(update["id"], "bails-report");
        let html = update["html"].as_str().unwrap();
        assert!(html.contains("Report 0 &lt;&amp;&gt;"), "{html}");
        assert!(!html.contains(LAZY_ATTRIBUTE), "{html}");
    }

    // The page's render was not spent: its event runs.
    tester.click("increment").await;
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn a_load_is_a_get_of_the_pages_session() {
    let mut owner = Tester::new(app());
    owner.start::<LazyPage>(()).await;
    let url = owner
        .element("report")
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned();

    let mut stranger = Tester::new(owner.app().clone());
    stranger.set_header(ajax(), "1");
    assert_ne!(stranger.fetch_url(url.clone()).await.status(), StatusCode::OK);

    let post = owner
        .post_component_resource("report", "bails-lazy")
        .header(ajax(), "1")
        .send()
        .await;
    assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn a_placeholder_outside_a_form_names_no_panel() {
    let mut tester = Tester::new(app());
    tester.start::<LazyPage>(()).await;
    tester.assert_not_contains(&format!(r#"name="{LAZY_FIELD}""#));
}

#[tokio::test]
async fn a_submit_leaves_the_fields_of_a_panel_not_loaded_as_they_are_unchecked() {
    let mut tester = Tester::new(app());
    tester.start::<LazyFormPage>(()).await;
    tester.assert_contains(&format!(r#"<input type="hidden" name="{LAZY_FIELD}" value="details">"#));
    tester.form("form").fill("title", "Prof").submit_with("save").await;
    tester
        .assert_feedback("form:messages", &[])
        .assert_text("shown", "Prof Ann")
        .assert_text("saved", "1");
}

#[tokio::test]
async fn a_panel_named_that_is_no_lazy_panel_is_checked_and_written() {
    let mut tester = Tester::new(app());
    tester.start::<LazyFormPage>(()).await;
    tester.form("form").fill("title", "").submit_with("save").await;
    tester
        .assert_feedback("form:messages", &["title is required."])
        .assert_text("shown", "Dr Ann")
        .assert_text("saved", "0");
}

#[template("templates/lazy_ready.html")]
struct ReadyView;

#[derive(Default, Serialize, Deserialize)]
struct Job {
    done: bool,
    heard: u32,
}

/// The session's data, so that the store keeps the session.
#[derive(Default, Serialize, Deserialize)]
struct Visits(u32);

/// What the loader of the report's content loaded.
static LOADED: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
struct ReportText;

impl Loader<Job> for ReportText {
    type Key = ();
    type Value = String;

    fn key(&self, _job: &Job) {}

    async fn load(&self, _key: &(), _cx: &PageContext<'_>) -> Result<String> {
        LOADED.fetch_add(1, Ordering::SeqCst);
        Ok("The report".into())
    }
}

struct ReadyPage;

impl Page for ReadyPage {
    type Params = ();
    type State = Job;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Job> {
        Ok(Job::default())
    }

    fn build(_job: &Job) -> Box<dyn Component<Job>> {
        Box::new(ReadyView {
            heard: Label::new(|job: &Job| job.heard).handle(HEARD),
            finish: Container::empty().on("click", |job: &mut Job, cx| {
                job.done = true;
                cx.session::<Visits>().unwrap().0 += 1;
            }),
            report: LazyPanel::new(Label::new(Load::new(ReportText, |text: &String| text.clone())).loads(ReportText))
                .ready_when(|job: &Job, _: &PageContext<'_>| job.done)
                .ask_every(Duration::from_secs(5))
                .on_content_loaded(|job: &mut Job, cx| {
                    job.heard += 1;
                    cx.add(&HEARD);
                }),
            other: LazyPanel::new(Label::new(|_: &Job| "Other")).ready_when(|_: &Job, _: &PageContext<'_>| false),
            plain: LazyPanel::new(Label::new(|_: &Job| "Plain")),
        })
    }
}

fn ready_app() -> App {
    App::builder()
        .session::<Visits>()
        .session_idle_timeout(Duration::from_millis(800))
        .mount::<ReadyPage>("/ready")
        .mode(Mode::Development)
        .build()
}

/// The URL of the content of the lazy panel `id`.
fn content_url(tester: &Tester, id: &str) -> String {
    tester
        .element(id)
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned()
}

/// The URL that asks which of the panels of `ReadyPage` are ready.
fn ready_url(tester: &Tester) -> String {
    let url = content_url(tester, "report").replace("report.bails-lazy", &format!("report.{LAZY_READY_RESOURCE}"));
    format!("{url}&{LAZY_READY_FIELD}=other&{LAZY_READY_FIELD}=plain&{LAZY_READY_FIELD}=nothing")
}

#[tokio::test]
async fn a_panel_waits_until_its_content_is_ready_and_then_loads_it() {
    let mut tester = Tester::new(ready_app());
    tester.start::<ReadyPage>(()).await;
    tester
        .assert_attribute("report", LAZY_WAIT_ATTRIBUTE, "5000")
        .assert_attribute("other", LAZY_WAIT_ATTRIBUTE, "1000");
    let plain = tester.element("plain").unwrap();
    assert_eq!(plain.attribute(LAZY_WAIT_ATTRIBUTE), None);

    tester.set_header(ajax(), "1");
    let asked = tester.fetch_url(ready_url(&tester)).await;
    assert_eq!(asked.status(), StatusCode::OK);
    assert_eq!(asked.json::<Value>(), serde_json::json!({ "ready": ["plain"] }));

    // A load that comes too early gets the placeholder again, and loads nothing.
    let early: Value = tester.fetch_url(content_url(&tester, "report")).await.json();
    let html = early["updates"][0]["html"].as_str().unwrap();
    assert!(
        html.contains(LAZY_WAIT_ATTRIBUTE) && !html.contains("The report"),
        "{html}"
    );
    assert_eq!(LOADED.load(Ordering::SeqCst), 0);

    tester.click("finish").await;
    tester.reload().await;
    let asked: Value = tester.fetch_url(ready_url(&tester)).await.json();
    let ready = asked["ready"].as_array().unwrap();
    assert!(
        ready.contains(&"report".into()) && !ready.contains(&"other".into()),
        "{ready:?}"
    );
    assert_eq!(LOADED.load(Ordering::SeqCst), 0, "asking loads nothing");
    let loaded: Value = tester.fetch_url(content_url(&tester, "report")).await.json();
    let html = loaded["updates"][0]["html"].as_str().unwrap();
    assert!(html.contains("The report") && !html.contains(LAZY_ATTRIBUTE), "{html}");
    assert!(html.contains("data-bails-on-content-loaded"), "{html}");
    assert_eq!(LOADED.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_handler_hears_that_the_content_came() {
    let mut tester = Tester::new(ready_app());
    tester.start::<ReadyPage>(()).await;
    tester
        .fire("report", CONTENT_LOADED_EVENT)
        .await
        .assert_text("heard", "1");
}

#[tokio::test]
async fn asking_is_a_get_by_the_client_of_a_page_of_the_session_for_a_hundred_panels_at_most() {
    let mut tester = Tester::new(ready_app());
    tester.start::<ReadyPage>(()).await;
    let url = ready_url(&tester);
    assert_eq!(tester.fetch_url(url.clone()).await.status(), StatusCode::BAD_REQUEST);

    let mut stranger = Tester::new(tester.app().clone());
    stranger.set_header(ajax(), "1");
    assert_eq!(stranger.fetch_url(url.clone()).await.status(), StatusCode::FORBIDDEN);

    let post = tester
        .post_component_resource("report", LAZY_READY_RESOURCE)
        .header(ajax(), "1")
        .send()
        .await;
    assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);

    tester.set_header(ajax(), "1");
    let more = format!("&{LAZY_READY_FIELD}=plain");
    // The URL names four already.
    let most = format!("{url}{}", more.repeat(LAZY_READY_PANELS - 4));
    assert_eq!(tester.fetch_url(most.clone()).await.status(), StatusCode::OK);
    let refused = tester.fetch_url(format!("{most}{more}")).await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn asking_does_not_keep_the_session_alive() {
    let mut tester = Tester::new(ready_app());
    tester.start::<ReadyPage>(()).await;
    tester.click("finish").await;
    let url = ready_url(&tester);
    tester.set_header(ajax(), "1");
    let wait = || std::thread::sleep(Duration::from_millis(500));
    wait();
    assert_eq!(tester.fetch_url(url.clone()).await.status(), StatusCode::OK);
    wait();
    assert_eq!(tester.fetch_url(url).await.status(), StatusCode::FORBIDDEN);
}
