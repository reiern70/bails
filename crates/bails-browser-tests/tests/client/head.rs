//! Head contributions (#60) in a browser: a page writes the scripts and style sheets of its components once, and an
//! Ajax answer that shows a component brings its own, which the client loads before it applies the update and the
//! calls. The map's module registers the very function the answer calls, so the call works only if the module ran
//! first; its files are served late, so the client has to wait for them.
//!
//! They run under Bails' strict Content Security Policy (#183), and under one that lets only what carries the page's
//! nonce run, which the client then gives the scripts and style sheets it adds.

use std::time::Duration;

use axum::Router;
use bails::headers::{Csp, Directive, SecurityHeaders};
use bails::{
    Answer, App, Children, Component, ComponentExt, Head, Link, Markup, Mode, Page, PageContext, RenderContext,
    Resource, ResourceContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[template("head.html")]
struct HeadView;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    map: bool,
}

/// The scripts and style sheets of the page's components, at `/assets/{file}`; the map's come late.
struct Asset;

#[derive(Serialize, Deserialize)]
struct File {
    file: String,
}

impl Resource for Asset {
    type Params = File;

    async fn respond(params: File, _cx: &ResourceContext<'_>) -> Result<Answer> {
        let (content_type, content) = match params.file.as_str() {
            "chart.js" => ("text/javascript", "window.charts = (window.charts ?? 0) + 1;"),
            "chart.css" => ("text/css", ".chart { width: 123px; }"),
            "map.js" => (
                "text/javascript",
                "Bails.register('drawMap', (id) => {
                    const map = document.getElementById(id);
                    window.drawn = { id, width: getComputedStyle(map).width, charts: window.charts };
                });",
            ),
            "map.css" => ("text/css", ".map { width: 321px; }"),
            _ => return Err(bails::Error::new(bails::ErrorKind::NotFound, "no such file")),
        };
        if params.file.starts_with("map") {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Ok(Answer::bytes(content_type, Bytes::from_static(content.as_bytes())))
    }
}

/// A component drawn by its files: `<name>.css` and `<name>.js`.
struct Drawn(&'static str);

impl Component<Board> for Drawn {
    fn render(&self, markup: &Markup, board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Board>, board)
    }

    fn head(&self, _board: &Board, head: &mut Head<'_>) -> Result<()> {
        let name = self.0;
        let style = head.url_of_resource::<Asset>(&File {
            file: format!("{name}.css"),
        })?;
        let script = head.url_of_resource::<Asset>(&File {
            file: format!("{name}.js"),
        })?;
        head.style(style).script(script);
        Ok(())
    }
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(HeadView {
            first: Drawn("chart"),
            second: Drawn("chart"),
            show: Link::new(|board: &mut Board, cx| {
                board.map = true;
                cx.add("map");
                cx.call("drawMap", vec![json!("bails-map")]);
            }),
            map: Drawn("map").visible_when(|board: &Board| board.map).with_placeholder(),
        })
    }
}

/// The board under Bails' strict policy; a policy it breaks fails the test when the browser closes.
async fn open() -> (Server, Browser, Tab) {
    open_under(Csp::strict()).await
}

async fn open_under(policy: Csp) -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Production)
        .security_headers(SecurityHeaders::default().csp(policy))
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/board")).await;
    tab.wait_for("window.Bails !== undefined && window.charts !== undefined")
        .await;
    (server, browser, tab)
}

/// The keys of the head's items, in order.
async fn items(tab: &Tab) -> Vec<String> {
    tab.eval("Array.from(document.querySelectorAll('[data-bails-head]'), (item) => item.dataset.bailsHead)")
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_component_used_twice_brings_its_files_once() {
    let (_server, browser, tab) = open().await;

    assert_eq!(items(&tab).await, ["/assets/chart.css", "/assets/chart.js"]);
    assert_eq!(tab.eval::<u32>("window.charts").await, 1);
    assert_eq!(
        tab.eval::<String>("getComputedStyle(document.querySelector('.chart')).width")
            .await,
        "123px"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_component_shown_by_ajax_gets_its_files_loaded_before_the_calls_run() {
    let (_server, browser, tab) = open().await;

    tab.click(&bails_browser_tests::by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    assert_eq!(
        tab.eval::<serde_json::Value>("window.drawn").await,
        json!({ "id": "bails-map", "width": "321px", "charts": 1 })
    );
    assert_eq!(
        items(&tab).await,
        [
            "/assets/chart.css",
            "/assets/chart.js",
            "/assets/map.css",
            "/assets/map.js"
        ]
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn under_a_policy_of_nonces_alone_the_files_an_answer_brings_get_the_page_s_nonce() {
    const NONCE_ALONE: [&str; 0] = [];
    let policy = Csp::strict()
        .set(Directive::ScriptSrc, NONCE_ALONE)
        .set(Directive::StyleSrc, NONCE_ALONE);
    let (_server, browser, tab) = open_under(policy).await;
    assert_eq!(
        tab.eval::<String>("getComputedStyle(document.querySelector('.chart')).width")
            .await,
        "123px"
    );

    tab.click(&bails_browser_tests::by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    assert_eq!(
        tab.eval::<serde_json::Value>("window.drawn").await,
        json!({ "id": "bails-map", "width": "321px", "charts": 1 })
    );
    let nonces: Vec<String> = tab
        .eval(
            "Array.from(document.querySelectorAll('script[src], link[rel=stylesheet], [data-bails-head]'), \
             (element) => element.nonce)",
        )
        .await;
    assert_eq!(nonces.len(), 5, "the client and the four files: {nonces:?}");
    assert!(!nonces[0].is_empty());
    assert!(nonces.iter().all(|nonce| *nonce == nonces[0]), "{nonces:?}");
    assert_eq!(
        tab.eval::<Vec<String>>(
            "Array.from(document.querySelectorAll('[nonce]'), (element) => element.getAttribute('nonce'))"
        )
        .await
        .into_iter()
        .filter(|nonce| !nonce.is_empty())
        .count(),
        0,
        "the page shows no nonce to its own scripts"
    );
    browser.close().await;
}
