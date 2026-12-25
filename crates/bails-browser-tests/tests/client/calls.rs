//! The calls kept for the next page the browser shows (#63) in a browser: with an Ajax answer that keeps the page, the
//! answer makes them; else the page the browser loads makes them once loaded, after the module that registers the
//! function, which is served late, and under a strict Content Security Policy: this page's new version, or the page a
//! handler sends the browser to.

use std::time::Duration;

use axum::Router;
use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::http::{HeaderName, HeaderValue};
use bails::{
    Answer, App, Children, Component, ComponentExt, Handle, Head, Label, Link, Markup, Mode, Page, PageContext,
    RenderContext, Resource, ResourceContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::json;

const COUNT: Handle = Handle::new();

#[template("calls.html")]
struct CallsView;

#[derive(Default, Serialize, Deserialize)]
struct Saves {
    count: u32,
}

/// The module that registers `note`, which adds a note to the list: served late, so the page's calls must wait for it.
struct NotesJs;

impl Resource for NotesJs {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let script = "Bails.register('note', (text) => {
            const item = document.createElement('li');
            item.textContent = text;
            document.getElementById('bails-notes').append(item);
        });";
        Ok(Answer::bytes("text/javascript", Bytes::from_static(script.as_bytes())))
    }
}

/// The list of notes, which asks for the module.
struct Notes;

impl<S> Component<S> for Notes {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<S>, state)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        let url = head.url_of_resource::<NotesJs>(&())?;
        head.script(url);
        Ok(())
    }
}

struct SavesPage;

impl Page for SavesPage {
    type Params = ();
    type State = Saves;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Saves> {
        Ok(Saves::default())
    }

    fn build(_saves: &Saves) -> Box<dyn Component<Saves>> {
        Box::new(CallsView {
            notes: Notes.with_markup_id(),
            count: Label::new(|saves: &Saves| saves.count).handle(COUNT),
            save: Link::new(|saves: &mut Saves, cx| {
                saves.count += 1;
                cx.add(&COUNT);
                cx.call_on_next_page("note", vec![json!(format!("Saved {} by Ajax.", saves.count))]);
            })
            .with_markup_id(),
            quiet: Link::new(|saves: &mut Saves, cx| {
                saves.count += 1;
                cx.call_on_next_page("note", vec![json!(format!("Saved {} quietly.", saves.count))]);
            })
            .with_markup_id(),
            go: Link::new(|saves: &mut Saves, cx| {
                saves.count += 1;
                cx.call_on_next_page("note", vec![json!("Saved, and gone.")]);
                cx.redirect::<SavesPage>(()).expect("the page is mounted");
            })
            .with_markup_id(),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<SavesPage>("/saves")
        .mount_resource::<NotesJs>("/notes.js")
        .mode(Mode::Production)
        .build();
    let policy = axum::middleware::map_response(|mut response: axum::response::Response| async move {
        let header: HeaderName = CONTENT_SECURITY_POLICY;
        response
            .headers_mut()
            .insert(header, HeaderValue::from_static("default-src 'self'"));
        response
    });
    let server = Server::start(Router::new().bails(app).layer(policy)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/saves")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    (server, browser, tab)
}

/// The notes the page shows.
async fn notes(tab: &Tab) -> Vec<String> {
    tab.eval("Array.from(document.querySelectorAll('#bails-notes li'), (item) => item.textContent)")
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_answer_that_keeps_the_page_makes_the_call() {
    let (_server, browser, tab) = open().await;

    tab.click(&by_id("bails-save")).await;

    tab.wait_for("document.querySelectorAll('#bails-notes li').length === 1")
        .await;
    assert_eq!(notes(&tab).await, ["Saved 1 by Ajax."]);
    assert_eq!(tab.text(&by_id("bails-count")).await, "1");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_the_browser_loads_makes_the_call_once_its_module_ran() {
    let (_server, browser, tab) = open().await;

    tab.click(&by_id("bails-quiet")).await;

    tab.wait_for("location.search.includes('s=') && document.querySelectorAll('#bails-notes li').length === 1")
        .await;
    assert_eq!(notes(&tab).await, ["Saved 1 quietly."]);
    assert_eq!(tab.text(&by_id("bails-count")).await, "1");

    tab.reload().await;
    tab.wait_for("document.readyState === 'complete' && window.Bails !== undefined")
        .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(notes(&tab).await, Vec::<String>::new(), "loaded again, it makes none");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_a_handler_sends_the_browser_to_makes_the_call() {
    let (_server, browser, tab) = open().await;

    tab.click(&by_id("bails-go")).await;

    tab.wait_for("!location.search.includes('s=') && document.querySelectorAll('#bails-notes li').length === 1")
        .await;
    assert_eq!(notes(&tab).await, ["Saved, and gone."]);
    assert_eq!(tab.text(&by_id("bails-count")).await, "0", "a fresh visit");
    browser.close().await;
}
