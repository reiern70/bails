//! A page that takes events without a session (#1652): the content of its lazy panel comes, with a link that works, and
//! its handlers order downloads, in each of their modes and without JavaScript; the browser gets no session.

use axum::Router;
use bails::{
    Answer, App, Component, ComponentExt, Container, Download, DownloadMode, Handle, Label, LazyPanel, Link, Mode,
    Page, PageContext, Result, StatelessEvents, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path, saved};
use serde::{Deserialize, Serialize};

use crate::no_client::text_of;

const COUNT: Handle = Handle::new();
const HEARD: Handle = Handle::new();

#[template("stateless_resources.html")]
struct SheetView;

#[derive(Default, Serialize, Deserialize)]
struct Asked {
    #[serde(default)]
    count: u32,
    #[serde(default)]
    heard: u32,
}

struct SheetPage;

fn export(mode: DownloadMode) -> impl Component<Asked> {
    Link::new(move |sheet: &mut Asked, cx| {
        sheet.count += 1;
        cx.add(&COUNT);
        cx.download(Download::resource("rows", "csv").mode(mode))
            .expect("the rows' resource");
    })
    .on_downloaded(|sheet: &mut Asked, cx| {
        sheet.heard += 1;
        cx.add(&HEARD);
    })
}

impl Page for SheetPage {
    type Params = Asked;
    type State = Asked;

    async fn init(asked: Asked, _cx: &PageContext<'_>) -> Result<Asked> {
        Ok(asked)
    }

    fn params(sheet: &Asked) -> Option<Asked> {
        Some(Asked {
            count: sheet.count,
            heard: sheet.heard,
        })
    }

    fn stateless_events() -> StatelessEvents {
        StatelessEvents::KeptInUrl
    }

    fn build(_sheet: &Asked) -> Box<dyn Component<Asked>> {
        Box::new(SheetView {
            count: Label::new(|sheet: &Asked| sheet.count).handle(COUNT),
            heard: Label::new(|sheet: &Asked| sheet.heard).handle(HEARD),
            report: LazyPanel::new(Container::new(sheet_view::Report {
                more: Link::new(|sheet: &mut Asked, cx| {
                    sheet.count += 10;
                    cx.add(&COUNT);
                }),
                total: Label::new(|sheet: &Asked| format!("total {}", sheet.count)),
            })),
            rows: Container::empty().with_resource("csv", |_params, sheet: &mut Asked, _cx| {
                Ok(Answer::bytes("text/csv", format!("rows {}", sheet.count)).download("rows.csv"))
            }),
            blob: export(DownloadMode::Blob),
            frame: export(DownloadMode::Frame),
            window: export(DownloadMode::NewWindow),
            same: export(DownloadMode::SameWindow),
        })
    }
}

async fn served() -> Server {
    let app = App::builder().mount::<SheetPage>("/sheet").mode(Mode::Development);
    Server::start(Router::new().bails(app.build())).await
}

/// Whether an answer set a cookie other than the one that tells how a download went.
fn sets_a_session(server: &Server) -> bool {
    let cookies = server.exchanges();
    let mut cookies = cookies.iter().filter_map(|each| each.answered("set-cookie"));
    cookies.any(|cookie| !cookie.starts_with("bails-download-"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_without_a_session_loads_its_lazy_panel_and_downloads_in_each_mode() {
    for link in ["blob", "frame", "window", "same"] {
        let server = served().await;
        let browser = Browser::launch().await;
        let folder = browser.allow_downloads().await;
        let tab = browser.open(&server.url("/sheet?count=2")).await;
        tab.wait_for(&format!("{} === 'total 2'", text_of("report:total")))
            .await;
        tab.run("window.kept = true").await;
        tab.click(&by_path("report:more")).await;
        tab.wait_for(&format!("{} === '12'", text_of("count"))).await;

        tab.click(&by_path(link)).await;

        tab.wait_for(&format!("{} === '1'", text_of("heard"))).await;
        assert_eq!(saved(&folder, "rows.csv").await, b"rows 13", "{link}");
        assert!(tab.eval::<bool>("window.kept === true").await, "{link}: the page stays");
        assert!(!sets_a_session(&server), "{link}");
        browser.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_without_a_session_downloads_without_javascript() {
    let server = served().await;
    let browser = Browser::launch().await;
    let folder = browser.allow_downloads().await;
    let tab = browser.open_without_scripts(&server.url("/sheet?count=2")).await;

    tab.click(&by_path("blob")).await;

    assert_eq!(saved(&folder, "rows.csv").await, b"rows 3");
    assert!(!sets_a_session(&server));
    browser.close().await;
}
