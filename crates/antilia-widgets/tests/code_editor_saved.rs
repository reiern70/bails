//! The code editor's text last saved, the problems a check finds in its text, what the server tells the browser of
//! them, the JSON reader that finds them (#421), and the preview of Markdown that follows an editor.

use antilia_widgets::code_editor::{
    BLUR_EVENT, CHANGE_EVENT, ERRORS_CALL, FOCUS_EVENT, SAVE_EVENT, SAVED_CALL, json_problems,
};
use antilia_widgets::{
    CodeEditor, CodeEditorAt, CodeEditorOptions, CodeLanguage, CodeProblem, CodeView, JsonProblem, MarkdownPreview,
    WidgetTextsExt,
};
use bails::text::Texts;
use bails::{
    App, Args, Component, ComponentExt, Container, Form, Handle, Mode, Page, PageContext, Result, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::json;

const FORM_SETTINGS: Handle = Handle::new();

const SETTINGS: Handle = Handle::new();

/// What no component carries.
const ABSENT: Handle = Handle::new();

#[template("templates/code_editor_saved.html")]
struct SettingsView;

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    json: String,
    saved: String,
    view: CodeView,
    notes: String,
    notes_view: CodeView,
    in_step: bool,
}

struct SettingsPage;

const SAVED: &str = "{ \"theme\": \"ocean\" }";

impl Page for SettingsPage {
    type Params = ();
    type State = Settings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings {
            json: SAVED.to_owned(),
            saved: SAVED.to_owned(),
            notes: "# Notes".to_owned(),
            ..Settings::default()
        })
    }

    fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(SettingsView {
            form: Form::new(settings_view::Form {
                settings: CodeEditor::new(lens!(Settings => json), lens!(Settings => view))
                    .options(CodeEditorOptions {
                        save_on_blur: true,
                        ..CodeEditorOptions::of(CodeLanguage::Json)
                    })
                    .saved(lens!(Settings => saved))
                    .check(|_: &Settings, text: &str| json_problems(text))
                    .on_change(|_: &mut Settings, cx| cx.add(&FORM_SETTINGS))
                    .on_save(|settings: &mut Settings, cx| {
                        if json_problems(&settings.json).is_empty() {
                            settings.saved.clone_from(&settings.json);
                            CodeEditorAt::new(&SETTINGS).saved(cx, &settings.saved);
                        }
                    })
                    .handle(SETTINGS)
                    .handle(FORM_SETTINGS),
                notes: CodeEditor::new(lens!(Settings => notes), lens!(Settings => notes_view))
                    .options(CodeEditorOptions::of(CodeLanguage::Markdown)),
                preview: MarkdownPreview::following("form:notes").in_step(|settings: &Settings| settings.in_step),
            }),
            shown: MarkdownPreview::of(|settings: &Settings| format!("**{}**", settings.saved))
                .label("shown")
                .placeholder("empty")
                .images_from_other_sites(true),
            by_path: Container::empty().on("click", |_: &mut Settings, cx| {
                let editor = CodeEditorAt::new("form:settings");
                editor.saved(cx, "{}");
                editor.problems(cx, &[]).expect("no problems are told");
            }),
            saved_nowhere: Container::empty().on("click", |_: &mut Settings, cx| {
                CodeEditorAt::new(&ABSENT).saved(cx, "{}");
            }),
            problems_nowhere: Container::empty().on("click", |_: &mut Settings, cx| {
                CodeEditorAt::new(&ABSENT)
                    .problems(cx, &[])
                    .expect("no problems are told");
            }),
        })
    }
}

#[template("templates/code_editor_wrong.html")]
struct WrongView;

struct WrongPage;

