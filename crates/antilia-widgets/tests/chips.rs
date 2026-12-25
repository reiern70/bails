//! The chips, rendered on the server (#229): the auto-complete's markup with the suggestions written into its template
//! as text, free or only of the suggestions; and what the server takes of them, by a form or by Ajax, forged or not: no
//! more values than the most, none longer than 200 characters, only suggestions where only they go, and none missing
//! where one is required.

use antilia_widgets::{Chips, WidgetTextsExt, WidgetsExt};
use bails::form::Length;
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Handle, HeadKind, Label, Mode, Page, PageContext,
    Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const CHANGES: Handle = Handle::new();
const TOPICS_SHOWN: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Post {
    tags: Vec<String>,
    topics: Vec<String>,
    labels: Vec<String>,
    changes: u32,
}

#[template("templates/chips.html")]
struct PostView;

struct PostPage;

impl Page for PostPage {
    type Params = ();
    type State = Post;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Post> {
        Ok(Post {
            tags: vec!["rust".into(), "a <b> & \"c\"".into()],
            ..Post::default()
        })
    }

    fn build(_post: &Post) -> Box<dyn Component<Post>> {
        Box::new(PostView {
            tags_shown: Label::new(|post: &Post| post.tags.join(" | ")),
            topics_shown: Label::new(|post: &Post| post.topics.join(" | ")).handle(TOPICS_SHOWN),
            changes: Label::new(|post: &Post| post.changes.to_string()).handle(CHANGES),
            messages: FeedbackPanel::new(),
            form: Form::new(post_view::Form {
                tags: Chips::new(lens!(Post => tags)).suggestions(|_: &Post| {
                    vec!["rust".to_owned(), "web <b> & \"x\"".to_owned(), "Ünïcode".to_owned()]
                }),
                topics: Chips::new(lens!(Post => topics))
                    .suggestions(|_: &Post| ["news", "sport", "music", "art"].map(str::to_owned).to_vec())
                    .only_suggestions()
                    .validator(Length::max(10))
                    .required()
                    .max_values(3)
                    .on_update("change", |post: &mut Post, cx| {
                        post.changes += 1;
                        cx.add(&TOPICS_SHOWN);
                        cx.add(&CHANGES);
                    }),
                labels: Chips::new(lens!(Post => labels))
                    .validator(Length::max(30))
                    .validator(Length::max(20)),
                save: Button::new(|_: &mut Post, cx| cx.success("Saved.")),
            }),
        })
    }
}

async fn post() -> Tester {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PostPage>("/post")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PostPage>(()).await;
    tester
}

/// The outer HTML of the chips at `path`, without the paths of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).expect("the chips are there").html().to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

/// A JSON array of `count` values, as a forged request sends it.
fn many(count: usize) -> String {
    serde_json::to_string(&(0..count).map(|n| format!("tag {n}")).collect::<Vec<_>>()).unwrap()
}

// The markup.

