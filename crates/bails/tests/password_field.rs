//! A password field (#495): never writes its value or a refused input back into the page, and is required unless
//! told otherwise.

use bails::form::{FeedbackPanel, Length};
use bails::{
    App, Button, Component, Form, Label, Mode, Page, PageContext, PasswordField, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/password.html")]
struct SignupView;

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    name: String,
    password: String,
    hint: Option<String>,
    saved: u32,
}

struct SignupPage;

impl Page for SignupPage {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup {
            password: "old secret".into(),
            ..Signup::default()
        })
    }

    fn build(_state: &Signup) -> Box<dyn Component<Signup>> {
        Box::new(SignupView {
            messages: FeedbackPanel::new(),
            saved: Label::new(|signup: &Signup| {
                format!("{} [{}] {:?}", signup.saved, signup.password.len(), signup.hint)
            }),
            form: Form::new(signup_view::Form {
                name: TextField::new(lens!(Signup => name)).validator(Length::min(3)),
                password: PasswordField::new(lens!(Signup => password)).validator(Length::min(8)),
                hint: PasswordField::new(lens!(Signup => hint)).optional(),
                save: Button::new(|signup: &mut Signup, _| signup.saved += 1),
            }),
        })
    }
}

async fn signup() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mount::<SignupPage>("/signup")
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<SignupPage>(()).await;
    tester
}

#[tokio::test]
async fn a_password_field_writes_no_value() {
    let tester = signup().await;

    tester
        .assert_attribute("form:password", "value", "")
        .assert_attribute("form:password", "aria-required", "true")
        .assert_no_attribute("form:hint", "aria-required");
    assert!(!tester.html().contains("old secret"), "{}", tester.html());
}

#[tokio::test]
async fn a_refused_submit_keeps_no_password_nor_shows_it() {
    let mut tester = signup().await;
    tester
        .form("form")
        .fill("name", "x")
        .fill("password", " s3cret <typed> ")
        .fill("hint", "my hint")
        .submit_with("save")
        .await;

    tester
        .assert_value("form:name", "x")
        .assert_attribute("form:password", "value", "")
        .assert_attribute("form:hint", "value", "");
    assert!(!tester.html().contains("s3cret"), "{}", tester.html());
    assert!(!tester.html().contains("my hint"), "{}", tester.html());
    tester.reload().await;
    assert!(!tester.html().contains("s3cret"), "{}", tester.html());
}

#[tokio::test]
async fn a_password_is_required_untrimmed_and_written_into_the_state() {
    let mut tester = signup().await;
    tester.form("form").fill("name", "Ana").submit_with("save").await;
    tester.assert_feedback("messages", &["password is required."]);

    tester
        .form("form")
        .fill("name", "Ana")
        .fill("password", " 1234567 ")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &[]);
    tester.assert_text("saved", "1 [9] None");
}
