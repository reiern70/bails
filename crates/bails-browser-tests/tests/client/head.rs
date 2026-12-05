//! Head contributions (#60) in a browser: a page writes the scripts and style sheets of its components once, and an
//! Ajax answer that shows a component brings its own, which the client loads before it applies the update and the
//! calls. The map's module registers the very function the answer calls, so the call works only if the module ran
//! first; its files are served late, so the client has to wait for them.

use std::time::Duration;

use axum::Router;
use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::http::{HeaderName, HeaderValue};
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

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Production)
        .build();
    let policy = axum::middleware::map_response(|mut response: axum::response::Response| async move {
        let header: HeaderName = CONTENT_SECURITY_POLICY;
        response
            .headers_mut()
            .insert(header, HeaderValue::from_static("default-src 'self'"));
        response
    });
    let server = Server::start(Router::new().bails(app).layer(policy)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/board")).await;
    tab.wait_for("window.Bails !== undefined && window.charts !== undefined")
        .await;
    tab.run(
        "window.violations = [];
         document.addEventListener('securitypolicyviolation', (event) => {
             window.violations.push(event.violatedDirective);
         });",
    )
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
    assert_eq!(tab.eval::<Vec<String>>("window.violations").await, Vec::<String>::new());
    browser.close().await;
}
