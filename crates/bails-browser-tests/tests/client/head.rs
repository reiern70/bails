//! Head contributions (#60) in a browser: a page writes the scripts and style sheets of its components once, and an
//! Ajax answer that shows a component brings its own, which the client loads before it applies the update and the
//! calls. The map's module registers the very function the answer calls, so the call works only if the module ran
//! first; its files are served late, so the client has to wait for them.
//!
//! They run under Bails' strict Content Security Policy (#183), and under one that lets only what carries the page's
//! nonce run, which the client then gives the scripts and style sheets it adds.
//!
//! The application's items (#182), a style sheet, a `<meta>`, an icon and a classic script with its hash at the end of
//! the body, load on the page and come with Ajax answers once, under a policy of nonces alone, and a decorator's
//! changes hold in the browser.
//!
//! An answer changes a `<meta>` and swaps a named style sheet (#1606), and the page has the old style until the new one
//! has loaded.
//!
//! A script the network lost, on the page or in an answer, is loaded again without loading the page (#1713).

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use bails::head::{
    CrossOrigin, GlobalHeadItem, HeadContext, HeadItems, ImportMap, LinkCondition, LinkRel, SpeculationRule,
    SpeculationRules,
};
use bails::headers::{Csp, Directive, SecurityHeaders};
use bails::{
    Answer, App, AppBuilder, Children, Component, ComponentExt, Handle, Head, HeadItem, Link, Markup, Mode, Page,
    PageContext, RenderContext, Resource, ResourceContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use bytes::Bytes;
use futures_util::stream;
use serde::{Deserialize, Serialize};
use serde_json::json;

const FIRST: Handle = Handle::new();
const MAP: Handle = Handle::new();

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
            "light.css" => ("text/css", "body { padding-left: 11px; }"),
            "map-dark.css" => ("text/css", "body { padding-left: 22px; }"),
            "site.css" => ("text/css", "body { margin-left: 17px; }"),
            "site.js" => ("text/javascript", SITE_JS),
            "lib.js" => ("text/javascript", "export const name = 'lib';"),
            "bare.js" => ("text/javascript", "import { name } from 'lib'; window.lib = name;"),
            "icon.svg" => ("image/svg+xml", "<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            _ => return Err(bails::Error::new(bails::ErrorKind::NotFound, "no such file")),
        };
        if params.file.starts_with("map") {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Ok(Answer::bytes(content_type, Bytes::from_static(content.as_bytes())))
    }
}

/// The application's classic script, and its hash for `integrity`.
const SITE_JS: &str = "window.sites = (window.sites ?? 0) + 1;";
const SITE_JS_SRI: &str = "sha384-ddMDHhROmc64C/D51RglkNSE5qc0hZ5Dl0BDFaSTqNEJI7Jm3WVK3FLfDMbG0Kd4";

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
                cx.add(&MAP);
                cx.call("drawMap", vec![json!("bails-map")]);
            })
            .with_markup_id(),
            map: Drawn("map")
                .visible_when(|board: &Board| board.map)
                .with_placeholder()
                .handle(MAP),
        })
    }
}

/// The board under Bails' strict policy; a policy it breaks fails the test when the browser closes.
async fn open() -> (Server, Browser, Tab) {
    open_under(Csp::strict()).await
}

async fn open_under(policy: Csp) -> (Server, Browser, Tab) {
    open_app(policy, |builder| builder).await
}

