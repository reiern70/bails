//! A form's validator that names the fields it reads runs once those passed, whatever the other fields did (#1580).

use bails::form::{Awaiting, Depending, Equal, FeedbackPanel, Length, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, Container, Form, Handle, Mode, Page, PageContext, Result, TextField, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const FORM: Handle = Handle::new();

#[template("templates/dependent_validators.html")]
struct SignupView;

/// Which validators the form has, and what became of its fields.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Case {
    validators: String,
    #[serde(default)]
    hidden: String,
    #[serde(default)]
    disabled: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    case: Case,
    name: String,
    first: String,
    second: String,
    expected: String,
    from: String,
    to: String,
    note: String,
    saved: bool,
}

type Checked = std::result::Result<(), ValidationError>;

fn differ(signup: &Signup) -> Checked {
    if signup.first == signup.second {
        Ok(())
    } else {
        Err(ValidationError::text("They differ."))
    }
}

fn field(
    lens: impl bails::model::Lens<Signup, Target = String> + Clone + 'static,
    id: &'static str,
) -> impl Component<Signup> {
    TextField::new(lens)
        .validator(Length::max(5))
        .visible_when(move |signup: &Signup| !signup.case.hidden.contains(id))
        .enabled_when(move |signup: &Signup| !signup.case.disabled.contains(id))
}

struct SignupPage;

impl Page for SignupPage {
    type Params = Case;
    type State = Signup;

    async fn init(case: Case, _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup {
            case,
            expected: "12345".to_owned(),
            ..Signup::default()
        })
    }

    fn build(signup: &Signup) -> Box<dyn Component<Signup>> {
        let first = Handle::new();
        let inner = Form::new(signup_view::form::Inner {
            from: TextField::new(lens!(Signup => from)).validator(Length::max(5)),
            to: TextField::new(lens!(Signup => to)),
            note: TextField::new(lens!(Signup => note)).validator(Length::max(5)),
        });
        let form = Form::new(signup_view::Form {
            feedback: FeedbackPanel::new(),
            name: TextField::new(lens!(Signup => name)).required(),
            pair: Container::new(signup_view::form::Pair {
                first: field(lens!(Signup => first), "first").handle(first),
                second: field(lens!(Signup => second), "second"),
            }),
            inner: match signup.case.validators.as_str() {
                "inner" => inner.validator(
                    Depending::new(|signup: &Signup| {
                        if signup.from > signup.to {
                            Err(ValidationError::text("Backwards.").at("to"))
                        } else {
                            Ok(())
                        }
                    })
                    .on("from")
                    .on("to"),
                ),
                _ => inner,
            },
            save: Button::new(|signup: &mut Signup, _| signup.saved = true),
        })
        .validating(|_: &mut Signup, cx| cx.add(&FORM));
        let equal = Equal::new(lens!(Signup => first), lens!(Signup => second), "pair:second");
        Box::new(SignupView {
            form: match signup.case.validators.as_str() {
                "named" => form.validator(Depending::new(differ).on(&first).on("pair:second")),
                "container" => form.validator(Depending::new(differ).on("pair")),
                "unnamed" => form.validator(differ),
                "nowhere" => form.validator(Depending::new(differ).on("pair").on("pair:third")),
                "awaiting" => form.validator(
                    Depending::new(Awaiting::new(|signup: &Signup, _: &PageContext<'_>| {
                        let checked = differ(signup);
                        async move { checked }
                    }))
                    .on("pair"),
                ),
                "equal" => form.validator(equal),
                "equal to the state" => form.validator(Equal::new(
                    lens!(Signup => expected),
                    lens!(Signup => second),
                    "pair:second",
                )),
                _ => form,
            }
            .handle(FORM),
        })
    }
}

async fn page(validators: &str, hidden: &str, disabled: &str) -> Tester {
    let app = App::builder().mode(Mode::Development).mount::<SignupPage>("/").build();
    let mut tester = Tester::new(app);
    let case = Case {
        validators: validators.to_owned(),
        hidden: hidden.to_owned(),
        disabled: disabled.to_owned(),
    };
    tester.start::<SignupPage>(case).await;
    tester.assert_status(StatusCode::OK);
    tester
}

const REQUIRED: &str = "name is required.";
const DIFFER: &str = "They differ.";

