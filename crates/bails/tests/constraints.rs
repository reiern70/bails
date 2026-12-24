//! A form that checks the constraints of its data's type, those of the `validator` crate (#1587).
#![cfg(feature = "validator")]

use bails::form::{Constrained, Constraints, Converter, ValidationError};
use bails::{
    App, Button, CheckBoxMultipleChoice, Component, FeedbackPanel, FieldPanel, Form, Keyed, Label, ListView, Mode,
    Page, PageContext, PasswordField, RenderContext, Result, TextField, keys, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use validator::Validate;

#[template("templates/constraints.html")]
struct SignupView;

#[template("templates/required_when_phone.html")]
struct PhoneView;

const MOST_STREET: u64 = 30;

#[derive(Clone, Default, Serialize, Deserialize, Validate, Constrained)]
#[validate(schema(function = "adult_or_free", message = "A minor pays nothing."))]
struct Signup {
    #[validate(length(min = 2, max = 10))]
    name: String,
    #[validate(required, range(min = 16, max = 99))]
    age: Option<u8>,
    #[validate(email)]
    email: Option<String>,
    #[validate(length(min = 4), custom(function = "strong"))]
    password: String,
    #[validate(must_match(other = "password"))]
    again: String,
    #[validate(range(exclusive_min = 0.0))]
    price: f64,
    #[validate(length(max = 1))]
    topics: Vec<String>,
    #[validate(nested)]
    address: Address,
    #[validate(length(max = 5))]
    dashed: String,
    #[validate(nested)]
    phone: Phone,
    #[validate(nested)]
    lines: Vec<Line>,
    /// No field of the page has it.
    #[validate(length(max = 3))]
    note: String,
}

#[derive(Clone, Default, Serialize, Deserialize, Validate, Constrained)]
struct Address {
    #[validate(length(max = "MOST_STREET"))]
    street: String,
}

#[derive(Clone, Default, Serialize, Deserialize, Validate, Constrained)]
struct Phone {
    prefix: String,
    #[validate(length(max = 9))]
    number: String,
}

#[derive(Clone, Serialize, Deserialize, Validate, Constrained)]
struct Line {
    id: u32,
    #[validate(range(min = 1, max = 5))]
    quantity: u32,
}

impl Keyed for Line {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

fn strong(password: &str) -> std::result::Result<(), validator::ValidationError> {
    if password == "password" {
        return Err(validator::ValidationError::new("no-match"));
    }
    Ok(())
}

fn adult_or_free(signup: &Signup) -> std::result::Result<(), validator::ValidationError> {
    if signup.age.is_some_and(|age| age < 18) && signup.price > 1.0 {
        return Err(validator::ValidationError::new("minor"));
    }
    Ok(())
}

/// A code shown with a dash its value lacks.
struct Dashed;

impl Converter<String> for Dashed {
    fn read(&self, input: &str, _cx: &PageContext<'_>) -> std::result::Result<String, ValidationError> {
        Ok(input.replace('-', ""))
    }

    fn write(&self, code: &String, _cx: &RenderContext<'_>) -> String {
        format!("-{code}")
    }
}

#[derive(Serialize, Deserialize)]
struct Desk {
    signup: Signup,
    saved: u32,
}

#[derive(Serialize, Deserialize)]
struct Noted {
    note: String,
}

struct SignupPage;

impl Page for SignupPage {
    type Params = Noted;
    type State = Desk;

    async fn init(Noted { note }: Noted, _cx: &PageContext<'_>) -> Result<Desk> {
        let line = |id| Line { id, quantity: 1 };
        Ok(Desk {
            signup: Signup {
                name: "Ana".into(),
                age: Some(30),
                password: "secret".into(),
                price: 5.0,
                lines: vec![line(7), line(3)],
                note,
                ..Signup::default()
            },
            saved: 0,
        })
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        Box::new(SignupView {
            messages: FeedbackPanel::new(),
            saved: Label::new(|desk: &Desk| desk.saved.to_string()),
            form: Form::new(signup_view::Form {
                name: TextField::new(lens!(Desk => signup.name)),
                age: TextField::new(lens!(Desk => signup.age)),
                email: TextField::new(lens!(Desk => signup.email)),
                password: PasswordField::new(lens!(Desk => signup.password)),
                again: PasswordField::new(lens!(Desk => signup.again)),
                price: TextField::new(lens!(Desk => signup.price)),
                topics: CheckBoxMultipleChoice::new(lens!(Desk => signup.topics), |_: &Desk| {
                    ["Rust", "Ajax"].map(str::to_owned).to_vec()
                }),
                street: TextField::new(lens!(Desk => signup.address.street)),
                dashed: TextField::new(lens!(Desk => signup.dashed)).converter(Dashed),
                phone: FieldPanel::new(
                    lens!(Desk => signup.phone),
                    PhoneView {
                        prefix: TextField::new(lens!(Phone => prefix)),
                        number: TextField::new(lens!(Phone => number)),
                    },
                    Phone::clone,
                    Ok,
                ),
                lines: ListView::new(keys(lens!(Desk => signup.lines)), |id: u32| signup_view::form::Lines {
                    quantity: TextField::new(lens!(Desk => signup.lines[id].quantity)),
                }),
                save: Button::new(|desk: &mut Desk, _| desk.saved += 1),
            })
            .validator(Constraints::at(lens!(Desk => signup)).in_fields()),
        })
    }
}

async fn tester(note: &str) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<SignupPage>("/signup/{note}")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SignupPage>(Noted { note: note.into() }).await;
    tester
}

#[tokio::test]
async fn the_fields_have_the_constraints_of_the_type_in_their_elements() {
    let tester = tester("ok").await;
    for (field, attribute, value) in [
        ("name", "maxlength", Some("10")),
        // As a `Length`'s, the least is the server's alone.
        ("name", "minlength", None),
        ("name", "aria-required", None),
        ("age", "aria-required", Some("true")),
        ("age", "min", Some("16")),
        ("age", "max", Some("99")),
        ("price", "min", Some("0")),
        ("street", "maxlength", Some("30")),
        // The length is the value's, not that of the converter's text.
        ("dashed", "maxlength", Some("4096")),
        // A field of the panel's parts, not of the state.
        ("phone:number", "maxlength", Some("4096")),
        ("lines:3:quantity", "max", Some("5")),
    ] {
        let element = tester.element(&format!("form:{field}")).unwrap();
        assert_eq!(element.attribute(attribute), value, "{field} {attribute}");
    }
    assert_eq!(
        tester.html().matches("bails-required").count(),
        1,
        "the label of the age"
    );
}

#[tokio::test]
async fn each_error_is_of_the_field_bound_to_its_place_in_the_order_of_the_form() {
    let mut tester = tester("ok").await;
    tester
        .form("form")
        .fill("name", "A")
        .fill("age", "")
        .fill("email", "ana")
        .fill("password", "password")
        .fill("again", "other")
        .fill("price", "0")
        .fill("street", &"s".repeat(31))
        .fill("dashed", "12-34-56")
        .fill("phone:number", "0123456789")
        .fill("lines:3:quantity", "6")
        .submit_with("save")
        .await;
    tester
        .assert_feedback(
            "messages",
            &[
                "name must be between 2 and 10 characters long.",
                "age is required.",
                "email must be an email address, such as name@example.com.",
                "password is not in the expected form.",
                "again must match the field it repeats.",
                "price must be more than 0.",
                "street must be at most 30 characters long.",
                "dashed must be at most 5 characters long.",
                "phone must be at most 9 characters long.",
                "quantity must be between 1 and 5.",
            ],
        )
        .assert_attribute("form:lines:3:quantity", "aria-invalid", "true")
        .assert_no_attribute("form:lines:7:quantity", "aria-invalid")
        .assert_value("form:name", "A")
        .assert_text("saved", "0");
}

#[tokio::test]
async fn the_errors_of_no_field_are_of_the_form() {
    let mut tester = tester("long").await;
    tester
        .form("form")
        .fill("password", "secret")
        .fill("again", "secret")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["note must be at most 3 characters long."]);
}

#[tokio::test]
async fn a_type_checked_as_a_whole_gives_its_own_message() {
    let mut tester = tester("ok").await;
    tester
        .form("form")
        .fill("password", "secret")
        .fill("again", "secret")
        .fill("age", "17")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["A minor pays nothing."]);

    tester
        .form("form")
        .fill("password", "secret")
        .fill("again", "secret")
        .fill("age", "18")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &[]).assert_text("saved", "1");
}
