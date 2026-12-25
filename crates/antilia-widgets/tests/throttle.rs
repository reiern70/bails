//! The throttle (#419): the panel's drop-downs and the button's popover in Advanced Widgets' markup, a choice kept in
//! the session and shown by the other throttles of the page, its own events never waiting.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use antilia_widgets::{ThrottleButton, ThrottlePanel, ThrottleState, WidgetTextsExt, WidgetsExt};
use bails::push::Timer;
use bails::slowdown::{AnswerDelay, EXEMPT_PARAM, Slowdown, UploadSpeed};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[template("templates/throttle.html")]
struct ThrottleView;

#[derive(Serialize, Deserialize)]
struct Lab {
    throttle: ThrottleState,
    panel: Slowdown,
    count: u32,
}

struct ThrottlePage;

impl Page for ThrottlePage {
    type Params = ();
    type State = Lab;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Lab> {
        Ok(Lab {
            throttle: ThrottleState::new(cx.slowdown()),
            panel: cx.slowdown(),
            count: 0,
        })
    }

    fn build(_lab: &Lab) -> Box<dyn Component<Lab>> {
        Box::new(ThrottleView {
            throttle: ThrottleButton::new(lens!(Lab => throttle)),
            panel: ThrottlePanel::new(lens!(Lab => panel)),
            count: Label::new(|lab: &Lab| lab.count).handle(COUNT),
            count_up: Link::new(|lab: &mut Lab, cx| {
                lab.count += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

/// The waits the server asked its timer for.
type Waits = Arc<Mutex<Vec<Duration>>>;

fn tester(language: &str, timer: Option<Waits>) -> Tester {
    let texts = Texts::builder()
        .widget_texts(&["en", "de"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ThrottlePage>("/throttle")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    if let Some(waits) = timer {
        tester = tester.with_extension(Timer::new(move |wait| {
            waits.lock().unwrap().push(wait);
            Box::pin(std::future::ready(()))
        }));
    }
    tester.set_header(http::header::ACCEPT_LANGUAGE, language);
    tester
}

async fn page(timer: Option<Waits>) -> Tester {
    let mut tester = tester("en", timer);
    tester.start::<ThrottlePage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

async fn choose(tester: &mut Tester, path: &str, value: &str) {
    tester
        .fire_with(path, "change", &[(path, value), (EXEMPT_PARAM, "true")])
        .await;
}

#[tokio::test]
async fn the_panel_is_advanced_widgets_markup_with_a_drop_down_of_each() {
    let tester = page(Some(Waits::default())).await;
    let panel = written(&tester, "panel");
    for part in [
        r#"class="antilia-throttle""#,
        r#"<label class="antilia-throttle-setting"><span class="antilia-throttle-label">Ajax delay</span>"#,
        r#"<span class="antilia-throttle-label">Upload speed</span>"#,
        r#"<p class="antilia-throttle-hint">For this session only, the server waits"#,
        r#"<option value="none" selected="">None</option>"#,
        r#"<option value="half-second">0.5 s</option>"#,
        r#"<option value="five-seconds">5 s</option>"#,
        r#"<option value="full" selected="">Full speed</option>"#,
        r#"<option value="quarter-megabyte">256 kB/s</option>"#,
        r#"<option value="slow">64 kB/s</option>"#,
        EXEMPT_PARAM,
    ] {
        assert!(panel.contains(part), "{part} in {panel}");
    }
    assert!(
        !panel.contains("antilia-throttle-warning"),
        "a server with a timer slows down: {panel}"
    );
    assert!(
        tester.head().iter().any(|item| item.url.contains("widgets/throttle")),
        "the page loads the throttle's style sheet"
    );
}

#[tokio::test]
async fn a_server_without_a_timer_says_nothing_slows_down() {
    let tester = page(None).await;
    let panel = written(&tester, "panel");
    assert!(
        panel.contains(r#"class="antilia-throttle-warning""#)
            && panel.contains(">The server has no timer: nothing slows down.</p>"),
        "{panel}"
    );
}

#[tokio::test]
async fn the_button_is_a_gauge_with_a_dot_hidden_while_nothing_slows_down() {
    let tester = page(Some(Waits::default())).await;
    let button = written(&tester, "throttle");
    for part in [
        r#"<span class="antilia-throttle-button"><button"#,
        r#"title="Slow down Ajax and uploads""#,
        r#"aria-label="Slow down Ajax and uploads""#,
        "<svg",
        r#"class="antilia-throttle-state" role="status""#,
        "hidden",
        r#"{&quot;click&quot;:{&quot;ep&quot;:[[&quot;bails-unslowed&quot;,&quot;true&quot;]]}}"#,
        r#"{&quot;close&quot;:{&quot;ep&quot;:[[&quot;bails-unslowed&quot;,&quot;true&quot;]]}}"#,
    ] {
        assert!(button.contains(part), "{part} in {button}");
    }
    assert!(!button.contains(r#"class="antilia-popover"#), "the popover is closed");
}

#[tokio::test]
async fn a_choice_keeps_the_session_slowed_down_but_its_own_events() {
    let waits = Waits::default();
    let mut tester = page(Some(waits.clone())).await;
    tester.click("count_up").await;
    assert!(waits.lock().unwrap().is_empty(), "nothing slows down at first");

    choose(&mut tester, "panel:delay", "second").await;
    tester.assert_updated("throttle:state").assert_not_updated("panel");
    tester.assert_text("throttle:state", "Ajax +1 s");
    assert!(waits.lock().unwrap().is_empty(), "the choice itself never waits");

    tester.click("count_up").await;
    tester.assert_text("count", "2");
    assert_eq!(*waits.lock().unwrap(), [Duration::from_secs(1)]);

    tester.start::<ThrottlePage>(()).await;
    tester.assert_text("throttle:state", "Ajax +1 s");
    assert!(written(&tester, "panel").contains(r#"<option value="second" selected="">1 s</option>"#));
}

#[tokio::test]
async fn the_button_opens_the_panel_whose_choice_the_page_shows() {
    let mut tester = page(Some(Waits::default())).await;
    tester.click("throttle:open").await;
    tester.assert_updated("throttle:settings");
    let settings = written(&tester, "throttle:settings");
    for part in [
        r#"class="antilia-popover"#,
        r#"data-trigger="bails-throttle:open""#,
        r#"data-placement="bottom-right""#,
        r#"data-max-width="22rem""#,
        ">Slow down<",
        r#"class="antilia-throttle""#,
    ] {
        assert!(settings.contains(part), "{part} in {settings}");
    }

    choose(&mut tester, "throttle:settings:throttle:upload", "slow").await;
    tester
        .assert_updated("panel")
        .assert_updated("throttle:state")
        .assert_not_updated("throttle:settings");
    tester.assert_text("throttle:state", "Uploads 64 kB/s");
    assert!(written(&tester, "panel").contains(r#"<option value="slow" selected="">64 kB/s</option>"#));
}

#[tokio::test]
async fn the_button_shows_the_session_as_it_is_when_it_opens() {
    let mut tester = page(Some(Waits::default())).await;
    choose(&mut tester, "panel:delay", "two-seconds").await;
    choose(&mut tester, "panel:upload", "megabyte").await;
    tester.assert_text("throttle:state", "Ajax +2 s · Uploads 1 MB/s");
    tester.assert_attribute("throttle:state", "title", "Ajax +2 s · Uploads 1 MB/s");

    tester.click("throttle:open").await;
    let settings = written(&tester, "throttle:settings");
    assert!(
        settings.contains(r#"<option value="two-seconds" selected="">2 s</option>"#),
        "{settings}"
    );
    assert!(
        settings.contains(r#"<option value="megabyte" selected="">1 MB/s</option>"#),
        "{settings}"
    );
}

#[tokio::test]
async fn a_value_of_no_choice_is_refused() {
    let waits = Waits::default();
    let mut tester = page(Some(waits.clone())).await;
    choose(&mut tester, "panel:delay", "forever").await;
    tester.click("count_up").await;
    assert!(waits.lock().unwrap().is_empty(), "nothing slows down");
    tester.assert_text("throttle:state", "");
}

#[tokio::test]
async fn the_texts_are_in_the_page_language() {
    let mut tester = tester("de", Some(Waits::default()));
    tester.start::<ThrottlePage>(()).await;
    let panel = written(&tester, "panel");
    assert!(
        panel.contains(">Ajax-Verzögerung<") && panel.contains(">Volle Geschwindigkeit<"),
        "{panel}"
    );
    tester.assert_attribute("throttle:open", "title", "Ajax und Uploads verlangsamen");

    choose(&mut tester, "panel:delay", "half-second").await;
    tester.assert_text("throttle:state", "Ajax +0,5 s");
}

#[test]
fn every_delay_and_speed_has_a_text() {
    let ftl = include_str!("../texts/en.ftl");
    for delay in AnswerDelay::ALL {
        assert!(ftl.contains(&format!("antilia-throttle-delay-{} =", delay.name())));
    }
    for speed in UploadSpeed::ALL {
        assert!(ftl.contains(&format!("antilia-throttle-upload-{} =", speed.name())));
    }
}
