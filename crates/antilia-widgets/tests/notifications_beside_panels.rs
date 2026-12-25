//! Notifications beside feedback panels (#1211): they leave out by themselves the messages a visible panel of the page
//! shows in the same answer, and show the others.

use antilia_widgets::{Notifications, WidgetsExt};
use bails::form::{FeedbackPanel, Level};
use bails::{
    App, Button, Component, ComponentExt, Container, Form, Link, Mode, Page, PageContext, Result, TextField, lens,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/notifications_beside_panels.html")]
struct BesideView;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Beside {
    #[serde(default)]
    name: String,
    /// Whether the form's panel is hidden.
    #[serde(default)]
    hidden: bool,
    /// Whether the element around the panel of the page's warnings is hidden.
    #[serde(default)]
    alone: bool,
    /// The components the Ajax answers render, separated by spaces.
    #[serde(default)]
    updates: String,
}

struct BesidePage;

impl Page for BesidePage {
    type Params = Beside;
    type State = Beside;

    async fn init(beside: Beside, _cx: &PageContext<'_>) -> Result<Beside> {
        Ok(beside)
    }

    fn build(_beside: &Beside) -> Box<dyn Component<Beside>> {
        use beside_view::{Aside, Form as FormView};

        Box::new(BesideView {
            notifications: Notifications::new().feedback(),
            form: Form::new(FormView {
                feedback: FeedbackPanel::within_parent().visible_when(|beside: &Beside| !beside.hidden),
                name: TextField::new(lens!(Beside => name)).required(),
                save: Button::new(|_: &mut Beside, _| {}),
            })
            .on_error(|beside: &mut Beside, cx| beside.updates.split_whitespace().for_each(|path| cx.add_path(path))),
            aside: Container::new(Aside {
                warnings: FeedbackPanel::new().only(Level::Warning),
            })
            .with_markup_id()
            .visible_when(|beside: &Beside| !beside.alone),
            say: Link::new(|beside: &mut Beside, cx| {
                cx.info("Hello.");
                cx.message_for(cx.path().clone(), Level::Warning, "Careful.");
                beside.updates.split_whitespace().for_each(|path| cx.add_path(path));
            }),
        })
    }
}

async fn started(beside: Beside, javascript: bool) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<BesidePage>("/beside")
        .widgets()
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BesidePage>(beside).await;
    tester.set_javascript(javascript);
    tester
}

/// The texts of the notifications of the last render, the newest first.
fn notified(tester: &Tester) -> Vec<String> {
    let html = tester
        .element("notifications:dismiss:incoming")
        .or_else(|| tester.element("notifications:incoming"))
        .expect("the stack of the render")
        .html()
        .to_owned();
    html.split("class=\"antilia-notification-body\">")
        .skip(1)
        .filter_map(|rest| rest.split_once("</div>"))
        .map(|(text, _)| text.to_owned())
        .collect()
}

const NAME: &str = "name is required.";

#[tokio::test]
async fn the_page_tells_once_what_a_visible_panel_shows() {
    let mut tester = started(Beside::default(), false).await;
    tester.form("form").submit_with("save").await;
    tester.assert_feedback("form:feedback", &[NAME]);
    assert_eq!(notified(&tester), [""; 0]);

    tester.click("say").await;
    tester.assert_feedback("aside:warnings", &["Careful."]);
    assert_eq!(notified(&tester), ["Hello."], "the panel takes warnings alone");
}

#[tokio::test]
async fn the_messages_of_a_hidden_panel_are_notifications() {
    let hidden = Beside {
        hidden: true,
        alone: true,
        ..Beside::default()
    };
    let mut tester = started(hidden, false).await;
    tester.form("form").submit_with("save").await;
    assert_eq!(notified(&tester), [NAME]);

    tester.click("say").await;
    assert_eq!(notified(&tester), ["Careful.", "Hello."]);
}

#[tokio::test]
async fn an_ajax_answer_counts_only_the_panels_it_renders() {
    for (updates, expected) in [
        ("notifications", &[NAME][..]),
        ("notifications aside", &[NAME]),
        ("notifications form", &[]),
        ("notifications form:feedback", &[]),
    ] {
        let beside = Beside {
            updates: updates.to_owned(),
            ..Beside::default()
        };
        let mut tester = started(beside, true).await;
        tester.form("form").submit_with("save").await;
        tester.assert_updated("notifications");
        assert_eq!(notified(&tester), expected, "{updates}");
    }
    for (updates, expected) in [
        ("notifications form", &["Careful.", "Hello."][..]),
        ("notifications aside", &["Hello."]),
        ("notifications aside:warnings", &["Hello."]),
    ] {
        let beside = Beside {
            updates: updates.to_owned(),
            ..Beside::default()
        };
        let mut tester = started(beside, true).await;
        tester.click("say").await;
        assert_eq!(notified(&tester), expected, "{updates}");
    }
}
