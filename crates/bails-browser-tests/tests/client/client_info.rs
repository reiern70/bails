//! What the browser tells of itself (#186) in a browser: the page sends it once it loads, without the veil, by Ajax, or
//! over its socket once it opened, and an answer that renders the element again does not make it send again; and the calls an answer
//! makes before its updates, which see the page as it was.

use axum::Router;
use bails::push::TopicOf;
use bails::{App, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const ZONE: Handle = Handle::new();

const VISITS: TopicOf<()> = TopicOf::new("visits");

#[template("client_info.html")]
struct ClientInfoView;

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    zone: String,
    count: u32,
}

struct VisitPage;

impl Page for VisitPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit::default())
    }

    fn build(_visit: &Visit) -> Box<dyn bails::Component<Visit>> {
        Box::new(ClientInfoView {
            zone: Label::new(|visit: &Visit| visit.zone.clone())
                .on_client_info(|visit: &mut Visit, cx| {
                    let client = cx.client_info().unwrap_or_default();
                    visit.zone = format!(
                        "{} {}",
                        client.time_zone().unwrap_or("none"),
                        client.languages().join(",")
                    );
                    cx.add(&ZONE);
                })
                .handle(ZONE),
            // Subscribed to a topic, the page opens its socket, when the application takes them.
            count: Label::new(|visit: &Visit| visit.count)
                .on_topic(VISITS, |_: &mut Visit, _, ()| {})
                .handle(COUNT),
            save: Link::new(|visit: &mut Visit, cx| {
                visit.count += 1;
                cx.prepend_call("seen", vec![serde_json::json!("before")]);
                cx.call("seen", vec![serde_json::json!("after")]);
                cx.add(&COUNT);
                // Renders the element that asked again: it does not ask again.
                cx.add(&ZONE);
            })
            .with_markup_id(),
        })
    }
}

fn app(sockets: bool) -> App {
    let app = App::builder().mount::<VisitPage>("/visit").mode(Mode::Production);
    if sockets { app.websockets() } else { app }.build()
}

async fn open(sockets: bool) -> (Server, Browser, Tab) {
    let server = Server::start(Router::new().bails(app(sockets))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/visit")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.run(
        "window.seen = []; Bails.register('seen', (when) => \
         window.seen.push(`${when}: ${document.getElementById('bails-count').textContent}`))",
    )
    .await;
    (server, browser, tab)
}

/// The time zone and languages the browser tells.
async fn told(tab: &Tab) -> String {
    tab.eval("`${Intl.DateTimeFormat().resolvedOptions().timeZone} ${navigator.languages.slice(0, 8).join(',')}`")
        .await
}

fn asked(server: &Server) -> usize {
    server
        .exchanges()
        .iter()
        .filter(|exchange| exchange.uri.contains("client-info"))
        .count()
}

async fn check(sockets: bool) {
    let (server, browser, tab) = open(sockets).await;
    let expected = told(&tab).await;

    tab.wait_for(&format!(
        "document.getElementById('bails-zone').textContent === {}",
        serde_json::to_string(&expected).unwrap()
    ))
    .await;
    assert!(
        !tab.eval::<bool>("document.documentElement.classList.contains('bails-busy')")
            .await,
        "no veil"
    );

    if sockets {
        server.wait_for_sockets(1).await;
    }
    tab.click("#bails-save").await;
    tab.wait_for("window.seen.length === 2").await;
    assert_eq!(
        tab.eval::<Vec<String>>("window.seen").await,
        ["before: 0", "after: 1"],
        "the call of prepend sees the page before the update"
    );
    assert_eq!(tab.text(&by_id("bails-zone")).await, expected);

    if sockets {
        // The page asks as it loads, by Ajax while its socket opens, or over it; its click goes over it.
        assert!(asked(&server) <= 1, "{:#?}", server.ajax());
        assert!(
            server.ajax().iter().all(|exchange| !exchange.uri.contains("save")),
            "over the socket: {:#?}",
            server.ajax()
        );
    } else {
        assert_eq!(asked(&server), 1, "{:#?}", server.ajax());
    }
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_tells_the_server_about_the_browser_by_ajax_once() {
    check(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_tells_the_server_about_the_browser_over_its_socket() {
    check(true).await;
}
