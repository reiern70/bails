//! Validators that report several errors (#1162), of a field and of a form.

use bails::form::{Awaiting, FeedbackPanel, Length, ValidationError, Validator, validate_within};
use bails::{
    App, Button, Component, Container, Form, Label, Mode, Page, PageContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/several_errors.html")]
struct TripView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    password: String,
    from: u32,
    to: u32,
}

fn strong(password: &str) -> std::result::Result<(), ValidationError> {
    let digit = password.chars().any(|c| c.is_ascii_digit());
    let upper = password.chars().any(char::is_uppercase);
    ValidationError::all(
        Length::min(8)
            .validate(password)
            .err()
            .into_iter()
            .chain((!digit).then(|| ValidationError::text("Needs a digit.")))
            .chain((!upper).then(|| ValidationError::text("Needs a capital."))),
    )
}

fn dates(trip: &Trip) -> std::result::Result<(), ValidationError> {
    if trip.from == 0 && trip.to == 0 {
        Err(ValidationError::text("No start.")
            .at("from")
            .and(ValidationError::text("No end.").at("to"))
            .and(ValidationError::text("No trip.")))
    } else {
        Ok(())
    }
}

/// Asks [`dates`] for the form around the dates'.
struct Around;

impl Validator<Trip> for Around {
    fn validate(&self, _trip: &Trip) -> std::result::Result<(), ValidationError> {
        Ok(())
    }

    fn validate_in(&self, trip: &Trip, cx: &PageContext<'_>) -> std::result::Result<(), ValidationError> {
        if trip.from + trip.to == 1 {
            return validate_within(&|_: &Trip| dates(&Trip::default()), trip, cx, "dates:trip");
        }
        Ok(())
    }
}

struct TripPage;

impl Page for TripPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip::default())
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        use trip_view::form::{Dates, dates::Trip as TripForm};

        Box::new(TripView {
            messages: FeedbackPanel::new(),
            taken: Label::new(|trip: &Trip| trip.password.clone()),
            form: Form::new(trip_view::Form {
                password: TextField::new(lens!(Trip => password))
                    .validator(|password: &String| strong(password))
                    .validator(Awaiting::new(|password: &String, _: &PageContext<'_>| {
                        let leaked = password == "Password1";
                        async move {
                            ValidationError::all(
                                ["Leaked.", "Twice."]
                                    .into_iter()
                                    .filter(|_| leaked)
                                    .map(ValidationError::text),
                            )
                        }
                    })),
                dates: Container::new(Dates {
                    trip: Form::new(TripForm {
                        from: TextField::new(lens!(Trip => from)).required(),
                        to: TextField::new(lens!(Trip => to)).required(),
                    })
                    .validator(dates),
                }),
                save: Button::new(|_: &mut Trip, _| {}),
            })
            .validator(Around),
        })
    }
}

async fn submit(password: &str, from: &str, to: &str) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<TripPage>("/trip")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TripPage>(()).await;
    tester
        .form("form")
        .fill("password", password)
        .fill("dates:trip:from", from)
        .fill("dates:trip:to", to)
        .submit_with("save")
        .await;
    tester
}

#[tokio::test]
async fn each_error_of_a_field_s_validator_is_its_own_message_in_order() {
    submit("short", "1", "2").await.assert_feedback(
        "messages",
        &[
            "password must be at least 8 characters long.",
            "Needs a digit.",
            "Needs a capital.",
        ],
    );
    submit("Password1", "1", "2")
        .await
        .assert_feedback("messages", &["Leaked.", "Twice."]);
    submit("Correct1", "1", "2")
        .await
        .assert_feedback("messages", &[])
        .assert_text("taken", "Correct1");
}

#[tokio::test]
async fn each_error_of_a_form_s_validator_is_about_its_own_component() {
    // Those of the form itself, and those the form around it asks a validator of it for.
    for from in ["0", "1"] {
        submit("Correct1", from, "0")
            .await
            .assert_feedback("messages", &["No start.", "No end.", "No trip."])
            .assert_attribute("form:dates:trip:from", "aria-invalid", "true")
            .assert_attribute("form:dates:trip:to", "aria-invalid", "true");
    }
}
