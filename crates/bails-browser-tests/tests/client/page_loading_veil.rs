//! The veil over a page while it loads (#420) in a browser.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use antilia_widgets::{PageLoadingVeil, WidgetsExt};
use axum::Router;
use axum::http::header;
use axum::routing::get;
use bails::{
    App, Component, ComponentExt, Container, Handle, HeadItem, Label, Mode, Page, PageContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

const COUNT: Handle = Handle::new();

#[template("page_loading_veil.html")]
struct VeiledView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

struct VeiledPage;

impl Page for VeiledPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_counter: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(VeiledView {
            veil: PageLoadingVeil,
            count: Label::new(|counter: &Counter| counter.count.to_string()).handle(COUNT),
            add: Container::empty().on("click", |counter: &mut Counter, cx| {
                counter.count += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

/// While `late` holds, `/late.js` waits for a permit.
#[derive(Clone)]
struct Gate {
    late: Arc<AtomicBool>,
    permits: Arc<Semaphore>,
}

async fn serve() -> (Server, Gate) {
    let gate = Gate {
        late: Arc::new(AtomicBool::new(false)),
        permits: Arc::new(Semaphore::new(0)),
    };
    let app = App::builder()
        .mount::<VeiledPage>("/veiled")
        .widgets()
        .head(HeadItem::script("/late.js"))
        .mode(Mode::Development)
        .build();
    let held = gate.clone();
    let late = get(move || {
        let held = held.clone();
        async move {
            if held.late.load(Ordering::SeqCst) {
                held.permits.acquire().await.expect("the gate stays open").forget();
            }
            (
                [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                "window.late = true;",
            )
        }
    });
    let server = Server::start(Router::new().route("/late.js", late).bails(app)).await;
    (server, gate)
}

fn veil(property: &str) -> String {
    format!("getComputedStyle(document.documentElement, '::before').{property}")
}

const VEILED: &str = "document.documentElement.classList.contains('antilia-page-loading')";

async fn started(tab: &Tab) {
    tab.wait_for(&format!(
        "window.Bails !== undefined && window.late === true && document.readyState === 'complete' && !{VEILED}"
    ))
    .await;
}

/// Reloads the page with `/late.js` held, until the page is parsed and veiled.
async fn reload_late(tab: &Tab, gate: &Gate) {
    gate.late.store(true, Ordering::SeqCst);
    tab.run("window.loaded = true; location.reload()").await;
    tab.wait_for(&format!(
        "window.loaded === undefined && document.getElementById('bails-count') !== null && {VEILED} \
         && window.late === undefined"
    ))
    .await;
}

async fn count(tab: &Tab) -> String {
    tab.text("#bails-count").await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_veil_takes_the_clicks_until_the_modules_started_and_then_lets_them_through() {
    let (server, gate) = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/veiled")).await;
    started(&tab).await;
    assert_eq!(tab.eval::<String>(&veil("content")).await, "none");
    tab.click("button").await;
    tab.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;

    reload_late(&tab, &gate).await;
    assert_eq!(count(&tab).await, "1", "the page kept its state");
    assert_eq!(tab.eval::<String>(&veil("position")).await, "fixed");
    assert_eq!(tab.eval::<String>(&veil("cursor")).await, "wait");
    // after a moment, the page whitens and the spinner turns
    tab.wait_for(&format!("{} === 'rgba(255, 255, 255, 0.5)'", veil("backgroundColor")))
        .await;
    tab.wait_for("getComputedStyle(document.documentElement, '::after').opacity === '1'")
        .await;
    tab.run(
        "window.clicked = []; document.addEventListener('click', (event) => window.clicked.push(event.target.tagName), \
         true)",
    )
    .await;
    tab.click("button").await;
    tab.wait_for("window.clicked.length === 1").await;
    assert_eq!(
        tab.eval::<String>("window.clicked[0]").await,
        "HTML",
        "the veil took the click"
    );

    gate.permits.add_permits(1);
    started(&tab).await;
    assert_eq!(tab.eval::<String>(&veil("content")).await, "none");
    assert_eq!(count(&tab).await, "1", "the click the veil took reached no component");
    tab.click("button").await;
    tab.wait_for("document.getElementById('bails-count').textContent === '2'")
        .await;
    assert_eq!(tab.eval::<String>("window.clicked[1]").await, "BUTTON");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_veil_lifts_itself_after_its_time() {
    let (server, gate) = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/veiled")).await;
    started(&tab).await;
    reload_late(&tab, &gate).await;
    assert_eq!(tab.eval::<String>(&veil("visibility")).await, "visible");
    // the page's own time, shorter than the ten seconds
    tab.run("document.documentElement.style.setProperty('--antilia-page-loading-timeout', '0s')")
        .await;
    tab.wait_for(&format!("{} === 'hidden'", veil("visibility"))).await;
    tab.wait_for("getComputedStyle(document.documentElement, '::after').visibility === 'hidden'")
        .await;
    assert!(tab.eval::<bool>(VEILED).await, "the module is still awaited");
    gate.permits.add_permits(1);
    started(&tab).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_browser_without_script_never_sees_the_veil() {
    let (server, _gate) = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/veiled")).await;
    tab.wait_for("document.readyState === 'complete'").await;
    assert!(tab.eval::<bool>(VEILED).await, "the server veils the page");
    assert_eq!(tab.eval::<String>(&veil("content")).await, "none");
    assert_eq!(
        tab.eval::<String>("getComputedStyle(document.documentElement, '::after').content")
            .await,
        "none"
    );
    browser.close().await;
}
