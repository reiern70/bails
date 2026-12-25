//! The resizable element's first size, least size and step, and its handle while it is switched off (#1208).

use antilia_widgets::{Resizable, ResizableSize, ResizeAxis, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Container, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const PANE: Handle = Handle::new();
const TOLD: Handle = Handle::new();

#[template("resizable.html")]
struct BoxView;

#[derive(Default, Serialize, Deserialize)]
struct Boxed {
    size: ResizableSize,
    locked: bool,
    presses: u32,
}

struct BoxPage;

impl Page for BoxPage {
    type Params = ();
    type State = Boxed;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Boxed> {
        Ok(Boxed {
            size: ResizableSize::height(200),
            ..Boxed::default()
        })
    }

    fn build(_state: &Boxed) -> Box<dyn Component<Boxed>> {
        Box::new(BoxView {
            pane: Resizable::new(
                Container::new(box_view::Pane {
                    press: Container::empty().on("click", |state: &mut Boxed, cx| {
                        state.presses += 1;
                        cx.add(&TOLD);
                    }),
                }),
                ResizeAxis::Vertical,
                lens!(Boxed => size),
            )
            .step(7)
            .resizable_when(|state: &Boxed| !state.locked)
            .on_resize(|_: &mut Boxed, _, cx| cx.add(&TOLD))
            .handle(PANE),
            lock: Container::empty().on("click", |state: &mut Boxed, cx| {
                state.locked = !state.locked;
                cx.add(&PANE);
            }),
            told: Label::new(|state: &Boxed| format!("{:?} high, {} presses", state.size.height, state.presses))
                .handle(TOLD),
        })
    }
}

const BOX: &str = "document.querySelector('.antilia-resizable')";
const HANDLE: &str = ".antilia-resizable-handle";

async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<BoxPage>("/box")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/box")).await;
    tab.wait_for(&format!("document.querySelector({HANDLE:?}) !== null"))
        .await;
    (server, browser, tab)
}

/// Waits until the box is `height` pixels high and the server says so.
async fn high(tab: &Tab, height: u32) {
    tab.wait_for(&format!(
        "{BOX}.offsetHeight === {height} && document.body.textContent.includes('Some({height}) high')"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_keys_resize_by_the_step_down_to_32_pixels_and_a_double_click_goes_back_to_the_first_size() {
    let (_server, browser, tab) = page().await;
    high(&tab, 200).await;
    tab.run(&format!("document.querySelector({HANDLE:?}).focus()")).await;
    tab.press("ArrowDown").await;
    high(&tab, 207).await;
    tab.press_shifted("ArrowDown").await;
    high(&tab, 242).await;
    tab.press("Home").await;
    high(&tab, 32).await;
    tab.double_click(HANDLE).await;
    high(&tab, 200).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_box_switched_off_shows_no_handle_keeps_its_size_and_its_button_works() {
    let (_server, browser, tab) = page().await;
    let shown = format!("getComputedStyle(document.querySelector({HANDLE:?})).display");
    tab.drag(HANDLE, 0.0, 50.0).await;
    high(&tab, 250).await;
    tab.click(".antilia-resizable button").await;
    tab.wait_for("document.body.textContent.includes('1 presses')").await;
    tab.click("body > button").await;
    tab.wait_for(&format!("{shown} === 'none' && {BOX}.offsetHeight === 250"))
        .await;
    tab.click(".antilia-resizable button").await;
    tab.wait_for("document.body.textContent.includes('2 presses')").await;
    tab.click("body > button").await;
    tab.wait_for(&format!("{shown} !== 'none'")).await;
    tab.double_click(HANDLE).await;
    high(&tab, 200).await;
    browser.close().await;
}
