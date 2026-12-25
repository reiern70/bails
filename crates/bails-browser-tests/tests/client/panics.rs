//! Panics (#156) in a browser: an event whose handler panics is answered with a `500`, by Ajax or over the page's
//! socket, which the client turns into `bails:error` and its message; the connection is not dropped, the socket stays
//! open, and the next event goes on from the state the page had.

use axum::Router;
use axum::http::StatusCode;
use bails::push::TopicOf;
use bails::{App, AppBuilder, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

const NEWS_HANDLE: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

#[template("panics.html")]
struct PanicsView;

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    count: u32,
}

struct PanicsPage;

impl Page for PanicsPage {
    type Params = ();
    type State = Tally;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Tally> {
        Ok(Tally::default())
    }

    fn build(_tally: &Tally) -> Box<dyn bails::Component<Tally>> {
        Box::new(PanicsView {
            // Subscribed, so the page connects: by socket when the application takes them.
            news: Container::new(panics_view::News {
                count: Label::new(|tally: &Tally| tally.count).with_markup_id(),
            })
            .subscribe_to(NEWS)
            .handle(NEWS_HANDLE),
            more: Link::new(|tally: &mut Tally, cx| {
                tally.count += 1;
                cx.add(&NEWS_HANDLE);
            })
            .with_markup_id(),
            boom: Link::new(|tally: &mut Tally, cx| {
                tally.count += 100;
                cx.add(&NEWS_HANDLE);
                panic!("the handler failed");
            })
            .with_markup_id(),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder().mount::<PanicsPage>("/panics").mode(Mode::Production)
}

/// Opens the page, whose script notes the statuses of `bails:error`.
async fn open(app: App) -> (Server, Browser, Tab) {
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/panics")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.run("window.failures = []; document.addEventListener('bails:error', (event) => window.failures.push(event.detail.status))")
        .await;
    (server, browser, tab)
}

/// Clicks the link that panics, and the one that does not once the message is gone.
async fn boom_then_more(tab: &Tab) {
    tab.click(&by_id("bails-boom")).await;
    tab.wait_for("document.querySelector('.bails-error[role=alert]') !== null")
        .await;
    assert_eq!(tab.eval::<Vec<u16>>("window.failures").await, [500]);
    assert_eq!(
        tab.text(&by_id("bails-news:count")).await,
        "0",
        "the page stays as it was"
    );
    tab.click(".bails-error").await;
    tab.wait_for("document.querySelector('.bails-error') === null").await;

    tab.click(&by_id("bails-more")).await;
    tab.wait_for("document.getElementById('bails-news:count').textContent === '1'")
        .await;
    assert_eq!(tab.eval::<Vec<u16>>("window.failures").await, [500], "no other failure");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_ajax_event_that_panics_fires_bails_error_and_the_next_goes_on_from_the_state_before() {
    let (server, browser, tab) = open(builder().build()).await;

    boom_then_more(&tab).await;

    let statuses: Vec<_> = server
        .wait_for_answers(2)
        .await
        .into_iter()
        .map(|exchange| exchange.status)
        .collect();
    assert_eq!(
        statuses,
        [Some(StatusCode::INTERNAL_SERVER_ERROR), Some(StatusCode::OK)],
        "answered, not dropped"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_event_that_panics_over_the_socket_fires_bails_error_and_the_socket_stays_open() {
    let (server, browser, tab) = open(builder().websockets().build()).await;
    server.wait_for_sockets(1).await;

    boom_then_more(&tab).await;

    assert!(
        server.ajax().is_empty(),
        "both events went over the socket: {:#?}",
        server.ajax()
    );
    assert_eq!(
        server.sockets().len(),
        1,
        "the socket stayed open: {:#?}",
        server.sockets()
    );
    browser.close().await;
}
