//! Bundles (#182) in a browser, under a policy that lets only what carries the page's nonce run: in production the
//! page loads a bundle of style sheets, joined by Bails, and a script bundle that stands for its parts, once each; the
//! joined sheets keep their pictures, though one of them is in another folder; and an Ajax answer that shows a component
//! asking for other parts adds nothing. In development the page loads the parts.

use axum::Router;
use bails::asset::{Asset, Bundle};
use bails::headers::{Csp, Directive, SecurityHeaders};
use bails::{
    App, Children, Component, ComponentExt, Handle, Head, Link, Markup, Mode, Page, PageContext, RenderContext, Result,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};
use serde_json::json;

const MAP: Handle = Handle::new();

#[template("head.html")]
struct HeadView;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    map: bool,
}

static CHART_CSS: Asset = Asset::new(
    "board/chart.css",
    "text/css; charset=utf-8",
    b".chart { width: 123px; background-image: url(img/dot.svg); }",
);
static MAP_CSS: Asset = Asset::new(
    "board/map/map.css",
    "text/css; charset=utf-8",
    b".map { width: 321px; background-image: url(../img/dot.svg); }",
);
static DOT: Asset = Asset::hashed(
    "board/img/dot.svg",
    "image/svg+xml",
    b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>",
);
static CHART_JS: Asset = Asset::new(
    "board/chart.js",
    "text/javascript; charset=utf-8",
    b"window.charts = (window.charts ?? 0) + 1;",
);
static MAP_JS: Asset = Asset::new(
    "board/map.js",
    "text/javascript; charset=utf-8",
    b"Bails.register('drawMap', (id) => {
        window.drawn = { id, width: getComputedStyle(document.getElementById(id)).width };
    });",
);
/// What the application's bundler made of the two scripts.
static BOARD_JS: Asset = Asset::new(
    "board/board.js",
    "text/javascript; charset=utf-8",
    b"window.charts = (window.charts ?? 0) + 1;
    window.bundled = (window.bundled ?? 0) + 1;
    Bails.register('drawMap', (id) => {
        window.drawn = { id, width: getComputedStyle(document.getElementById(id)).width };
    });",
);

/// A component drawn by its assets.
struct Drawn(&'static Asset, &'static Asset);

impl Component<Board> for Drawn {
    fn render(&self, markup: &Markup, board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Board>, board)
    }

    fn head(&self, _board: &Board, head: &mut Head<'_>) -> Result<()> {
        head.style(self.0.url()).script(self.1.url());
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
            first: Drawn(&CHART_CSS, &CHART_JS),
            second: Drawn(&CHART_CSS, &CHART_JS),
            show: Link::new(|board: &mut Board, cx| {
                board.map = true;
                cx.add(&MAP);
                cx.call("drawMap", vec![json!("bails-map")]);
            })
            .with_markup_id(),
            map: Drawn(&MAP_CSS, &MAP_JS)
                .visible_when(|board: &Board| board.map)
                .with_placeholder()
                .handle(MAP),
        })
    }
}

async fn open(mode: Mode) -> (Server, Browser, Tab) {
    const NONCE_ALONE: [&str; 0] = [];
    let policy = Csp::strict()
        .set(Directive::ScriptSrc, NONCE_ALONE)
        .set(Directive::StyleSrc, NONCE_ALONE);
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .asset(&DOT)
        .bundle(Bundle::styles("board/all.css", [&CHART_CSS, &MAP_CSS]))
        .bundle(Bundle::covering(&BOARD_JS, [&CHART_JS, &MAP_JS]))
        .mode(mode)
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

/// The computed `property` of the first element `selector` finds.
async fn style(tab: &Tab, selector: &str, property: &str) -> String {
    tab.eval(&format!(
        "getComputedStyle(document.querySelector('{selector}')).{property}"
    ))
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn in_production_the_bundles_load_once_and_an_answer_adds_none() {
    let (_server, browser, tab) = open(Mode::Production).await;

    let head = items(&tab).await;
    assert_eq!(head.len(), 2, "{head:?}");
    assert!(head[0].starts_with("/_bails/board/all-"), "{head:?}");
    assert_eq!(head[1], BOARD_JS.url());
    assert_eq!(tab.eval::<u32>("window.bundled").await, 1);
    assert_eq!(tab.eval::<u32>("window.charts").await, 1);
    assert_eq!(style(&tab, ".chart", "width").await, "123px");
    let dot = format!("url(\"{}{}\")", tab.eval::<String>("location.origin").await, DOT.url());
    assert_eq!(style(&tab, ".chart", "backgroundImage").await, dot);

    tab.click(&by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    assert_eq!(
        tab.eval::<String>("window.drawn.width").await,
        "321px",
        "the map's style sheet came with the bundle"
    );
    assert_eq!(style(&tab, ".map", "backgroundImage").await, dot, "from another folder");
    assert_eq!(items(&tab).await, head, "nothing added");
    assert_eq!(tab.eval::<u32>("window.bundled").await, 1);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn in_development_the_parts_load_on_their_own() {
    let (_server, browser, tab) = open(Mode::Development).await;

    assert_eq!(items(&tab).await, [CHART_CSS.url(), CHART_JS.url()]);
    assert!(tab.eval::<bool>("window.bundled === undefined").await);

    tab.click(&by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    assert_eq!(tab.eval::<String>("window.drawn.width").await, "321px");
    assert_eq!(
        items(&tab).await,
        [CHART_CSS.url(), CHART_JS.url(), MAP_CSS.url(), MAP_JS.url()]
    );
    browser.close().await;
}
