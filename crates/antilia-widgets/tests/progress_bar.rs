//! The progress bar (#401): known and unknown progress, still or moving, its own label and name, in the looks, updated
//! by a timer, the style sheets in the head and no script, and each state keeps the contract of `@antilia/rendered`.

mod markup_contract;

use std::time::Duration;

use antilia_widgets::{Look, LookExt, ProgressBar, ProgressOptions, WidgetsExt};
use bails::ajax::{TIMER_EVENT, Timer};
use bails::{App, Component, ComponentExt, Handle, Link, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const UPLOAD: Handle = Handle::new();

#[template("templates/progress_bar.html")]
struct UploadView;

#[derive(Default, Serialize, Deserialize)]
struct Upload {
    done: f64,
}

struct UploadPage;

impl Page for UploadPage {
    type Params = ();
    type State = Upload;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Upload> {
        Ok(Upload { done: 40.0 })
    }

    fn build(_upload: &Upload) -> Box<dyn Component<Upload>> {
        Box::new(UploadView {
            upload: ProgressBar::of(|upload: &Upload| Some(upload.done))
                .handle(UPLOAD)
                .on_timer(Timer::every(Duration::from_secs(1)), |upload: &mut Upload, cx| {
                    upload.done += 25.0;
                    cx.add(&UPLOAD);
                }),
            paid: ProgressBar::new(|_: &Upload| {
                ProgressOptions::new(Some(74.6))
                    .still()
                    .label("3 of 4 <&>")
                    .accessible_name(r#"Paid "<&>'"#)
            }),
            waiting: ProgressBar::of(|_: &Upload| None),
            bootstrap: ProgressBar::of(|_: &Upload| Some(-5.0)).look(|_: &Upload| Look::BOOTSTRAP),
            reset: Link::new(|upload: &mut Upload, cx| {
                upload.done = 0.0;
                cx.add(&UPLOAD);
            }),
        })
    }
}

#[template("templates/progress_bar_span.html")]
struct SpanView;

/// A page whose bar is a `<span>`, which cannot hold a `<progress>`.
struct SpanPage;

impl Page for SpanPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(SpanView {
            bar: ProgressBar::of(|_: &()| Some(1.0)),
        })
    }
}

#[template("templates/progress_bar_contract.html")]
struct ContractView;

/// A page whose bars have the values of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(ContractView {
            known: ProgressBar::of(|_: &()| Some(40.0)).with_markup_id(),
            labelled: ProgressBar::new(|_: &()| {
                ProgressOptions::new(Some(75.0))
                    .label("3 of 4 <&>")
                    .accessible_name(r#"Collected "<&>'"#)
            })
            .with_markup_id(),
            still: ProgressBar::new(|_: &()| ProgressOptions::new(Some(60.0)).still()).with_markup_id(),
            finished: ProgressBar::of(|_: &()| Some(140.0)).with_markup_id(),
            unknown: ProgressBar::of(|_: &()| None).with_markup_id(),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<UploadPage>("/")
        .mount::<SpanPage>("/span")
        .mount::<ContractPage>("/contract")
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<UploadPage>(()).await;
    tester
}

