//! A page whose state token holds the state itself leaves it out of its links (#999): the client adds it to a link the
//! browser is about to open, and when the client does not load, the first click brings links that hold it.

use axum::Router;
use bails::{
    App, Component, ComponentExt, Label, LazyPanel, Link, Mode, Page, PageContext, Result, SealedStore, SealingKey,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::{open, text_of, without_client};

#[template("long_state.html")]
struct LongView;

#[derive(Serialize, Deserialize)]
struct Long {
    count: u32,
    text: String,
}

struct LongPage;

impl Page for LongPage {
    type Params = ();
    type State = Long;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Long> {
        Ok(Long {
            count: 0,
            text: "state".repeat(100),
        })
    }

    fn build(_long: &Long) -> Box<dyn Component<Long>> {
        Box::new(LongView {
            count: Label::new(|long: &Long| long.count).with_markup_id(),
            more: Link::new(|long: &mut Long, cx| {
                long.count += 1;
                cx.add("count");
            }),
            other: Link::new(|long: &mut Long, _cx| long.count += 10),
            lazy: LazyPanel::new(Label::new(|long: &Long| format!("Loaded {}", long.count))),
        })
    }
}

fn router() -> Router {
    let app = App::builder()
        .mount::<LongPage>("/")
        .store(SealedStore::signed(vec![SealingKey::generate(1)]))
        .mode(Mode::Development)
        .build();
    Router::new().bails(app)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_client_moves_the_address_on_and_gives_a_link_its_state() {
    let server = Server::start(router()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;

    // The lazy panel's URL has no state: the client loads it with the page's (#1014).
    tab.wait_for(&format!("{} === 'Loaded 0'", text_of("lazy"))).await;
    tab.click(&by_path("more")).await;
    tab.wait_for(&format!(
        "{} === '1' && location.search.startsWith('?s=')",
        text_of("count")
    ))
    .await;
    assert!(
        tab.eval::<bool>("!location.search.includes('~') && !byPath('other').getAttribute('href').includes('s=')")
            .await
    );

    // A link opened without the client's click, as in a new tab, brings the state.
    tab.run("byPath('other').focus(); location.href = byPath('other').href")
        .await;
    tab.wait_for(&format!(
        "document.readyState === 'complete' && {} === '11'",
        text_of("count")
    ))
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn when_the_client_does_not_load_the_first_click_brings_links_that_work() {
    let server = Server::start(without_client(router())).await;
    let (browser, tab) = open(&server, "/").await;

    for count in ["0", "1", "2"] {
        tab.click(&by_path("more")).await;
        tab.wait_for(&format!(
            "document.readyState === 'complete' && location.search.includes('bails-links=1') && {} === '{count}'",
            text_of("count")
        ))
        .await;
    }
    browser.close().await;
}
