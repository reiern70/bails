//! The features of the page's own of the rich text editor (#559): the HTML they write kept by the policy, their names
//! in the options, their tools where the toolbar names them or at its end, and their events heard within their caps.

use antilia_widgets::rich_text::{
    EXTENSION_EVENT, MOST_EXTENSION_VALUE, RichTextEditor, RichTextEditorOptions, RichTextExtension,
    RichTextExtensionTool, RichTextFormat, RichTextState, RichTextTool, Values,
};
use antilia_widgets::{RichTextFeature, RichTextPolicy, WidgetTextsExt};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const HEARD: Handle = Handle::new();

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
                    cx.add(&HEARD);
                }),
            notes: RichTextEditor::new(lens!(Articles => notes), lens!(Articles => notes_state)).options(
                RichTextEditorOptions {
                    format: RichTextFormat::Markdown,
                    extensions: vec![keys()],
                    ..RichTextEditorOptions::default()
                },
            ),
            heard: Label::new(|articles: &Articles| articles.heard.join(" | ")).handle(HEARD),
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

fn variables() -> RichTextExtension {
    RichTextExtension::new("variables")
        .node(
            "variable",
            vec![("name", Values::OneOf(vec!["customer".to_owned(), "7".to_owned()]))],
        )
        .mark("marked", Vec::new())
        .in_markdown()
        .options(serde_json::json!({ "names": ["customer"] }))
        .with_tool(RichTextExtensionTool::menu("variable", "variable-tool"))
        .with_tool(RichTextExtensionTool::action("today", "today-tool").shortcut("Mod-Shift-D"))
}

#[test]
fn the_json_keeps_the_nodes_and_the_marks_of_the_features_of_the_page_s_own() {
    let json = r#"{"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"variable","attrs":{"name":"customer","onclick":"x()"}},
        {"type":"variable","attrs":{"name":7}},
        {"type":"variable","attrs":{"name":"other"}},
        {"type":"variable","attrs":{"name":["customer"]}},
        {"type":"marked"},
        {"type":"text","text":"a","marks":[{"type":"marked"},{"type":"variable"}]}]}]}"#;
    let policy = RichTextPolicy::of([RichTextFeature::Bold]);
    assert_eq!(policy.clean_json(json).report.names(), ["<marked>", "<variable>"]);
    let kept = policy.extensions([variables()]).clean_json(json);
    let expected = r#"{"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"variable","attrs":{"name":"customer"}},
        {"type":"variable","attrs":{"name":7}},
        {"type":"variable"},
        {"type":"variable"},
        {"type":"text","text":"a","marks":[{"type":"marked"}]}]}]}"#;
    let read = |json: &str| serde_json::from_str::<serde_json::Value>(json).expect("JSON");
    assert_eq!(read(&kept.json), read(expected));
    assert_eq!(
        kept.report.names(),
        ["<marked>", "<variable>", "variable.name", "variable.onclick"]
    );
}

#[test]
fn a_feature_of_the_page_s_own_does_not_loosen_the_addresses_of_the_json() {
    let policy =
        RichTextPolicy::all().extensions([RichTextExtension::new("link").mark("link", vec![("href", Values::Any)])]);
    let cleaned = policy.clean_json(
        r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a","marks":[{"type":"link","attrs":{"href":"javascript:x()"}}]}]}]}"#,
    );
    assert!(!cleaned.json.contains("javascript"), "{}", cleaned.json);
}

#[template("templates/rich_text_extensions.html")]
struct PlacedView;

struct PlacedPage;

impl Page for PlacedPage {
    type Params = ();
    type State = Articles;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Articles> {
        Ok(Articles::default())
    }

    fn build(_articles: &Articles) -> Box<dyn Component<Articles>> {
        let bold = RichTextExtension::new("bold").with_tool(RichTextExtensionTool::toggle("bold", "own-bold"));
        Box::new(PlacedView {
            article: RichTextEditor::new(lens!(Articles => article), lens!(Articles => article_state)).options(
                RichTextEditorOptions {
                    toolbar: vec![vec![
                        RichTextTool::Bold,
                        RichTextTool::Own("variable"),
                        RichTextTool::Own("unknown"),
                        RichTextTool::Italic,
                        RichTextTool::Underline,
                    ]],
                    extensions: vec![variables(), bold, RichTextExtension::new("italic")],
                    ..RichTextEditorOptions::default()
                },
            ),
            notes: RichTextEditor::new(lens!(Articles => notes), lens!(Articles => notes_state)).options(
                RichTextEditorOptions {
                    format: RichTextFormat::Markdown,
                    toolbar: vec![vec![RichTextTool::Own("kbd"), RichTextTool::Own("today")]],
                    extensions: vec![keys(), variables()],
                    ..RichTextEditorOptions::default()
                },
            ),
            heard: Label::new(|_: &Articles| String::new()).with_markup_id(),
        })
    }
}

/// The names of the tools of `html`, in order.
fn tools_of(html: &str) -> Vec<&str> {
    html.split("data-tool=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

#[tokio::test]
async fn the_toolbar_places_the_tools_of_the_page_s_own_which_replace_the_built_in_ones() {
    let texts = Texts::builder()
        .add(
            "en",
            "key-tool = Keyboard key\nvariable-tool = Variable\ntoday-tool = Today\nown-bold = Strong",
        )
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PlacedPage>("/")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PlacedPage>(()).await;
    tester.assert_status(StatusCode::OK);

    let article = tester.element("article").expect("the editor").html().to_owned();
    // Italic is replaced by a feature without a tool; today, which the toolbar does not name, ends it.
    assert_eq!(tools_of(&article), ["bold", "variable", "underline", "today"]);
    for part in [
        r#"data-extension="" data-tool="bold" title="Strong" aria-label="Strong" tabindex="-1" aria-pressed="false"><span class="antilia-rich-text-tool-label">Strong</span></button>"#,
        r#"data-tool="variable" title="Variable" aria-label="Variable" tabindex="-1" aria-haspopup="menu" aria-expanded="false">"#,
        r#"role="menu" aria-label="Variable" data-own="" hidden"#,
        r#"data-tool="today" title="Today" aria-label="Today" data-shortcut="Mod-Shift-D" tabindex="-1"><span"#,
        "&quot;extensionOptions&quot;:{&quot;variables&quot;:{&quot;names&quot;:[&quot;customer&quot;]}}",
    ] {
        assert!(article.contains(part), "{part}\n{article}");
    }

    let notes = tester.element("notes").expect("the editor").html().to_owned();
    assert_eq!(tools_of(&notes), ["today", "variable"]);
    assert!(
        notes.contains("&quot;extensions&quot;:[&quot;variables&quot;]"),
        "{notes}"
    );
}
