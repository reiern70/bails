//! Lazy panels (#771) in a browser: two panels load at once, beside the queue of events, with a spinner and a veil
//! meanwhile; one that fails shows its failure and a button that tries again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Router;
use bails::{
    App, Component, ComponentExt, Container, Error, ErrorKind, Handle, Label, LazyPanel, Markup, Mode, Page,
    PageContext, RenderContext, Result, Spinner, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const HEARD: Handle = Handle::new();

#[template("lazy.html")]
struct LazyView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

/// Whether the flaky panel failed its first load.
static FAILED: AtomicBool = AtomicBool::new(false);

/// A content whose first load fails.
struct Flaky;

impl Component<Counter> for Flaky {
    fn render(&self, markup: &Markup, _counter: &Counter, cx: &mut RenderContext<'_>) -> Result<()> {
        if !FAILED.swap(true, Ordering::SeqCst) {
            return Err(Error::new(ErrorKind::Internal, "the flaky panel fails"));
        }
        cx.open_tag(markup);
        cx.out().text("Flaky loaded");
        cx.close_tag(markup);
        Ok(())
    }
}

struct LazyPage;

impl Page for LazyPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_counter: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(LazyView {
            count: Label::new(|counter: &Counter| counter.count).handle(COUNT),
            increment: Container::empty()
                .with_markup_id()
                .on("click", |counter: &mut Counter, cx| {
                    counter.count += 1;
                    cx.add(&COUNT);
                }),
            first: LazyPanel::new(Label::new(|counter: &Counter| format!("First {}", counter.count))),
            second: LazyPanel::new(Label::new(|counter: &Counter| format!("Second {}", counter.count)))
                .spinner(Spinner::Dots)
                .loading_text("Loading the second…"),
            flaky: LazyPanel::new(Flaky)
                .spinner(Spinner::Bar)
                .failure_text("No luck.")
                .retry_text("Again"),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder().mount::<LazyPage>("/lazy").mode(Mode::Production).build();
    let server = Server::start(Router::new().bails(app)).await;
    server.hold();
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/lazy")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

fn is_load(uri: &str) -> bool {
    uri.contains(".bails-lazy")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_panels_load_at_once_beside_the_events_with_a_spinner_and_a_veil() {
    let (server, browser, tab) = open().await;

    // All three loads are on their way together, none waiting for another.
    let loads = server.wait_for_ajax(3).await;
    assert!(loads.iter().all(|load| load.method == "GET" && is_load(&load.uri)));
    for id in ["bails-first", "bails-second"] {
        let busy: bool = tab
            .eval(&format!(
                "(() => {{ const panel = document.getElementById('{id}'); \
                 const veil = panel.querySelector('.bails-lazy-veil'); \
                 return panel.getAttribute('aria-busy') === 'true' && veil !== null \
                 && getComputedStyle(veil).position === 'absolute' && veil.offsetWidth > 0 \
                 && panel.querySelector('[role=status]') !== null \
                 && panel.querySelector('.bails-lazy-spinner').getAnimations({{ subtree: true }}).length > 0; }})()"
            ))
            .await;
        assert!(busy, "{id} shows its veil and its turning spinner while it loads");
    }
    assert_eq!(
        tab.eval::<u32>("document.querySelectorAll('#bails-second .bails-lazy-spinner > span').length")
            .await,
        3,
        "the dots"
    );

    // An event goes while the loads wait: they hold no queue.
    tab.click("#bails-increment").await;
    let all = server.wait_for_ajax(4).await;
    assert_eq!(all[3].event().as_deref(), Some("increment.click"));

    server.open();
    tab.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;
    tab.wait_for("/^First [01]$/.test(document.getElementById('bails-first').textContent)")
        .await;
    tab.wait_for("/^Second [01]$/.test(document.getElementById('bails-second').textContent)")
        .await;
    let settled: bool = tab
        .eval(
            "['bails-first', 'bails-second'].every((id) => { const panel = document.getElementById(id); \
             return !panel.hasAttribute('aria-busy') && !panel.hasAttribute('data-bails-lazy') \
             && panel.querySelector('.bails-lazy-veil') === null && panel.getAttribute('style') === null; })",
        )
        .await;
    assert!(settled, "the content took the placeholders' place");
    // No load made a version: the page's events go on from the event's.
    tab.click("#bails-increment").await;
    tab.wait_for("document.getElementById('bails-count').textContent === '2'")
        .await;
    assert!(browser.take_violations().is_empty(), "no inline style or script");

    // The flaky panel failed once, and loads when tried again.
    tab.wait_for("document.querySelector('#bails-flaky [role=alert]')?.textContent === 'No luck.'")
        .await;
    assert_eq!(
        tab.eval::<String>("document.getElementById('bails-flaky').getAttribute('aria-busy')")
            .await,
        "false"
    );
    tab.click("#bails-flaky .bails-lazy-retry").await;
    tab.wait_for("document.getElementById('bails-flaky').textContent === 'Flaky loaded'")
        .await;
    assert!(
        server
            .exchanges()
            .iter()
            .filter(|exchange| is_load(&exchange.uri))
            .all(|exchange| exchange.method == "GET"),
    );
    browser.close().await;
}

#[template("lazy_ready.html")]
struct ReadyView;

/// Whether the content of the waiting panels is ready.
static READY: AtomicBool = AtomicBool::new(false);

struct ReadyPage;

impl Page for ReadyPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_counter: &Counter) -> Box<dyn Component<Counter>> {
        let ready = |_: &Counter, _: &PageContext<'_>| READY.load(Ordering::SeqCst);
        Box::new(ReadyView {
            heard: Label::new(|counter: &Counter| counter.count).handle(HEARD),
            first: LazyPanel::new(Label::new(|_: &Counter| "First"))
                .ready_when(ready)
                .ask_every(Duration::from_millis(200))
                .on_content_loaded(|counter: &mut Counter, cx| {
                    counter.count += 1;
                    cx.add(&HEARD);
                }),
            second: LazyPanel::new(Label::new(|_: &Counter| "Second"))
                .ready_when(ready)
                .ask_every(Duration::from_secs(60)),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_panels_whose_content_is_not_ready_ask_together_until_it_is() {
    let app = App::builder()
        .mount::<ReadyPage>("/ready")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/ready")).await;

    let asked = server.wait_for_ajax(3).await;
    for exchange in &asked {
        assert_eq!(exchange.method, "GET");
        assert!(
            exchange.uri.contains("r=first.bails-lazy-ready") || exchange.uri.contains("r=second.bails-lazy-ready"),
            "{}",
            exchange.uri
        );
        assert!(exchange.uri.contains("&bails-lazy="), "both in one: {}", exchange.uri);
    }
    let waiting: bool = tab
        .eval("document.querySelectorAll('.bails-lazy[aria-busy=true] > .bails-lazy-veil').length === 2")
        .await;
    assert!(waiting, "the placeholders stay");

    READY.store(true, Ordering::SeqCst);
    tab.wait_for("document.getElementById('bails-first').textContent === 'First'")
        .await;
    tab.wait_for("document.getElementById('bails-second').textContent === 'Second'")
        .await;
    tab.wait_for("document.getElementById('bails-heard').textContent === '1'")
        .await;
    let count = server.exchanges().len();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(server.exchanges().len(), count, "nothing asks any more");
    assert!(browser.take_violations().is_empty(), "no inline style or script");
    browser.close().await;
}
