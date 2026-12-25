//! The code editor (#421): what the server writes for the module and without JavaScript, the text and the view the
//! browser sends kept in the page state, what a read only editor keeps, and what is refused.

use antilia_widgets::code_editor::{BLUR_EVENT, CHANGE_EVENT, FOCUS_EVENT, SAVE_EVENT, line_column};
use antilia_widgets::{
    CodeEditor, CodeEditorOptions, CodeLanguage, CodeRange, CodeView, ResizableSize, ResizeAxis, WidgetTextsExt,
};
use bails::form::Length;
use bails::text::Texts;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const KNOWN: Handle = Handle::new();

#[template("templates/code_editor.html")]
struct EditorsView;

#[derive(Default, Serialize, Deserialize)]
struct Sources {
    java: String,
    java_view: CodeView,
    notes: String,
    notes_view: CodeView,
    locked: String,
    locked_view: CodeView,
    grammar: String,
    grammar_view: CodeView,
    heard: Vec<String>,
    saved: String,
}

struct EditorsPage;

impl Page for EditorsPage {
    type Params = ();
    type State = Sources;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Sources> {
        Ok(Sources {
            java: "class Order {\nint total;\n}\n".to_owned(),
            notes: "\n# Notes\nÜber 😀 <b>".to_owned(),
            locked: "fixed".to_owned(),
            ..Sources::default()
        })
    }

