//! The page a provider chose for its URL (#1811), in a browser: it shows at the provider's URL, its Ajax events go to
//! its own, which the address bar takes with the first new version, and the back button and a reload ask the provider.

use axum::Router;
use bails::{
    App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, PageProvider, ProvidedPage, Result,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};

const COUNT: Handle = Handle::new();

#[template("duplicate_tabs.html")]
struct CounterView;

struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(0)
    }

    fn build(_count: &u32) -> Box<dyn Component<u32>> {
        Box::new(CounterView {
            count: Label::new(|count: &u32| *count).handle(COUNT),
            increment: Link::new(|count: &mut u32, cx| {
                *count += 1;
                cx.add(&COUNT);
            })
            .with_markup_id(),
        })
    }
}

struct Home;

impl PageProvider for Home {
    type Params = ();

    async fn page(_params: (), _cx: &PageContext<'_>) -> Result<ProvidedPage> {
        Ok(ProvidedPage::of::<CounterPage>(()))
    }
}

/// Waits until `tab` shows `count` at the address `path`, with a version of the page's state or without.
async fn shows(tab: &Tab, path: &str, version: bool, count: u32) {
    tab.wait_for(&format!(
        "window.Bails !== undefined && location.pathname === '{path}' && \
         location.search.startsWith('?s=') === {version} && \
         document.getElementById('bails-count').textContent === '{count}'"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_provided_page_takes_its_own_address_with_its_first_new_version() {
    let app = App::builder()
        .mount_provider::<Home>("/")
        .mount::<CounterPage>("/counter")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    shows(&tab, "/", false, 0).await;

    tab.click("#bails-increment").await;
    shows(&tab, "/counter", true, 1).await;
    tab.click("#bails-increment").await;
    shows(&tab, "/counter", true, 2).await;
    assert_eq!(server.ajax().len(), 2);

    // A reload shows the version, and the provider's address the page anew.
    let _: () = tab.eval("location.reload()").await;
    shows(&tab, "/counter", true, 2).await;
    let _: () = tab.eval("location.assign('/')").await;
    shows(&tab, "/", false, 0).await;
    tab.click("#bails-increment").await;
    shows(&tab, "/counter", true, 1).await;
    browser.close().await;
}
