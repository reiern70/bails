//! The attributes of an element's Ajax calls (#186) in a browser: a debounce sends what was typed once the user
//! stopped, an active channel sends one save of a burst of clicks, and one behavior on a list takes the clicks of its
//! rows, telling which.

use std::time::Duration;

use axum::Router;
use bails::ajax::{AjaxAttributes, Channel};
use bails::{App, Component, ComponentExt, Container, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

#[template("attributes.html")]
struct AttributesView;

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    searched: Option<String>,
    saved: u32,
    chosen: Option<String>,
}

struct AttributesPage;

impl Page for AttributesPage {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk::default())
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        Box::new(AttributesView {
            search: Container::empty()
                .on("input", |desk: &mut Desk, cx| {
                    desk.searched = cx.params().get("search").map(str::to_owned);
                    cx.add("searched");
                })
                .ajax_attributes("input", AjaxAttributes::new().debounce(Duration::from_millis(400))),
            searched: Label::new(lens!(Desk => searched?)),
            save: Container::empty()
                .on("click", |desk: &mut Desk, cx| {
                    desk.saved += 1;
                    cx.add("saved");
                })
                .ajax_attributes("click", AjaxAttributes::new().channel(Channel::active("save"))),
            saved: Label::new(lens!(Desk => saved)),
            rows: Container::new(attributes_view::Rows {
                first: Container::empty(),
                second: Container::empty(),
            })
            .on("click", |desk: &mut Desk, cx| {
                desk.chosen = cx.child().map(str::to_owned);
                cx.add("chosen");
            })
            .ajax_attributes("click", AjaxAttributes::new().child_selector("li")),
            chosen: Label::new(lens!(Desk => chosen?)),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<AttributesPage>("/attributes")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/attributes")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_debounced_field_sends_what_was_typed_once_the_user_stopped() {
    let (server, browser, tab) = open().await;

    tab.type_into(&by_id("bails-search"), "bails").await;
    tab.wait_for("document.getElementById('bails-searched').textContent === 'bails'")
        .await;

    let ajax = server.ajax();
    assert_eq!(ajax.len(), 1, "one call for the burst of typing");
    assert_eq!(ajax[0].field("search"), Some("bails"));
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_active_channel_sends_one_save_of_a_burst_of_clicks() {
    let (server, browser, tab) = open().await;
    server.hold();

    for _ in 0..3 {
        tab.click(&by_id("bails-save")).await;
    }
    server.wait_for_ajax(1).await;
    server.open();
    tab.wait_for("document.getElementById('bails-saved').textContent === '1'")
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(server.ajax().len(), 1);
    tab.click(&by_id("bails-save")).await;
    tab.wait_for("document.getElementById('bails-saved').textContent === '2'")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_list_takes_the_clicks_of_its_rows_and_tells_which() {
    let (_server, browser, tab) = open().await;

    tab.click(&by_id("bails-rows:second")).await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'bails-rows:second'")
        .await;
    tab.click(&by_id("bails-rows:first")).await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'bails-rows:first'")
        .await;
    browser.close().await;
}