#[tokio::test]
async fn chips_write_the_auto_completes_markup_with_their_suggestions_as_text_in_its_template() {
    let tester = post().await;

    assert_eq!(
        written(&tester, "form:tags"),
        concat!(
            r#"<div class="antilia-autocomplete antilia-autocomplete-multiple" id="bails-form:tags" "#,
            r#"data-antilia-autocomplete="" data-active-class="antilia-autocomplete-active" "#,
            // their choices are in the page, and they take a value typed in
            r#"data-written="" data-free="" data-min-length="0" data-max="50" data-max-values="50" "#,
            r#"data-placeholder="Type to search…" data-no-match="No matches" data-remove="Remove {0}" "#,
            r#"data-multiple="" data-highlight="">"#,
            // the form's control: the values chosen, apart by commas
            r#"<input type="text" bails:id="tags" id="bails-form:tags-control" name="tags" "#,
            r#"value="rust, a &lt;b&gt; &amp; &quot;c&quot;" class="antilia-autocomplete-native">"#,
            // the field: a chip for each value, its text escaped, and the box to type in, which has no name
            r#"<div class="antilia-autocomplete-field"><span class="antilia-autocomplete-chips">"#,
            r#"<span class="antilia-chip" data-id="rust"><span class="antilia-chip-text">rust</span>"#,
            r#"<span class="antilia-chip-remove" role="button" tabindex="-1" aria-label="Remove rust" "#,
            r#"title="Remove rust"></span></span>"#,
            r#"<span class="antilia-chip" data-id="a &lt;b&gt; &amp; &quot;c&quot;">"#,
            r#"<span class="antilia-chip-text">a &lt;b&gt; &amp; "c"</span>"#,
            r#"<span class="antilia-chip-remove" role="button" tabindex="-1" "#,
            r#"aria-label="Remove a &lt;b&gt; &amp; &quot;c&quot;" title="Remove a &lt;b&gt; &amp; &quot;c&quot;">"#,
            r#"</span></span></span>"#,
            r#"<input class="antilia-autocomplete-text" id="bails-form:tags-control-text" type="text" "#,
            r#"autocomplete="off" spellcheck="false" role="combobox" aria-autocomplete="list" "#,
            r#"aria-expanded="false" aria-controls="bails-form:tags-control-list" maxlength="200" placeholder="">"#,
            r#"</div>"#,
            // the list, empty and closed
            r#"<div class="antilia-autocomplete-menu" hidden="" popover="manual"><div class="antilia-scrollbar">"#,
            r#"<ul class="antilia-autocomplete-list" id="bails-form:tags-control-list" role="listbox"></ul></div>"#,
            r#"<div class="antilia-autocomplete-status" role="status" hidden=""></div></div>"#,
            // the parts the module copies, and the suggestions, each the text of an <li>, escaped
            r#"<template><li class="antilia-autocomplete-option" role="option"></li>"#,
            r#"<mark class="antilia-autocomplete-match"></mark>"#,
            r#"<span class="antilia-chip" data-id=""><span class="antilia-chip-text"></span>"#,
            r#"<span class="antilia-chip-remove" role="button" tabindex="-1"></span></span>"#,
            r#"<ul data-suggestions=""><li>rust</li><li>web &lt;b&gt; &amp; "x"</li><li>Ünïcode</li></ul>"#,
            r#"</template></div>"#,
        )
    );
}

