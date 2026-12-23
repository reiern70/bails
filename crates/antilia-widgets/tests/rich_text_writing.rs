//! The writing aids of the rich text editor (#422): the proofreader the browser asks through the editor's resource,
//! within the caps on what it sends, its issues told in the code units the browser counts; the suggesters of mentions
//! and of completions, their items checked; and the mentions the server reads in a text.

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::rich_text::{
    MOST_PROOFREAD_CHARACTERS, MOST_PROOFREAD_TEXTS, MOST_SUGGESTIONS, RichTextEditor, RichTextEditorOptions,
    RichTextFeature, RichTextFormat, RichTextIssue, RichTextIssueKind, RichTextMention, RichTextState,
    RichTextSuggester, RichTextSuggestion, RichTextSuggestionInsert,
};
use bails::text::Texts;
use bails::{App, Component, Form, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[template("templates/rich_text_writing.html")]
struct WritingView;

#[derive(Default, Serialize, Deserialize)]
struct Writing {
    writing: String,
    writing_state: RichTextState,
    markdown: String,
    markdown_state: RichTextState,
    locked: String,
    locked_state: RichTextState,
    checking: bool,
}

struct WritingPage;

/// Finds `teh` and a word said twice, the language it was told in the message of the first.
fn proofreader(texts: &[String], language: Option<&str>) -> Vec<Vec<RichTextIssue>> {
    texts
        .iter()
        .map(|text| {
            let mut issues: Vec<RichTextIssue> = text
                .match_indices("teh")
                .map(|(at, word)| {
                    RichTextIssue::spelling(at..at + word.len(), ["the"])
                        .message(language.unwrap_or("none"))
                        .rule("TEH")
                })
                .collect();
            if let Some(at) = text.find("very very") {
                issues.push(RichTextIssue::new(at..at + 9, RichTextIssueKind::Grammar).replacements(["very", ""]));
            }
            // off the text, and within a character: dropped
            issues.push(RichTextIssue::new(text.len()..text.len() + 3, RichTextIssueKind::Style));
            if let Some(at) = text.find('é') {
                issues.push(RichTextIssue::new(at + 1..at + 2, RichTextIssueKind::Style));
            }
            issues
        })
        .collect()
}

fn people() -> RichTextSuggester {
    RichTextSuggester::mentions("people", '@', |query: &str, max: usize| {
        let mut found: Vec<RichTextSuggestion> = [("ada", "Ada Lovelace"), ("alan", "Alan Turing")]
            .into_iter()
            .filter(|(_, name)| name.to_lowercase().starts_with(&query.to_lowercase()))
            .map(|(id, name)| RichTextSuggestion::new(id, name).detail(format!("{id}@example.org")))
            .collect();
        // an id the cleaning would not keep, and so many more than the editor shows
        found.push(RichTextSuggestion::new("<b>", "Bad"));
        found.extend((0..40).map(|index| RichTextSuggestion::new(format!("more{index}"), "More")));
        found.truncate(max + 1);
        found
    })
}

impl Page for WritingPage {
    type Params = ();
    type State = Writing;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Writing> {
        Ok(Writing {
            writing: "<p>Hi</p>".to_owned(),
            markdown: "Hi".to_owned(),
            locked: "<p>Locked</p>".to_owned(),
            checking: true,
            ..Writing::default()
        })
    }

    fn build(_writing: &Writing) -> Box<dyn Component<Writing>> {
        let mentions = RichTextEditorOptions {
            features: RichTextEditorOptions::default()
                .features
                .into_iter()
                .chain([RichTextFeature::Mention])
                .collect(),
            ..RichTextEditorOptions::default()
        };
        Box::new(WritingView {
            form: Form::new(writing_view::Form {
                writing: RichTextEditor::new(lens!(Writing => writing), lens!(Writing => writing_state))
                    .options(mentions.clone())
                    .proofreader_with({
                        let proofreader: std::sync::Arc<dyn antilia_widgets::rich_text::RichTextProofreader> =
                            std::sync::Arc::new(proofreader);
                        move |writing: &Writing| writing.checking.then(|| proofreader.clone())
                    })
                    .suggester(people())
                    .suggester(RichTextSuggester::mentions("topics", '#', |query: &str, _: usize| {
                        vec![RichTextSuggestion::new(query.to_owned(), query.to_owned())]
                    }))
                    .suggester(RichTextSuggester::words("terms", ["Bails", "bails-test", "Tiptap"])),
                markdown: RichTextEditor::new(lens!(Writing => markdown), lens!(Writing => markdown_state))
                    .options(RichTextEditorOptions {
                        format: RichTextFormat::Markdown,
                        ..mentions.clone()
                    })
                    .suggester(people()),
                locked: RichTextEditor::new(lens!(Writing => locked), lens!(Writing => locked_state))
                    .options(RichTextEditorOptions {
                        read_only: true,
                        ..mentions
                    })
                    .proofreader(proofreader)
                    .suggester(people()),
            }),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .add("en", "empty = Nothing")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<WritingPage>("/writing")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<WritingPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// Posts `body` to the resource `resource` of the editor at `path`: the answer's status and JSON.
async fn post(tester: &mut Tester, path: &str, resource: &str, body: &Value) -> (StatusCode, Value) {
    let fetched = tester
        .post_component_resource(path, resource)
        .body("application/json", body.to_string())
        .send()
        .await;
    let json = serde_json::from_slice(fetched.bytes()).unwrap_or(Value::Null);
    (fetched.status(), json)
}

fn options_of(tester: &Tester, path: &str) -> Value {
    let editor = tester.element(path).unwrap();
    serde_json::from_str(editor.attribute("data-antilia-rich-text-editor").unwrap()).unwrap()
}

#[tokio::test]
async fn an_editor_with_aids_tells_its_proofreader_and_suggesters_and_writes_their_resources_and_texts() {
    let tester = page().await;
    let options = options_of(&tester, "form:writing");
    assert_eq!(options["proofread"], true);
    assert_eq!(
        options["proofreadLimits"],
        json!({ "texts": 100, "characters": 20_000 })
    );
    assert_eq!(
        options["suggesters"],
        json!([
            { "name": "people", "char": "@", "insert": "mention" },
            { "name": "topics", "char": "#", "insert": "mention" },
            { "name": "terms", "insert": "text" },
        ])
    );
    let writing = tester.element("form:writing").unwrap();
    assert!(writing.attribute("data-antilia-rich-text-proofread").is_some());
    assert!(writing.attribute("data-antilia-rich-text-suggest").is_some());
    let html = writing.html();
    assert!(html.contains("data-text=\"issue-spelling\""), "{html}");
    assert!(html.contains("data-text=\"issue-delete\""), "{html}");
    assert!(html.contains("data-text=\"suggestions-none\""), "{html}");
    assert!(!html.contains("data-text=\"uploading\""), "{html}");
    // Markdown writes no mentions: its suggester inserts text
    let markdown = options_of(&tester, "form:markdown");
    assert!(markdown.get("proofread").is_none() && markdown.get("proofreadLimits").is_none());
    assert_eq!(
        markdown["suggesters"],
        json!([{ "name": "people", "char": "@", "insert": "text" }])
    );
    // what the user only reads has no aids
    let locked = options_of(&tester, "form:locked");
    assert!(locked.get("proofread").is_none() && locked.get("suggesters").is_none());
    let locked = tester.element("form:locked").unwrap();
    assert!(locked.attribute("data-antilia-rich-text-proofread").is_none());
    assert!(!locked.html().contains("antilia-rich-text-texts"));
}

#[tokio::test]
async fn the_proofreader_answers_the_issues_on_the_texts_in_the_code_units_the_browser_counts() {
    let mut tester = page().await;
    let (status, json) = post(
        &mut tester,
        "form:writing",
        "proofread",
        &json!({ "texts": ["😀 teh end", "very very good", "café", ""], "language": "en-GB" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        json["issues"],
        json!([
            [{ "from": 3, "to": 6, "kind": "spelling", "message": "en-GB", "replacements": ["the"], "rule": "TEH" }],
            [{ "from": 0, "to": 9, "kind": "grammar", "replacements": ["very", ""] }],
            [],
            [],
        ])
    );
    // a language that is no tag is none
    let (_, json) = post(
        &mut tester,
        "form:writing",
        "proofread",
        &json!({ "texts": ["teh"], "language": "<x>" }),
    )
    .await;
    assert_eq!(json["issues"][0][0]["message"], "none");
}

#[tokio::test]
async fn the_proofreader_takes_so_many_texts_and_characters_and_only_when_it_checks() {
    let mut tester = page().await;
    let many = vec!["a"; MOST_PROOFREAD_TEXTS + 1];
    let (status, _) = post(&mut tester, "form:writing", "proofread", &json!({ "texts": many })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let long = "é".repeat(MOST_PROOFREAD_CHARACTERS + 1);
    let (status, _) = post(&mut tester, "form:writing", "proofread", &json!({ "texts": [long] })).await;
    assert!(status.is_client_error(), "{status}");
    let (status, _) = post(&mut tester, "form:writing", "proofread", &json!({ "texts": "teh" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(&mut tester, "form:locked", "proofread", &json!({ "texts": ["teh"] })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(&mut tester, "form:markdown", "proofread", &json!({ "texts": ["teh"] })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let address = tester
        .element("form:writing")
        .unwrap()
        .attribute("data-antilia-rich-text-proofread")
        .unwrap()
        .to_owned();
    let fetched = tester.fetch_url(address).await;
    assert!(
        fetched.status().is_client_error(),
        "a GET is refused: {}",
        fetched.status()
    );
}

#[tokio::test]
async fn a_suggester_answers_the_items_of_an_id_the_cleaning_keeps_so_many_at_most() {
    let mut tester = page().await;
    let (status, json) = post(
        &mut tester,
        "form:writing",
        "suggest",
        &json!({ "name": "people", "query": "ad" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        json["items"][0],
        json!({ "id": "ada", "label": "Ada Lovelace", "detail": "ada@example.org" })
    );
    let items = json["items"].as_array().unwrap();
    assert!(items.iter().all(|item| item["id"] != "<b>"));
    assert_eq!(items.len(), MOST_SUGGESTIONS);
    let (_, json) = post(
        &mut tester,
        "form:writing",
        "suggest",
        &json!({ "name": "terms", "query": "BAILS" }),
    )
    .await;
    assert_eq!(
        json["items"],
        json!([{ "id": "0", "label": "Bails" }, { "id": "1", "label": "bails-test" }])
    );
    let (_, json) = post(
        &mut tester,
        "form:writing",
        "suggest",
        &json!({ "name": "topics", "query": "a b" }),
    )
    .await;
    assert_eq!(json["items"], json!([]), "an id of a blank is left out");
    let (status, _) = post(
        &mut tester,
        "form:writing",
        "suggest",
        &json!({ "name": "people", "query": "a".repeat(51) }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(
        &mut tester,
        "form:writing",
        "suggest",
        &json!({ "name": "nobody", "query": "a" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(
        &mut tester,
        "form:locked",
        "suggest",
        &json!({ "name": "people", "query": "a" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn the_mentions_of_a_text_are_read_as_the_editor_writes_them() {
    let html = concat!(
        "<p>Ask <span class=\"antilia-mention\" data-mention=\"people\" data-id=\"ada\">@Ada &amp; co</span> ",
        "about <span class=\"antilia-mention\" data-mention=\"topics\" data-id=\"review\">#review</span>, ",
        "<span data-mention=\"people\" data-id=\"alan\">@Alan</span> ",
        "<span class=\"antilia-mention\" data-mention=\"bad name\" data-id=\"x\">@x</span></p>"
    );
    assert_eq!(
        RichTextMention::of(html),
        vec![
            RichTextMention {
                kind: "people".to_owned(),
                id: "ada".to_owned(),
                label: "@Ada & co".to_owned(),
            },
            RichTextMention {
                kind: "topics".to_owned(),
                id: "review".to_owned(),
                label: "#review".to_owned(),
            },
        ]
    );
    assert!(RichTextMention::of("<p>No one</p>").is_empty());
}

#[test]
#[should_panic(expected = "trigger")]
fn a_trigger_is_no_letter() {
    let _ = RichTextSuggester::mentions("people", 'a', |_: &str, _: usize| Vec::new());
}

#[test]
fn a_suggester_inserts_what_it_is_told() {
    let terms = RichTextSuggester::words("terms", ["Bails"]).insert(RichTextSuggestionInsert::Mention);
    assert_eq!(terms.inserts(), RichTextSuggestionInsert::Mention);
    assert_eq!(terms.trigger(), None);
}

#[template("templates/rich_text_limited.html")]
struct LimitedView;

struct LimitedPage;

impl Page for LimitedPage {
    type Params = ();
    type State = Writing;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Writing> {
        Ok(Writing::default())
    }

    fn build(_writing: &Writing) -> Box<dyn Component<Writing>> {
        Box::new(LimitedView {
            text: RichTextEditor::new(lens!(Writing => writing), lens!(Writing => writing_state))
                .proofreader(proofreader)
                .most_proofread_texts(300)
                .most_proofread_characters(30_000),
        })
    }
}

#[tokio::test]
async fn an_editor_sets_how_many_texts_and_characters_its_proofreader_takes() {
    let texts = Texts::builder()
        .add("en", "empty = Nothing")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<LimitedPage>("/limited")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<LimitedPage>(()).await;
    assert_eq!(
        options_of(&tester, "text")["proofreadLimits"],
        json!({ "texts": 300, "characters": 30_000 })
    );
    for (texts, status) in [
        (vec!["a".to_owned(); 300], StatusCode::OK),
        (vec!["a".to_owned(); 301], StatusCode::BAD_REQUEST),
        // the most escaped in JSON, within the limit of the body
        (vec!["\u{1}".repeat(30_000)], StatusCode::OK),
        (vec!["a".repeat(30_001)], StatusCode::BAD_REQUEST),
    ] {
        let (answered, json) = post(&mut tester, "text", "proofread", &json!({ "texts": texts })).await;
        assert_eq!(answered, status, "{json}");
    }
}