#[tokio::test]
async fn a_validator_runs_once_the_fields_it_names_passed_whatever_the_others_did() {
    for validators in ["named", "container", "awaiting"] {
        let mut tester = page(validators, "", "").await;
        tester.form("form").fill("pair:first", "a").submit_with("save").await;
        tester
            .assert_feedback("form:feedback", &[REQUIRED, DIFFER])
            .assert_value("form:pair:first", "a");
        let signup = tester.state::<SignupPage>();
        assert!(
            signup.first.is_empty() && !signup.saved,
            "{validators}: nothing is taken"
        );

        // Alone, it refuses the submit too.
        let form = tester.form("form").fill("name", "Ana").fill("pair:first", "a");
        form.submit_with("save").await;
        tester.assert_feedback("form:feedback", &[DIFFER]);

        let form = tester.form("form").fill("name", "Ana").fill("pair:first", "");
        form.submit_with("save").await;
        assert!(tester.state::<SignupPage>().saved, "{validators}");
    }
}

#[tokio::test]
async fn a_validator_waits_for_each_field_it_names() {
    for validators in ["named", "container", "awaiting", "equal"] {
        for field in ["first", "second"] {
            let mut tester = page(validators, "", "").await;
            let form = tester.form("form").fill("name", "Ana");
            form.fill(&format!("pair:{field}"), "too long").submit().await;
            let message = format!("{field} must be at most 5 characters long.");
            tester.assert_feedback("form:feedback", &[&message]);
        }
    }
}

#[tokio::test]
async fn a_validator_that_names_no_field_waits_for_all() {
    let mut tester = page("unnamed", "", "").await;
    tester.form("form").fill("pair:first", "a").submit().await;
    tester.assert_feedback("form:feedback", &[REQUIRED]);

    let form = tester.form("form").fill("name", "Ana").fill("pair:first", "a");
    form.submit().await;
    tester.assert_feedback("form:feedback", &[DIFFER]);
}

#[tokio::test]
async fn a_validator_is_left_out_when_a_field_is_hidden_or_none_is_enabled() {
    for (validators, hidden, disabled, runs) in [
        ("named", "second", "", false),
        ("named", "first second", "", false),
        ("named", "", "first second", false),
        ("named", "", "second", true),
        ("nowhere", "", "", false),
        ("equal", "second", "", false),
        ("equal", "", "first second", false),
        ("equal", "", "second", true),
    ] {
        let mut tester = page(validators, hidden, disabled).await;
        let mut form = tester.form("form").fill("name", "Ana");
        if !hidden.contains("first") && !disabled.contains("first") {
            form = form.fill("pair:first", "a");
        }
        form.submit_with("save").await;
        let saved = tester.state::<SignupPage>().saved;
        assert_eq!(saved, !runs, "{validators}, hidden: {hidden}, disabled: {disabled}");
    }
}

#[tokio::test]
async fn equal_names_the_fields_bound_to_its_places() {
    let mut tester = page("equal", "", "").await;
    tester.form("form").fill("pair:first", "a").submit().await;
    tester.assert_feedback("form:feedback", &[REQUIRED, "second must match the field it repeats."]);

    // No field is bound to the other place, which is compared as the state has it.
    let mut tester = page("equal to the state", "", "").await;
    tester.form("form").fill("pair:second", "1").submit().await;
    tester.assert_feedback("form:feedback", &[REQUIRED, "second must match the field it repeats."]);
}

#[tokio::test]
async fn a_check_as_the_user_types_runs_the_validators_whose_fields_passed() {
    let mut tester = page("named", "", "").await;
    tester.form("form").fill("pair:first", "a").validate().await;
    tester.assert_feedback("form:feedback", &[REQUIRED, DIFFER]);
}

#[tokio::test]
async fn a_validator_of_a_form_inside_names_its_fields_from_that_form() {
    let mut tester = page("inner", "", "").await;
    let form = tester.form("form").fill("inner:from", "b").fill("inner:to", "a");
    form.fill("inner:note", "too long").submit().await;
    tester
        .assert_feedback(
            "form:feedback",
            &[REQUIRED, "note must be at most 5 characters long.", "Backwards."],
        )
        .assert_attribute("form:inner:to", "aria-invalid", "true");
}
