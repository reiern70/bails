//! Notifications that show the feedback of every Ajax answer by themselves (#1528), in an application that announces
//! its Ajax answers.

use antilia_widgets::{Notification, Notifications, NotifyExt, WidgetsExt};
use bails::form::{FeedbackPanel, Level};
use bails::{
    AjaxAnswer, App, Button, Component, ComponentExt, Container, Form, Handle, Label, Link, Mode, Page, PageContext,
    Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[template("templates/notifications_ajax_answer.html")]
struct AnswersView;

const ACT: Handle = Handle::new();

/// Which feedback the notifications show.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
enum Shows {
    #[default]
    All,
    None,
    WithinForm,
    WithinAct,
    WithoutAct,
    Errors,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Answers {
    name: String,
    count: u32,
    shows: Shows,
    /// The level of the message the link leaves.
    says: Option<Level>,
    /// Whether the link sends a notification.
    notifies: bool,
    /// Whether the panel after the notifications adds itself to every Ajax answer.
    panel: bool,
    /// The components the link adds, separated by spaces.
    updates: String,
}

struct AnswersPage;

impl Page for AnswersPage {
    type Params = Answers;
    type State = Answers;

    async fn init(answers: Answers, _cx: &PageContext<'_>) -> Result<Answers> {
        Ok(answers)
    }

    fn build(answers: &Answers) -> Box<dyn Component<Answers>> {
        use answers_view::{Aside, Form as FormView};

        let notifications =
            Notifications::new().showing(|_: &Answers| vec![Notification::new(Level::Info, "Of the state.")]);
        Box::new(AnswersView {
            notifications: match answers.shows {
                Shows::All => notifications.feedback(),
                Shows::None => notifications,
                Shows::WithinForm => notifications.feedback_within("form"),
                Shows::WithinAct => notifications.feedback_within(&ACT),
                Shows::WithoutAct => notifications.feedback().feedback_without(&ACT),
                Shows::Errors => notifications.feedback().feedback_at_least(Level::Error),
            },
            form: Form::new(FormView {
                name: TextField::new(lens!(Answers => name)).required(),
                save: Button::new(|_: &mut Answers, _| {}),
            })
            .on_error(|_: &mut Answers, cx| cx.add(&COUNT)),
            count: Label::new(|answers: &Answers| answers.count).handle(COUNT),
            aside: Container::new(Aside {
                panel: FeedbackPanel::new().on_announce(|_: &AjaxAnswer, answers: &mut Answers, cx| {
                    if answers.panel {
                        cx.add_self();
                    }
                }),
            }),
            act: Link::new(|answers: &mut Answers, cx| {
                answers.count += 1;
                cx.add(&COUNT);
                answers.updates.split_whitespace().for_each(|path| cx.add_path(path));
                if let Some(level) = answers.says {
                    cx.message(level, "Said.");
                }
                if answers.notifies {
                    cx.notify(Level::Info, "Sent.");
                }
            })
            .handle(ACT),
        })
    }
}

async fn started(answers: Answers, announces: bool) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<AnswersPage>("/answers")
        .announce_ajax_answers(announces)
        .widgets()
        .build();
    let mut tester = Tester::new(app);
    tester.start::<AnswersPage>(answers).await;
    assert_eq!(notified(&tester), ["Of the state."]);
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

fn says(level: Level) -> Answers {
    Answers {
        says: Some(level),
        ..Answers::default()
    }
}

#[tokio::test]
async fn an_answer_whose_event_left_a_message_shows_it_and_not_those_of_the_state_again() {
    let mut tester = started(says(Level::Error), true).await;
    tester.click("act").await;
    tester.assert_updated("count");
    tester.assert_updated("notifications");
    assert_eq!(notified(&tester), ["Said."]);
}

#[tokio::test]
async fn the_errors_of_a_refused_input_show() {
    let mut tester = started(Answers::default(), true).await;
    tester.form("form").submit_with("save").await;
    tester.assert_updated("notifications");
    assert_eq!(notified(&tester), ["name is required."]);
}

#[tokio::test]
async fn an_answer_without_messages_leaves_them_out() {
    let mut tester = started(Answers::default(), true).await;
    tester.click("act").await;
    tester.assert_updated("count");
    tester.assert_not_updated("notifications");
}

#[tokio::test]
async fn an_application_that_does_not_announce_its_answers_leaves_them_out() {
    let mut tester = started(says(Level::Error), false).await;
    tester.click("act").await;
    tester.assert_updated("count");
    tester.assert_not_updated("notifications");
}

#[tokio::test]
async fn only_the_messages_they_show_count() {
    for (shows, level, shown) in [
        (Shows::None, Level::Error, false),
        (Shows::WithinForm, Level::Error, false),
        (Shows::WithinAct, Level::Error, true),
        (Shows::WithoutAct, Level::Error, false),
        (Shows::Errors, Level::Warning, false),
        (Shows::Errors, Level::Error, true),
    ] {
        let answers = Answers { shows, ..says(level) };
        let mut tester = started(answers, true).await;
        tester.click("act").await;
        if shown {
            tester.assert_updated("notifications");
            assert_eq!(notified(&tester), ["Said."]);
        } else {
            tester.assert_not_updated("notifications");
        }
    }
}

#[tokio::test]
async fn a_panel_of_the_answer_that_shows_the_messages_leaves_them_out() {
    let answers = Answers {
        panel: true,
        ..says(Level::Error)
    };
    let mut tester = started(answers, true).await;
    tester.click("act").await;
    tester.assert_feedback("aside:panel", &["Said."]);
    tester.assert_not_updated("notifications");
}

#[tokio::test]
async fn notifications_the_handler_adds_or_sends_to_render_whole_as_before() {
    let answers = Answers {
        updates: "notifications".to_owned(),
        ..says(Level::Error)
    };
    let mut tester = started(answers, true).await;
    tester.click("act").await;
    assert_eq!(notified(&tester), ["Said.", "Of the state."]);

    let answers = Answers {
        notifies: true,
        ..says(Level::Error)
    };
    let mut tester = started(answers, true).await;
    tester.click("act").await;
    assert_eq!(notified(&tester), ["Sent.", "Said.", "Of the state."]);
}
