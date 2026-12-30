//! The lazy panels of the page under test (#1816): the tester loads their contents into its page.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bails::load::{Load, Loader};
use bails::{
    App, Component, ComponentExt, Container, Error, ErrorKind, Form, Handle, Label, LazyPanel, Mode, Page, PageContext,
    Result, TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const HEARD: Handle = Handle::new();
const TEXT: Handle = Handle::new();
const REPORT: Handle = Handle::new();
const LATE: Handle = Handle::new();

#[template("tests/templates/lazy.html")]
struct LazyView;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Job {
    heard: u32,
    more: u32,
    done: bool,
    name: String,
}

/// How often it was asked whether the late content is ready, which it is after four times.
#[derive(Clone, Default)]
struct Asked(Arc<AtomicUsize>);

#[derive(Clone)]
struct Fails;

impl Loader<Job> for Fails {
    type Key = ();
    type Value = String;

    fn key(&self, _job: &Job) {}

    async fn load(&self, _key: &(), _cx: &PageContext<'_>) -> Result<String> {
        Err(Error::new(ErrorKind::NotFound, "no such report"))
    }
}

struct LazyPage;

impl Page for LazyPage {
    type Params = ();
    type State = Job;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Job> {
        Ok(Job::default())
    }

    fn build(_job: &Job) -> Box<dyn Component<Job>> {
        Box::new(LazyView {
            heard: Label::new(|job: &Job| job.heard).handle(HEARD),
            finish: Container::empty().on("click", |job: &mut Job, cx| {
                job.done = true;
                cx.keep_page();
            }),
            report: LazyPanel::new(Container::new(lazy_view::Report {
                text: Label::new(|job: &Job| format!("Report {}", job.more)).handle(TEXT),
                more: Container::empty().on("click", |job: &mut Job, cx| {
                    job.more += 1;
                    cx.add(&TEXT);
                }),
                inner: LazyPanel::new(Label::new(|_: &Job| "Inner")),
            }))
            .on_content_loaded(|job: &mut Job, cx| {
                job.heard += 1;
                cx.add(&HEARD);
            })
            .handle(REPORT),
            late: LazyPanel::new(Label::new(|_: &Job| "Late"))
                .ready_when(|job: &Job, cx: &PageContext<'_>| {
                    let asked = cx.extension::<Asked>();
                    job.done || asked.is_some_and(|asked| asked.0.fetch_add(1, Ordering::SeqCst) >= 4)
                })
                .ask_every(Duration::from_secs(5))
                .handle(LATE),
            form: Form::new(lazy_view::Form {
                details: LazyPanel::new(Container::new(lazy_view::form::Details {
                    name: TextField::new(lens!(Job => name)),
                })),
            }),
            broken: LazyPanel::new(Label::new(Load::new(Fails, |text: &String| text.clone())).loads(Fails))
                .visible_when(|job: &Job| job.name == "broken"),
        })
    }
}

async fn started() -> Tester {
    let app = App::builder().mount::<LazyPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.start::<LazyPage>(()).await;
    tester
}

#[tokio::test]
async fn a_content_takes_the_placeholders_place_and_is_a_part_of_the_page() {
    let mut tester = started().await;
    tester.assert_not_loaded("report").assert_not_loaded(&REPORT);
    let url = tester.url().to_owned();

    tester.load_lazy(&REPORT).await.assert_text("report:text", "Report 0");
    tester.assert_component::<Label<()>>("report:text");
    assert_ne!(tester.url(), url, "its handler made a version");
    tester
        .click("report:more")
        .await
        .assert_updated("report:text")
        .assert_text("report:text", "Report 1");

    // The one inside it was not loaded with it.
    tester.assert_not_loaded("report:inner");
    tester
        .load_lazy("report:inner")
        .await
        .assert_updated("report:inner")
        .assert_text("report:inner", "Inner");
}

#[tokio::test]
async fn what_the_panel_does_once_its_content_came_is_seen() {
    let mut tester = started().await;
    tester.assert_text("heard", "0");
    tester
        .load_lazy("report")
        .await
        .assert_text("heard", "1")
        .assert_updated("heard");
    assert_eq!(tester.state::<LazyPage>().heard, 1);
}

#[tokio::test]
async fn a_content_is_loaded_at_the_version_the_page_has_by_then() {
    let mut tester = started().await;
    tester.load_lazy("report").await.click("report:more").await;
    tester.click("finish").await;
    tester.load_lazy("late").await.assert_text("late", "Late");
}

#[tokio::test]
async fn all_the_panels_load_with_those_inside_them() {
    let mut tester = started().await;
    tester.load_all_lazy().await;
    tester
        .assert_text("report:text", "Report 0")
        .assert_text("report:inner", "Inner")
        .assert_text("heard", "1")
        .assert_value("form:details:name", "")
        .assert_not_loaded("late");

    tester.form("form").fill("details:name", "Ana").submit().await;
    assert_eq!(tester.state::<LazyPage>().name, "Ana");

    tester.click("finish").await;
    tester.load_all_lazy().await.assert_text("late", "Late");
    tester.load_all_lazy().await.assert_text("late", "Late");
}

#[tokio::test]
async fn a_panel_that_is_not_ready_says_so_and_can_be_asked_again() {
    let mut tester = started().await;
    assert!(!tester.load_lazy_if_ready(&LATE).await);
    tester.assert_not_loaded("late");
    tester.click("finish").await;
    assert!(tester.load_lazy_if_ready(&LATE).await);
    tester.assert_text("late", "Late");
}

#[tokio::test(start_paused = true)]
async fn a_panel_is_waited_for_at_its_interval_within_a_bound() {
    let app = App::builder().mount::<LazyPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app).with_extension(Asked::default());
    tester.start::<LazyPage>(()).await;
    let started = tokio::time::Instant::now();
    tester
        .load_lazy_within("late", Duration::from_secs(60))
        .await
        .assert_text("late", "Late");
    let waited = started.elapsed().as_secs();
    assert!((5..20).contains(&waited), "{waited}");
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "the content of the lazy panel at `late` was not ready in 12s")]
async fn a_panel_that_never_is_ready_fails_the_wait() {
    started().await.load_lazy_within("late", Duration::from_secs(12)).await;
}

#[tokio::test]
#[should_panic(expected = "the content of the lazy panel at `late` is not ready")]
async fn a_panel_that_must_load_and_is_not_ready_fails() {
    started().await.load_lazy("late").await;
}

#[tokio::test]
#[should_panic(expected = "cannot load `report`: it is no lazy panel, or its content is loaded")]
async fn a_content_that_is_loaded_loads_no_more() {
    let mut tester = started().await;
    tester.load_lazy("report").await;
    tester.load_lazy("report").await;
}

#[tokio::test]
#[should_panic(expected = "expected the content of `report` not to be loaded, but the page shows it")]
async fn a_content_that_is_loaded_is_told() {
    let mut tester = started().await;
    tester.load_lazy("report").await.assert_not_loaded("report");
}

#[tokio::test]
#[should_panic(expected = "only the client loads its content")]
async fn nothing_loads_without_javascript() {
    let mut tester = started().await;
    tester.set_javascript(false).load_all_lazy().await;
}

#[tokio::test]
async fn an_error_is_the_page_the_test_sees() {
    let mut tester = started().await;
    tester.load_all_lazy().await;
    tester.form("form").fill("details:name", "broken").submit().await;
    tester.reload().await;
    tester.load_lazy("broken").await.assert_status(StatusCode::NOT_FOUND);
}
