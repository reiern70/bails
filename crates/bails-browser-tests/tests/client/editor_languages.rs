//! The code editor's grammars of the page's own (#1236): one made of the editor's kit as it is first needed, brought
//! by the editor, under its name and its other names; and one that does not load.

use antilia_widgets::{CodeEditor, CodeEditorOptions, CodeLanguage, CodeView, WidgetTextsExt, WidgetsExt};
use axum::Router;
use axum::http::header::CONTENT_TYPE;
use axum::routing::get;
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

#[template("editor_languages.html")]
struct LanguagesView;

#[derive(Default, Serialize, Deserialize)]
struct Written {
    shout: String,
    shout_view: CodeView,
    notes: String,
    notes_view: CodeView,
    broken: String,
    broken_view: CodeView,
}

struct LanguagesPage;

impl Page for LanguagesPage {
    type Params = ();
    type State = Written;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Written> {
        Ok(Written {
            shout: "be LOUD".into(),
            notes: "```s++\nLOUD\n```\n\n```YELL now\nLOUD\n```\n\n```js\nreturn\n```\n".into(),
            broken: "plain LOUD".into(),
            ..Written::default()
        })
    }

    fn build(_state: &Written) -> Box<dyn Component<Written>> {
        Box::new(LanguagesView {
            shout: CodeEditor::new(lens!(Written => shout), lens!(Written => shout_view))
                .options(CodeEditorOptions::of(CodeLanguage::scripted("yell", "/languages.js"))),
            notes: CodeEditor::new(lens!(Written => notes), lens!(Written => notes_view))
                .options(CodeEditorOptions::of(CodeLanguage::Markdown)),
            broken: CodeEditor::new(lens!(Written => broken), lens!(Written => broken_view))
                .options(CodeEditorOptions::of(CodeLanguage::Page("broken".into()))),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_code_editor_takes_a_grammar_that_loads_by_any_of_its_names() {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<LanguagesPage>("/languages")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let script = get(|| async { ([(CONTENT_TYPE, "text/javascript")], include_str!("editor_languages.js")) });
    let server = Server::start(Router::new().route("/languages.js", script).bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/languages")).await;
    tab.wait_for(
        "((words) => JSON.stringify(words) === JSON.stringify([['LOUD'], ['LOUD', 'LOUD', 'return'], []]))\
         ([...document.querySelectorAll('.cm-content')].map((text) => \
         [...text.querySelectorAll('.tok-keyword')].map((word) => word.textContent)))",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}
