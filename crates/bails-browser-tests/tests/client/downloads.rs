//! Downloads an event orders without leaving the page (#179), in a real browser: in each of the client's modes, a
//! blob, a hidden frame, a new window and the page's own window, the browser saves the file, the page stays, and the
//! component that ordered it hears how it went; a failure saves nothing, and is heard too. Without the client, the
//! event's answer is the file, and the browser stays on the page.

use axum::Router;
use bails::{
    Answer, App, Component, ComponentExt, Container, DataPage, Download, DownloadMode, Error, ErrorKind, Handle, Label,
    Link, Loaded, Mode, PageContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path, files, saved};
use serde::{Deserialize, Serialize};

use crate::no_client::without_client;

const OUTCOME_HANDLE: Handle = Handle::new();

#[template("downloads.html")]
struct DownloadsView;

#[derive(Default, Serialize, Deserialize)]
struct Exports {
    broken: bool,
    outcome: String,
}

type View = Loaded<Exports, Vec<&'static str>>;

/// A link that orders the table's export in `mode`, and tells how it went.
fn export(mode: DownloadMode) -> impl Component<View> {
    Link::new(move |_page: &mut View, cx| {
        cx.download(Download::resource("table", "csv").mode(mode))
            .expect("the table has a resource");
    })
    .on_downloaded(|page: &mut View, cx| {
        page.outcome = "done".into();
        cx.add(&OUTCOME_HANDLE);
    })
    .on_download_failed(|page: &mut View, cx, failure| {
        page.outcome = format!("failed {} {}", failure.status(), failure.text());
        cx.add(&OUTCOME_HANDLE);
    })
}

struct DownloadsPage;

impl DataPage for DownloadsPage {
    type Params = ();
    type State = Exports;
    type Data = Vec<&'static str>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Exports> {
        Ok(Exports {
            broken: false,
            outcome: "Nothing yet".into(),
        })
    }

    async fn load(state: &Exports, _cx: &PageContext<'_>) -> Result<Vec<&'static str>> {
        Ok(if state.broken { Vec::new() } else { vec!["1,10", "2,20"] })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(DownloadsView {
            table: Container::empty().with_resource("csv", |_params, page: &mut View, _cx| {
                if page.data().is_empty() {
                    return Err(Error::new(ErrorKind::NotFound, "no rows to export"));
                }
                Ok(Answer::bytes("text/csv; charset=utf-8", page.data().join("\n")).download("orders.csv"))
            }),
            blob: export(DownloadMode::Blob),
            frame: export(DownloadMode::Frame),
            window: export(DownloadMode::NewWindow),
            same: export(DownloadMode::SameWindow),
            r#break: Link::new(|page: &mut View, cx| {
                page.broken = true;
                cx.keep_page();
            }),
            outcome: Label::new(|page: &View| page.outcome.clone()).handle(OUTCOME_HANDLE),
        })
    }
}

fn app(mode: Mode) -> App {
    App::builder().mount::<DownloadsPage>("/").mode(mode).build()
}

/// The JavaScript expression of the outcome's text.
const OUTCOME: &str = "byPath('outcome').textContent";

async fn open(router: Router) -> (Server, Browser, Tab, std::path::PathBuf) {
    let server = Server::start(router).await;
    let browser = Browser::launch().await;
    let folder = browser.allow_downloads().await;
    let tab = browser.open(&server.url("/")).await;
    (server, browser, tab, folder)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn each_mode_saves_the_file_and_the_page_stays_and_hears_it() {
    for link in ["blob", "frame", "window", "same"] {
        let (server, browser, tab, folder) = open(Router::new().bails(app(Mode::Development))).await;
        tab.run("window.kept = true").await;
        let topics = "window.topics = []; Bails.Event.subscribe('*', (event) => \
             { if (event.type.startsWith('/download/')) window.topics.push(event.type); })";
        tab.run(topics).await;

        tab.click(&by_path(link)).await;
        tab.wait_for(&format!("{OUTCOME} === 'done'")).await;

        assert_eq!(saved(&folder, "orders.csv").await, b"1,10\n2,20", "{link}");
        assert!(tab.eval::<bool>("window.kept === true").await, "{link}: the page stays");
        assert_eq!(
            tab.eval::<Vec<String>>("window.topics").await,
            ["/download/before", "/download/success"],
            "{link}"
        );
        // A frame stays a little after its download came, so the browser keeps the file (#704).
        tab.wait_for("document.querySelector('iframe') === null").await;
        assert!(
            !tab.eval::<bool>("document.cookie.includes('bails-download-')").await,
            "{link}: the client took its cookie"
        );
        assert!(
            tab.eval::<String>("location.href").await.starts_with(&server.url("/")),
            "{link}: the address stays the page's"
        );
        assert_eq!(
            tab.eval::<usize>("history.length").await,
            1,
            "{link}: the history holds no download"
        );
        browser.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_failure_saves_nothing_and_the_component_hears_why() {
    for link in ["blob", "frame", "window", "same"] {
        let (_server, browser, tab, folder) = open(Router::new().bails(app(Mode::Development))).await;
        tab.run("window.kept = true").await;
        tab.click(&by_path("break")).await;
        tab.wait_for("!document.documentElement.classList.contains('bails-busy')")
            .await;

        tab.click(&by_path(link)).await;
        tab.wait_for(&format!("{OUTCOME}.startsWith('failed')")).await;

        assert_eq!(
            tab.eval::<String>(OUTCOME).await,
            "failed 404 Not Found: no rows to export",
            "{link}"
        );
        assert!(tab.eval::<bool>("window.kept === true").await, "{link}: the page stays");
        assert!(
            !tab.has(".bails-error").await,
            "{link}: the component heard it, so no message"
        );
        assert_eq!(files(&folder), Vec::<String>::new(), "{link}: nothing saved");
        browser.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_the_client_the_events_answer_is_the_file_and_the_browser_stays() {
    let router = without_client(Router::new().bails(app(Mode::Development)));
    let (server, browser, tab, folder) = open(router).await;
    assert!(tab.eval::<bool>("window.Bails === undefined").await);
    tab.run("window.kept = true").await;
    let before = tab.eval::<String>("location.href").await;

    tab.click(&by_path("frame")).await;

    assert_eq!(saved(&folder, "orders.csv").await, b"1,10\n2,20");
    assert!(tab.eval::<bool>("window.kept === true").await, "the page stays");
    assert_eq!(tab.eval::<String>("location.href").await, before);
    assert!(before.starts_with(&server.url("/")));
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_people_examples_export_saves_the_people_found() {
    let (_server, browser, tab, folder) = open(Router::new().bails(people::app(Mode::Development))).await;
    tab.wait_for("window.Bails !== undefined").await;

    tab.click(&by_path("export")).await;
    tab.wait_for("byPath('exported').textContent !== ''").await;

    let csv = String::from_utf8(saved(&folder, "people.csv").await).expect("UTF-8");
    assert_eq!(csv, people::csv(&people::found("")));
    assert_eq!(
        tab.eval::<String>("byPath('exported').textContent").await,
        "Exported 1000 people to people.csv."
    );
    browser.close().await;
}
