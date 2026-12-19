//! The error page of an application with live reload (#291), in a browser: it reloads by itself once a file changes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bails::{App, Component, Error, ErrorKind, Label, Mode, Page, PageContext, Result, Texts, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

#[template("live_reload.html")]
struct MendedView;

#[derive(Serialize, Deserialize)]
struct Visit;

struct MendedPage;

static BROKEN: AtomicBool = AtomicBool::new(false);

impl Page for MendedPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        if BROKEN.load(Ordering::Relaxed) {
            return Err(Error::new(ErrorKind::Internal, "broken"));
        }
        Ok(Visit)
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(MendedView {
            name: Label::new(|_: &Visit| "Ana"),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_error_page_reloads_by_itself_once_mended() {
    let dir = std::env::temp_dir().join(format!("bails-browser-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let texts = dir.join("en.ftl");
    std::fs::write(&texts, "greeting = Hello\n").unwrap();
    let app = App::builder()
        .mount::<MendedPage>("/")
        .texts(Texts::builder().dir(&dir).build().unwrap())
        .mode(Mode::Development)
        .poll_interval(Duration::from_millis(100))
        .live_reload(true)
        .build();
    let server = Server::start(axum::Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("document.title === 'Mended' && window.Bails !== undefined")
        .await;

    BROKEN.store(true, Ordering::Relaxed);
    std::fs::write(&texts, "greeting = Good morning\n").unwrap();
    tab.wait_for("document.title === 'Something went wrong' && window.Bails !== undefined")
        .await;

    BROKEN.store(false, Ordering::Relaxed);
    std::fs::write(&texts, "greeting = Good evening, all\n").unwrap();
    tab.wait_for("document.title === 'Mended' && window.Bails !== undefined")
        .await;

    browser.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
}