async fn open_app(policy: Csp, more: impl FnOnce(AppBuilder) -> AppBuilder) -> (Server, Browser, Tab) {
    let app = more(
        App::builder()
            .mount::<BoardPage>("/board")
            .mount_resource::<Asset>("/assets/{file}")
            .mode(Mode::Production)
            .security_headers(SecurityHeaders::default().csp(policy)),
    )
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
async fn under_a_policy_that_requires_trusted_types_an_answer_s_files_load_and_its_update_is_applied() {
    let (_server, browser, tab) = open_under(Csp::strict().trusted_types()).await;

    tab.click(&bails_browser_tests::by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    assert_eq!(
        tab.eval::<serde_json::Value>("window.drawn").await,
        json!({ "id": "bails-map", "width": "321px", "charts": 1 })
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_applications_items_load_under_nonces_alone_and_come_with_answers_once() {
    const NONCE_ALONE: [&str; 0] = [];
    let policy = Csp::strict()
        .set(Directive::ScriptSrc, NONCE_ALONE)
        .set(Directive::StyleSrc, NONCE_ALONE);
    let (_server, browser, tab) = open_app(policy, |builder| {
        builder
            .head(HeadItem::meta("theme-color", "#1f2a5c"))
            .head(HeadItem::link(LinkRel::Icon, "/assets/icon.svg"))
            .head(HeadItem::style("/assets/site.css"))
            .head(
                GlobalHeadItem::new(
                    HeadItem::script("/assets/site.js")
                        .classic()
                        .integrity(SITE_JS_SRI)
                        .crossorigin(CrossOrigin::Anonymous)
                        .at_body_end(),
                )
                .after_components(),
            )
            .head_decorator(|_cx: &HeadContext<'_>, head: &mut HeadItems| {
                // The chart's module goes to the end of the body too.
                if let Some(chart) = head.get_mut("/assets/chart.js") {
                    chart.set_body_end(true);
                }
            })
    })
    .await;
    tab.wait_for("window.sites !== undefined").await;
    let all = [
        "name theme-color",
        "icon /assets/icon.svg",
        "/assets/site.css",
        "/assets/chart.css",
        "/assets/chart.js",
        "/assets/site.js",
    ];
    assert_eq!(items(&tab).await, all);
    assert_eq!(
        tab.eval::<Vec<String>>(
            "Array.from(document.body.querySelectorAll('[data-bails-head]'), (item) => item.dataset.bailsHead)"
        )
        .await,
        ["/assets/chart.js", "/assets/site.js"]
    );
    assert_eq!(
        tab.eval::<String>("getComputedStyle(document.body).marginLeft").await,
        "17px"
    );
    assert_eq!(
        tab.eval::<u32>("window.sites").await,
        1,
        "the script ran: its hash is its content's"
    );

    tab.click(&bails_browser_tests::by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    let mut shown = all.to_vec();
    shown.splice(4..4, ["/assets/map.css", "/assets/map.js"]);
    assert_eq!(
        items(&tab).await,
        shown,
        "the application's items once, the map's added"
    );
    assert_eq!(tab.eval::<u32>("window.sites").await, 1);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_import_map_works_and_an_answer_adds_data_under_nonces_and_trusted_types() {
    const NONCE_ALONE: [&str; 0] = [];
    let policy = Csp::strict().set(Directive::ScriptSrc, NONCE_ALONE).trusted_types();
    let (_server, browser, tab) = open_app(policy, |builder| {
        builder
            .head(HeadItem::script("/assets/bare.js"))
            .head(HeadItem::import_map(&ImportMap::new().import("lib", "/assets/lib.js")))
            .head_decorator(|cx: &HeadContext<'_>, head: &mut HeadItems| {
                if cx.is_ajax() {
                    let data = json!({ "name": "</script><script>window.broken = 1</script>" });
                    head.push(HeadItem::json("application/ld+json", "map", &data).unwrap());
                    let rules =
                        SpeculationRules::new().prefetch(SpeculationRule::links(LinkCondition::href("/none/*")));
                    head.push(HeadItem::speculation_rules("map", &rules));
                }
            })
    })
    .await;
    tab.wait_for("window.lib === 'lib'").await;

    tab.click(&bails_browser_tests::by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    assert_eq!(
        tab.eval::<serde_json::Value>(
            "JSON.parse(document.querySelector('script[type=\"application/ld+json\"]').textContent)"
        )
        .await,
        json!({ "name": "</script><script>window.broken = 1</script>" })
    );
    assert!(
        tab.eval::<bool>(
            "document.querySelector('script[type=speculationrules]') !== null && window.broken === undefined"
        )
        .await
    );
    browser.close().await;
}

/// Asks for the page's theme and its `theme-color`, which showing the map changes.
struct Themed<C>(C);

impl<C: Component<Board>> Component<Board> for Themed<C> {
    fn render(&self, markup: &Markup, board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        self.0.render(markup, board, cx)
    }

    fn head(&self, board: &Board, head: &mut Head<'_>) -> Result<()> {
        let (color, file) = match board.map {
            true => ("#000000", "map-dark.css"),
            false => ("#ffffff", "light.css"),
        };
        let url = head.url_of_resource::<Asset>(&File { file: file.into() })?;
        head.add(HeadItem::meta("theme-color", color))
            .add(HeadItem::style(url).named("theme"));
        self.0.head(board, head)
    }
}

/// The board with a theme.
struct ThemedPage;

impl Page for ThemedPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(HeadView {
            first: Themed(Drawn("chart")).handle(FIRST),
            second: Drawn("chart"),
            show: Link::new(|board: &mut Board, cx| {
                board.map = true;
                cx.add(&FIRST);
            })
            .with_markup_id(),
            map: Drawn("map").visible_when(|_: &Board| false).with_placeholder(),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_answer_changes_a_meta_and_swaps_the_theme_without_a_moment_without_style() {
    const NONCE_ALONE: [&str; 0] = [];
    let policy = Csp::strict().set(Directive::StyleSrc, NONCE_ALONE);
    let (server, browser, _) = open_app(policy, |builder| builder.mount::<ThemedPage>("/themed")).await;
    let tab = browser.open(&server.url("/themed")).await;
    tab.wait_for("window.Bails !== undefined && window.charts !== undefined")
        .await;
    const PADDING: &str = "getComputedStyle(document.body).paddingLeft";
    assert_eq!(tab.eval::<String>(PADDING).await, "11px");
    // Every padding the page has while the sheet, which comes late, loads.
    tab.eval::<bool>(
        "(() => { window.paddings = new Set(); \
         const look = () => { window.paddings.add(getComputedStyle(document.body).paddingLeft); \
         requestAnimationFrame(look); }; look(); return true; })()",
    )
    .await;

    tab.click(&bails_browser_tests::by_id("bails-show")).await;

    tab.wait_for(
        "window.paddings.has('22px') && document.querySelectorAll('[data-bails-head=\"style theme\"]').length === 1",
    )
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>("Array.from(window.paddings)").await,
        ["11px", "22px"]
    );
    assert_eq!(
        items(&tab).await,
        [
            "name theme-color",
            "style theme",
            "/assets/chart.css",
            "/assets/chart.js"
        ]
    );
    assert_eq!(
        tab.eval::<String>("document.querySelector('meta[name=theme-color]').content")
            .await,
        "#000000"
    );
    browser.close().await;
}

/// Cuts off the answers to the first `times` requests for each script of the components.
fn losing(router: Router, times: u32) -> Router {
    let asked = Arc::new(Mutex::new(HashMap::<String, u32>::new()));
    router.layer(from_fn(move |request: Request, next: Next| {
        let asked = asked.clone();
        async move {
            let path = request.uri().path().to_owned();
            let response = next.run(request).await;
            if !path.starts_with("/assets/") || !path.ends_with(".js") {
                return response;
            }
            let lost = {
                let mut asked = asked.lock().unwrap();
                let count = asked.entry(path).or_default();
                *count += 1;
                *count <= times
            };
            if !lost {
                return response;
            }
            let (mut parts, _) = response.into_parts();
            parts.headers.remove("content-length");
            let cut = stream::once(async { Err::<Bytes, _>(io::Error::other("the network changed")) });
            Response::from_parts(parts, Body::from_stream(cut))
        }
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_scripts_the_network_lost_are_loaded_again_before_the_calls_run() {
    const NONCE_ALONE: [&str; 0] = [];
    let policy = Csp::strict().set(Directive::ScriptSrc, NONCE_ALONE).trusted_types();
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Asset>("/assets/{file}")
        .mode(Mode::Production)
        .security_headers(SecurityHeaders::default().csp(policy))
        .build();
    let server = Server::start(losing(Router::new().bails(app), 2)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/board")).await;

    tab.wait_for("window.charts !== undefined").await;
    tab.run("window.stayed = true;").await;
    tab.click(&bails_browser_tests::by_id("bails-show")).await;

    tab.wait_for("window.drawn !== undefined").await;
    assert_eq!(
        tab.eval::<serde_json::Value>("window.drawn").await,
        json!({ "id": "bails-map", "width": "321px", "charts": 1 })
    );
    assert!(tab.eval::<bool>("window.stayed === true").await, "the page stayed");
    for script in ["/assets/chart.js", "/assets/map.js"] {
        let asked = server
            .exchanges()
            .iter()
            .filter(|request| request.is_for(script))
            .count();
        assert_eq!(asked, 3, "{script}: lost twice, then loaded");
    }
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
