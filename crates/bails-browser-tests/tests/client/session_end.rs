//! The page of a session that ended on its own (#577) in a browser: a page without a connection asks once the idle
//! timeout passed and goes there; a page with one gets it pushed by the sweep, and asks nothing.

use std::time::Duration;

use axum::Router;
use bails::{App, Component, ComponentExt, Container, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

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
                news: Container::empty().subscribe("news"),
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
