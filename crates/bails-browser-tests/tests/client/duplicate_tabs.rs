//! A page opened in a second tab goes elsewhere (#180), in a browser: a duplicated tab, here a window opened without
//! `noopener`, which gets a copy of its opener's `sessionStorage` as a duplicated tab does, and a page's `?s=` URL
//! opened in a new tab, go to the home page before they send any event, or to a fresh visit of the page, or stay, as the
//! application chose; a reload and the back button stay, and so does a `?s=` URL whose tab closed, and a page started
//! again in its tab after its state expired.

use axum::Router;
use bails::{
    App, Component, ComponentExt, DuplicateTabs, ExpiredPages, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

use crate::board::{Forgetful, moment};

#[template("duplicate_tabs.html")]
struct CounterView;

#[derive(Default, Serialize, Deserialize)]
struct Count {
    count: u32,
}

fn counter() -> Box<dyn Component<Count>> {
    Box::new(CounterView {
        count: Label::new(|count: &Count| count.count).with_markup_id(),
        increment: Link::new(|count: &mut Count, cx| {
            count.count += 1;
            cx.add("count");
        })
        .with_markup_id(),
    })
}

/// A counter, which a test duplicates.
struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_count: &Count) -> Box<dyn Component<Count>> {
        counter()
    }
}

/// The home page, at `/`.
struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_count: &Count) -> Box<dyn Component<Count>> {
        counter()
    }
}

/// The counter and the home page in a browser.
struct TabsTest {
    server: Server,
    browser: Browser,
    tab: Tab,
    store: Forgetful,
}

impl TabsTest {
    /// Serves the pages, where a second tab goes as `tabs` says, and opens the counter, clicked once, so its address is
    /// its version's, `/counter?s=…`.
    async fn open(tabs: DuplicateTabs) -> Self {
        let store = Forgetful::default();
        let app = App::builder()
            .mount::<HomePage>("/")
            .mount::<CounterPage>("/counter")
            .duplicate_tabs(tabs)
            .expired_pages(ExpiredPages::Recreate { notice: false })
            .store(store.clone())
            .mode(Mode::Production)
            .build();
        let server = Server::start(Router::new().bails(app)).await;
        let browser = Browser::launch().await;
        let tab = browser.open(&server.url("/counter")).await;
        tab.wait_for("window.Bails !== undefined").await;
        tab.click("#bails-increment").await;
        tab.wait_for("location.search.startsWith('?s=') && document.getElementById('bails-count').textContent === '1'")
            .await;
        Self {
            server,
            browser,
            tab,
            store,
        }
    }

    /// The counter's address, its version's.
    async fn address(&self) -> String {
        self.tab.eval("location.pathname + location.search").await
    }

    /// The Ajax events the server got so far.
    fn events(&self) -> usize {
        self.server.ajax().len()
    }

    async fn close(self) {
        self.browser.close().await;
    }
}

/// Waits until `tab` shows the page at `path`, loaded, with no `?s=`: a fresh visit.
async fn shows_fresh(tab: &Tab, path: &str) {
    tab.wait_for(&format!(
        "location.pathname === '{path}' && location.search === '' && document.readyState === 'complete' && \
         window.Bails !== undefined"
    ))
    .await;
}

