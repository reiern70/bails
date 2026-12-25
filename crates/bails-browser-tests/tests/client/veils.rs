//! The veils a page adds (#800, #784): the page's veil, invisible for its delay so that a quick request flashes nothing,
//! then a veil with a spinner until the request is done; a veil over one component alone; and a filter field whose
//! calls veil the rows they fill and a button, not the page, while the field stays usable.

use axum::Router;
use bails::ajax::{Filter, PageVeil};
use bails::{
    App, Component, ComponentExt, Container, Form, Handle, Label, Link, Mode, Page, PageContext, Result, TextField,
    lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

use crate::board::moment;

const CALLS: Handle = Handle::new();
const ROWS: Handle = Handle::new();

const VEILED: &str = "document.querySelector('.bails-veil') !== null";
const SPINNER: &str = "document.querySelector('.bails-veil > .bails-veil-spinner') !== null";
const LOCAL_VEILS: &str = "document.querySelectorAll('.bails-local-veil').length";

#[template("veils.html")]
struct View;

#[derive(Default, Serialize, Deserialize)]
struct Search {
    text: String,
    calls: u32,
}

fn rows(search: &Search) -> String {
    ["Ada", "Alan", "Grace", "Linus"]
        .iter()
        .filter(|name| name.to_lowercase().contains(&search.text.to_lowercase()))
        .copied()
        .collect::<Vec<_>>()
        .join(", ")
}

struct VeilsPage;

impl Page for VeilsPage {
    type Params = ();
    type State = Search;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Search> {
        Ok(Search::default())
    }

    fn build(_state: &Search) -> Box<dyn Component<Search>> {
        let count = |search: &mut Search, cx: &mut bails::EventContext<'_>| {
            search.calls += 1;
            cx.add(&CALLS);
        };
        Box::new(View {
            veil: PageVeil::new(),
            slow: Link::new(count),
            calls: Label::new(|search: &Search| search.calls).handle(CALLS),
            search: Form::new(view::Search {
                filter: TextField::new(lens!(Search => text))
                    .on_filter(&Filter::new().veil("rows").veil("delete"), |_: &mut Search, cx| {
                        cx.add(&ROWS)
                    }),
            }),
            rows: Label::new(rows).handle(ROWS),
            delete: Link::new(count).with_markup_id(),
            panel: Container::new(view::Panel {
                inside: Link::new(count),
            })
            .local_veil(),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<VeilsPage>("/veils")
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/veils")).await;
    // Notes whether a veil ever showed, however briefly.
    tab.run(
        "window.veiled = false; new MutationObserver(() => { window.veiled ||= document.querySelector('.bails-veil') !== null; })\
         .observe(document.body, { childList: true })",
    )
    .await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_veil_waits_its_delay_then_shows_a_spinner_until_the_request_is_done() {
    let (server, _browser, tab) = open().await;

    tab.click(&by_path("slow")).await;
    tab.wait_for("document.getElementById('bails-calls').textContent === '1'")
        .await;
    moment().await;
    assert!(
        !tab.eval::<bool>("window.veiled").await,
        "a quick request flashes no veil"
    );

    server.hold();
    tab.click(&by_path("slow")).await;
    assert!(!tab.eval::<bool>(VEILED).await, "the veil waits its delay");
    tab.wait_for(&format!("{VEILED} && {SPINNER}")).await;
    server.open();
    tab.wait_for("document.getElementById('bails-calls').textContent === '2'")
        .await;
    tab.wait_for(&format!("!({VEILED})")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_filter_veils_the_rows_and_the_button_not_the_page_and_its_field_stays_usable() {
    let (server, _browser, tab) = open().await;
    server.hold();

    tab.type_into("#filter", "al").await;
    tab.wait_for(&format!("{LOCAL_VEILS} === 2")).await;
    assert!(!tab.eval::<bool>(VEILED).await, "the page is not veiled");
    tab.type_text("x").await;
    assert_eq!(tab.value("#filter").await, "alx", "the field takes the typing");

    server.open();
    tab.wait_for("document.getElementById('bails-rows').textContent === ''")
        .await;
    tab.wait_for(&format!("{LOCAL_VEILS} === 0")).await;
    assert!(!tab.eval::<bool>("window.veiled").await, "the page was never veiled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_local_veil_covers_its_component_alone() {
    let (server, _browser, tab) = open().await;
    server.hold();

    tab.click(&by_path("panel:inside")).await;
    tab.wait_for(&format!("{LOCAL_VEILS} === 1")).await;
    assert!(!tab.eval::<bool>(VEILED).await, "the page is not veiled");

    server.open();
    tab.wait_for(&format!("{LOCAL_VEILS} === 0")).await;
}

/// A veil that comes up between the user's look at a field and the press on it takes the press: the keys typed next
/// went nowhere, as the field had lost the focus (#1259).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_press_on_a_veil_leaves_the_focus_in_the_field_the_user_types_in() {
    let (server, _browser, tab) = open().await;
    tab.click("#filter").await;
    server.hold();
    tab.run("Bails.fire(byPath('slow'), 'click', {})").await;
    tab.wait_for(VEILED).await;

    tab.click_through("#filter").await;
    tab.type_text("al").await;
    assert_eq!(tab.value("#filter").await, "al", "the field takes the typing");

    server.open();
    tab.wait_for("document.getElementById('bails-rows').textContent === 'Alan'")
        .await;
    tab.wait_for(&format!("!({VEILED})")).await;
}
