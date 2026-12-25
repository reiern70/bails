//! Timers (#186) in a browser: a component's timer ticks at its interval, one tick at a time, each an Ajax call that
//! shows no veil, until its handler stops it.

use std::time::Duration;

use axum::Router;
use bails::ajax::Timer;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const TICKS: Handle = Handle::new();

#[template("timers.html")]
struct TimersView;

#[derive(Default, Serialize, Deserialize)]
struct Ticks {
    count: u32,
}

struct TimersPage;

impl Page for TimersPage {
    type Params = ();
    type State = Ticks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Ticks> {
        Ok(Ticks::default())
    }

    fn build(_ticks: &Ticks) -> Box<dyn Component<Ticks>> {
        Box::new(TimersView {
            ticks: Label::new(|ticks: &Ticks| ticks.count)
                .on_timer(
                    Timer::every(Duration::from_millis(200)).when(|ticks: &Ticks| ticks.count < 3),
                    |ticks: &mut Ticks, cx| {
                        ticks.count += 1;
                        cx.add(&TICKS);
                    },
                )
                .handle(TICKS),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<TimersPage>("/timers")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/timers")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_timer_ticks_without_the_veil_until_its_handler_stops_it() {
    let (server, browser, tab) = open().await;
    tab.run(
        "window.veiled = false; new MutationObserver(() => { window.veiled ||= document.querySelector('.bails-veil') !== null; })\
         .observe(document.body, { childList: true })",
    )
    .await;

    tab.wait_for("document.getElementById('bails-ticks').textContent === '3'")
        .await;
    tab.wait_for("!document.getElementById('bails-ticks').hasAttribute('data-bails-timer')")
        .await;
    tokio::time::sleep(Duration::from_millis(800)).await;

    let ticks = server.ajax();
    assert_eq!(ticks.len(), 3, "the handler stopped the timer at 3");
    assert!(ticks.iter().all(|tick| tick.event().as_deref() == Some("ticks.timer")));
    assert!(!tab.eval::<bool>("window.veiled").await, "no tick showed the veil");
    browser.close().await;
}
