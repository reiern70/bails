//! WebSockets (#14) in a browser: a page of an application that takes them connects by socket, gets its pushes and
//! sends its events over it, with no Ajax request; the cookies a login sets over the socket reach the browser through
//! the cookie path, out of the scripts' reach; and where the socket does not open, the page keeps to server-sent events
//! and Ajax.

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use bails::push::{Push, TopicOf};
use bails::socket::{COOKIE_PATH, SOCKET_PATH};
use bails::{App, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Server, Tab, by_id};
use serde::{Deserialize, Serialize};
use serde_json::json;

const NOTES_HANDLE: Handle = Handle::new();

const NOTES: TopicOf<Option<Note>> = TopicOf::new("notes");

/// What a push to the notes says.
#[derive(Serialize, Deserialize)]
struct Note {
    from: String,
}

fn note(from: &str) -> Option<Note> {
    Some(Note { from: from.to_owned() })
}

#[template("socket.html")]
struct SocketView;

/// What the session keeps: who logged in.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    user: String,
    count: u32,
    last: String,
}

/// Notes that every page subscribed to `notes` counts when a push fires the topic, and who is logged in.
struct NotesPage;

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Notes> {
        let user = cx.session::<Visit>()?.user.clone().unwrap_or_else(|| "guest".into());
        Ok(Notes {
            user,
            ..Notes::default()
        })
    }

    fn build(_notes: &Notes) -> Box<dyn bails::Component<Notes>> {
        Box::new(SocketView {
            user: Label::new(|notes: &Notes| notes.user.clone()).with_markup_id(),
            notes: Container::new(socket_view::Notes {
                count: Label::new(|notes: &Notes| notes.count).with_markup_id(),
                last: Label::new(|notes: &Notes| notes.last.clone()).with_markup_id(),
            })
            .on_topic(NOTES, |notes: &mut Notes, cx, note| {
                notes.count += 1;
                notes.last = note.map_or_else(|| "someone".to_owned(), |note| note.from);
                cx.add(&NOTES_HANDLE);
            })
            .handle(NOTES_HANDLE),
            post: Link::new(|_: &mut Notes, cx| {
                cx.push(NOTES, Push::new().fire_of(NOTES, &note("Ana")).unwrap());
                cx.keep_page();
            })
            .with_markup_id(),
            login: Link::new(|_: &mut Notes, cx| {
                cx.renew_session();
                if let Ok(mut visit) = cx.session::<Visit>() {
                    visit.user = Some("Ana".into());
                }
            })
            .with_markup_id(),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<NotesPage>("/notes")
        .mode(Mode::Production)
        .session::<Visit>()
        .websockets()
        .build()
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
async fn a_page_gets_its_pushes_and_sends_its_events_over_its_socket() {
    let app = app();
    let server = Server::start(Router::new().bails(app.clone())).await;
    let browser = Browser::launch().await;
    let (one, two) = (page(&browser, &server).await, page(&browser, &server).await);
    let sockets = server.wait_for_sockets(2).await;
    assert!(
        sockets.iter().all(|exchange| exchange.headers.contains_key("origin")),
        "{sockets:#?}"
    );

    one.run("document.getElementById('bails-post').click()").await;
    for tab in [&one, &two] {
        tab.wait_for("document.getElementById('bails-notes:count').textContent === '1'")
            .await;
        assert_eq!(tab.text(&by_id("bails-notes:last")).await, "Ana");
    }
    app.pusher().send(NOTES, Push::new().message(json!({ "hi": "there" })));
    two.wait_for("window.got.length === 1 && window.got[0].hi === 'there'")
        .await;

    assert!(
        server.ajax().is_empty(),
        "the click and the events of the topic went over the sockets: {:#?}",
        server.ajax()
    );
    assert!(server.connections().is_empty(), "no server-sent events");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_cookies_of_a_login_over_the_socket_reach_the_browser_through_the_cookie_path() {
    let server = Server::start(Router::new().bails(app())).await;
    let browser = Browser::launch().await;
    let tab = page(&browser, &server).await;
    let sockets = server.wait_for_sockets(1).await;
    assert_eq!(tab.text(&by_id("bails-user")).await, "guest");

    tab.click("#bails-login").await;

    // The answer sends the browser to the page anew, once its cookies are set: the page connects with the session's
    // new id, and a page that starts anew shows the session's user.
    let again = server.wait_for_sockets(2).await;
    let cookie = |exchange: &Exchange| exchange.headers["cookie"].to_str().unwrap().to_owned();
    assert_ne!(cookie(&sockets[0]), cookie(&again[1]), "the session's new id");
    tab.run("location.href = '/notes'").await;
    tab.wait_for("document.getElementById('bails-user')?.textContent === 'Ana'")
        .await;
    let set: Vec<_> = server
        .exchanges()
        .into_iter()
        .filter(|exchange| exchange.uri == COOKIE_PATH)
        .collect();
    assert_eq!(set.len(), 1, "{set:#?}");
    assert_eq!(set[0].method, "POST");
    assert_eq!(set[0].status, Some(StatusCode::NO_CONTENT));
    assert!(set[0].answered_headers.contains_key("set-cookie"));
    assert!(server.ajax().is_empty(), "the login went over the socket");
    assert!(
        !tab.eval::<String>("document.cookie").await.contains("bails-session"),
        "the session's cookie is out of the scripts' reach"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn where_the_socket_does_not_open_the_page_keeps_to_server_sent_events_and_ajax() {
    // A proxy that refuses WebSockets.
    let refused = Router::new()
        .route(SOCKET_PATH, get(|| async { StatusCode::FORBIDDEN }))
        .bails(app());
    let server = Server::start(refused).await;
    let browser = Browser::launch().await;
    let tab = page(&browser, &server).await;
    server.wait_for_connections(1).await;
    assert_eq!(server.sockets().len(), 1, "it tried once");

    tab.click("#bails-post").await;
    tab.wait_for("document.getElementById('bails-notes:count').textContent === '1'")
        .await;
    let ajax = server.wait_for_answers(2).await;
    assert_eq!(ajax[0].event().as_deref(), Some("post.click"));
    assert_eq!(ajax[1].event().as_deref(), Some("notes.push"));
    browser.close().await;
}
