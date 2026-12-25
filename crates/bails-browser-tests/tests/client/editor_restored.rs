//! The text an editor shows again as a window of the desktop closes with its changes dropped, and the text the page
//! writes into its text area, in the browser (#1218).

use antilia_widgets::desktop::DesktopAt;
use antilia_widgets::{
    CodeEditor, CodeView, Desktop, DesktopState, DesktopWindow, RichTextEditor, RichTextEditorAt, RichTextState,
    WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use bails::text::Texts;
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::text_of;

const SAID: Handle = Handle::new();

#[template("editor_restored.html")]
struct RestoredView;

#[derive(Serialize, Deserialize)]
struct Restored {
    desktop: DesktopState,
    code: String,
    saved: String,
    view: CodeView,
    plain: String,
    plain_view: CodeView,
    rich: String,
    rich_saved: String,
    state: RichTextState,
}

struct RestoredPage;

impl Page for RestoredPage {
    type Params = ();
    type State = Restored;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Restored> {
        Ok(Restored {
            desktop: DesktopState::default(),
            code: "draft".into(),
            saved: "kept".into(),
            view: CodeView::default(),
            plain: "plain".into(),
            plain_view: CodeView::default(),
            rich: "<p>one</p>\n<p>two</p>".into(),
            rich_saved: "<p>one</p><p>two</p>".into(),
            state: RichTextState::default(),
        })
    }

    fn build(_state: &Restored) -> Box<dyn Component<Restored>> {
        Box::new(RestoredView {
            desktop: Desktop::new(lens!(Restored => desktop))
                .window(DesktopWindow::new("notes").size(600, 500).closable(true))
                .with_children(restored_view::Desktop {
                    notes: Container::new(restored_view::desktop::Notes {
                        saved: CodeEditor::new(lens!(Restored => code), lens!(Restored => view))
                            .saved(lens!(Restored => saved))
                            .on_change(|_: &mut Restored, cx| cx.add(&SAID)),
                        plain: CodeEditor::new(lens!(Restored => plain), lens!(Restored => plain_view))
                            .on_change(|_: &mut Restored, cx| cx.add(&SAID)),
                        rich: RichTextEditor::new(lens!(Restored => rich), lens!(Restored => state))
                            .saved(lens!(Restored => rich_saved))
                            .on_save(|state: &mut Restored, cx| {
                                state.rich_saved.clone_from(&state.rich);
                                RichTextEditorAt::new("desktop:notes:rich").saved(cx, &state.rich_saved);
                            })
                            .on_change(|_: &mut Restored, cx| cx.add(&SAID)),
                    }),
                }),
            open: Link::new(|state: &mut Restored, cx| {
                DesktopAt::new("desktop").activate(cx, &mut state.desktop, "notes");
            }),
            said: Label::new(|state: &Restored| format!("{}|{}|{}", state.code, state.plain, state.rich)).handle(SAID),
        })
    }
}

const WINDOW: &str = "document.querySelector('.antilia-window')";
const CONFIRM: &str = "document.querySelector('[data-desktop-dialog=confirm]')";

async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "notes = Notes\n")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<RestoredPage>("/restored")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/restored")).await;
    tab.wait_for(
        "document.querySelectorAll('.cm-content').length === 2 && document.querySelector('.ProseMirror') !== null",
    )
    .await;
    tab.run(
        "window.dropped = []; \
         for (const editor of ['code-editor', 'rich-text-editor']) { \
             document.addEventListener(`antilia-${editor}:discard`, () => dropped.push(editor)); }",
    )
    .await;
    (server, browser, tab)
}

/// The JavaScript expression of the lines editor `name` shows, joined by `/`.
fn shown(name: &str) -> String {
    format!(
        "[...byPath('desktop:notes:{name}').querySelectorAll('.cm-line, .ProseMirror > p')]\
         .map((line) => line.textContent).join('/')"
    )
}

