//! Server push (#13) in a browser: the page connects for what the server pushes, a push updates it and gives its
//! messages to the page's scripts, the topics it fires run the handlers of the components subscribed to them, by Ajax,
//! and the page connects anew for its new session after a logout. A page that loads again gets what was pushed while
//! it loaded, or loads again when the server no longer keeps it (#139). A push that comes while a click is on its way
//! sends its topic's event after the click's answer, from the version the click made, with its render (#176).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use bails::push::{Audience, PUSH_PATH, Push};
use bails::{App, ComponentExt, Container, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, eventually};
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
            bump: Link::new(|notes: &mut Notes, cx| {
                notes.count += 10;
                cx.add("notes");
            }),
            logout: Link::new(|_: &mut Notes, cx| cx.end_session()),
            // It adds no component: the page loads its new version (#139).
            again: Link::new(|_: &mut Notes, _| {}),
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_push_that_comes_while_a_click_is_on_its_way_sends_its_event_from_the_version_the_click_made() {
    let (app, server, browser) = open().await;
    let tab = page(&browser, &server).await;
    server.wait_for_connections(1).await;

    server.hold();
    tab.click("#bails-bump").await;
    server.wait_for_ajax(1).await;
    app.pusher().send(
        Audience::topic("notes"),
        Push::new().fire("notes", json!({ "from": "Bo" })),
    );
    // The push comes over the page's connection, which the server does not hold, and waits in the client's queue.
    tokio::time::sleep(Duration::from_millis(300)).await;
    server.open();

    tab.wait_for("document.getElementById('bails-notes:count').textContent === '11'")
        .await;
    let sent = server.wait_for_answers(2).await;
    assert_eq!(sent.len(), 2, "{sent:#?}");
    let (click, push) = (&sent[0], &sent[1]);
    assert_eq!(click.event().as_deref(), Some("bump.click"));
    assert_eq!(push.event().as_deref(), Some("notes.push"));
    assert_eq!(
        push.field("bails-state"),
        click.answered("state"),
        "the topic's event comes from the version the click made, with its render"
    );
    assert_ne!(push.field("bails-state"), click.field("bails-state"));
    assert!(sent.iter().all(|exchange| exchange.answered("reload").is_none()));
    browser.close().await;
}

/// Holds the pages' connections while it is closed, as a page that has loaded and not connected yet (#139).
#[derive(Clone, Default)]
struct Gate(Arc<AtomicBool>);

impl Gate {
    fn close(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    fn open(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    /// `router`, whose connections the gate holds.
    fn around(&self, router: Router) -> Router {
        let gate = self.clone();
        router.layer(from_fn(move |request: Request, next: Next| {
            let gate = gate.clone();
            async move {
                if request.uri().path() == PUSH_PATH {
                    while gate.0.load(Ordering::SeqCst) {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                }
                next.run(request).await
            }
        }))
    }
}

/// The application with `replay` pushes kept, behind a gate, and a browser.
async fn gated(replay: usize) -> (App, Server, Gate, Browser) {
    let app = App::builder()
        .mount::<NotesPage>("/notes")
        .mode(Mode::Production)
        .push_replay(replay)
        .build();
    let gate = Gate::default();
    let server = Server::start(gate.around(Router::new().bails(app.clone()))).await;
    let browser = Browser::launch().await;
    (app, server, gate, browser)
}

/// Clicks the link whose page loads again, behind the closed gate, and waits until the new page asks to connect.
async fn load_again(tab: &Tab, server: &Server, gate: &Gate) {
    server.wait_for_connections(1).await;
    gate.close();
    tab.click("#bails-again").await;
    eventually(
        "the new page's connection",
        || async { (server.connections().len() == 2).then_some(()) },
        || format!("{:#?}", server.connections()),
    )
    .await;
    tab.wait_for("window.Bails !== undefined").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_that_loads_again_after_an_event_gets_what_was_pushed_while_it_loaded() {
    let (app, server, gate, browser) = gated(256).await;
    let tab = page(&browser, &server).await;
    load_again(&tab, &server, &gate).await;
    let mark = &server.connections()[1].uri;
    assert!(mark.contains("mark="), "{mark}");

    app.pusher().send(
        Audience::topic("notes"),
        Push::new().fire("notes", json!({ "from": "Ana" })),
    );
    gate.open();

    tab.wait_for("document.getElementById('bails-notes:count').textContent === '1'")
        .await;
    assert_eq!(tab.text(&by_id("bails-notes:last")).await, "Ana");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_reloads_when_the_server_no_longer_keeps_what_was_pushed_while_it_loaded() {
    let (app, server, gate, browser) = gated(1).await;
    let tab = page(&browser, &server).await;
    load_again(&tab, &server, &gate).await;
    tab.run("window.before = true").await;

    // The server keeps the last push alone: the page's is dropped.
    app.pusher().send(
        Audience::topic("notes"),
        Push::new().fire("notes", json!({ "from": "Ana" })),
    );
    app.pusher()
        .send(Audience::topic("others"), Push::new().message(json!("not for it")));
    gate.open();

    tab.wait_for("window.Bails !== undefined && window.before === undefined")
        .await;
    server.wait_for_connections(3).await;
    browser.close().await;
}
