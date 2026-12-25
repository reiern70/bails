//! A link of a page writes its event's URL once, in its `href` (#140): in a real browser, under the page's Content
//! Security Policy, the client posts its click by Ajax to the event's URL the `href` holds, the page's own query
//! parameters kept byte for byte, and with the version of the answer before it, as for any other event.

use axum::Router;
use bails::{App, Component, ComponentExt, Handle, Label, Link, ListView, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use http::{Method, StatusCode};
use serde::{Deserialize, Serialize};

const CLICKS_HANDLE: Handle = Handle::new();

#[template("links.html")]
struct LinksView;

#[derive(Default, Serialize, Deserialize)]
struct Clicks {
    count: usize,
}

struct LinksPage;

impl Page for LinksPage {
    type Params = ();
    type State = Clicks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks::default())
    }

    fn build(_clicks: &Clicks) -> Box<dyn Component<Clicks>> {
        Box::new(LinksView {
            clicks: Label::new(|clicks: &Clicks| clicks.count).handle(CLICKS_HANDLE),
            rows: ListView::new(
                |_clicks: &Clicks| vec![1_usize, 2, 3],
                |by: usize| links_view::Rows {
                    add: Link::new(move |clicks: &mut Clicks, cx| {
                        clicks.count += by;
                        cx.add(&CLICKS_HANDLE);
                    }),
                },
            ),
        })
    }
}

/// The text of the page's count.
const CLICKS: &str = "document.querySelector('p span').textContent";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_links_click_goes_by_ajax_to_the_event_its_href_holds() {
    let app = App::builder()
        .mount::<LinksPage>("/links")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    // The page's own parameters, with characters a URL escapes and a `~`, stay as the request has them.
    let tab = browser.open(&server.url("/links?q=a%26b~c&utm=x%20y")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.run("window.loaded = 'once'").await;

    let attribute: Vec<Option<String>> = tab
        .eval("Array.from(document.querySelectorAll('li a'), (a) => a.getAttribute('data-bails-on-click'))")
        .await;
    assert_eq!(
        attribute,
        vec![Some(String::new()); 3],
        "the links write their URL once"
    );

    tab.click("li:nth-child(2) a").await;
    tab.wait_for(&format!("{CLICKS} === '2'")).await;
    // The answers as the server recorded them, which may be a moment after the browser read them.
    let first = server.wait_for_answers(1).await;
    tab.click("li:nth-child(3) a").await;
    tab.wait_for(&format!("{CLICKS} === '5'")).await;
    let both = server.wait_for_answers(2).await;

    for (exchange, row) in both.iter().zip([2, 3]) {
        assert_eq!(exchange.method, Method::POST);
        assert_eq!(
            exchange.uri,
            format!("/links?q=a%26b~c&utm=x%20y&e=rows:{row}:add.click")
        );
        assert_eq!(exchange.status, Some(StatusCode::OK));
    }
    assert_eq!(
        both[1].field("bails-state"),
        first[0].answered("state"),
        "the second click goes with the version the first answer gave"
    );
    assert_eq!(
        tab.eval::<String>("window.loaded").await,
        "once",
        "the browser never loaded the page again"
    );
    browser.close().await;
}