/// Checks that `tab` still shows `address`, a while after the other tabs had their chance to answer, and that its
/// clicks still go: it is the tab's own. It comes to the front.
async fn stays(tab: &Tab, address: &str, count: u32) {
    moment().await;
    // A tab behind another draws no frames, so it takes no clicks.
    tab.page().bring_to_front().await.expect("the tab comes to the front");
    let shown: String = tab.eval("location.pathname + location.search").await;
    assert_eq!(shown, address);
    tab.click("#bails-increment").await;
    tab.wait_for(&format!(
        "document.getElementById('bails-count').textContent === '{}'",
        count + 1
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_duplicated_tab_goes_to_the_home_page_before_it_sends_any_event() {
    let test = TabsTest::open(DuplicateTabs::Home).await;
    let address = test.address().await;
    let events = test.events();

    let copy = test.browser.opened_by(&test.tab, "window.open(location.href)").await;

    shows_fresh(&copy, "/").await;
    assert_eq!(test.events(), events, "the duplicate sent no event");
    assert!(
        !test
            .server
            .exchanges()
            .iter()
            .any(|exchange| exchange.method == "GET" && exchange.uri.contains("e=")),
        "nor followed a link's event"
    );
    // The copy took an id of its own, and the original keeps its page.
    let ids: (String, String) = (
        test.tab
            .eval("JSON.parse(sessionStorage.getItem('bails-tab')).id")
            .await,
        copy.eval("JSON.parse(sessionStorage.getItem('bails-tab')).id").await,
    );
    assert_ne!(ids.0, ids.1);
    stays(&test.tab, &address, 1).await;
    // The home page in the copy is its own.
    copy.page().bring_to_front().await.expect("the tab comes to the front");
    copy.click("#bails-increment").await;
    copy.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_s_address_opened_in_a_new_tab_goes_to_the_home_page() {
    let test = TabsTest::open(DuplicateTabs::Home).await;
    let address = test.address().await;
    let events = test.events();
    let other = test.browser.open(&test.server.url(&address)).await;

    shows_fresh(&other, "/").await;
    assert_eq!(test.events(), events);
    stays(&test.tab, &address, 1).await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_reload_and_the_back_button_keep_the_page() {
    let test = TabsTest::open(DuplicateTabs::Home).await;
    let address = test.address().await;

    test.tab.run("location.reload()").await;
    test.tab
        .wait_for("document.readyState === 'complete' && window.Bails !== undefined")
        .await;
    stays(&test.tab, &address, 1).await;

    let address = test.address().await;
    test.tab.run("location.assign('/')").await;
    shows_fresh(&test.tab, "/").await;
    test.tab.run("history.back()").await;
    test.tab
        .wait_for(&format!(
            "location.pathname + location.search === {} && document.readyState === 'complete' && \
             window.Bails !== undefined",
            serde_json::to_string(&address).unwrap()
        ))
        .await;
    stays(&test.tab, &address, 2).await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_s_address_whose_tab_closed_and_a_page_started_again_stay() {
    let test = TabsTest::open(DuplicateTabs::Home).await;
    let address = test.address().await;

    // Started again in its tab after its state expired: a new instance, at the address of the version that was.
    test.store.forget();
    test.tab.run("location.reload()").await;
    test.tab
        .wait_for("document.getElementById('bails-count').textContent === '0' && window.Bails !== undefined")
        .await;
    stays(&test.tab, &address, 0).await;

    let address = test.address().await;
    test.tab.page().clone().close().await.expect("the tab closes");
    let other = test.browser.open(&test.server.url(&address)).await;
    other.wait_for("window.Bails !== undefined").await;
    stays(&other, &address, 1).await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn recreate_sends_a_duplicated_tab_to_a_fresh_visit_of_the_page() {
    let test = TabsTest::open(DuplicateTabs::Recreate).await;
    let address = test.address().await;

    let copy = test.browser.opened_by(&test.tab, "window.open(location.href)").await;

    shows_fresh(&copy, "/counter").await;
    let count: String = copy.eval("document.getElementById('bails-count').textContent").await;
    assert_eq!(count, "0", "a new instance");
    stays(&test.tab, &address, 1).await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn fork_gives_a_duplicated_tab_a_copy_that_goes_its_own_way() {
    let test = TabsTest::open(DuplicateTabs::Fork).await;
    let address = test.address().await;

    let copy = test.browser.opened_by(&test.tab, "window.open(location.href)").await;

    copy.wait_for(&format!(
        "location.pathname === '/counter' && location.search.startsWith('?s=') && \
         location.pathname + location.search !== {} && document.readyState === 'complete' && \
         window.Bails !== undefined",
        serde_json::to_string(&address).unwrap()
    ))
    .await;
    let count: String = copy.eval("document.getElementById('bails-count').textContent").await;
    assert_eq!(count, "1", "what the first tab showed");
    let copied: String = copy.eval("location.pathname + location.search").await;
    stays(&copy, &copied, 1).await;
    copy.click("#bails-increment").await;
    copy.wait_for("document.getElementById('bails-count').textContent === '3'")
        .await;
    // The first tab's page did not move with it.
    stays(&test.tab, &address, 1).await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn allow_keeps_a_duplicated_tab_on_the_page() {
    let test = TabsTest::open(DuplicateTabs::Allow).await;
    let address = test.address().await;

    let copy = test.browser.opened_by(&test.tab, "window.open(location.href)").await;
    copy.wait_for("document.readyState === 'complete' && window.Bails !== undefined")
        .await;

    stays(&copy, &address, 1).await;
    test.close().await;
}
