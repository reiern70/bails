//! The popovers (#402) in a browser: one a handler opens shows at its trigger in the top layer, takes the focus,
//! follows a scroll, closes by Escape, a press outside, its cross and its trigger, giving the focus back and telling
//! the server, and without scripts shows in the flow; each state keeps the contract of `@antilia/rendered`.

use antilia_widgets::{Button, ButtonOptions, Popover, PopoverOptions, PopoverState, WidgetsExt};
use axum::Router;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

use crate::markup_contract;

const CLOSINGS: Handle = Handle::new();

#[template("popover_page.html")]
struct HelpView;

#[derive(Default, Serialize, Deserialize)]
struct Help {
    help: PopoverState,
    closings: u32,
}

fn build() -> Box<dyn Component<Help>> {
    Box::new(HelpView {
        show: Button::new(|_: &Help| ButtonOptions::new("Help")).on("click", |help: &mut Help, cx| {
            help.help.open(cx, "help", "status-button")
        }),
        closings: Label::new(|help: &Help| help.closings.to_string()).handle(CLOSINGS),
        help: Popover::new(lens!(Help => help), |_: &Help| {
            PopoverOptions::new().title("Server status").text("All systems run <&>")
        })
        .on_close(|help: &mut Help, cx| {
            help.closings += 1;
            cx.add(&CLOSINGS);
        }),
    })
}

struct HelpPage;

impl Page for HelpPage {
    type Params = ();
    type State = Help;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Help> {
        Ok(Help::default())
    }

    fn build(_help: &Help) -> Box<dyn Component<Help>> {
        build()
    }
}

struct OpenPage;

impl Page for OpenPage {
    type Params = ();
    type State = Help;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Help> {
        Ok(Help {
            help: PopoverState::opened_at("status-button"),
            closings: 0,
        })
    }

    fn build(_help: &Help) -> Box<dyn Component<Help>> {
        build()
    }
}

async fn serve() -> Server {
    let app = App::builder()
        .mount::<HelpPage>("/help")
        .mount::<OpenPage>("/open")
        .widgets()
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// The popover as the page has it, the properties the module sets through the CSSOM aside.
const HOST: &str = "(() => { const host = document.getElementById('bails-help').cloneNode(true); \
    host.querySelectorAll('[style]').forEach((each) => each.removeAttribute('style')); \
    return host.outerHTML; })()";

const BUBBLE: &str = "document.querySelector('#bails-help > .antilia-popover')";

/// What breaks the contract's `state` in the popover of the page.
async fn problems(tab: &bails_browser_tests::Tab, state: &str) -> Vec<String> {
    let html: String = tab.eval(HOST).await;
    let problems = markup_contract::check(
        &markup_contract::contract("popover"),
        state,
        &format!("{state}.html"),
        &html,
        "#bails-help",
    );
    assert!(problems.is_empty(), "{state}: {problems:?} in {html}");
    problems
}

async fn open(tab: &bails_browser_tests::Tab) {
    tab.click("#status-button").await;
    tab.wait_for(&format!(
        "{BUBBLE} !== null && {BUBBLE}.matches(':popover-open') && {BUBBLE}.hasAttribute('data-side')"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_popover_opens_at_its_trigger_and_closes_as_the_user_asks() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/help")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    problems(&tab, "closed").await;

    open(&tab).await;
    problems(&tab, "placed").await;
    assert!(tab.eval::<bool>(&format!("document.activeElement === {BUBBLE}")).await);
    assert_eq!(
        tab.eval::<String>(&format!("{BUBBLE}.getAttribute('data-side')")).await,
        "bottom"
    );
    assert_eq!(
        tab.eval::<String>(&format!("getComputedStyle({BUBBLE}).overflow"))
            .await,
        "visible"
    );
    assert_eq!(
        tab.eval::<String>("document.getElementById('status-button').getAttribute('aria-expanded')")
            .await,
        "true"
    );
    let y = format!("{BUBBLE}.style.getPropertyValue('--antilia-popover-y')");
    let before: String = tab.eval(&y).await;
    tab.eval::<bool>("(window.scrollBy(0, 40), true)").await;
    tab.wait_for(&format!("{y} !== '{before}'")).await;

    tab.press("Escape").await;
    tab.wait_for(&format!(
        "{BUBBLE} === null && document.getElementById('bails-closings').textContent === '1'"
    ))
    .await;
    assert!(
        tab.eval::<bool>("document.activeElement === document.getElementById('status-button')")
            .await
    );

    open(&tab).await;
    tab.click("p:last-of-type").await;
    tab.wait_for("document.getElementById('bails-closings').textContent === '2'")
        .await;

    open(&tab).await;
    tab.click("#bails-help .antilia-popover-close").await;
    tab.wait_for("document.getElementById('bails-closings').textContent === '3'")
        .await;

    open(&tab).await;
    tab.click("#status-button").await;
    tab.wait_for("document.getElementById('bails-closings').textContent === '4'")
        .await;
    assert_eq!(server.ajax().len(), 8, "four openings and four closings");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_popover_open_without_scripts_shows_in_the_flow() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/open")).await;
    problems(&tab, "open").await;
    assert_eq!(
        tab.eval::<String>(&format!("getComputedStyle({BUBBLE}).display")).await,
        "block"
    );
    assert_eq!(
        tab.eval::<String>(&format!("getComputedStyle({BUBBLE}).position"))
            .await,
        "relative"
    );
}
