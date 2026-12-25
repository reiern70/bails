//! The rich text editor in JSON (#1224): its format and every feature sent to the module, and the document the
//! browser sends or the form posts kept but for what its features do not write, cleaned by the policy or a
//! sanitizer of the page's own.

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::rich_text::{
    CHANGE_EVENT, CleanedJson, CleaningReport, JsonSanitizer, RichTextCleaning, RichTextEditor, RichTextEditorOptions,
    RichTextFeature, RichTextFormat, RichTextState,
};
use bails::text::Texts;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const KNOWN: Handle = Handle::new();

#[template("templates/rich_text_markdown.html")]
struct NotesView;

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    notes: String,
    notes_state: RichTextState,
    own: String,
    own_state: RichTextState,
    heard: Vec<String>,
}

struct NotesPage;

/// Keeps no document, as a sanitizer of a page's own may.
struct NoDocuments;

impl JsonSanitizer for NoDocuments {
    fn clean(&self, json: &str) -> CleanedJson {
        let mut report = CleaningReport::default();
        if !json.is_empty() {
            report.add_element("doc");
        }
        CleanedJson {
            json: String::new(),
            report,
        }
    }
}

const NOTES: &str = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"<one>","marks":[{"type":"underline"}]}]}]}"#;

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes {
            notes: NOTES.to_owned(),
            ..Notes::default()
        })
    }

    fn build(_notes: &Notes) -> Box<dyn Component<Notes>> {
        let json = RichTextEditorOptions {
            format: RichTextFormat::Json,
            cleaning: RichTextCleaning::Report,
            ..RichTextEditorOptions::default()
        };
        Box::new(NotesView {
            form: Form::new(notes_view::Form {
                notes: RichTextEditor::new(lens!(Notes => notes), lens!(Notes => notes_state))
                    .options(json.clone())
                    .on_cleaned(|notes: &mut Notes, cx, report: &CleaningReport| {
                        notes.heard.push(format!("cleaned {report}"));
                        cx.add(&KNOWN);
                    })
                    .on_change(|_: &mut Notes, cx| cx.add(&KNOWN)),
                own: RichTextEditor::new(lens!(Notes => own), lens!(Notes => own_state))
                    .options(json)
                    .json_sanitizer(NoDocuments),
                save: Button::new(|notes: &mut Notes, cx: &mut bails::EventContext<'_>| {
                    notes.heard.push("submit".to_owned());
                    cx.add(&KNOWN);
                }),
            }),
            known: Label::new(|notes: &Notes| format!("{} | {:?} | {:?}", notes.notes, notes.own, notes.heard))
                .handle(KNOWN),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<NotesPage>("/notes")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<NotesPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn known(tester: &Tester) -> String {
    tester.element("known").expect("the known is there").text().to_owned()
}

#[tokio::test]
async fn a_json_editor_tells_its_format_and_offers_every_feature() {
    let tester = page().await;
    let notes = tester
        .element("form:notes")
        .expect("the editor is there")
        .html()
        .to_owned();
    assert!(notes.contains(r#"{&quot;format&quot;:&quot;json&quot;"#), "{notes}");
    assert!(notes.contains("&lt;one&gt;"), "the document escaped: {notes}");
    for feature in [
        RichTextFeature::Underline,
        RichTextFeature::TextAlign,
        RichTextFeature::TextColor,
    ] {
        let name = serde_json::to_string(&feature).expect("a name").replace('"', "&quot;");
        assert!(notes.contains(&name), "{name} in JSON: {notes}");
    }
    for tool in ["underline", "textColor", "alignLeft"] {
        assert!(notes.contains(&format!(r#"data-tool="{tool}""#)), "tool {tool}");
    }
}

#[tokio::test]
async fn the_document_sent_is_kept_but_what_it_may_not_hold() {
    let mut tester = page().await;
    tester
        .fire_with(
            "form:notes",
            CHANGE_EVENT,
            &[(
                "text",
                r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"run","marks":[{"type":"link","attrs":{"href":"javascript:steal()"}}]},{"type":"text","text":"!","marks":[{"type":"bold"}]}]},{"type":"script"}]}"#,
            )],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    let kept = r#"{"content":[{"content":[{"text":"run","type":"text"},{"marks":[{"type":"bold"}],"text":"!","type":"text"}],"type":"paragraph"}],"type":"doc"}"#;
    assert!(now.starts_with(kept), "{now}");
    assert!(now.ends_with(r#"["cleaned <link>, <script>"]"#), "{now}");
}

#[tokio::test]
async fn the_form_posts_json_cleaned_by_the_policy_or_by_a_sanitizer_of_its_own() {
    let mut tester = page().await;
    tester
        .form("form")
        .fill("notes", "<p>no document</p>")
        .fill("own", NOTES)
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(known(&tester), r#"| "" | ["submit"]"#);
}
