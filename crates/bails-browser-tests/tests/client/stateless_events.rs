//! A page that takes events without a session (#1611): its link and its form work with the client and without
//! JavaScript, a refused submit and what is lost with the answer are shown, and the browser gets no cookie.

use axum::Router;
use bails::form::FeedbackPanel;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Link, Mode, Page, PageContext, Result, StatelessEvents,
    TextField, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::text_of;

const COUNT: Handle = Handle::new();

#[template("stateless_events.html")]
struct VisitView;

#[derive(Default, Serialize, Deserialize)]
struct Asked {
    #[serde(default)]
    count: u32,
}

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    count: u32,
    name: String,
    said: String,
}

struct VisitPage;

impl Page for VisitPage {
    type Params = Asked;
    type State = Visit;

    async fn init(asked: Asked, _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit {
            count: asked.count,
            ..Visit::default()
        })
    }

    fn params(visit: &Visit) -> Option<Asked> {
        Some(Asked { count: visit.count })
    }

    fn stateless_events() -> StatelessEvents {
        StatelessEvents::Lost
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(VisitView {
            messages: FeedbackPanel::new(),
            form: Form::new(visit_view::Form {
                name: TextField::new(lens!(Visit => name)).required(),
                save: Button::new(|visit: &mut Visit, cx| {
                    visit.said = format!("hello {}", visit.name);
                    cx.info("saved");
                }),
            }),
            count: Label::new(|visit: &Visit| visit.count).handle(COUNT),
            said: Label::new(|visit: &Visit| visit.said.clone()),
            add: Link::new(|visit: &mut Visit, cx| {
                visit.count += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

fn router() -> Router {
    Router::new().bails(
        App::builder()
            .mount::<VisitPage>("/visit")
            .mode(Mode::Development)
            .build(),
    )
}

async fn shows(tab: &Tab, path: &str, text: &str) {
    tab.wait_for(&format!(
        "document.readyState === 'complete' && {} === '{text}'",
        text_of(path)
    ))
    .await;
}

/// Counts, sends the form empty, then sends it with a name.
async fn use_the_page(tab: &Tab) {
    tab.click(&by_path("add")).await;
    shows(tab, "count", "1").await;
    tab.click(&by_path("add")).await;
    shows(tab, "count", "2").await;

    tab.click(&by_path("form:save")).await;
    tab.wait_for("document.querySelector('.bails-invalid') !== null").await;
    shows(tab, "count", "2").await;

    tab.type_into(&by_path("form:name"), "Ana").await;
    tab.click(&by_path("form:save")).await;
    shows(tab, "said", "hello Ana").await;
    assert!(tab.text(&by_path("messages")).await.contains("saved"));
    assert_eq!(tab.value(&by_path("form:name")).await, "Ana");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_takes_events_without_a_session_with_the_client_and_without_javascript() {
    let server = Server::start(router()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/visit")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.run("window.marker = 'here'").await;

    use_the_page(&tab).await;

    assert_eq!(tab.eval::<String>("window.marker").await, "here", "the page stayed");
    assert_eq!(server.ajax().len(), 4);
    tab.click(&by_path("add")).await;
    shows(&tab, "count", "3").await;
    assert!(
        server
            .exchanges()
            .iter()
            .all(|each| each.answered("set-cookie").is_none())
    );
    browser.close().await;

    let server = Server::start(router()).await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/visit")).await;

    use_the_page(&tab).await;

    assert_eq!(server.ajax().len(), 0);
    assert!(
        server
            .exchanges()
            .iter()
            .all(|each| each.answered("set-cookie").is_none())
    );
    browser.close().await;
}
