//! The page of a session that ended on its own (#577) in a browser: a page without a connection asks once the idle
//! timeout passed and goes there; a page with one gets it pushed by the sweep, and asks nothing. The session guard
//! (#793) warns before the end in a modal dialog with a count-down, which keeps the session at its button, under the
//! strict Content Security Policy, in a light and a dark browser.

use std::time::Duration;

use axum::Router;
use bails::push::TopicOf;
use bails::{
    App, Component, ComponentExt, Container, Link, Mode, Page, PageContext, Result, SessionEndGuard, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use chromiumoxide::cdp::browser_protocol::emulation::{MediaFeature, SetEmulatedMediaParams};
use chromiumoxide::page::ScreenshotParams;
use serde::{Deserialize, Serialize};

const NEWS: TopicOf<()> = TopicOf::new("news");

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[template("session_end.html")]
struct DeskView;

/// The desk, whose news subscribes to a topic when `S` says so.
struct DeskPage<const S: bool>;

impl<const S: bool> Page for DeskPage<S> {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        let login = Link::new(|_: &mut (), cx| {
            cx.session::<Visit>().expect("the session").user = Some("ada".into());
        });
        if S {
            Box::new(DeskView {
                news: Container::empty().subscribe_to(NEWS),
                login,
            })
        } else {
            Box::new(DeskView {
                news: Container::empty(),
                login,
            })
        }
    }
}

#[template("logged_out.html")]
struct LoggedOutView;

struct LoggedOutPage;

impl Page for LoggedOutPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LoggedOutView)
    }
}

async fn open(path: &str) -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<DeskPage<false>>("/desk")
        .mount::<DeskPage<true>>("/news")
        .mount::<LoggedOutPage>("/logged-out")
        .mode(Mode::Production)
        .session::<Visit>()
        .session_idle_timeout(Duration::from_secs(1))
        .session_sweep(Duration::from_millis(200))
        .session_end_page("/logged-out")
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url(path)).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

fn checks(server: &Server) -> usize {
    server
        .exchanges()
        .iter()
        .filter(|exchange| exchange.uri == "/_bails/session")
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_without_a_connection_asks_once_the_idle_timeout_passed_and_goes_to_the_page() {
    let (server, browser, tab) = open("/desk").await;
    tab.click("a").await;
    server.wait_for_answers(1).await;

    tab.wait_for("document.title === 'Logged out'").await;
    assert_eq!(checks(&server), 1);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_with_a_connection_gets_the_page_pushed_by_the_sweep() {
    let (server, browser, tab) = open("/news").await;
    tab.wait_for("document.documentElement.hasAttribute('data-bails-connected')")
        .await;
    tab.click("a").await;
    server.wait_for_answers(1).await;

    tab.wait_for("document.title === 'Logged out'").await;
    assert_eq!(checks(&server), 0, "the push came before the page asked");
    browser.close().await;
}

/// The warning's dialog, shown.
const WARNED: &str = "document.querySelector('dialog.bails-session-warning')?.open === true";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_guard_warns_with_a_count_down_keeps_the_session_at_its_button_and_else_goes_to_the_page() {
    let app = App::builder()
        .mount::<DeskPage<false>>("/desk")
        .mount::<LoggedOutPage>("/logged-out")
        .mode(Mode::Production)
        .session::<Visit>()
        .session_idle_timeout(Duration::from_secs(5))
        .session_guard(SessionEndGuard::new("/logged-out").warning(Duration::from_secs(3)))
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/desk")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.click("a").await;
    server.wait_for_answers(1).await;

    tab.wait_for(WARNED).await;
    assert_eq!(
        tab.eval::<String>("document.activeElement.className").await,
        "bails-session-keep",
        "the button has the focus"
    );
    assert_eq!(
        tab.eval::<String>("document.querySelector('dialog.bails-session-warning h2').textContent")
            .await,
        "Your session is about to end"
    );
    assert!(
        tab.eval::<bool>("/^0:0[0-3]$/.test(document.querySelector('.bails-session-count').textContent)")
            .await
    );
    tab.press("Tab").await;
    assert_eq!(
        tab.eval::<String>("document.activeElement.className").await,
        "bails-session-keep",
        "Tab stays in the dialog"
    );
    let pictures = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("session-guard");
    std::fs::create_dir_all(&pictures).expect("a folder for the pictures");
    for scheme in ["light", "dark"] {
        let params = SetEmulatedMediaParams::builder()
            .feature(MediaFeature::new("prefers-color-scheme", scheme))
            .build();
        tab.page()
            .execute(params)
            .await
            .expect("the browser prefers the scheme");
        let picture = tab
            .page()
            .screenshot(ScreenshotParams::builder().build())
            .await
            .expect("a picture of the page");
        std::fs::write(pictures.join(format!("warning-{scheme}.png")), picture).expect("the picture saved");
    }

    tab.press("Enter").await;
    tab.wait_for("document.querySelector('dialog.bails-session-warning') === null")
        .await;
    assert_eq!(tab.eval::<String>("document.title").await, "Desk");

    tab.wait_for(WARNED).await;
    tab.wait_for("document.title === 'Logged out'").await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}
