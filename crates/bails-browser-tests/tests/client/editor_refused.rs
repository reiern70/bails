//! The code editor whose form refuses its text, in the browser (#1235): it stays, and shows why.

use antilia_widgets::code_editor::json_problems;
use antilia_widgets::{CodeEditor, CodeView, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::form::{FormTextsExt, Length};
use bails::text::Texts;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::text_of;

const FORM: Handle = Handle::new();
const SAVED: Handle = Handle::new();

#[template("editor_refused.html")]
struct RefusedView;

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    code: String,
    view: CodeView,
    saved: String,
    long: String,
    long_view: CodeView,
}

struct RefusedPage;

impl Page for RefusedPage {
    type Params = ();
    type State = Settings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings {
            long: "ab\ncdef".to_owned(),
            ..Settings::default()
        })
    }

    fn build(_state: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(RefusedView {
            form: Form::new(refused_view::Form {
                code: CodeEditor::new(lens!(Settings => code), lens!(Settings => view))
                    .required()
                    .check(|_: &Settings, text: &str| json_problems(text)),
                save: Button::new(|settings: &mut Settings, cx| {
                    settings.saved.clone_from(&settings.code);
                    cx.add(&FORM);
                    cx.add(&SAVED);
                })
                .on_error(|_: &mut Settings, cx| cx.add(&FORM)),
            })
            .handle(FORM),
            long: CodeEditor::new(lens!(Settings => long), lens!(Settings => long_view)).validator(Length::max(5)),
            saved: Label::new(|settings: &Settings| settings.saved.clone()).handle(SAVED),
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

/// Counts the answers applied of each event, in `window.answered`.
const COUNT_ANSWERS: &str = "window.answered = { submit: 0, 'code-blur': 0 }; \
    Bails.Event.subscribe('/ajax/call/done', (_event, call) => { window.answered[call.e] += 1; })";

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .form_texts(&["en"])
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<RefusedPage>("/refused")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_editor_the_form_refuses_stays_and_announces_why_until_its_text_is_taken() {
    let server = Server::start(Router::new().bails(app())).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/refused")).await;
    tab.wait_for("document.querySelector('.cm-content')?.getAttribute('aria-required') === 'true'")
        .await;
    tab.run("window.drawn = document.querySelector('.cm-editor')").await;
    tab.run(COUNT_ANSWERS).await;
    let save = by_path("form:save");

    tab.click(&save).await;
    tab.wait_for(&shows(&["div code is required."])).await;

    tab.click(&format!("{} .cm-content", by_path("form:code"))).await;
    tab.type_text("x").await;
    tab.click(&save).await;
    tab.wait_for(&shows(&["button Line 1, column 1: a value was expected, not 'x'."]))
        .await;
    // the answer to the editor's blur shows the error already, and a submit during the one before would be dropped
    tab.wait_for("window.answered.submit === 2").await;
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_button_below_stays_under_the_pointer_while_it_is_pressed_though_the_errors_go() {
    let server = Server::start(Router::new().bails(app())).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/refused")).await;
    tab.wait_for("document.querySelector('.cm-content')?.getAttribute('aria-required') === 'true'")
        .await;
    tab.run(COUNT_ANSWERS).await;
    let save = by_path("form:save");
    let top = format!("document.querySelector({save:?}).getBoundingClientRect().top");
    let code = format!("{} .cm-content", by_path("form:code"));
    let error = "button Line 1, column 1: a value was expected, not 'x'.";

    tab.click(&code).await;
    tab.type_text("x").await;
    tab.click(&save).await;
    tab.wait_for(&shows(&[error])).await;
    tab.wait_for("window.answered.submit === 1").await;
    let pressed_at: f64 = tab.eval(&top).await;

    tab.click(&code).await;
    tab.press("End").await;
    tab.press("Backspace").await;
    tab.type_text("7").await;
    // the press takes the focus from the editor, whose text the server then finds right, while the button is held
    tab.mouse_down(&save).await;
    tab.wait_for("window.answered['code-blur'] === 2").await;
    assert!(
        tab.eval::<bool>(&shows(&[error])).await,
        "the errors stay during the press"
    );
    assert_eq!(tab.eval::<f64>(&top).await, pressed_at);

    tab.mouse_up(&save).await;
    tab.wait_for(&format!("{} === '7' && {}", text_of("saved"), shows(&[])))
        .await;

    // errors that come during a press that is no click of a button are shown once it ends
    tab.click(&code).await;
    tab.press("End").await;
    tab.type_text("x").await;
    tab.mouse_down(&by_path("saved")).await;
    tab.wait_for("window.answered['code-blur'] === 3").await;
    assert!(tab.eval::<bool>(&shows(&[])).await, "no errors come during the press");
    tab.mouse_up(&by_path("saved")).await;
    tab.wait_for("document.querySelectorAll('.antilia-code-editor-error').length === 1")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_text_longer_than_the_validator_takes_can_be_made_shorter_and_no_longer() {
    let server = Server::start(Router::new().bails(app())).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/refused")).await;
    let long = by_path("long");
    let lines = |text: &str| {
        format!(
            "[...document.querySelectorAll({long:?} + ' .cm-line')].map((line) => line.textContent).join('|') === {text:?}"
        )
    };
    tab.wait_for(&lines("ab|cdef")).await;

    tab.click(&format!("{long} .cm-line:last-child")).await;
    tab.press("End").await;
    tab.type_text("x").await;
    tab.press("Backspace").await;
    tab.wait_for(&lines("ab|cde")).await;
    tab.press("Backspace").await;
    tab.wait_for(&lines("ab|cd")).await;
    tab.type_text("xy").await;
    tab.press("Backspace").await;
    tab.wait_for(&lines("ab|c")).await;
    tab.type_text("xy").await;
    tab.wait_for(&lines("ab|cx")).await;
    browser.close().await;
}
