//! The rich text editor in Markdown (#422): its format and the features Markdown writes sent to the module, its tools,
//! and the Markdown the browser sends or the form posts kept as it is, but the addresses of its links and images that
//! may not be, cleaned by the policy or a sanitizer of the page's own.

use antilia_widgets::rich_text::{
    CHANGE_EVENT, CleanedMarkdown, CleaningReport, FOCUS_EVENT, MarkdownSanitizer, RichTextCleaning, RichTextEditor,
    RichTextEditorOptions, RichTextFormat, RichTextState,
};
use antilia_widgets::{RichTextFeature, WidgetTextsExt};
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

/// Takes every address out, as a sanitizer of a page's own may.
struct NoAddresses;

impl MarkdownSanitizer for NoAddresses {
    fn clean(&self, markdown: &str) -> CleanedMarkdown {
        let mut report = CleaningReport::default();
        if markdown.contains("](") {
            report.add_element("a");
        }
        CleanedMarkdown {
            markdown: markdown.replace("](", "] ("),
            report,
        }
    }
}

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes {
            notes: "# Notes\n\n- **one** <u>two</u>\n".to_owned(),
            ..Notes::default()
        })
    }

    fn build(_notes: &Notes) -> Box<dyn Component<Notes>> {
        let markdown = RichTextEditorOptions {
            format: RichTextFormat::Markdown,
            cleaning: RichTextCleaning::Report,
            ..RichTextEditorOptions::default()
        };
        Box::new(NotesView {
            form: Form::new(notes_view::Form {
                notes: RichTextEditor::new(lens!(Notes => notes), lens!(Notes => notes_state))
                    .options(markdown.clone())
                    .on_cleaned(|notes: &mut Notes, cx, report: &CleaningReport| {
                        notes.heard.push(format!("cleaned {report}"));
                        cx.add(&KNOWN);
                    })
                    .on_change(|_: &mut Notes, cx| cx.add(&KNOWN)),
                own: RichTextEditor::new(lens!(Notes => own), lens!(Notes => own_state))
                    .options(markdown)
                    .markdown_sanitizer(NoAddresses),
                save: Button::new(|notes: &mut Notes, cx: &mut bails::EventContext<'_>| {
                    notes.heard.push("submit".to_owned());
                    cx.add(&KNOWN);
                }),
            }),
            known: Label::new(|notes: &Notes| {
                format!(
                    "{:?} | {:?} | {:?} | {}",
                    notes.notes, notes.own, notes.heard, notes.notes_state.cleaned
                )
            })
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
async fn a_markdown_editor_tells_its_format_and_offers_what_markdown_writes() {
    let tester = page().await;
    let notes = tester
        .element("form:notes")
        .expect("the editor is there")
        .html()
        .to_owned();
    for part in [
        r#"data-antilia-rich-text-editor="{&quot;format&quot;:&quot;markdown&quot;,&quot;features&quot;:[&quot;heading&quot;,&quot;bold&quot;,&quot;italic&quot;,&quot;strike&quot;,&quot;code&quot;,&quot;link&quot;,"#,
        r#"data-tool="bold""#,
        r#"data-tool="taskList""#,
        "># Notes\n\n- **one** &lt;u&gt;two&lt;/u&gt;\n</textarea>",
    ] {
        assert!(notes.contains(part), "{part} in {notes}");
    }
    for feature in [
        RichTextFeature::Underline,
        RichTextFeature::Superscript,
        RichTextFeature::Subscript,
        RichTextFeature::TextColor,
        RichTextFeature::TextBackground,
        RichTextFeature::TextAlign,
    ] {
        let name = serde_json::to_string(&feature).expect("a name");
        let sent = name.replace('"', "&quot;");
        assert!(!notes.contains(&sent), "no {name} in Markdown: {notes}");
    }
    for tool in ["underline", "superscript", "textColor", "textBackground", "alignLeft"] {
        assert!(!notes.contains(&format!(r#"data-tool="{tool}""#)), "no tool {tool}");
    }
}

#[tokio::test]
async fn the_markdown_sent_is_kept_but_the_addresses_it_may_not_hold() {
    let mut tester = page().await;
    tester
        .fire_with(
            "form:notes",
            CHANGE_EVENT,
            &[(
                "text",
                "# Title\n\n[safe](https://a.org) [run](javascript&colon;steal()) ![far](https://b.org/c.png) \
                 ![here](/d.png) <b>bold</b>",
            )],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    let kept = r##""# Title\n\n[safe](https://a.org) [run](#) ![far](#) ![here](/d.png) <b>bold</b>""##;
    assert!(now.starts_with(kept), "{now}");
    assert!(now.ends_with(r#"| ["cleaned <a>, <img>"] | <a>, <img>"#), "{now}");
}

#[tokio::test]
async fn the_form_posts_markdown_cleaned_by_the_policy_or_by_a_sanitizer_of_its_own() {
    let mut tester = page().await;
    tester
        .form("form")
        .fill("notes", "*kept* [no](vbscript:x)")
        .fill("own", "[gone](https://a.org)")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    assert!(
        now.starts_with(r#""*kept* [no](#)" | "[gone] (https://a.org)" | ["submit"]"#),
        "{now}"
    );
}

#[tokio::test]
async fn the_focus_of_an_editor_that_hears_nothing_of_it_keeps_the_page() {
    let mut tester = page().await;
    tester.fire("form:own", FOCUS_EVENT).await;
    tester.assert_status(StatusCode::OK);
    assert!(
        tester
            .ajax_answer()
            .is_some_and(|answer| answer.redirect.is_none() && answer.updates.is_empty()),
        "{:?}",
        tester.ajax_answer()
    );
}
