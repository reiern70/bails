//! Validators that await (#1151), as one that asks a database: of a field, of a choice and of a form, on a submit, as the
//! user types and in a field's Ajax behavior.

use std::future::Future;
use std::sync::{Arc, Mutex};

use bails::form::{Awaiting, FeedbackPanel, Length, ValidationError, Validator};
use bails::{
    App, Button, Component, ComponentExt, DropDownChoice, Form, Handle, Label, Mode, Page, PageContext, Result,
    TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const MESSAGES: Handle = Handle::new();
const SUMMARY: Handle = Handle::new();

#[template("templates/awaiting_validators.html")]
struct SignupView;

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    name: String,
    plan: String,
    saved: u32,
}

/// What was asked, in order.
#[derive(Clone, Default)]
struct Asked(Arc<Mutex<Vec<String>>>);

impl Asked {
    async fn is_taken(&self, what: &str, value: &str) -> bool {
        tokio::task::yield_now().await;
        self.0.lock().unwrap().push(format!("{what} {value}"));
        value.contains("taken")
    }

    fn all(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Refuses, as `what`, a value that is taken.
fn free(
    what: &'static str,
    value: &str,
    cx: &PageContext<'_>,
) -> impl Future<Output = std::result::Result<(), ValidationError>> + Send + use<> {
    let asked = cx.extension::<Asked>().expect("the request has it").clone();
    let value = value.to_owned();
    async move {
        if asked.is_taken(what, &value).await {
            Err(ValidationError::text(format!("{what}: {value} is taken.")))
        } else {
            Ok(())
        }
    }
}

struct SignupPage;

impl Page for SignupPage {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup::default())
    }

    fn build(_signup: &Signup) -> Box<dyn Component<Signup>> {
        Box::new(SignupView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            summary: Label::new(|signup: &Signup| format!("{:?} {:?} {}", signup.name, signup.plan, signup.saved))
                .handle(SUMMARY),
            signup: Form::new(signup_view::Signup {
                name: TextField::new(lens!(Signup => name))
                    .validator(Awaiting::new(|name: &String, cx: &PageContext<'_>| {
                        free("first", name, cx)
                    }))
                    .validator(Awaiting::new(|name: &String, cx: &PageContext<'_>| {
                        free("second", name, cx)
                    }))
                    .validator(Length::min(3))
                    .on_update("change", |_: &mut Signup, cx| cx.add(&SUMMARY))
                    .on_update_error(|_: &mut Signup, cx| cx.add(&MESSAGES)),
                plan: DropDownChoice::new(lens!(Signup => plan), |_: &Signup| {
                    vec![String::new(), "free".to_owned(), "taken".to_owned()]
                })
                .validator(Awaiting::new(|plan: &String, cx: &PageContext<'_>| {
                    free("plan", plan, cx)
                })),
                save: Button::new(|signup: &mut Signup, _| signup.saved += 1),
            })
            .validator(Awaiting::new(|signup: &Signup, cx: &PageContext<'_>| {
                let check = free("form", &format!("{}/{}", signup.name, signup.plan), cx);
                async move { check.await.map_err(|error| error.at("name")) }
            }))
            .validating(|_: &mut Signup, cx| cx.add(&MESSAGES)),
        })
    }
}

async fn started() -> (Tester, Asked) {
    let asked = Asked::default();
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<SignupPage>("/signup")
            .build(),
    )
    .with_extension(asked.clone());
    tester.start::<SignupPage>(()).await;
    (tester, asked)
}

#[tokio::test]
async fn they_are_awaited_in_order_before_the_form_takes_the_input() {
    for javascript in [true, false] {
        let (mut tester, asked) = started().await;
        tester.set_javascript(javascript);
        tester
            .form("signup")
            .fill("name", "anna")
            .select("plan", "free")
            .submit_with("save")
            .await;

        tester.assert_text("summary", "\"anna\" \"free\" 1");
        assert_eq!(
            asked.all(),
            ["first anna", "second anna", "plan free", "form anna/free"]
        );
    }
}

#[tokio::test]
async fn the_first_that_refuses_gives_the_fields_error_and_the_state_stays() {
    let (mut tester, asked) = started().await;
    tester
        .form("signup")
        .fill("name", "taken")
        .select("plan", "taken")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["first: taken is taken.", "plan: taken is taken."])
        .assert_attribute("signup:name", "aria-invalid", "true")
        .assert_attribute("signup:name", "value", "taken")
        .assert_text("summary", "\"\" \"\" 0");
    // Neither the field's second validator nor the form's was asked.
    assert_eq!(asked.all(), ["first taken", "plan taken"]);
}

#[tokio::test]
async fn they_are_not_asked_about_what_the_others_refuse() {
    let (mut tester, asked) = started().await;
    tester.form("signup").fill("name", "an").submit_with("save").await;

    tester.assert_feedback("messages", &["name must be at least 3 characters long."]);
    assert!(asked.all().is_empty());
}

#[tokio::test]
async fn an_ajax_behavior_of_the_field_awaits_them() {
    let (mut tester, _) = started().await;
    tester.fire_with("signup:name", "change", &[("name", "taken")]).await;
    tester
        .assert_feedback("messages", &["first: taken is taken."])
        .assert_text("summary", "\"\" \"\" 0");

    tester.fire_with("signup:name", "change", &[("name", "anna")]).await;
    tester.assert_text("summary", "\"anna\" \"\" 0");
}

#[tokio::test]
async fn a_validating_form_awaits_them_as_the_user_types() {
    let (mut tester, _) = started().await;
    tester
        .fire_with("signup", "input", &[("name", "anna-taken"), ("plan", "")])
        .await;
    tester.assert_feedback("messages", &["first: anna-taken is taken."]);
}

#[test]
fn a_value_nothing_awaits_the_check_of_is_refused() {
    let validator = Awaiting::new(|_: &String, _: &PageContext<'_>| async { Ok(()) });
    assert!(validator.validate(&"anna".to_owned()).is_err());
}
