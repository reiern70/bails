//! The download button (#1172) in a browser: busy from the click until the download ended, also when the browser blocked
//! the new window; and a form's button, rendered again by the answer that orders its download.

use std::time::Duration;

use antilia_widgets::{ButtonExt, ButtonOptions, DownloadButton, WidgetsExt};
use axum::Router;
use bails::{
    Answer, App, Button, Component, ComponentExt, Container, Download, DownloadMode, Form, Handle, Label, Mode, Page,
    PageContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path, saved};
use serde::{Deserialize, Serialize};

const ENDED: Handle = Handle::new();
const FORM: Handle = Handle::new();

#[template("download_button.html")]
struct ExportsView;

#[derive(Default, Serialize, Deserialize)]
struct Exports {
    ended: String,
}

fn slow(mode: DownloadMode) -> Download {
    Download::resource("table", "csv").mode(mode)
}

fn export(mode: DownloadMode) -> impl Component<Exports> {
    DownloadButton::new(
        |_: &Exports| ButtonOptions::new("Export"),
        move |_: &mut Exports, _| slow(mode),
    )
    .on_success(|exports: &mut Exports, _| exports.ended = "came".into())
    .on_failure(|exports: &mut Exports, _, failure| exports.ended = format!("failed {}", failure.status()))
    .on_completed(|_, cx| cx.add(&ENDED))
}

struct ExportsPage;

impl Page for ExportsPage {
    type Params = ();
    type State = Exports;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Exports> {
        Ok(Exports::default())
    }

    fn build(_exports: &Exports) -> Box<dyn Component<Exports>> {
        Box::new(ExportsView {
            table: Container::empty().with_resource("csv", |_params, _: &mut Exports, _cx| {
                std::thread::sleep(Duration::from_millis(1500));
                Ok(Answer::bytes("text/csv", "1,10").download("orders.csv"))
            }),
            blob: export(DownloadMode::Blob),
            window: export(DownloadMode::NewWindow),
            form: Form::new(exports_view::Form {
                send: Button::new(|_: &mut Exports, cx| {
                    cx.add(&FORM);
                    cx.download(slow(DownloadMode::Frame))
                        .expect("the table has a resource");
                })
                .drawn_as_button(|_: &Exports| ButtonOptions::new("Send").busy_while_calling())
                .on_downloaded(|exports: &mut Exports, cx| {
                    exports.ended = "sent".into();
                    cx.add(&ENDED);
                }),
            })
            .handle(FORM),
            ended: Label::new(|exports: &Exports| exports.ended.clone()).handle(ENDED),
        })
    }
}

async fn open() -> (Server, Browser, Tab, std::path::PathBuf) {
    let app = App::builder()
        .mount::<ExportsPage>("/")
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let folder = browser.allow_downloads().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    // What each download finds its button as, when it starts.
    tab.run(
        "window.started = []; Bails.Event.subscribe('/download/before', (_event, _attrs, download) => \
         setTimeout(() => window.started.push(document.getElementById(download.id).getAttribute('aria-busy')), 100))",
    )
    .await;
    (server, browser, tab, folder)
}

/// Waits until the download ended as `ended` and the button at `path` is done.
async fn done(tab: &Tab, path: &str, ended: &str) {
    tab.wait_for(&format!(
        "byPath('ended').textContent === '{ended}' && !byPath('{path}').hasAttribute('aria-busy') \
         && !byPath('{path}').classList.contains('ant-button--busy')"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_download_button_is_busy_until_its_file_came_and_a_forms_too() {
    for (path, ended) in [("blob", "came"), ("form:send", "sent")] {
        let (_server, browser, tab, folder) = open().await;
        tab.click(&by_path(path)).await;
        tab.wait_for("window.started.length === 1").await;
        assert_eq!(tab.eval::<Vec<String>>("window.started").await, ["true"], "{path}");
        done(&tab, path, ended).await;
        assert_eq!(saved(&folder, "orders.csv").await, b"1,10", "{path}");
        browser.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_download_button_is_done_when_the_browser_blocks_its_window() {
    let (_server, browser, tab, _folder) = open().await;
    tab.run("window.open = () => null").await;
    tab.click(&by_path("window")).await;
    done(&tab, "window", "failed 0").await;
    browser.close().await;
}
