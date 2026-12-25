//! A button's own handler of the input its form refused (#1152).

use bails::form::FeedbackPanel;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, TextField, lens,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const MESSAGES: Handle = Handle::new();

#[template("templates/button_errors.html")]
struct ErrorsView;

#[derive(Default, Serialize, Deserialize)]
struct Letter {
    name: String,
    log: String,
}

struct ErrorsPage;

impl Page for ErrorsPage {
    type Params = ();
    type State = Letter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Letter> {
        Ok(Letter::default())
    }

    fn build(_letter: &Letter) -> Box<dyn Component<Letter>> {
        Box::new(ErrorsView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            log: Label::new(|letter: &Letter| letter.log.clone()).with_markup_id(),
            form: Form::new(errors_view::Form {
                name: TextField::new(lens!(Letter => name)).required(),
                save: Button::new(|letter: &mut Letter, _| letter.log.push_str(" saved")).on_error(
                    |letter: &mut Letter, cx| {
                        letter.log.push_str(" save refused");
                        let button = cx.path().to_string();
                        cx.info(format!("Not saved by {button}."));
                        cx.add(&MESSAGES);
                    },
                ),
                send: Button::new(|letter: &mut Letter, _| letter.log.push_str(" sent"))
                    .on_error(|_: &mut Letter, cx| cx.info("Not sent.")),
                plain: Button::new(|letter: &mut Letter, _| letter.log.push_str(" plain")),
                cancel: Button::new(|letter: &mut Letter, _| letter.log.push_str(" cancelled"))
                    .on_error(|_: &mut Letter, cx| cx.info("Not cancelled."))
                    .skip_validation(),
            })
            .on_submit(|letter: &mut Letter, _| letter.log.push_str(" submitted"))
            .on_error(|_: &mut Letter, cx| cx.info("Refused.")),
        })
    }
}

async fn tester(javascript: bool) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ErrorsPage>("/errors")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ErrorsPage>(()).await;
    tester.set_javascript(javascript);
    tester
}

#[tokio::test]
async fn the_button_pressed_hears_of_the_input_refused_before_the_form() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;

        tester.form("form").submit_with("save").await;

        // Its answer holds what it added, and what it changed in the state is gone.
        if javascript {
            tester.assert_updated("messages");
        }
        tester
            .assert_feedback(
                "messages",
                &["name is required.", "Not saved by form:save.", "Refused."],
            )
            .assert_text("log", "");

        tester.form("form").submit_with("send").await;
        tester.assert_feedback("messages", &["name is required.", "Not sent.", "Refused."]);

        tester.form("form").submit_with("plain").await;
        tester.assert_feedback("messages", &["name is required.", "Refused."]);
    }
}

#[tokio::test]
async fn a_button_whose_form_took_the_input_or_did_not_read_it_hears_nothing() {
    let mut tester = tester(false).await;

    tester.form("form").submit_with("cancel").await;
    tester.assert_feedback("messages", &[]).assert_text("log", "cancelled");

    tester.form("form").fill("name", "Ana").submit_with("save").await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("log", "cancelled saved submitted");
}