impl Page for WrongPage {
    type Params = ();
    type State = Settings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings::default())
    }

    fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(WrongView {
            wrong: MarkdownPreview::of(|_: &Settings| String::new()),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .add("en", "shown = What is saved\nempty = Nothing saved")
        .widget_texts(&["en", "de"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<SettingsPage>("/settings")
        .mount::<WrongPage>("/wrong")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SettingsPage>(()).await;
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

#[tokio::test]
async fn the_editor_tells_whether_its_text_has_changes_not_saved() {
    let mut tester = page().await;
    tester.assert_status(StatusCode::OK);
    let settings = written(&tester, "form:settings");
    for part in [
        r#"data-antilia-code-key="bails-form:settings""#,
        r#"data-modified="false""#,
        r#"&quot;saveOnBlur&quot;:true"#,
    ] {
        assert!(settings.contains(part), "{part} in {settings}");
    }
    assert!(!settings.contains("data-antilia-code-saved") && !settings.contains("data-antilia-code-errors"));
    assert!(
        !written(&tester, "form:notes").contains("data-modified"),
        "without a text saved, the browser tells"
    );
    tester
        .fire_with("form:settings", CHANGE_EVENT, &[("text", "{ \"theme\": \"dusk\" }")])
        .await;
    tester.assert_updated("form:settings");
    let settings = written(&tester, "form:settings");
    for part in [
        r#"data-modified="true""#,
        r#"data-antilia-code-saved="{ &quot;theme&quot;: &quot;ocean&quot; }""#,
    ] {
        assert!(settings.contains(part), "{part} in {settings}");
    }
    assert!(tester.calls().is_empty(), "a change checks nothing");
    tester.fire(SAVE_PATH, SAVE_EVENT).await;
    tester.assert_status(StatusCode::OK);
    let calls = tester.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0].name, ERRORS_CALL);
    assert_eq!(calls[0].args, vec![json!("bails-form:settings"), json!([])]);
    assert_eq!(calls[1].name, SAVED_CALL);
    assert_eq!(
        calls[1].args,
        vec![json!("bails-form:settings"), json!("{ \"theme\": \"dusk\" }")]
    );
    tester.reload().await;
    let settings = written(&tester, "form:settings");
    assert!(settings.contains(r#"data-modified="false""#), "{settings}");
}

const SAVE_PATH: &str = "form:settings";

#[tokio::test]
async fn an_editor_without_a_handler_of_its_focus_leaves_the_page_as_it_is() {
    let mut tester = page().await;
    tester.fire("form:settings", FOCUS_EVENT).await;
    tester.assert_status(StatusCode::OK);
    let answer = tester.ajax_answer().expect("an answer to the script");
    assert_eq!(answer.redirect, None, "the page does not render anew");
    assert!(answer.updates.is_empty(), "{answer:?}");
}

#[tokio::test]
async fn an_editor_is_named_by_its_path_too_and_one_nothing_carries_fails_the_event() {
    let mut tester = page().await;
    tester.fire("by_path", "click").await;
    let calls = tester.calls();
    assert_eq!(calls[0].args, [json!("bails-form:settings"), json!("{}")]);
    assert_eq!(calls[1].args, [json!("bails-form:settings"), json!([])]);
    for button in ["saved_nowhere", "problems_nowhere"] {
        let mut tester = page().await;
        tester.fire(button, "click").await;
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[tokio::test]
async fn the_problems_the_check_finds_show_as_it_is_written_and_as_the_user_leaves_it() {
    let mut tester = page().await;
    tester
        .fire_with(
            "form:settings",
            BLUR_EVENT,
            &[("text", "{ \"theme\": \"😀\",\n  \"size\": 4 5 }")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, ERRORS_CALL);
    assert_eq!(
        calls[0].args,
        vec![
            json!("bails-form:settings"),
            json!([[29, 30, "Line 2, column 13: ',' or '}' was expected, not '5'."]])
        ]
    );
    tester.reload().await;
    let settings = written(&tester, "form:settings");
    assert!(
        settings.contains(
            r#"data-antilia-code-errors="[[29,30,&quot;Line 2, column 13: ',' or '}' was expected, not '5'.&quot;]]""#
        ),
        "{settings}"
    );
    tester
        .fire_with("form:settings", SAVE_EVENT, &[("text", "{ \"size\": 4 }")])
        .await;
    let calls = tester.calls();
    assert_eq!(calls[0].args[1], json!([]), "a text without problems takes them away");
    assert_eq!(calls[1].name, SAVED_CALL);
}

#[tokio::test]
async fn the_problems_are_told_in_the_language_of_the_request() {
    let mut tester = page().await;
    tester.set_header(http::header::ACCEPT_LANGUAGE, "de");
    tester.fire_with("form:settings", BLUR_EVENT, &[("text", "[1,")]).await;
    assert_eq!(
        tester.calls()[0].args[1],
        json!([[3, 3, "Zeile 1, Spalte 4: das JSON endet zu früh."]])
    );
}

#[test]
fn the_json_reader_finds_the_first_problem_where_it_is() {
    for valid in [
        "{}",
        "[]",
        " 0 ",
        "-0.5e+10",
        "\"\\u00e9\\n\"",
        r#"{ "a": [1, true, false, null, { "b": "😀" }], "c": -12.5E3 }"#,
    ] {
        assert!(json_problems(valid).is_empty(), "{valid}");
    }
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert!(json_problems(&deep).is_empty(), "no recursion, however deep");
    for (text, problem, from, to, column, found) in [
        ("", JsonProblem::End, 0, 0, 1_usize, None),
        ("{\"a\":", JsonProblem::End, 5, 5, 6, None),
        ("x", JsonProblem::Value, 0, 1, 1, Some("'x'")),
        ("tru e", JsonProblem::Value, 3, 4, 4, Some("' '")),
        ("{ 1 }", JsonProblem::Name, 2, 3, 3, Some("'1'")),
        ("{ \"a\", 1 }", JsonProblem::Colon, 5, 6, 6, Some("','")),
        ("{ \"a\": 1 ]", JsonProblem::ObjectNext, 9, 10, 10, Some("']'")),
        ("{ \"a\": 1, }", JsonProblem::Name, 10, 11, 11, Some("'}'")),
        ("[1 2]", JsonProblem::ArrayNext, 3, 4, 4, Some("'2'")),
        ("[1,]", JsonProblem::Value, 3, 4, 4, Some("']'")),
        ("{} {}", JsonProblem::Trailing, 3, 4, 4, Some("'{'")),
        ("\"a\u{1}\"", JsonProblem::String, 2, 3, 3, Some("U+0001")),
        ("\"\\x\"", JsonProblem::String, 2, 3, 3, Some("'x'")),
        ("\"😀\\u12g4\"", JsonProblem::String, 7, 8, 7, Some("'g'")),
        ("01", JsonProblem::Trailing, 1, 2, 2, Some("'1'")),
        ("1.e5", JsonProblem::Number, 2, 3, 3, Some("'e'")),
        ("-", JsonProblem::End, 1, 1, 2, None),
        ("[😀]", JsonProblem::Value, 1, 3, 2, Some("'😀'")),
    ] {
        let mut args = Args::new().with("line", 1_usize).with("column", column);
        if let Some(found) = found {
            args = args.with("found", found);
        }
        assert_eq!(
            json_problems(text),
            vec![CodeProblem {
                from,
                to,
                key: problem.key().into(),
                args
            }],
            "{text}"
        );
    }
    let problems = json_problems("{\n  \"é\": 1\n  \"b\": 2 }");
    assert_eq!(
        problems[0].args,
        Args::new()
            .with("line", 3_usize)
            .with("column", 3_usize)
            .with("found", "'\"'")
    );
}

#[tokio::test]
async fn a_preview_follows_its_editor_or_shows_the_servers_text() {
    let tester = page().await;
    let preview = written(&tester, "form:preview");
    for part in [
        r#"class="antilia-markdown-preview""#,
        r#"data-antilia-markdown-preview="{&quot;editor&quot;:&quot;bails-form:notes&quot;,&quot;step&quot;:false,&quot;placeholder&quot;:&quot;Nothing to preview&quot;}""#,
        r#"data-bails-widget=""#,
        r#"role="region""#,
        r#"aria-label="Preview""#,
        r#"tabindex="0""#,
        "></div>",
    ] {
        assert!(preview.contains(part), "{part} in {preview}");
    }
    assert!(
        written(&tester, "form:notes").contains(r#"data-antilia-code-key="bails-form:notes""#),
        "the preview finds its editor by its key"
    );
    let shown = written(&tester, "shown");
    for part in [
        r#"&quot;text&quot;:&quot;**{ \&quot;theme\&quot;: \&quot;ocean\&quot; }**&quot;"#,
        r#"&quot;placeholder&quot;:&quot;Nothing saved&quot;,&quot;otherSites&quot;:true}"#,
        r#"aria-label="What is saved""#,
    ] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    let html = tester.html();
    for asset in ["/_bails/widgets/modules/code-editor-", "/_bails/widgets/code-editor-"] {
        assert!(html.contains(asset), "{asset} is in the head");
    }
}

#[tokio::test]
async fn a_preview_needs_a_div_of_its_own() {
    let mut tester = page().await;
    tester.start::<WrongPage>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
