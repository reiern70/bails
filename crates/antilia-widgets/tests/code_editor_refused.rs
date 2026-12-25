//! The code editor as a field its form validates (#1235): a text with problems, a missing one and one a validator
//! refuses are not taken, and the editor shows why.

use antilia_widgets::code_editor::{BLUR_EVENT, json_problems};
use antilia_widgets::{CodeEditor, CodeEditorOptions, CodeView, WidgetTextsExt};
use bails::form::{FormTextsExt, Length};
use bails::text::Texts;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const FORM: Handle = Handle::new();
const SAVED: Handle = Handle::new();

#[template("templates/code_editor_refused.html")]
struct RefusedView;

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    code: String,
    view: CodeView,
    saved: String,
}

/// The page of an editor, `REQUIRED`, `READ_ONLY` and showing its errors, `SHOWN`, or not.
struct RefusedPage<const REQUIRED: bool, const READ_ONLY: bool, const SHOWN: bool>;

impl<const REQUIRED: bool, const READ_ONLY: bool, const SHOWN: bool> Page for RefusedPage<REQUIRED, READ_ONLY, SHOWN> {
    type Params = ();
    type State = Settings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings {
            code: "1".to_owned(),
            ..Settings::default()
        })
    }

    fn build(_state: &Settings) -> Box<dyn Component<Settings>> {
        let editor = CodeEditor::new(lens!(Settings => code), lens!(Settings => view))
            .options(CodeEditorOptions {
                read_only: READ_ONLY,
                ..CodeEditorOptions::default()
            })
            .max_length(40)
            .check(|_: &Settings, text: &str| json_problems(text))
            .validator(Length::max(20))
            .show_errors(SHOWN);
        Box::new(RefusedView {
            form: Form::new(refused_view::Form {
                code: if REQUIRED { editor.required() } else { editor },
                save: Button::new(|settings: &mut Settings, cx| {
                    settings.saved = format!("saved {}", settings.code);
                    cx.add(&FORM);
                    cx.add(&SAVED);
                })
                .on_error(|_: &mut Settings, cx| cx.add(&FORM)),
            })
            .handle(FORM),
            saved: Label::new(|settings: &Settings| settings.saved.clone()).handle(SAVED),
        })
    }
}

async fn page<P: Page<Params = ()>>() -> Tester {
    let texts = Texts::builder()
        .add("en", "")
        .form_texts(&["en"])
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<P>("/refused")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<P>(()).await;
    tester
}

/// Sends the form with `text` in the editor; gives the editor's element then.
async fn sent(tester: &mut Tester, text: &str) -> String {
    tester.form("form").fill("code", text).submit_with("save").await;
    tester.element("form:code").expect("the editor").html().to_owned()
}

fn errors(html: &str) -> Option<String> {
    let (_, rest) = html.split_once("data-antilia-code-errors=\"")?;
    let (json, _) = rest.split_once('"')?;
    Some(json.replace("&quot;", "\"").replace("&#39;", "'"))
}

#[tokio::test]
async fn a_text_with_problems_is_refused_and_each_is_shown_once_at_its_place() {
    let mut tester = page::<RefusedPage<false, false, true>>().await;
    let html = sent(&mut tester, "{\r\n 7}").await;
    tester.assert_text("saved", "");
    assert_eq!(
        errors(&html).as_deref(),
        Some(r#"[[3,4,"Line 2, column 2: a name in double quotes was expected, not '7'."]]"#)
    );
    assert!(
        html.contains(" data-antilia-code-refused") && html.contains(r#"aria-invalid="true""#),
        "{html}"
    );
    assert!(html.contains(" 7}</textarea>"), "the input stays: {html}");

    let html = sent(&mut tester, "[7]").await;
    tester.assert_text("saved", "saved [7]");
    assert_eq!(errors(&html), None);
    assert!(
        !html.contains("code-refused") && !html.contains("aria-invalid"),
        "{html}"
    );
}

#[tokio::test]
async fn the_errors_without_a_place_are_listed_too() {
    let mut tester = page::<RefusedPage<true, false, true>>().await;
    let html = sent(&mut tester, "").await;
    assert!(html.contains(r#"aria-required="true""#), "{html}");
    assert_eq!(errors(&html).as_deref(), Some(r#"[[null,null,"code is required."]]"#));
    tester.fire_with("form:code", BLUR_EVENT, &[("text", "")]).await;
    assert!(tester.calls().is_empty(), "leaving it empty takes nothing away");

    for long in ["[1,2,3,4,5,6,7,8,9,10,11]", &"1".repeat(41)] {
        let html = sent(&mut tester, long).await;
        let errors = errors(&html).expect("an error");
        assert!(errors.starts_with("[[null,null,\"code"), "{errors}");
        assert_eq!(errors.matches("null,null").count(), 1, "{errors}");
    }
    tester.assert_text("saved", "");
}

#[tokio::test]
async fn an_optional_editor_takes_an_empty_text_and_a_read_only_one_keeps_its_own() {
    let mut tester = page::<RefusedPage<false, false, true>>().await;
    let html = sent(&mut tester, "").await;
    tester.assert_text("saved", "saved");
    assert_eq!(errors(&html), None);

    let mut tester = page::<RefusedPage<true, true, true>>().await;
    sent(&mut tester, "x").await;
    tester.assert_text("saved", "saved 1");
}

#[tokio::test]
async fn an_editor_that_shows_no_errors_is_still_refused() {
    let mut tester = page::<RefusedPage<false, false, false>>().await;
    let html = sent(&mut tester, "x").await;
    tester.assert_text("saved", "");
    assert_eq!(errors(&html), None);
    assert!(html.contains(r#"aria-invalid="true""#), "{html}");
    tester.fire_with("form:code", BLUR_EVENT, &[("text", "x")]).await;
    assert!(tester.calls().is_empty());
}