/// Writes an X at the end of the first line of editor `name`, and waits until the server has heard `said`.
async fn type_into(tab: &Tab, name: &str, said: &str) {
    tab.run(&format!(
        "byPath('desktop:notes:{name}').querySelector('.cm-content, .ProseMirror').focus()"
    ))
    .await;
    tab.press("End").await;
    tab.type_text("X").await;
    tab.wait_for(&format!("{} === '{said}'", text_of("said"))).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_window_closed_with_its_changes_dropped_shows_the_saved_texts_when_it_opens_again() {
    let (_server, browser, tab) = page().await;
    type_into(&tab, "saved", "draftX|plain|<p>one</p>\\n<p>two</p>").await;
    type_into(&tab, "plain", "draftX|plainX|<p>one</p>\\n<p>two</p>").await;
    type_into(&tab, "rich", "draftX|plainX|<p>oneX</p><p>two</p>").await;

    tab.click(".antilia-window [data-action=close]").await;
    tab.wait_for(&format!("!{CONFIRM}.hidden")).await;
    tab.click("[data-desktop-dialog=confirm] [data-confirm=discard]").await;
    tab.wait_for(&format!("{WINDOW}.hasAttribute('data-closed')")).await;
    assert_eq!(
        tab.eval::<Vec<String>>("dropped").await,
        ["code-editor", "code-editor", "rich-text-editor"].map(String::from)
    );
    tab.wait_for(&format!("{} === 'kept|plain|<p>one</p><p>two</p>'", text_of("said")))
        .await;

    tab.click(&by_path("open")).await;
    tab.wait_for(&format!("!{WINDOW}.hasAttribute('data-closed')")).await;
    assert_eq!(tab.eval::<String>(&shown("saved")).await, "kept");
    assert_eq!(tab.eval::<String>(&shown("plain")).await, "plain");
    assert_eq!(tab.eval::<String>(&shown("rich")).await, "one/two");

    // Nothing is left to ask about.
    tab.click(".antilia-window [data-action=close]").await;
    tab.wait_for(&format!("{WINDOW}.hasAttribute('data-closed')")).await;
    assert!(tab.eval::<bool>(&format!("{CONFIRM}.hidden")).await);
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_editor_takes_the_text_the_page_writes_into_its_text_area() {
    let (_server, browser, tab) = page().await;
    for (name, text) in [("plain", "a\\nb"), ("rich", "<p>c</p><p>d</p>")] {
        tab.run(&format!(
            "(() => {{ const area = byPath('desktop:notes:{name}').querySelector('textarea'); \
             area.value = '{text}'; area.dispatchEvent(new Event('input', {{ bubbles: true }})); }})()"
        ))
        .await;
    }
    assert_eq!(tab.eval::<String>(&shown("plain")).await, "a/b");
    assert_eq!(tab.eval::<String>(&shown("rich")).await, "c/d");
    tab.wait_for(&format!("{} === 'draft|a\\nb|<p>c</p><p>d</p>'", text_of("said")))
        .await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_tells_whether_its_text_has_changes_not_saved() {
    const RICH: &str = "byPath('desktop:notes:rich')";
    let (_server, browser, tab) = page().await;
    let modified = |value: &str| format!("{RICH}.getAttribute('data-modified') === '{value}'");
    // The same document, though the server writes its HTML another way.
    tab.wait_for(&modified("false")).await;
    tab.run(&format!(
        "window.told = []; {RICH}.addEventListener('antilia-rich-text-editor:modified', \
         (event) => told.push(event.detail.modified))"
    ))
    .await;
    type_into(&tab, "rich", "draft|plain|<p>oneX</p><p>two</p>").await;
    tab.wait_for(&modified("true")).await;
    tab.press("Backspace").await;
    tab.wait_for(&modified("false")).await;
    tab.type_text("Y").await;
    tab.wait_for(&modified("true")).await;
    tab.press_ctrl("s").await;
    tab.wait_for(&modified("false")).await;
    assert_eq!(tab.eval::<Vec<bool>>("told").await, [true, false, true, false]);

    // Changes dropped give way to the text saved since, not to the one the page was written with.
    tab.type_text("Z").await;
    tab.wait_for(&modified("true")).await;
    tab.click(".antilia-window [data-action=close]").await;
    tab.wait_for(&format!("!{CONFIRM}.hidden")).await;
    tab.click("[data-desktop-dialog=confirm] [data-confirm=discard]").await;
    tab.wait_for(&modified("false")).await;
    assert_eq!(tab.eval::<String>(&shown("rich")).await, "oneY/two");
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}