#[tokio::test]
async fn chips_of_only_their_suggestions_take_no_value_typed_in_and_say_their_most() {
    let tester = post().await;

    let topics = tester.element("form:topics").expect("the chips are there");
    assert_eq!(topics.attribute("data-written"), Some(""));
    assert_eq!(topics.attribute("data-free"), None);
    assert_eq!(topics.attribute("data-max-values"), Some("3"));
    assert_eq!(topics.attribute("data-placeholder"), Some("Type to search…"));
    tester.assert_contains(r#"aria-controls="bails-form:topics-control-list" maxlength="200" aria-required="true""#);
}

#[tokio::test]
async fn the_box_takes_no_more_characters_than_the_validators_unless_it_only_searches() {
    let mut tester = post().await;

    // The `<input>` has every value, so it has no limit of one.
    let labels = written(&tester, "form:labels");
    assert!(labels.contains(r#"-list" maxlength="20" placeholder="#), "{labels}");
    assert_eq!(labels.matches("maxlength").count(), 1, "{labels}");
    let topics = written(&tester, "form:topics");
    assert!(topics.contains(r#"-list" maxlength="200" "#), "{topics}");

    // A forged value is still refused.
    tester
        .form("form")
        .fill("labels", &serde_json::to_string(&["x".repeat(21)]).unwrap())
        .fill("topics", r#"["news"]"#)
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["labels must be at most 20 characters long."]);
}

#[tokio::test]
async fn the_page_loads_the_auto_completes_module_and_style_sheets_and_no_widget_script() {
    let tester = post().await;

    let head = tester.head();
    let has = |kind: HeadKind, path: &str| head.iter().any(|item| item.kind == kind && item.url.contains(path));
    assert!(has(HeadKind::Script, "/widgets/modules/autocomplete-"), "{head:?}");
    assert!(has(HeadKind::Style, "/widgets/autocomplete-"), "{head:?}");
    assert!(has(HeadKind::Style, "/widgets/server/autocomplete-"), "{head:?}");
    assert!(!has(HeadKind::Script, "/widgets/chips-"), "{head:?}");
    tester.assert_not_contains("data-antilia-options");
}

// What the server takes.

#[tokio::test]
async fn a_submit_takes_the_values_typed_and_those_suggested() {
    let mut tester = post().await;

    tester
        .form("form")
        .fill("tags", r#"["web <b> & \"x\"","new one"]"#)
        .fill("topics", r#"["news","art"]"#)
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("tags-shown", r#"web <b> & "x" | new one"#)
        .assert_text("topics-shown", "news | art");
}

#[tokio::test]
async fn more_values_than_the_most_are_refused_and_the_state_keeps_its_own() {
    let mut tester = post().await;

    // Thousands of values, as a forged request sends them: the state is not filled with them.
    tester
        .form("form")
        .fill("tags", &many(5000))
        .fill("topics", r#"["news"]"#)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["At most 50 values."])
        .assert_text("tags-shown", r#"rust | a <b> & "c""#);

    tester
        .form("form")
        .fill("tags", &many(50))
        .fill("topics", r#"["news","sport","music","art"]"#)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["At most 3 values."])
        .assert_text("topics-shown", "");

    tester
        .form("form")
        .fill("tags", &many(50))
        .fill("topics", r#"["news","sport","music"]"#)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("topics-shown", "news | sport | music");
}

#[tokio::test]
async fn a_value_longer_than_two_hundred_characters_is_refused() {
    let mut tester = post().await;

    let long = "é".repeat(201);
    tester
        .form("form")
        .fill("tags", &serde_json::to_string(&["rust", long.as_str()]).unwrap())
        .fill("topics", r#"["news"]"#)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["tags must be at most 200 characters long."])
        .assert_text("tags-shown", r#"rust | a <b> & "c""#);

    // Two hundred characters, though more bytes, go.
    let most = "é".repeat(200);
    tester
        .form("form")
        .fill("tags", &serde_json::to_string(&[most.as_str()]).unwrap())
        .fill("topics", r#"["news"]"#)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("tags-shown", &most);
}

#[tokio::test]
async fn a_value_larger_than_the_page_state_takes_is_refused_with_the_form_and_its_message() {
    let mut tester = post().await;

    // More than the page's state takes: the form keeps none of it, and answers with its message (#379).
    let huge = "x".repeat(100_000);
    tester
        .form("form")
        .fill("tags", &serde_json::to_string(&["rust", huge.as_str()]).unwrap())
        .fill("topics", r#"["news"]"#)
        .submit_with("save")
        .await;
    tester
        .assert_status(bails_test::StatusCode::OK)
        .assert_feedback("messages", &["tags must be at most 200 characters long."])
        .assert_text("tags-shown", r#"rust | a <b> & "c""#);
}

#[tokio::test]
async fn where_only_suggestions_go_another_value_is_refused_by_a_form_and_by_ajax() {
    let mut tester = post().await;

    tester
        .form("form")
        .fill("topics", r#"["news","forged"]"#)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["topics must be one of the choices."])
        .assert_text("topics-shown", "");

    tester
        .fire_with("form:topics", "change", &[("topics", r#"["sport"]"#)])
        .await;
    tester
        .assert_updated("topics-shown")
        .assert_text("topics-shown", "sport")
        .assert_text("changes", "1");

    // A value edited into the page, or forged: the state keeps its own, and the handler does not run.
    for forged in [
        r#"["sport","<b>"]"#,
        &many(4),
        r#"[{"id":"forged","label":"art"}]"#,
        "[1",
    ] {
        tester.fire_with("form:topics", "change", &[("topics", forged)]).await;
        tester.assert_text("topics-shown", "sport").assert_text("changes", "1");
    }
}

#[tokio::test]
async fn required_chips_must_have_a_value() {
    let mut tester = post().await;

    tester.form("form").fill("topics", "").submit_with("save").await;

    tester.assert_feedback("messages", &["topics is required."]);
    assert!(
        written(&tester, "form:topics")
            .contains(r#"class="antilia-autocomplete-native bails-invalid" aria-invalid="true">"#),
        "the input is invalid"
    );
}

#[tokio::test]
async fn the_form_works_without_the_client_with_the_values_apart_by_commas() {
    let mut tester = post().await;
    tester.set_javascript(false);

    tester
        .form("form")
        .fill("tags", " go,  rust ,")
        .fill("topics", "music, art")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("tags-shown", "go | rust")
        .assert_text("topics-shown", "music | art")
        .assert_value("form:tags", "go, rust");
}
