//! Checking input as the user types (#186): a validating form checks every field, and its own validators, at each
//! `input`, without taking anything, and the fields keep what they were sent; a field's `on_change` takes its input as
//! the user changes it, once they stopped typing into a control one types into; a change that sends a field's value
//! again leaves the page as it was, and saves no version of it (#218).

use std::time::Duration;

use bails::ajax::{AJAX_ATTRIBUTE, AjaxAttributes};
use bails::form::{FeedbackPanel, Length, Range, ValidationError};
use bails::{
    App, Button, CheckBox, Component, ComponentExt, DropDownChoice, FileField, Form, Handle, Label, Mode, Page,
    PageContext, Result, TextArea, TextField, UploadedFile, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const LEFT: Handle = Handle::new();
const SIGNUP: Handle = Handle::new();

#[template("templates/validating.html")]
struct ValidatingView;

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    name: String,
    age: Option<u8>,
    photo: Option<UploadedFile>,
    saved: u32,
    note: String,
    slow: String,
    plan: String,
    news: bool,
}

struct ValidatingPage;

impl Page for ValidatingPage {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup {
            plan: "Free".to_owned(),
            ..Signup::default()
        })
    }

    fn build(_signup: &Signup) -> Box<dyn Component<Signup>> {
        Box::new(ValidatingView {
            shown: Label::new(|signup: &Signup| signup.name.clone()),
            saved: Label::new(|signup: &Signup| signup.saved),
            signup: Form::new(validating_view::Signup {
                feedback: FeedbackPanel::new(),
                name: TextField::new(lens!(Signup => name))
                    .required()
                    .validator(Length::min(2)),
                age: TextField::new(lens!(Signup => age)).validator(Range::min(18)),
                photo: FileField::new(lens!(Signup => photo)).required(),
                save: Button::new(|signup: &mut Signup, _| signup.saved += 1),
            })
            .validator(|signup: &Signup| {
                if signup.name == "admin" {
                    Err(ValidationError::text("That name is taken.").at("name"))
                } else {
                    Ok(())
                }
            })
            .validating(|signup: &mut Signup, cx| {
                // Dropped with the input: the check takes nothing.
                signup.saved += 100;
                cx.add(&SIGNUP);
            })
            .handle(SIGNUP),
            note: TextArea::new(lens!(Signup => note)).on_change(|_: &mut Signup, cx| cx.add(&LEFT)),
            left: Label::new(|signup: &Signup| format!("{} left", 100 - signup.note.len())).handle(LEFT),
            slow: TextField::new(lens!(Signup => slow))
                .on_change(|_: &mut Signup, _| {})
                .ajax_attributes("input", AjaxAttributes::new().debounce(Duration::from_millis(500))),
            plan: DropDownChoice::new(lens!(Signup => plan), |_: &Signup| {
                vec!["Free".to_owned(), "Pro".to_owned()]
            })
            .on_change(|_: &mut Signup, _| {}),
            news: CheckBox::new(lens!(Signup => news)).on_change(|_: &mut Signup, cx| cx.add(&LEFT)),
        })
    }
}

async fn started() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<ValidatingPage>("/signup")
            .build(),
    );
    tester.start::<ValidatingPage>(()).await;
    tester
}

#[tokio::test]
async fn a_validating_form_sends_its_fields_input_to_its_event_validate_with_every_field() {
    let tester = started().await;

    assert!(
        tester
            .element("signup")
            .and_then(|form| form.attribute("data-bails-on-input").map(str::to_owned))
            .is_some_and(|url| url.ends_with("e=signup.validate")),
        "{}",
        tester.html()
    );
    tester.assert_attribute(
        "signup",
        AJAX_ATTRIBUTE,
        r#"{"input":{"tr":{"d":300,"p":true},"f":true}}"#,
    );
}

#[tokio::test]
async fn it_checks_every_field_and_its_own_validators_and_takes_nothing() {
    let mut tester = started().await;

    tester
        .form("signup")
        .fill("name", "A")
        .fill("age", "12")
        .validate()
        .await;

    // The required file field is left out: its file goes with a submit alone.
    tester
        .assert_updated("signup")
        .assert_not_updated("shown")
        .assert_feedback(
            "signup:feedback",
            &["name must be at least 2 characters long.", "age must be at least 18."],
        )
        .assert_value("signup:name", "A")
        .assert_value("signup:age", "12")
        .assert_attribute("signup:name", "aria-invalid", "true")
        .assert_no_attribute("signup:photo", "aria-invalid");

    tester
        .form("signup")
        .fill("name", "admin")
        .fill("age", "30")
        .validate()
        .await;
    tester
        .assert_feedback("signup:feedback", &["That name is taken."])
        .assert_no_attribute("signup:age", "aria-invalid");

    // Valid, it shows no message, and the fields keep what was typed; the state did not take it.
    tester.form("signup").fill("name", "Ann").validate().await;
    tester
        .assert_feedback("signup:feedback", &[])
        .assert_value("signup:name", "Ann")
        .assert_no_attribute("signup:name", "aria-invalid");
    tester.reload().await;
    tester.assert_text("shown", "").assert_text("saved", "0");
}

#[tokio::test]
async fn a_submit_takes_what_was_checked() {
    let mut tester = started().await;
    tester.form("signup").fill("name", "Ann").validate().await;

    tester
        .form("signup")
        .fill("age", "30")
        .attach("photo", "me.png", "image/png", b"\x89PNG\r\n\x1a\n")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("signup:feedback", &[])
        .assert_text("shown", "Ann")
        .assert_text("saved", "1");
}

#[tokio::test]
async fn on_change_waits_for_the_user_to_stop_typing_into_a_control_one_types_into() {
    let mut tester = started().await;

    tester
        .assert_attribute("note", AJAX_ATTRIBUTE, r#"{"input":{"tr":{"d":300,"p":true}}}"#)
        .assert_attribute("slow", AJAX_ATTRIBUTE, r#"{"input":{"tr":{"d":500,"p":true}}}"#)
        .assert_no_attribute("plan", AJAX_ATTRIBUTE)
        .assert_no_attribute("news", AJAX_ATTRIBUTE);
    for path in ["note", "slow", "plan", "news"] {
        assert!(
            tester
                .element(path)
                .and_then(|element| element.attribute("data-bails-on-input").map(str::to_owned))
                .is_some_and(|url| url.ends_with(&format!("e={path}.input"))),
            "{path}: {}",
            tester.html()
        );
    }

    tester.fire_with("note", "input", &[("note", "Hello")]).await;
    tester.assert_updated("left").assert_text("left", "95 left");

    tester.fire_with("news", "input", &[("news", "on")]).await;
    tester.assert_updated("left");
}

#[tokio::test]
async fn a_field_s_change_that_sends_its_value_again_keeps_the_pages_version() {
    let mut tester = started().await;
    tester.fire_with("slow", "input", &[("slow", "Ann")]).await;
    let url = tester.url().to_owned();

    // The same value again leaves the page as it was: no new version (#218).
    tester.fire_with("slow", "input", &[("slow", "Ann")]).await;
    assert_eq!(tester.url(), url);

    tester.fire_with("slow", "input", &[("slow", "Bea")]).await;
    assert_ne!(tester.url(), url);
}
