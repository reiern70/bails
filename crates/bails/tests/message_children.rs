//! A `<bails:message>` that holds components (#263): its text places each child, an element with a `bails:id` or plain
//! markup with an `id`, where it writes `{ $name }`, so each language orders the sentence its own way around it. The
//! children are components of the message's parent, and a text that places a child never, twice, or names one the
//! message does not hold is an error, when the page renders and in `Texts::check`.

use bails::{App, Component, Label, Link, Mode, Page, PageContext, Result, Texts, template};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const TEXTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/message_children");

fn texts() -> Texts {
    Texts::builder()
        .dir(TEXTS)
        .default_language("en")
        .build()
        .expect("the texts read")
}

/// The texts, with `see-the-table` in English as `text`.
fn texts_with(text: &str) -> Texts {
    let english = include_str!("message_children/en/message_children.ftl")
        .lines()
        .filter(|line| !line.starts_with("see-the-table"))
        .collect::<Vec<_>>()
        .join("\n");
    Texts::builder()
        .add("en", include_str!("message_children/en.ftl"))
        .add("es", include_str!("message_children/es.ftl"))
        .add_template("message_children", "en", format!("{english}\nsee-the-table = {text}\n"))
        .add_template(
            "message_children",
            "es",
            include_str!("message_children/es/message_children.ftl"),
        )
        .default_language("en")
        .build()
        .expect("the texts read")
}

#[template("templates/message_children.html")]
struct ChildrenView;

#[derive(Default, Serialize, Deserialize)]
struct Clicks(u32);

struct ChildrenPage;

impl Page for ChildrenPage {
    type Params = ();
    type State = Clicks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks(0))
    }

    fn build(_state: &Clicks) -> Box<dyn Component<Clicks>> {
        Box::new(ChildrenView {
            table: Link::new(|clicks: &mut Clicks, _cx| clicks.0 += 1),
            count: Label::new(|clicks: &Clicks| clicks.0.to_string()),
        })
    }
}

fn browser(texts: Texts, language: &str) -> Tester {
    let app = App::builder()
        .mount::<ChildrenPage>("/")
        .mode(Mode::Development)
        .texts(texts)
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester
}

#[test]
fn every_language_places_the_children() {
    texts().check().unwrap();
}

#[tokio::test]
async fn the_text_places_the_component_where_it_names_it() {
    let mut tester = browser(texts(), "en");

    tester.start::<ChildrenPage>(()).await;

    tester.assert_status(StatusCode::OK);
    let html = tester.html().to_owned();
    let start = html
        .find("The people, drawn by the browser; <a")
        .expect("the text before the link");
    let link = &html[start..];
    let end = link.find("</a>").expect("the link ends");
    assert!(
        link[end..].starts_with("</a> &amp; more, rendered on the server.</p>"),
        "the text goes on after the link, escaped: {link}"
    );
    tester
        .assert_contains(r#"<p>Read <a id="guide" href="/guide">the guide</a> first.</p>"#)
        .assert_contains("Nothing &lt;inside&gt; &amp; more.")
        .assert_not_contains("bails:message")
        .assert_not_contains("the table</a>, rendered");
}

#[tokio::test]
async fn each_language_orders_the_sentence_its_own_way() {
    let mut tester = browser(texts(), "es");

    tester.start::<ChildrenPage>(()).await;

    let html = tester.html().to_owned();
    let start = html.find("<p><a").expect("the sentence starts with the link");
    let end = html[start..].find("</a>").expect("the link ends") + start;
    assert!(
        html[end..]
            .starts_with("</a>, renderizada en el servidor, y las personas &lt;dibujadas&gt; por el navegador.</p>"),
        "{}",
        &html[start..]
    );
    tester.assert_contains(r#"<p>Lee primero <a id="guide" href="/guide">la guía</a>.</p>"#);
}

#[tokio::test]
async fn the_child_is_a_component_of_the_message_s_parent() {
    let mut tester = browser(texts(), "en");
    tester.start::<ChildrenPage>(()).await;

    tester.click("table").await;

    tester.assert_status(StatusCode::OK).assert_text("count", "1");
}

#[tokio::test]
async fn a_text_that_leaves_out_a_child_is_an_error() {
    let mut tester = browser(texts_with("The people, without the table."), "en");

    tester.start::<ChildrenPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("message_children.html:1:4")
        .assert_contains("does not place the child `table`");
}

#[tokio::test]
async fn a_text_that_places_a_child_twice_is_an_error() {
    let mut tester = browser(texts_with("{ $table } and { $table }"), "en");

    tester.start::<ChildrenPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("places the child `table` 2 times");
}

#[tokio::test]
async fn a_placeholder_that_names_no_child_is_an_error() {
    let mut tester = browser(texts_with("{ $table } and { $chart }"), "en");

    tester.start::<ChildrenPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("chart");
}

#[test]
fn the_check_finds_the_texts_that_misplace_the_children() {
    for (text, problem) in [
        ("The people, without the table.", "does not place the child `table`"),
        ("{ $table } and { $table }", "places the child `table` 2 times"),
        ("{ $table } and { $chart }", "chart"),
    ] {
        let error = texts_with(text).check().unwrap_err();
        let message = error.message();
        assert!(
            message.contains("the templates' texts do not place their children:")
                && message.contains("message_children.html:1:4: the text `see-the-table` in en: ")
                && message.contains(problem),
            "{text}: {message}"
        );
    }
}
