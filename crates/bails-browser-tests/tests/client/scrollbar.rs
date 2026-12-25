//! The scroll bars (#329) in a browser: an element marked for them scrolls in a bar of its own, whose thumb follows
//! the scrolling and is dragged, an event's handler scrolls it, and an update that morphs it, or the element around it,
//! leaves it in its bar.

use antilia_widgets::{Button, ButtonOptions, ScrollTo, Scrollbar, ScrollbarAxis, WidgetsExt, scroll};
use axum::Router;
use bails::{App, Component, ComponentExt, Container, Handle, Label, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const FRAME: Handle = Handle::new();
const FRAME_NOTES: Handle = Handle::new();

#[template("scrollbar_page.html")]
struct NotesView;

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    count: u32,
}

struct NotesPage;

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes::default())
    }

    fn build(_notes: &Notes) -> Box<dyn Component<Notes>> {
        Box::new(NotesView {
            frame: Container::new(notes_view::Frame {
                notes: Scrollbar::new(Container::new(notes_view::frame::Notes {
                    count: Label::new(|notes: &Notes| notes.count.to_string()),
                }))
                .axis(ScrollbarAxis::Y)
                .handle(FRAME_NOTES),
            })
            .handle(FRAME),
            bottom: Button::new(|_: &Notes| ButtonOptions::new("Bottom"))
                .on("click", |_: &mut Notes, cx| {
                    scroll(cx, "frame:notes", ScrollTo::Bottom, false).expect("a call");
                })
                .with_markup_id(),
            grow: Button::new(|_: &Notes| ButtonOptions::new("Grow"))
                .on("click", |notes: &mut Notes, cx| {
                    notes.count += 1;
                    cx.add(&FRAME_NOTES);
                })
                .with_markup_id(),
            redraw: Button::new(|_: &Notes| ButtonOptions::new("Redraw"))
                .on("click", |notes: &mut Notes, cx| {
                    notes.count += 1;
                    cx.add(&FRAME);
                })
                .with_markup_id(),
        })
    }
}

async fn serve() -> Server {
    let app = App::builder()
        .mount::<NotesPage>("/notes")
        .widgets()
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

const NOTES: &str = "document.getElementById('bails-frame:notes')";

/// Waits for the page, then gives the notes a height they overflow, as a page's style sheet does.
async fn ready(tab: &Tab) {
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.eval::<serde_json::Value>(
        "(() => { const sheet = new CSSStyleSheet(); sheet.replaceSync('.notes { height: 120px; overflow-y: auto; }'); \
         document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]; return null; })()",
    )
    .await;
    tab.wait_for(&format!(
        "{NOTES}.parentElement.querySelector('.antilia-scrollbar-track--y:not([hidden])') !== null"
    ))
    .await;
}

/// The notes' bars: whether they are in the wrapper, how many tracks it holds, and the thumb's top and height.
async fn bars(tab: &Tab) -> (bool, bool, u32, f64, f64) {
    tab.eval(&format!(
        "(() => {{ const notes = {NOTES}; const wrapper = notes.parentElement; \
         const thumb = wrapper.querySelector('.antilia-scrollbar-thumb'); \
         const rail = wrapper.querySelector('.antilia-scrollbar-rail').getBoundingClientRect(); \
         const box = thumb.getBoundingClientRect(); \
         return [wrapper.classList.contains('antilia-scrollbar'), notes.classList.contains('antilia-scrollbar-host'), \
         wrapper.querySelectorAll(':scope > .antilia-scrollbar-track').length, box.top - rail.top, box.height]; }})()"
    ))
    .await
}

async fn scroll_top(tab: &Tab) -> f64 {
    tab.eval(&format!("{NOTES}.scrollTop")).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_element_scrolls_in_its_bar_dragged_and_scrolled_by_a_handler_and_keeps_it_through_updates() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/notes")).await;
    ready(&tab).await;

    let (wrapped, host, tracks, top, height) = bars(&tab).await;
    assert!(wrapped && host, "the notes are in the wrapper of their bar");
    assert_eq!(tracks, 1);
    assert!(top.abs() < 0.5, "the thumb starts at the top: {top}");
    assert!(
        (24.0..60.0).contains(&height),
        "the thumb is as long as the share in sight: {height}"
    );
    let native: f64 = tab.eval(&format!("{NOTES}.offsetWidth - {NOTES}.clientWidth")).await;
    assert!(native.abs() < 0.5, "the native bar is hidden: {native}");

    tab.drag(
        "[id='bails-frame:notes'] + .antilia-scrollbar-track .antilia-scrollbar-thumb",
        0.0,
        30.0,
    )
    .await;
    let dragged = scroll_top(&tab).await;
    assert!(dragged > 100.0, "dragging the thumb scrolls the notes: {dragged}");
    let (_, _, _, top, _) = bars(&tab).await;
    assert!(top > 20.0, "the thumb follows: {top}");

    tab.click("#bails-bottom").await;
    server.wait_for_answers(1).await;
    tab.wait_for(&format!(
        "{NOTES}.scrollTop + {NOTES}.clientHeight >= {NOTES}.scrollHeight - 1"
    ))
    .await;
    let at_bottom = scroll_top(&tab).await;

    tab.click("#bails-grow").await;
    tab.wait_for(&format!("{NOTES}.querySelector('span').textContent === '1'"))
        .await;
    let (wrapped, host, tracks, _, _) = bars(&tab).await;
    assert!(wrapped && host, "an update morphing the notes leaves them in their bar");
    assert_eq!(tracks, 1);
    assert!(
        (scroll_top(&tab).await - at_bottom).abs() < 1.0,
        "and where they were scrolled to"
    );

    tab.click("#bails-redraw").await;
    tab.wait_for(&format!("{NOTES}.querySelector('span').textContent === '2'"))
        .await;
    tab.wait_for(&format!("{NOTES}.classList.contains('antilia-scrollbar-host')"))
        .await;
    let (wrapped, host, tracks, _, _) = bars(&tab).await;
    assert!(
        wrapped && host,
        "an update morphing the element around them gives the notes their bar again"
    );
    assert_eq!(tracks, 1);
    let wrappers: u32 = tab.eval("document.querySelectorAll('.antilia-scrollbar').length").await;
    assert_eq!(wrappers, 1, "and leaves no other");
}
