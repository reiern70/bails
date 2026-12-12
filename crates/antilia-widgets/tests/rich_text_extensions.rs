//! The features of the page's own of the rich text editor (#559): the HTML they write kept by the policy, their names
//! in the options, their tools at the end of the toolbar, and their events heard within their caps.

use antilia_widgets::rich_text::{
    EXTENSION_EVENT, MOST_EXTENSION_VALUE, RichTextEditor, RichTextEditorOptions, RichTextExtension, RichTextFormat,
    RichTextState, RichTextTool, Values,
};
use antilia_widgets::{RichTextFeature, RichTextPolicy, WidgetTextsExt};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

fn keys() -> RichTextExtension {
    RichTextExtension::new("kbd")
        .elements(&["kbd"])
        .attribute("data-key", Values::OneOf(vec!["ctrl".to_owned()]), &["kbd"])
        .tool("key-tool", r#"<rect x="2" y="6" width="20" height="12" rx="2"/>"#)
}

fn outline() -> RichTextExtension {
    RichTextExtension::new("outline")
}

#[test]
fn the_policy_keeps_the_html_of_the_features_of_the_page_s_own() {
    let html = r#"<p>Press <kbd data-key="ctrl" title="x">Ctrl</kbd> <kbd data-key="alt">Alt</kbd></p>"#;
    let plain = RichTextPolicy::of([RichTextFeature::Bold]).clean(html);
    assert_eq!(plain.html.as_str(), "<p>Press Ctrl Alt</p>");
    let kept = RichTextPolicy::of([RichTextFeature::Bold])
        .extensions([keys()])
        .clean(html);
    assert_eq!(
        kept.html.as_str(),
        r#"<p>Press <kbd data-key="ctrl">Ctrl</kbd> <kbd>Alt</kbd></p>"#
    );
    assert_eq!(kept.report.names(), ["data-key", "title"]);
    let options = RichTextEditorOptions {
        extensions: vec![keys()],
        ..RichTextEditorOptions::default()
    };
    assert!(options.policy().clean("<kbd>K</kbd>").report.is_empty());
    let markdown = RichTextEditorOptions {
        format: RichTextFormat::Markdown,
        ..options
    };
    assert_eq!(markdown.policy().clean("<kbd>K</kbd>").html.as_str(), "K");
}

#[test]
#[should_panic(expected = "a letter, then letters and digits")]
fn a_feature_s_name_is_checked() {
    let _ = RichTextExtension::new("no-dash");
}

#[template("templates/rich_text_extensions.html")]
struct ExtensionsView;

#[derive(Default, Serialize, Deserialize)]
struct Articles {
    article: String,
    article_state: RichTextState,
    notes: String,
    notes_state: RichTextState,
    heard: Vec<String>,
}

struct ExtensionsPage;

impl Page for ExtensionsPage {
    type Params = ();
    type State = Articles;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Articles> {
        Ok(Articles {
            article: "<p>Press <kbd>Ctrl</kbd></p>".to_owned(),
            notes: "Notes".to_owned(),
            ..Articles::default()
        })
    }

    fn build(_articles: &Articles) -> Box<dyn Component<Articles>> {
        Box::new(ExtensionsView {
            article: RichTextEditor::new(lens!(Articles => article), lens!(Articles => article_state))
                .options(RichTextEditorOptions {
                    toolbar: vec![vec![RichTextTool::Bold]],
                    extensions: vec![keys(), outline()],
                    ..RichTextEditorOptions::default()
                })
                .on_extension_event("outline", |articles: &mut Articles, cx, value: &serde_json::Value| {
                    articles.heard.push(value.to_string());
                    cx.add("heard");
                }),
            notes: RichTextEditor::new(lens!(Articles => notes), lens!(Articles => notes_state)).options(
                RichTextEditorOptions {
                    format: RichTextFormat::Markdown,
                    extensions: vec![keys()],
                    ..RichTextEditorOptions::default()
                },
            ),
            heard: Label::new(|articles: &Articles| articles.heard.join(" | ")).with_markup_id(),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .add("en", "key-tool = Keyboard key")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ExtensionsPage>("/")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ExtensionsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn the_features_are_named_in_the_options_and_their_tools_end_the_toolbar() {
    let tester = page().await;
    let article = tester.element("article").expect("the editor").html().to_owned();
    assert!(
        article.contains("&quot;extensions&quot;:[&quot;kbd&quot;,&quot;outline&quot;]"),
        "{article}"
    );
    assert!(
        article.contains(r#"data-tool="bold" title="Bold" aria-label="Bold" tabindex="-1" aria-pressed="false">"#),
        "{article}"
    );
    assert!(
        article.contains(concat!(
            r#"</div><div class="antilia-rich-text-group" role="group"><button type="button" "#,
            r#"class="antilia-rich-text-tool" data-extension="" data-tool="kbd" title="Keyboard key" "#,
            r#"aria-label="Keyboard key" tabindex="-1" aria-pressed="false"><svg viewBox="0 0 24 24""#,
            r#" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="2" "#,
            r#"stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">"#,
            r#"<rect x="2" y="6" width="20" height="12" rx="2"></rect></svg></button></div></div>"#,
        )),
        "{article}"
    );
    assert!(
        article.contains(&format!(
            "data-bails-on-{EXTENSION_EVENT}=\"/?e=article.{EXTENSION_EVENT}\""
        )),
        "{article}"
    );
    let notes = tester.element("notes").expect("the editor").html().to_owned();
    assert!(
        !notes.contains("extensions") && !notes.contains("data-extension"),
        "{notes}"
    );
    assert!(!notes.contains(EXTENSION_EVENT), "{notes}");
}

#[tokio::test]
async fn an_event_of_the_page_s_own_is_heard_within_its_cap() {
    let mut tester = page().await;
    tester
        .fire_with(
            "article",
            EXTENSION_EVENT,
            &[("name", "outline"), ("value", r#"{"headings":["One","Two"]}"#)],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("heard");
    assert_eq!(
        tester.element("heard").expect("heard").text(),
        r#"{"headings":["One","Two"]}"#
    );
    let long = format!("\"{}\"", "a".repeat(MOST_EXTENSION_VALUE));
    for params in [
        [("name", "other"), ("value", "1")],
        [("name", "outline"), ("value", "{not json")],
        [("name", "outline"), ("value", long.as_str())],
    ] {
        let mut tester = page().await;
        tester.fire_with("article", EXTENSION_EVENT, &params).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}
