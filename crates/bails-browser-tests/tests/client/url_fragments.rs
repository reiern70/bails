//! Redirects to a place within a page in a browser (#1385): by Ajax, also when only the fragment differs from the page
//! shown, the page is loaded and shown at the place.

use std::sync::atomic::{AtomicU32, Ordering};

use axum::Router;
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, PageLink, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};

/// How often the page was made, for the one test of this module.
static VISITS: AtomicU32 = AtomicU32::new(0);

#[template("url_fragments.html")]
struct OrderView;

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(VISITS.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn build(_visit: &u32) -> Box<dyn Component<u32>> {
        let count = Handle::new();
        Box::new(OrderView {
            pay: Link::new(|_: &mut u32, cx| cx.redirect_to_fragment::<OrderPage>((), "payment").unwrap())
                .with_markup_id(),
            jump: PageLink::to_component(count).with_markup_id(),
            // Higher at each visit, so the place moves.
            space: Container::empty().set_attribute("height", |visit: &u32| 2000 * visit),
            count: Label::new(|visit: &u32| *visit).handle(count),
            after: Container::empty().set_attribute("height", |_: &u32| 3000),
        })
    }
}

/// Waits for the page of the visit `visit`, with `id` at the top of the window.
async fn at(tab: &Tab, visit: u32, id: &str) {
    tab.wait_for(&format!(
        "document.getElementById('bails-count')?.textContent === '{visit}' && document.readyState === 'complete' \
         && window.Bails !== undefined && location.hash === '#{id}' \
         && Math.abs(document.getElementById('{id}').getBoundingClientRect().top) < 20"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_redirect_to_a_fragment_loads_the_page_and_shows_the_place() {
    let app = App::builder()
        .mount::<OrderPage>("/order")
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/order")).await;
    tab.wait_for("document.readyState === 'complete' && window.Bails !== undefined")
        .await;

    // A place within the page needs no request.
    tab.click(&by_path("jump")).await;
    at(&tab, 1, "bails-count").await;

    // Only the fragment differs from the page shown, then nothing does.
    for visit in [2, 3] {
        tab.click(&by_path("pay")).await;
        at(&tab, visit, "payment").await;
    }

    // Back to the version left, not to a page made anew.
    tab.run("history.back()").await;
    tab.wait_for(
        "document.getElementById('bails-count')?.textContent === '2' && location.search.startsWith('?s=') \
         && document.readyState === 'complete'",
    )
    .await;
    browser.close().await;
}