/// The outer HTML of the bar at `path`, without the paths and the handle of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).expect("the bar is there").html().to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
        .replace(&format!(r#" bails:handle="{}""#, UPLOAD.name()), "")
}

#[tokio::test]
async fn a_bar_writes_its_progress_element_and_its_label() {
    let tester = page().await;

    assert_eq!(
        written(&tester, "upload"),
        concat!(
            r#"<div bails:id="upload" class="antilia-progress-bar" data-bails-on-timer="/?e=upload.timer" "#,
            r#"data-bails-timer="1000" id="bails-upload">"#,
            r#"<progress class="antilia-progress-bar-value" max="100" value="40">40%</progress>"#,
            r#"<span class="antilia-progress-bar-label" aria-hidden="true">40%</span></div>"#,
        )
    );
}

#[tokio::test]
async fn a_still_bar_rounds_its_value_and_shows_its_own_label_with_its_name_escaped() {
    let tester = page().await;

    assert_eq!(
        written(&tester, "paid"),
        concat!(
            r#"<div bails:id="paid" class="antilia-progress-bar antilia-progress-bar-still">"#,
            r#"<progress class="antilia-progress-bar-value" max="100" value="75" "#,
            r#"aria-label="Paid &quot;&lt;&amp;&gt;'">75%</progress>"#,
            r#"<span class="antilia-progress-bar-label" aria-hidden="true">3 of 4 &lt;&amp;&gt;</span></div>"#,
        )
    );
}

#[tokio::test]
async fn an_unknown_progress_has_no_value_nor_label() {
    let tester = page().await;

    assert_eq!(
        written(&tester, "waiting"),
        concat!(
            r#"<div bails:id="waiting" class="antilia-progress-bar">"#,
            r#"<progress class="antilia-progress-bar-value" max="100"></progress></div>"#,
        )
    );
}

#[tokio::test]
async fn a_value_out_of_range_is_kept_within_it_in_bootstraps_look() {
    let tester = page().await;

    let bootstrap = written(&tester, "bootstrap");
    assert!(
        bootstrap.contains(r#"class="antilia-look-bootstrap antilia-progress-bar progress""#),
        "{bootstrap}"
    );
    assert!(
        bootstrap.contains(r#"max="100" value="0">0%</progress>"#),
        "{bootstrap}"
    );
    for (value, shown) in [
        (Some(f64::NAN), Some(0)),
        (Some(99.5), Some(100)),
        (Some(250.0), Some(100)),
        (None, None),
    ] {
        assert_eq!(ProgressOptions::new(value).percentage(), shown, "{value:?}");
    }
}

#[tokio::test]
async fn a_timer_moves_the_bar_and_a_link_puts_it_back() {
    let mut tester = page().await;

    tester.fire("upload", TIMER_EVENT).await;
    tester.assert_updated("upload");
    assert!(written(&tester, "upload").contains(r#"value="65">65%</progress>"#));

    tester.fire("upload", TIMER_EVENT).await;
    tester.fire("upload", TIMER_EVENT).await;
    assert!(
        written(&tester, "upload").contains(r#"value="100">100%</progress>"#),
        "kept at 100"
    );

    tester.click("reset").await;
    tester.assert_updated("upload");
    assert!(written(&tester, "upload").contains(r#"value="0">0%</progress>"#));
}

#[tokio::test]
async fn the_page_loads_the_style_sheets_and_no_script() {
    let tester = page().await;
    let html = tester.html();

    for asset in ["/widgets/themes-", "/widgets/look-", "/widgets/progress-bar-"] {
        assert!(html.contains(asset), "{asset} in {html}");
    }
    assert!(!html.contains("/widgets/modules/"), "no module: {html}");
}

#[tokio::test]
async fn a_bar_that_is_no_div_is_refused() {
    let mut tester = Tester::new(app());
    tester.start::<SpanPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        tester
            .html()
            .contains("a ProgressBar is a &lt;div&gt;, not a &lt;span&gt;"),
        "{}",
        tester.html()
    );
}

/// The states the server writes, each with a fixture of the contract and the bar of the page that is it.
const WRITTEN: [(&str, &str, &str); 6] = [
    ("known", "known.html", "#bails-known"),
    ("labelled", "labelled.html", "#bails-labelled"),
    ("still", "still.html", "#bails-still"),
    ("finished", "finished.html", "#bails-finished"),
    ("unknown", "unknown.html", "#bails-unknown"),
    ("no-script", "no-script.html", "#bails-known"),
];

#[tokio::test]
async fn the_markup_of_each_state_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("progress-bar");
    let mut tester = Tester::new(app());
    tester.start::<ContractPage>(()).await;
    let html = tester.html().to_owned();

    for (state, fixture, element) in WRITTEN {
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                WRITTEN.iter().any(|(s, f, _)| s == state && f == fixture),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
    assert!(
        markup_contract::check(
            &contract,
            "known",
            "known.html",
            &html.replacen("40%", "41%", 1),
            "#bails-known"
        )
        .iter()
        .any(|problem| problem.contains("41%")),
        "a text the fixture has not"
    );
}
