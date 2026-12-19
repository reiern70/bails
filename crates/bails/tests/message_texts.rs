//! Feedback messages that are texts (#361), shown in the language of the render that shows them, and texts that are
//! arguments of other texts (#364).

use bails::form::{FeedbackPanel, Level, Message};
use bails::{
    App, Component, ComponentPath, Container, Label, Language, Link, Mode, Page, PageContext, Result, Text, Texts,
    template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;

const NAME: &str = "<b>Ana</b> & Co";

#[template("templates/message_texts.html")]
struct MessagesView;

struct MessagesPage;

impl Page for MessagesPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(0)
    }

    fn build(_state: &u32) -> Box<dyn Component<u32>> {
        Box::new(MessagesView {
            messages: FeedbackPanel::new(),
            nested: Label::new(|_: &u32| heard()),
            tools: Container::new(messages_view::Tools {
                thank: Link::new(|count: &mut u32, cx| {
                    *count += 1;
                    cx.success(Text::new("thanks").with("count", *count).with("name", NAME));
                }),
                other: Link::new(|_: &mut u32, cx| {
                    let nested = ComponentPath::parse("nested").expect("a path");
                    cx.message_for(
                        nested,
                        Level::Info,
                        Text::new("thanks").with("count", 1).with("name", "Luis"),
                    );
                }),
                nest: Link::new(|_: &mut u32, cx| cx.info(heard())),
                plain: Link::new(|_: &mut u32, cx| cx.info("As <it> is.")),
                missing: Link::new(|_: &mut u32, cx| cx.info(Text::new("no-such-text"))),
                deep: Link::new(|_: &mut u32, cx| cx.info(deep(9))),
                next: Link::new(|_: &mut u32, cx| {
                    cx.message_on_next_page(Level::Info, Text::new("thanks").with("count", 1).with("name", "Eva"));
                    cx.set_language(Language::parse("es"));
                    cx.redirect::<MessagesPage>(()).expect("the page is mounted");
                }),
            }),
        })
    }
}

fn heard() -> Text {
    Text::new("heard").with("what", Text::new("a-page").with("name", NAME))
}

/// A text with `levels` levels of texts as arguments.
fn deep(levels: usize) -> Text {
    (0..levels).fold(Text::new("a-page").with("name", "x"), |text, _| {
        Text::new("heard").with("what", text)
    })
}

const EN: &str = "thanks = The application thanks\nheard = Heard: { $what }.\na-page = the page { $name }";
const ES: &str = "thanks = La aplicación agradece\nheard = Se oyó: { $what }.\na-page = la página { $name }";
const VIEW_EN: &str = "tools-thank-thanks = { $count ->
    [one] Thanks
   *[other] Thanks { $count } times
}, { $name }!
tools-other-thanks = Thanks from the other, { $name }!
tools-next-thanks = Thanks from before, { $name }!";
const VIEW_ES: &str = "tools-thank-thanks = { $count ->
    [one] Gracias
   *[other] Gracias { $count } veces
}, { $name }.
tools-other-thanks = Gracias del otro, { $name }.
tools-next-thanks = Gracias de antes, { $name }.";

fn tester(en: &str) -> Tester {
    let texts = Texts::builder()
        .add("en", en)
        .add("es", ES)
        .add_template("message_texts", "en", VIEW_EN)
        .add_template("message_texts", "es", VIEW_ES)
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<MessagesPage>("/")
        .mode(Mode::Development)
        .texts(texts)
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester
}

#[tokio::test]
async fn a_message_shows_in_the_language_of_the_render_that_shows_it_again() {
    let mut tester = tester(EN);
    tester.set_javascript(false);
    tester.start::<MessagesPage>(()).await;
    tester.click("tools:thank").await;
    tester.assert_feedback("messages", &[&format!("Thanks, {NAME}!")]);

    tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;

    tester
        .assert_feedback("messages", &[&format!("Gracias, {NAME}.")])
        .assert_contains("Gracias, &lt;b&gt;Ana&lt;/b&gt; &amp; Co.");

    tester.click("tools:thank").await;
    tester.assert_feedback("messages", &[&format!("Gracias 2 veces, {NAME}.")]);
    tester.set_header(ACCEPT_LANGUAGE, "en").reload().await;
    tester.assert_feedback("messages", &[&format!("Thanks 2 times, {NAME}!")]);
}

#[tokio::test]
async fn a_message_is_looked_up_for_the_component_whose_handler_added_it() {
    let mut tester = tester(EN);
    tester.start::<MessagesPage>(()).await;

    tester.click("tools:other").await;
    tester.assert_feedback("messages", &["Thanks from the other, Luis!"]);

    tester.click("tools:plain").await;
    tester.assert_feedback("messages", &["As <it> is."]);

    tester.click("tools:next").await;
    tester.assert_feedback("messages", &["Gracias de antes, Eva."]);
}

#[tokio::test]
async fn a_missing_text_of_a_message_fails_the_render() {
    let mut tester = tester(EN);
    tester.set_javascript(false);
    tester.start::<MessagesPage>(()).await;

    tester.click("tools:missing").await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("no text `no-such-text` for the component at `tools:missing` in en");
}

#[tokio::test]
async fn a_text_in_a_text_is_in_the_same_language_and_escaped_once() {
    let mut tester = tester(EN);
    tester.set_javascript(false);
    tester.start::<MessagesPage>(()).await;
    tester.click("tools:nest").await;
    tester
        .assert_text("nested", &format!("Heard: the page {NAME}."))
        .assert_feedback("messages", &[&format!("Heard: the page {NAME}.")])
        .assert_contains("Heard: the page &lt;b&gt;Ana&lt;/b&gt; &amp; Co.");

    tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;

    tester
        .assert_text("nested", &format!("Se oyó: la página {NAME}."))
        .assert_feedback("messages", &[&format!("Se oyó: la página {NAME}.")]);
}

#[tokio::test]
async fn a_missing_text_in_a_text_names_both() {
    let mut tester = tester("thanks = Thanks\nheard = Heard: { $what }.");

    tester.start::<MessagesPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("the argument `what` of the text `heard` is the text `a-page`: no text `a-page`");
}

#[tokio::test]
async fn texts_nested_too_deep_fail_the_event() {
    let mut tester = tester(EN);
    tester.start::<MessagesPage>(()).await;

    tester.click("tools:deep").await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[test]
fn nested_texts_are_kept_to_a_depth() {
    let kept = serde_json::to_string(&deep(8)).unwrap();
    assert_eq!(serde_json::from_str::<Text>(&kept).unwrap(), deep(8));
    // The level before was left: another one reads as well.
    assert_eq!(serde_json::from_str::<Text>(&kept).unwrap(), deep(8));

    assert!(serde_json::to_string(&deep(9)).is_err());
    let deeper = format!(r#"{{"key":"heard","args":[["what",{{"Nested":{kept}}}]]}}"#);
    let error = serde_json::from_str::<Text>(&deeper).unwrap_err();
    assert!(error.to_string().contains("more than 8 levels"), "{error}");
}

#[test]
fn a_message_tells_a_string_from_a_text() {
    let message = |text: bails::form::MessageText| Message::new(ComponentPath::root(), Level::Info, text);

    assert_eq!(message("Saved.".into()).text().plain(), Some("Saved."));
    assert_eq!(message(Text::new("saved").into()).text().plain(), None);
}
