//! What makes the code editor and the rich text editor send, after how long, and what the page hears of them in the
//! browser (#1220).

use std::time::Duration;

use antilia_widgets::{
    CodeEditor, CodeEditorOptions, CodeView, EditorSends, EditorWait, RichTextEditor, RichTextEditorOptions,
    RichTextState, WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::text_of;

const SAID: Handle = Handle::new();

#[template("editor_sends.html")]
struct SendsView;

#[derive(Default, Serialize, Deserialize)]
struct Sending {
    code: String,
    saved: String,
    view: CodeView,
    rich: String,
    state: RichTextState,
}

struct SendsPage;

impl Page for SendsPage {
    type Params = ();
    type State = Sending;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Sending> {
        Ok(Sending::default())
    }

    fn build(_state: &Sending) -> Box<dyn Component<Sending>> {
        Box::new(SendsView {
            code: CodeEditor::new(lens!(Sending => code), lens!(Sending => view))
                .options(CodeEditorOptions {
                    sends: EditorSends::on_blur(),
                    ..CodeEditorOptions::default()
                })
                .saved(lens!(Sending => saved))
                .on_blur(|_: &mut Sending, cx| cx.add(&SAID)),
            rich: RichTextEditor::new(lens!(Sending => rich), lens!(Sending => state))
                .options(RichTextEditorOptions {
                    sends: EditorSends {
                        text: EditorWait::For(Duration::from_millis(1500)),
                        selection: EditorWait::Never,
                        scroll: EditorWait::Never,
                        blur: false,
                        leave: false,
                    },
                    ..RichTextEditorOptions::default()
                })
                .on_change(|_: &mut Sending, cx| cx.add(&SAID)),
            said: Label::new(|state: &Sending| format!("{}|{}", state.code, state.rich)).handle(SAID),
        })
    }
}

/// Opens the page, which keeps in `heard` each event of the editors it hears, with when it came in `times`.
async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<SendsPage>("/sends")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/sends")).await;
    tab.wait_for("document.querySelector('.cm-content') !== null && document.querySelector('.ProseMirror') !== null")
        .await;
    tab.run(
        "window.heard = []; window.told = {}; \
         for (const editor of ['code-editor', 'rich-text-editor']) { \
             for (const name of ['focus', 'blur', 'select', 'save', 'modified', 'text', 'leave']) { \
                 document.addEventListener(`antilia-${editor}:${name}`, (event) => { \
                     heard.push(name); told[name] = event.detail; }); } } \
         document.addEventListener('change', () => heard.push('change'));",
    )
    .await;
    (server, browser, tab)
}

/// Waits `millis` in the page, for what should not come.
async fn pause(tab: &Tab, millis: u32) {
    tab.run(&format!(
        "window.paused = false; setTimeout(() => window.paused = true, {millis});"
    ))
    .await;
    tab.wait_for("window.paused").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_editor_sends_only_as_the_focus_leaves_and_the_page_hears_its_events() {
    let (server, browser, tab) = page().await;
    tab.click(&format!("{} .cm-content", by_path("code"))).await;
    tab.type_text("ab").await;
    tab.wait_for("heard.filter((name) => name === 'text').length === 2")
        .await;
    assert!(
        tab.eval::<bool>("told.modified.modified === true && told.text.text === 'ab'")
            .await
    );
    tab.press("ArrowLeft").await;
    tab.wait_for("told.select?.selection.head === 1").await;
    pause(&tab, 900).await;
    assert_eq!(server.ajax().len(), 1, "the focus alone went");

    tab.click("#other").await;
    tab.wait_for(&format!("{} === 'ab|'", text_of("said"))).await;
    assert_eq!(server.ajax().len(), 2);
    let heard: Vec<String> = tab.eval("heard.filter((name) => name !== 'select')").await;
    assert_eq!(
        heard,
        ["focus", "modified", "text", "text", "change", "blur"].map(String::from)
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_editor_waits_as_long_as_it_is_told_and_sends_though_the_focus_left() {
    let (server, browser, tab) = page().await;
    tab.click(&format!("{} .ProseMirror", by_path("rich"))).await;
    tab.type_text("ab").await;
    tab.press("ArrowLeft").await;
    tab.click("#other").await;
    tab.wait_for("heard.includes('blur')").await;
    pause(&tab, 700).await;
    assert_eq!(server.ajax().len(), 1, "the focus alone went");
    tab.wait_for(&format!("{} === '|<p>ab</p>'", text_of("said"))).await;
    assert_eq!(server.ajax().len(), 2);
    let heard: Vec<String> = tab.eval("heard.filter((name) => name !== 'select')").await;
    assert_eq!(
        heard,
        ["focus", "modified", "text", "text", "change", "blur"].map(String::from)
    );
    browser.close().await;
}
