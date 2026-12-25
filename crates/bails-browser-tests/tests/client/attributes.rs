//! The attributes of an element's Ajax calls (#186) in a browser: a debounce sends what was typed once the user
//! stopped, an active channel sends one save of a burst of clicks, and one behavior on a list takes the clicks of its
//! rows, telling which. A call sends its element's parameters and those of a function of the page's script, and its
//! indicator shows while it is on its way, in place of the veil. A filter bar without a form sends all its fields
//! (#1595).

use std::time::Duration;

use axum::Router;
use bails::ajax::{AjaxAttributes, Channel};
use bails::{App, Component, ComponentExt, Container, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

const CHOSEN: Handle = Handle::new();
const FILTERED: Handle = Handle::new();
const PICKED: Handle = Handle::new();
const SAVED: Handle = Handle::new();
const SEARCHED: Handle = Handle::new();

#[template("attributes.html")]
struct AttributesView;

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    searched: Option<String>,
    saved: u32,
    chosen: Option<String>,
    picked: Option<String>,
    filtered: Option<String>,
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
                    cx.add(&SEARCHED);
                })
                .ajax_attributes("input", AjaxAttributes::new().debounce(Duration::from_millis(400)))
                .with_markup_id(),
            searched: Label::new(lens!(Desk => searched?)).handle(SEARCHED),
            save: Container::empty()
                .on("click", |desk: &mut Desk, cx| {
                    desk.saved += 1;
                    cx.add(&SAVED);
                })
                .ajax_attributes("click", AjaxAttributes::new().channel(Channel::active("save")))
                .with_markup_id(),
            saved: Label::new(lens!(Desk => saved)).handle(SAVED),
            // The rows carry ids, which tell the handler which was clicked.
            rows: Container::new(attributes_view::Rows {
                first: Container::empty().with_markup_id(),
                second: Container::empty().with_markup_id(),
            })
            .on("click", |desk: &mut Desk, cx| {
                desk.chosen = cx.child().map(str::to_owned);
                cx.add(&CHOSEN);
            })
            .ajax_attributes("click", AjaxAttributes::new().child_selector("li")),
            chosen: Label::new(lens!(Desk => chosen?)).handle(CHOSEN),
            pick: Container::empty()
                .on("click", |desk: &mut Desk, cx| {
                    match (cx.param::<u32>("row"), cx.param::<u32>("top")) {
                        (Ok(row), Ok(top)) => desk.picked = Some(format!("{row:?} {top:?}")),
                        (Err(error), _) | (_, Err(error)) => cx.fail(error),
                    }
                    cx.add(&PICKED);
                })
                .ajax_attributes(
                    "click",
                    AjaxAttributes::new()
                        .param("row", "7")
                        .dynamic_params("scroll")
                        .indicator("picking"),
                )
                .with_markup_id(),
            picked: Label::new(lens!(Desk => picked?)).handle(PICKED),
            filter: Container::empty()
                .on("change", |desk: &mut Desk, cx| {
                    let field = |name| cx.params().get(name).unwrap_or("none");
                    desk.filtered = Some(format!("{} {} {}", field("name"), field("tag"), field("city")));
                    cx.add(&FILTERED);
                })
                .ajax_attributes("change", AjaxAttributes::new().element_fields()),
            filtered: Label::new(lens!(Desk => filtered?)).handle(FILTERED),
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_call_sends_its_parameters_and_shows_its_indicator_while_it_is_on_its_way() {
    let (server, browser, tab) = open().await;
    tab.run("Bails.parameters('scroll', () => ({ top: String(42) }))").await;
    server.hold();

    tab.click(&by_id("bails-pick")).await;
    let sent = server.wait_for_ajax(1).await;
    assert!(!tab.eval::<bool>("document.getElementById('picking').hidden").await);
    assert_eq!(
        tab.eval::<String>("document.getElementById('bails-pick').getAttribute('aria-busy')")
            .await,
        "true"
    );
    assert!(!tab.eval::<bool>("document.querySelector('.bails-veil') !== null").await);
    assert_eq!(sent[0].field("row"), Some("7"));
    assert_eq!(sent[0].field("top"), Some("42"));
    server.open();

    tab.wait_for("document.getElementById('bails-picked').textContent === 'Some(7) Some(42)'")
        .await;
    tab.wait_for("document.getElementById('picking').hidden").await;
    assert!(
        !tab.eval::<bool>("document.getElementById('bails-pick').hasAttribute('aria-busy')")
            .await
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_filter_bar_without_a_form_sends_all_its_fields() {
    let (server, browser, tab) = open().await;

    tab.type_into("#filter-name", "Ana").await;
    tab.run("document.activeElement.blur()").await;
    tab.wait_for("document.getElementById('bails-filtered').textContent === 'Ana new Oslo'")
        .await;

    assert_eq!(server.ajax().len(), 1);
    browser.close().await;
}
