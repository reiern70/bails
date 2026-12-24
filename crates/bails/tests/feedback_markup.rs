//! The markup and the classes an application gives the messages of a feedback panel (#1582).

use bails::form::{FeedbackItem, FeedbackPanel, Level};
use bails::{
    App, Component, ComponentExt, Constant, Container, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;

#[template("templates/feedback_markup.html")]
struct MarkupView;

fn alert(level: Level) -> &'static str {
    match level {
        Level::Error => "alert alert-danger",
        _ => "",
    }
}

fn notice(item: &FeedbackItem<'_>) -> impl Component<()> + use<> {
    let href = item.element_id().map(|id| format!("#{id}"));
    markup_view::Notice {
        title: Label::new(Constant(item.level().name())),
        to: Container::new(markup_view::notice::To {
            text: Label::new(Constant(item.text().to_owned())),
        })
        .set_attribute("href", Constant(href)),
    }
}

struct MarkupPage;

impl Page for MarkupPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(MarkupView {
            plain: FeedbackPanel::new(),
            classes: FeedbackPanel::new().list_class("messages").item_class(alert),
            list: FeedbackPanel::new().list_class("messages"),
            items: FeedbackPanel::new().item_class(alert).with_items(notice),
            labels: FeedbackPanel::new()
                .with_items(|item| Label::new(Constant(format!("{}: {}", item.path(), item.text())))),
            part: Container::new(markup_view::Part {
                say: Link::new(|_: &mut (), cx| {
                    cx.info("Info.");
                    cx.error("<b>Error</b> & \"more\"");
                }),
            }),
        })
    }
}

async fn said() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<MarkupPage>("/markup")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<MarkupPage>(()).await;
    tester.set_javascript(false);
    tester.click("part:say").await;
    tester
}

const ERROR: &str = "&lt;b&gt;Error&lt;/b&gt; &amp; &quot;more&quot;";

#[tokio::test]
async fn a_panel_writes_its_own_classes_and_the_text_alone_by_default() {
    said().await.assert_contains(&format!(
        "<ul class=\"bails-feedback\"><li class=\"bails-feedback-info\">Info.</li>\
         <li class=\"bails-feedback-error\">{ERROR}</li></ul>"
    ));
}

#[tokio::test]
async fn a_panel_adds_the_classes_of_its_list_and_of_its_items_by_level() {
    let tester = said().await;

    tester
        .assert_contains(&format!(
            "<ul class=\"bails-feedback messages\"><li class=\"bails-feedback-info\">Info.</li>\
             <li class=\"bails-feedback-error alert alert-danger\">{ERROR}</li></ul>"
        ))
        .assert_attribute("list", "class", "own messages")
        .assert_messages("classes", Level::Error, &["<b>Error</b> & \"more\""]);
}

#[tokio::test]
async fn each_message_shows_with_the_fragment_built_for_it() {
    let tester = said().await;

    tester
        .assert_attribute("items:0", "class", "bails-feedback-info")
        .assert_attribute("items:1", "class", "bails-feedback-error alert alert-danger")
        .assert_text("items:1:title", "error")
        .assert_attribute("items:1:to", "href", "#bails-part:say")
        .assert_text("items:1:to:text", "<b>Error</b> & \"more\"")
        .assert_not_contains("<b>Error")
        // The list in an item is part of its message.
        .assert_feedback("items", &["info Info.Hint", "error <b>Error</b> & \"more\"Hint"]);
}

#[tokio::test]
async fn each_message_shows_with_the_component_built_for_it() {
    said()
        .await
        .assert_feedback("labels", &["part:say: Info.", "part:say: <b>Error</b> & \"more\""]);
}
