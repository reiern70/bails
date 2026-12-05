//! Server push (#13) in a browser: the page connects for what the server pushes, a push updates it and gives its
//! messages to the page's scripts, the topics it fires run the handlers of the components subscribed to them, by Ajax,
//! and the page connects anew for its new session after a logout.

use axum::Router;
use bails::push::{Audience, Push};
use bails::{App, ComponentExt, Container, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[template("push.html")]
struct PushView;

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    count: u32,
    last: String,
}

/// Notes that every page subscribed to `notes` counts, from its own state, when a push fires the topic.
struct NotesPage;

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes::default())
    }

    fn build(_notes: &Notes) -> Box<dyn bails::Component<Notes>> {
        Box::new(PushView {
            notes: Container::new(push_view::Notes {
                count: Label::new(|notes: &Notes| notes.count),
                last: Label::new(|notes: &Notes| notes.last.clone()),
            })
            .on_push("notes", |notes: &mut Notes, cx, data| {
                notes.count += 1;
                notes.last = data["from"].as_str().unwrap_or("someone").to_owned();
                cx.add("notes");
            }),
            post: Link::new(|_: &mut Notes, cx| {
                cx.push(
                    Audience::topic("notes"),
                    Push::new().fire("notes", json!({ "from": "Ana" })),
                );
                // The page stays as it is: the push updates it, as every other page.
                cx.keep_page();
            }),
            logout: Link::new(|_: &mut Notes, cx| cx.end_session()),
        })
    }
}

async fn open() -> (App, Server, Browser) {
    let app = App::builder()
        .mount::<NotesPage>("/notes")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app.clone())).await;
    let browser = Browser::launch().await;
    (app, server, browser)
}

async fn page(browser: &Browser, server: &Server) -> Tab {
    let tab = browser.open(&server.url("/notes")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.run("window.got = []; Bails.onMessage((message) => window.got.push(message))")
        .await;
    tab
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_push_updates_every_page_subscribed_and_runs_their_handlers() {
    let (app, server, browser) = open().await;
    let (one, two) = (page(&browser, &server).await, page(&browser, &server).await);
    let connections = server.wait_for_connections(2).await;
    assert!(
        connections
            .iter()
            .all(|exchange| exchange.answered_headers["content-type"] == "text/event-stream"),
        "{connections:#?}"
    );

    // The first tab is behind the second, so a script clicks its link.
    one.run("document.getElementById('bails-post').click()").await;

    for tab in [&one, &two] {
        tab.wait_for("document.getElementById('bails-notes:count').textContent === '1'")
            .await;
        assert_eq!(tab.text(&by_id("bails-notes:last")).await, "Ana");
    }
    assert!(
        !two.has(".bails-veil").await,
        "a push, and the events of its topics, show no veil"
    );

    app.pusher()
        .send(Audience::topic("notes"), Push::new().message(json!({ "hi": "there" })));
    two.wait_for("window.got.length === 1 && window.got[0].hi === 'there'")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn after_a_logout_the_page_connects_for_its_new_session() {
    let (app, server, browser) = open().await;
    let tab = page(&browser, &server).await;
    server.wait_for_connections(1).await;

    tab.click("#bails-logout").await;

    // The page renders anew for the new session, and connects with its tokens.
    let connections = server.wait_for_connections(2).await;
    let cookie = |n: usize| connections[n].headers["cookie"].to_str().unwrap().to_owned();
    assert_ne!(cookie(0), cookie(1), "{connections:#?}");
    tab.wait_for("window.Bails !== undefined").await;
    tab.run("window.got = []; Bails.onMessage((message) => window.got.push(message))")
        .await;
    app.pusher()
        .send(Audience::topic("notes"), Push::new().message(json!("again")));
    tab.wait_for("window.got.length === 1 && window.got[0] === 'again'")
        .await;
    browser.close().await;
}
