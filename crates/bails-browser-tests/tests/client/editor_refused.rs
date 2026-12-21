//! The code editor whose form refuses its text, in the browser (#1235): it stays, and shows why.

use antilia_widgets::code_editor::json_problems;
use antilia_widgets::{CodeEditor, CodeView, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::form::FormTextsExt;
use bails::text::Texts;
use bails::{App, Button, Component, ComponentExt, Form, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::text_of;

#[template("editor_refused.html")]
struct RefusedView;

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    code: String,
    view: CodeView,
    saved: String,
}

struct RefusedPage;

impl Page for RefusedPage {
    type Params = ();
    type State = Settings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings::default())
    }

    fn build(_state: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(RefusedView {
            form: Form::new(refused_view::Form {
                code: CodeEditor::new(lens!(Settings => code), lens!(Settings => view))
                    .required()
                    .check(|_: &Settings, text: &str| json_problems(text)),
                save: Button::new(|settings: &mut Settings, cx| {
                    settings.saved.clone_from(&settings.code);
                    cx.add("form");
                    cx.add("saved");
                })
                .on_error(|_: &mut Settings, cx| cx.add("form")),
            }),
            saved: Label::new(|settings: &Settings| settings.saved.clone()).with_markup_id(),
        })
    }
}

/// The editor shows the errors `shown`, each `button` or `div` with its message.
fn shows(shown: &[&str]) -> String {
    let count = usize::from(!shown.is_empty());
    format!(
        "document.querySelectorAll('.antilia-code-editor-errors[role=alert]').length === {count} && \
         (document.querySelector('.cm-content').getAttribute('aria-invalid') === 'true') === {} && \
         [...document.querySelectorAll('.antilia-code-editor-error')]\
         .map((error) => `${{error.localName}} ${{error.textContent}}`).join('|') === {:?}",
        !shown.is_empty(),
        shown.join("|")
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_editor_the_form_refuses_stays_and_announces_why_until_its_text_is_taken() {
    let texts = Texts::builder()
        .add("en", "")
        .form_texts(&["en"])
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<RefusedPage>("/refused")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/refused")).await;
    tab.wait_for("document.querySelector('.cm-content')?.getAttribute('aria-required') === 'true'")
        .await;
    tab.run("window.drawn = document.querySelector('.cm-editor')").await;
    let save = by_path("form:save");

    tab.click(&save).await;
    tab.wait_for(&shows(&["div code is required."])).await;

    tab.click(&format!("{} .cm-content", by_path("form:code"))).await;
    tab.type_text("x").await;
    tab.click(&save).await;
    tab.wait_for(&shows(&["button Line 1, column 1: a value was expected, not 'x'."]))
        .await;
    tab.wait_for("document.querySelector('.cm-lintRange-error')?.textContent === 'x'")
        .await;
    assert!(tab.eval::<bool>(&format!("{} === ''", text_of("saved"))).await);

    tab.click(&format!("{} .cm-content", by_path("form:code"))).await;
    tab.press("End").await;
    tab.press("Backspace").await;
    tab.type_text("7").await;
    tab.click(&save).await;
    tab.wait_for(&format!("{} === '7' && {}", text_of("saved"), shows(&[])))
        .await;
    assert!(
        tab.eval::<bool>("document.querySelector('.cm-editor') === window.drawn")
            .await,
        "the updates left the editor in the page"
    );
    browser.close().await;
}
