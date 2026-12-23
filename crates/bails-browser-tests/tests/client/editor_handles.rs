//! Editors with an `id` of the template's named by their handles, in the browser (#1533): what the server saved
//! reaches them, and a preview follows its editor.

use antilia_widgets::code_editor::json_problems;
use antilia_widgets::{
    CodeEditor, CodeEditorAt, CodeEditorOptions, CodeLanguage, CodeProblem, CodeView, MarkdownPreview, RichTextEditor,
    RichTextEditorAt, RichTextState, WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Link, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

const CODE: Handle = Handle::new();
const RICH: Handle = Handle::new();

#[template("editor_handles.html")]
struct NamedView;

#[derive(Default, Serialize, Deserialize)]
struct Named {
    code: String,
    code_saved: String,
    view: CodeView,
    rich: String,
    rich_saved: String,
    state: RichTextState,
}

struct NamedPage;

impl Page for NamedPage {
    type Params = ();
    type State = Named;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Named> {
        Ok(Named {
            code: "draft".into(),
            rich: "<p>draft</p>".into(),
            ..Named::default()
        })
    }

    fn build(_state: &Named) -> Box<dyn Component<Named>> {
        Box::new(NamedView {
            code: CodeEditor::new(lens!(Named => code), lens!(Named => view))
                .options(CodeEditorOptions::of(CodeLanguage::Markdown))
                .saved(lens!(Named => code_saved))
                .handle(CODE),
            preview: MarkdownPreview::following(&CODE),
            rich: RichTextEditor::new(lens!(Named => rich), lens!(Named => state))
                .saved(lens!(Named => rich_saved))
                .handle(RICH),
            save: Link::new(|state: &mut Named, cx| {
                state.code_saved.clone_from(&state.code);
                state.rich_saved.clone_from(&state.rich);
                CodeEditorAt::new(&CODE).saved(cx, &state.code_saved);
                RichTextEditorAt::new(&RICH).saved(cx, &state.rich_saved);
            }),
            check: Link::new(|_: &mut Named, cx| {
                let problems: Vec<CodeProblem> = json_problems("{");
                CodeEditorAt::new(&CODE)
                    .problems(cx, &problems)
                    .expect("the problems are told");
            }),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn editors_with_an_id_of_the_template_are_reached_by_their_handles() {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<NamedPage>("/named")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/named")).await;
    let modified = |value: &str| {
        format!("['own-code', 'own-rich'].every((id) => document.getElementById(id).dataset.modified === '{value}')")
    };
    tab.wait_for("document.querySelector('#own-code .cm-content') && document.querySelector('#own-rich .ProseMirror')")
        .await;
    tab.wait_for(&modified("true")).await;
    tab.wait_for("byPath('preview').textContent.trim() === 'draft'").await;

    tab.click(&by_path("save")).await;
    tab.wait_for(&modified("false")).await;
    tab.click(&by_path("check")).await;
    tab.wait_for("document.querySelector('#own-code .antilia-code-editor-errors')?.textContent.trim()")
        .await;

    tab.click("#own-code .cm-line").await;
    tab.press_ctrl("End").await;
    tab.type_text("ed").await;
    tab.wait_for("byPath('preview').textContent.trim() === 'drafted'").await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}
