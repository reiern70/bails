//! Where the text of the code editor and the rich text editor is scrolled to once the editor shows again after a
//! hidden pane, and a press below the last line of the rich text editor (#1222).

use antilia_widgets::{CodeEditor, CodeView, ResizableSize, RichTextEditor, RichTextState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

#[template("editor_scroll.html")]
struct ScrollView;

#[derive(Default, Serialize, Deserialize)]
struct Scrolling {
    code: String,
    view: CodeView,
    rich: String,
    state: RichTextState,
    short: String,
    short_state: RichTextState,
}

struct ScrollPage;

impl Page for ScrollPage {
    type Params = ();
    type State = Scrolling;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Scrolling> {
        let size = ResizableSize {
            width: Some(400),
            height: Some(300),
        };
        Ok(Scrolling {
            code: "line\n".repeat(300),
            view: CodeView {
                top: 700,
                size,
                ..CodeView::default()
            },
            rich: "<p>line</p>".repeat(300),
            state: RichTextState {
                top: 700,
                size,
                ..RichTextState::default()
            },
            short: "<p>one</p><p>two</p>".into(),
            short_state: RichTextState {
                size,
                ..RichTextState::default()
            },
        })
    }

    fn build(_state: &Scrolling) -> Box<dyn Component<Scrolling>> {
        Box::new(ScrollView {
            code: CodeEditor::new(lens!(Scrolling => code), lens!(Scrolling => view)),
            rich: RichTextEditor::new(lens!(Scrolling => rich), lens!(Scrolling => state)),
            short: RichTextEditor::new(lens!(Scrolling => short), lens!(Scrolling => short_state)),
        })
    }
}

/// Opens the page, its pane hidden.
async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ScrollPage>("/scroll")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/scroll")).await;
    tab.wait_for(
        "document.querySelector('.cm-content') !== null && document.querySelectorAll('.ProseMirror').length === 2",
    )
    .await;
    frames(&tab).await;
    (server, browser, tab)
}

/// Waits until the page has drawn a few frames.
async fn frames(tab: &Tab) {
    tab.run(
        "window.drawn = 0; \
         (function next() { if (++drawn < 6) { requestAnimationFrame(next); } })();",
    )
    .await;
    tab.wait_for("drawn === 6").await;
}

/// Shows the pane, or hides it, and waits until it is drawn.
async fn show(tab: &Tab, shown: bool) {
    tab.run(&format!("document.getElementById('pane').hidden = {};", !shown))
        .await;
    frames(tab).await;
}

/// Where the code editor and the rich text editor of the pane are scrolled to.
async fn tops(tab: &Tab) -> (i64, i64) {
    tab.eval(
        "['.cm-scroller', '.antilia-rich-text-content'].map((each) => \
         Math.round(document.querySelector(`#pane ${each}`).scrollTop))",
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_editor_drawn_hidden_shows_where_it_was() {
    let (_server, browser, tab) = page().await;
    show(&tab, true).await;
    assert_eq!(tops(&tab).await, (700, 700));
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_editor_hidden_and_shown_stays_where_it_was() {
    let (server, browser, tab) = page().await;
    show(&tab, true).await;
    tab.run(
        "for (const each of ['.cm-scroller', '.antilia-rich-text-content']) { \
             document.querySelector(`#pane ${each}`).scrollTop = 1000; }",
    )
    .await;
    let sent = server.wait_for_answers(2).await;
    assert!(sent.iter().all(|each| each.field("top") == Some("1000")));
    show(&tab, false).await;
    show(&tab, true).await;
    assert_eq!(tops(&tab).await, (1000, 1000));
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_press_below_the_last_line_writes_at_the_end_of_the_text() {
    let (_server, browser, tab) = page().await;
    // as tall as a page makes it without a height of its own, the text does not fill the editor
    tab.run(
        "const style = document.querySelector('#below .antilia-rich-text-editor').style; \
         style.height = 'auto'; style.minHeight = '300px'; \
         document.addEventListener('mousedown', (event) => { window.pressed = event.target.className; }, true);",
    )
    .await;
    tab.click("#below .antilia-rich-text-content").await;
    assert!(
        tab.eval::<bool>("pressed.split(' ').includes('antilia-rich-text-content')")
            .await,
        "the press is beside the text"
    );
    tab.wait_for("document.activeElement === document.querySelector('#below .ProseMirror')")
        .await;
    tab.type_text("X").await;
    tab.wait_for("document.querySelector('#below .ProseMirror').textContent.includes('X')")
        .await;
    assert_eq!(
        tab.eval::<String>("document.querySelector('#below .ProseMirror').innerHTML")
            .await,
        "<p>one</p><p>twoX</p>"
    );
    browser.close().await;
}