    fn build(_sources: &Sources) -> Box<dyn Component<Sources>> {
        let heard = |what: &'static str| {
            move |sources: &mut Sources, cx: &mut bails::EventContext<'_>| {
                sources.heard.push(what.to_owned());
                cx.add(&KNOWN);
            }
        };
        Box::new(EditorsView {
            form: Form::new(editors_view::Form {
                source: CodeEditor::new(lens!(Sources => java), lens!(Sources => java_view))
                    .options(CodeEditorOptions {
                        tab_size: 2,
                        ..CodeEditorOptions::of(CodeLanguage::Java)
                    })
                    .max_length(100)
                    .height_between(80, Some(600))
                    .on_change(heard("change"))
                    .on_focus(heard("focus"))
                    .on_blur(heard("blur"))
                    .on_save(|sources: &mut Sources, cx| {
                        sources.saved = sources.java.clone();
                        sources.heard.push("save".to_owned());
                        cx.add(&KNOWN);
                    }),
                notes: CodeEditor::new(lens!(Sources => notes), lens!(Sources => notes_view))
                    .options_with(|sources: &Sources| CodeEditorOptions {
                        language: CodeLanguage::Markdown,
                        line_numbers: false,
                        folding: false,
                        wrap: true,
                        read_only: sources.heard.iter().any(|each| each == "save"),
                        resize: if sources.heard.iter().any(|each| each == "blur") {
                            None
                        } else {
                            Some(ResizeAxis::Both)
                        },
                        ..CodeEditorOptions::default()
                    })
                    .validator(Length::max(12))
                    .validator(Length::max(40))
                    .label("notes")
                    .placeholder("empty"),
                save: Button::new(|sources: &mut Sources, cx| {
                    sources.heard.push("submit".to_owned());
                    cx.add(&KNOWN);
                }),
            }),
            locked: CodeEditor::new(lens!(Sources => locked), lens!(Sources => locked_view))
                .options(CodeEditorOptions {
                    read_only: true,
                    selectable: false,
                    resize: None,
                    ..CodeEditorOptions::default()
                })
                .enabled_when(|_: &Sources| false),
            grammar: CodeEditor::new(lens!(Sources => grammar), lens!(Sources => grammar_view))
                .options(CodeEditorOptions::of(CodeLanguage::scripted("log", "/log.js"))),
            known: Label::new(|sources: &Sources| {
                let view = &sources.java_view;
                let (line, column) = line_column(&sources.java, view.main_range().head);
                format!(
                    "{} | {:?} | line {line} column {column} selected {} top {} left {} | {:?} | {} | saved {:?}",
                    sources.java.escape_debug(),
                    sources.heard,
                    view.selected(),
                    view.top,
                    view.left,
                    view.size,
                    sources.notes.escape_debug(),
                    sources.saved,
                )
            })
            .handle(KNOWN),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .add("en", "notes = The notes\nempty = Nothing yet")
        .widget_texts(&["en", "de"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<EditorsPage>("/editors")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<EditorsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

fn known(tester: &Tester) -> String {
    tester.element("known").expect("the known is there").text().to_owned()
}

#[tokio::test]
async fn an_editor_writes_its_text_area_options_view_and_events() {
    let tester = page().await;
    let source = written(&tester, "form:source");
    for part in [
        r#"class="sources antilia-resizable antilia-resizable-vertical""#,
        r#"data-antilia-code-editor="{&quot;language&quot;:&quot;java&quot;,&quot;lineNumbers&quot;:true,&quot;folding&quot;:true,&quot;readOnly&quot;:false,&quot;selectable&quot;:true,&quot;wrap&quot;:false,&quot;tabSize&quot;:2,&quot;disabled&quot;:false,&quot;saveOnBlur&quot;:false,&quot;placeholder&quot;:null,&quot;label&quot;:null,&quot;phrases&quot;:{"#,
        r#"&quot;Find&quot;:&quot;Find&quot;"#,
        r#"&quot;replaced $ matches&quot;:&quot;replaced $ matches&quot;"#,
        r#"data-antilia-code-view="{&quot;ranges&quot;:[],&quot;main&quot;:0,&quot;top&quot;:0,&quot;left&quot;:0}""#,
        r#"data-bails-widget=""#,
        r#"data-antilia-handle-label="Drag, or use the arrow keys, to resize the editor""#,
        r#"data-antilia-min-height="80""#,
        r#"data-antilia-max-height="600""#,
        r#"data-bails-on-resize="/editors?e=form:source.resize""#,
        r#"data-bails-on-code-change="/editors?e=form:source.code-change""#,
        r#"data-bails-on-code-focus="/editors?e=form:source.code-focus""#,
        r#"data-bails-on-code-blur="/editors?e=form:source.code-blur""#,
        r#"data-bails-on-code-save="/editors?e=form:source.code-save""#,
        r#"<textarea class="antilia-code-editor-field" bails:path="form:source" id="order-text" name="source" maxlength="100" spellcheck="false">class Order {"#,
        "</textarea></div>",
    ] {
        assert!(source.contains(part), "{part} in {source}");
    }
    let notes = written(&tester, "form:notes");
    for part in [
        r#"antilia-resizable-both"#,
        r#"&quot;language&quot;:&quot;markdown&quot;,&quot;lineNumbers&quot;:false,&quot;folding&quot;:false"#,
        r#"&quot;wrap&quot;:true"#,
        r#"&quot;placeholder&quot;:&quot;Nothing yet&quot;,&quot;label&quot;:&quot;The notes&quot;"#,
        r#"data-antilia-min-width="160""#,
        r#"aria-label="The notes">"#,
        "# Notes\nÜber 😀 &lt;b&gt;</textarea>",
    ] {
        assert!(notes.contains(part), "{part} in {notes}");
    }
    assert!(
        tester.html().contains("aria-label=\"The notes\">\n\n# Notes"),
        "a text that starts with a line break gets another, which the browser drops"
    );
    let locked = written(&tester, "locked");
    for part in [
        "antilia-code-editor-readonly antilia-code-editor-unselectable antilia-code-editor-disabled",
        r#"&quot;disabled&quot;:true"#,
        r#" readonly="" disabled="">fixed</textarea>"#,
    ] {
        assert!(locked.contains(part), "{part} in {locked}");
    }
    assert!(
        !locked.contains("data-bails-on-") && !locked.contains("antilia-resizable"),
        "{locked}"
    );
    assert!(written(&tester, "grammar").contains(r#"&quot;language&quot;:&quot;log&quot;"#));
    let html = tester.html();
    for asset in [
        "/_bails/widgets/modules/code-editor-",
        "/_bails/widgets/modules/resizable-",
        "/_bails/widgets/code-editor-",
        "<script type=\"module\" src=\"/log.js\"",
    ] {
        assert!(html.contains(asset), "{asset} is in the head");
    }
}

#[tokio::test]
async fn only_a_save_veils_the_page() {
    let tester = page().await;
    let source = written(&tester, "form:source");
    for event in ["code-change", "code-focus", "code-blur", "resize"] {
        let part = format!("&quot;{event}&quot;:{{&quot;nv&quot;:true}}");
        assert!(source.contains(&part), "{part} in {source}");
    }
    assert!(!source.contains("&quot;code-save&quot;:{"), "{source}");
}

#[tokio::test]
async fn the_phrases_are_in_the_language_of_the_request() {
    let mut tester = page().await;
    tester.set_header(http::header::ACCEPT_LANGUAGE, "de");
    tester.reload().await;
    let source = written(&tester, "form:source");
    for part in [
        r#"&quot;Find&quot;:&quot;Suchen&quot;"#,
        r#"&quot;replaced $ matches&quot;:&quot;$ Treffer ersetzt&quot;"#,
        "Ziehen oder die Pfeiltasten nutzen",
    ] {
        assert!(source.contains(part), "{part} in {source}");
    }
}

#[tokio::test]
async fn the_text_and_the_view_sent_are_kept_and_heard() {
    let mut tester = page().await;
    tester.fire("form:source", FOCUS_EVENT).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("known");
    tester.assert_not_updated("form:source");
    tester
        .fire_with(
            "form:source",
            CHANGE_EVENT,
            &[
                ("text", "class Order {\nlong total;\n}\n"),
                ("ranges", "18:22,0:5"),
                ("main", "0"),
                ("top", "40"),
                ("left", "3"),
            ],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        known(&tester),
        r#"class Order {\nlong total;\n}\n | ["focus", "change"] | line 2 column 9 selected 9 top 40 left 3 | ResizableSize { width: None, height: None } | \n# Notes\nÜber 😀 <b> | saved """#
    );
    tester
        .fire_with("form:source", CHANGE_EVENT, &[("ranges", "2:2"), ("top", "0")])
        .await;
    assert!(known(&tester).starts_with(
        r#"class Order {\nlong total;\n}\n | ["focus", "change", "change"] | line 1 column 3 selected 0 top 0"#
    ));
    tester.fire_with("form:source", "resize", &[("height", "9000")]).await;
    assert!(known(&tester).contains("height: Some(600)"), "{}", known(&tester));
    tester
        .fire_with(
            "form:source",
            SAVE_EVENT,
            &[("text", "class A {}"), ("ranges", "10:10")],
        )
        .await;
    tester
        .fire_with("form:source", BLUR_EVENT, &[("ranges", "10:10")])
        .await;
    let now = known(&tester);
    assert!(
        now.starts_with(r#"class A {} | ["focus", "change", "change", "change", "save", "blur"] | line 1 column 11"#),
        "{now}"
    );
    assert!(now.ends_with(r#"saved "class A {}""#), "{now}");
    tester.reload().await;
    let source = written(&tester, "form:source");
    for part in [
        r#"data-antilia-code-view="{&quot;ranges&quot;:[[10,10]],&quot;main&quot;:0,&quot;top&quot;:0,&quot;left&quot;:0}""#,
        r#"data-antilia-height="600""#,
        ">class A {}</textarea>",
    ] {
        assert!(source.contains(part), "{part} in {source}");
    }
}

#[tokio::test]
async fn the_view_counts_as_the_browser_does_and_resets() {
    let text = "a😀\nbc";
    assert_eq!(line_column(text, 0), (1, 1));
    assert_eq!(line_column(text, 3), (1, 3));
    assert_eq!(line_column(text, 4), (2, 1));
    assert_eq!(line_column(text, 99), (2, 3));
    let mut view = CodeView {
        ranges: vec![CodeRange { anchor: 4, head: 1 }, CodeRange { anchor: 5, head: 5 }],
        main: 1,
        top: 30,
        left: 2,
        size: ResizableSize::height(200),
        revision: 0,
    };
    assert_eq!(view.selected(), 3);
    assert_eq!(view.main_range(), CodeRange { anchor: 5, head: 5 });
    view.reset();
    assert_eq!(
        view,
        CodeView {
            size: ResizableSize::height(200),
            revision: 1,
            ..CodeView::default()
        }
    );
}

#[tokio::test]
async fn a_view_reset_writes_the_editor_anew() {
    let mut tester = page().await;
    let before = written(&tester, "form:source");
    tester
        .fire_with("form:source", CHANGE_EVENT, &[("ranges", "3:3")])
        .await;
    tester.reload().await;
    let version = |html: &str| {
        html.split("data-bails-widget=\"")
            .nth(1)
            .unwrap_or("")
            .split('"')
            .next()
            .unwrap_or("")
            .to_owned()
    };
    assert_eq!(
        version(&before),
        version(&written(&tester, "form:source")),
        "the view is not in the version"
    );
    let mut kept = Sources::default();
    kept.java_view.reset();
    assert_eq!(kept.java_view.revision, 1);
}

#[tokio::test]
async fn a_change_of_the_edge_it_resizes_by_writes_the_editor_anew() {
    let mut tester = page().await;
    let before = written(&tester, "form:notes");
    tester.fire_with("form:source", BLUR_EVENT, &[("ranges", "0:0")]).await;
    tester.reload().await;
    let after = written(&tester, "form:notes");
    assert!(!after.contains("antilia-resizable"), "{after}");
    assert_ne!(widget_version(&before), widget_version(&after));
}

/// The version of the widget `html` writes.
fn widget_version(html: &str) -> String {
    html.split("data-bails-widget=\"")
        .nth(1)
        .unwrap_or("")
        .split('"')
        .next()
        .unwrap_or("")
        .to_owned()
}

#[tokio::test]
async fn the_form_posts_the_text_and_a_read_only_editor_keeps_its_own() {
    let mut tester = page().await;
    tester
        .form("form")
        .fill("source", "class B {}")
        .fill("notes", "new notes")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    assert!(now.starts_with(r#"class B {} | ["submit"]"#), "{now}");
    assert!(now.contains("| new notes |"), "{now}");

    tester.fire_with("form:source", SAVE_EVENT, &[("ranges", "0:0")]).await;
    tester
        .fire_with(
            "form:notes",
            CHANGE_EVENT,
            &[("text", "sent while read only"), ("ranges", "0:0")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .form("form")
        .fill("source", "class C {}")
        .fill("notes", "posted while read only")
        .submit_with("save")
        .await;
    let now = known(&tester);
    assert!(now.starts_with("class C {}"), "{now}");
    assert!(now.contains("| new notes |"), "{now}");
}

#[tokio::test]
async fn an_editor_takes_the_length_of_its_validators_a_line_break_counting_as_one() {
    let mut tester = page().await;
    assert!(written(&tester, "form:notes").contains(r#" maxlength="12" "#));

    for (text, taken) in [("12345\r\n678901", true), ("12345\r\n6789012", false)] {
        let mut tester = page().await;
        tester.form("form").fill("notes", text).submit_with("save").await;
        assert_eq!(known(&tester).contains(r#"["submit"]"#), taken, "{text:?}");
    }

    let lines = format!("{}\r\n{}", "x".repeat(50), "x".repeat(49));
    tester
        .fire_with("form:source", CHANGE_EVENT, &[("text", lines.as_str())])
        .await;
    tester.assert_status(StatusCode::OK);
}

#[tokio::test]
async fn what_is_no_text_or_view_is_refused() {
    let long = "x".repeat(101);
    for fields in [
        vec![("text", long.as_str())],
        vec![("ranges", "1:2:3")],
        vec![("ranges", "0:999")],
        vec![("ranges", "a:1")],
        vec![("ranges", "0:0"), ("main", "1")],
        vec![("top", "-1")],
        vec![("left", "10000001")],
    ] {
        let mut tester = page().await;
        tester.fire_with("form:source", CHANGE_EVENT, &fields).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
    let many = (0..101).map(|_| "0:0").collect::<Vec<_>>().join(",");
    let mut tester = page().await;
    tester
        .fire_with("form:source", CHANGE_EVENT, &[("ranges", many.as_str())])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
    let mut tester = page().await;
    tester.fire_with("grammar", "resize", &[("height", "200")]).await;
    tester.assert_status(StatusCode::OK);
}
