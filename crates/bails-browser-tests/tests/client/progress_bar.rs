//! The progress bar (#401) in a browser: drawn by its style sheet under the page's strict policy, moved by a timer's
//! Ajax answers until it is done, and its markup keeps the contract of `@antilia/rendered` after each, with and without
//! scripts.

use std::time::Duration;

use antilia_widgets::{ProgressBar, ProgressOptions, WidgetsExt};
use axum::Router;
use bails::ajax::Timer;
use bails::{App, Component, ComponentExt, Handle, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

use crate::markup_contract;

const UPLOAD: Handle = Handle::new();

#[template("progress_bar_page.html")]
struct UploadView;

#[derive(Serialize, Deserialize)]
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
                .on_timer(
                    Timer::every(Duration::from_millis(200)).when(|upload: &Upload| upload.done < 100.0),
                    |upload: &mut Upload, cx| {
                        upload.done += 20.0;
                        cx.add(&UPLOAD);
                    },
                ),
            paid: ProgressBar::new(|_: &Upload| ProgressOptions::new(Some(60.0)).still()).with_markup_id(),
            waiting: ProgressBar::of(|_: &Upload| None).with_markup_id(),
        })
    }
}

async fn serve() -> Server {
    let app = App::builder()
        .mount::<UploadPage>("/progress")
        .widgets()
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// What breaks the contract's `state` in the bar `id` of the page's markup.
fn problems(html: &str, state: &str, fixture: &str, id: &str) -> Vec<String> {
    markup_contract::check(
        &markup_contract::contract("progress-bar"),
        state,
        fixture,
        html,
        &format!("#{id}"),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_timer_moves_the_bar_to_its_end_and_its_style_sheet_draws_it() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/progress")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;

    // Its style sheet draws it: the label over the bar, the bar's own track.
    assert_eq!(
        tab.eval::<String>(
            "(() => { const bar = document.getElementById('bails-upload'); \
             return `${getComputedStyle(bar).position} ${getComputedStyle(bar.lastElementChild).position}`; })()"
        )
        .await,
        "relative absolute"
    );
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(
        problems(&html, "known", "known.html", "bails-upload"),
        Vec::<String>::new(),
        "{html}"
    );
    assert_eq!(
        problems(&html, "still", "still.html", "bails-paid"),
        Vec::<String>::new(),
        "{html}"
    );
    assert_eq!(
        problems(&html, "unknown", "unknown.html", "bails-waiting"),
        Vec::<String>::new(),
        "{html}"
    );

    tab.wait_for("document.getElementById('bails-upload').firstElementChild.value === 100")
        .await;
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(
        problems(&html, "finished", "finished.html", "bails-upload"),
        Vec::<String>::new(),
        "{html}"
    );

    // Done, the timer stops.
    let requests = server.ajax().len();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(server.ajax().len(), requests, "no tick once it is done");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_bar_is_drawn_all_the_same() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/progress")).await;

    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(
        problems(&html, "no-script", "no-script.html", "bails-upload"),
        Vec::<String>::new(),
        "{html}"
    );
}
