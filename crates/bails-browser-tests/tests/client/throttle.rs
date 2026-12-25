//! The throttle (#419) in a browser: the gauge opens the panel in a popover, a choice there shows at once on the dot
//! and in the page's other panel, and the next Ajax event waits as chosen behind the veil, the throttle's own never.

use std::time::Duration;

use antilia_widgets::{ThrottleButton, ThrottlePanel, ThrottleState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::slowdown::{EXEMPT_PARAM, Slowdown};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_id, by_path};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[template("throttle_page.html")]
struct LabView;

#[derive(Serialize, Deserialize)]
struct Lab {
    throttle: ThrottleState,
    panel: Slowdown,
    count: u32,
}

struct LabPage;

impl Page for LabPage {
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
        Box::new(LabView {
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

async fn serve() -> Server {
    let texts = Texts::builder()
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<LabPage>("/lab")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

const BUBBLE: &str = "document.querySelector('[id=\"bails-throttle:settings\"] > .antilia-popover')";

const DOT: &str = "document.getElementById('bails-throttle:state')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_gauge_slows_the_session_down_as_its_panel_says() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/lab")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    assert!(tab.eval::<bool>(&format!("{DOT}.hidden")).await, "nothing slows down");

    tab.click(&by_id("bails-throttle:open")).await;
    tab.wait_for(&format!("{BUBBLE} !== null && {BUBBLE}.matches(':popover-open')"))
        .await;
    tab.click(&by_id("bails-throttle:settings:throttle:delay-control-toggle"))
        .await;
    tab.click(&by_id("bails-throttle:settings:throttle:delay-control-option-2"))
        .await;
    tab.wait_for(&format!("!{DOT}.hidden && {DOT}.textContent === 'Ajax +1 s'"))
        .await;
    tab.wait_for("document.getElementById('bails-panel:delay-control').value === 'second'")
        .await;
    assert!(
        tab.eval::<bool>(&format!("{BUBBLE} !== null && {BUBBLE}.matches(':popover-open')"))
            .await,
        "the popover stays open"
    );

    tab.press("Escape").await;
    tab.wait_for(&format!("{BUBBLE} === null")).await;

    tab.run("Bails.configure({ veilDelay: 100 })").await;
    let started = std::time::Instant::now();
    tab.click(&by_path("count_up")).await;
    tab.wait_for("document.querySelector('.bails-veil') !== null").await;
    tab.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;
    assert!(
        started.elapsed() >= Duration::from_millis(900),
        "the event waited a second: {:?}",
        started.elapsed()
    );
    for exchange in server.ajax() {
        let own = exchange.uri.contains("e=throttle:");
        let unslowed = exchange.fields.iter().any(|(name, _)| name == EXEMPT_PARAM);
        assert_eq!(unslowed, own, "{} waits only when it is no throttle's", exchange.uri);
    }
}
