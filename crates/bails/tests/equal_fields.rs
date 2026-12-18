//! A form's check that two fields hold the same value (#956): its message names the first field by its label or by a
//! text of the application, in the page's language, or does not name it.

use bails::form::{Equal, FeedbackPanel, FormTextsExt};
use bails::{App, Button, Component, Form, Mode, Page, PageContext, Result, TextField, Texts, lens, template};
use bails_test::Tester;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

#[template("templates/equal_fields.html")]
struct SignupView;

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    email: String,
    repeat: String,
    pin: String,
    again: String,
    code: String,
    copy: String,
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
            signup: Form::new(signup_view::Signup {
                feedback: FeedbackPanel::new(),
                email: TextField::new(lens!(Signup => email)),
                repeat: TextField::new(lens!(Signup => repeat)),
                pin: TextField::new(lens!(Signup => pin)),
                again: TextField::new(lens!(Signup => again)),
                code: TextField::new(lens!(Signup => code)),
                copy: TextField::new(lens!(Signup => copy)),
                save: Button::new(|_: &mut Signup, _| ()),
            })
            .validator(Equal::new(lens!(Signup => email), lens!(Signup => repeat), "repeat").other("email"))
            .validator(Equal::new(lens!(Signup => pin), lens!(Signup => again), "again").other_text("secret"))
            .validator(Equal::new(lens!(Signup => code), lens!(Signup => copy), "copy")),
        })
    }
}

#[tokio::test]
async fn the_message_of_two_fields_that_differ_is_in_the_page_s_language_whole() {
    for (language, messages) in [
        (
            "en",
            [
                "Repeat must be the same as Email.",
                "again must be the same as the secret number.",
                "copy must match the field it repeats.",
            ],
        ),
        (
            "es",
            [
                "«Repetir» debe coincidir con «Correo».",
                "«again» debe coincidir con «el número secreto».",
                "«copy» debe coincidir con el campo que repite.",
            ],
        ),
    ] {
        let texts = Texts::builder()
            .add("en", "secret = the secret number")
            .add_template(
                "equal_fields",
                "en",
                "signup-email-label = Email\nsignup-repeat-label = Repeat",
            )
            .add("es", "secret = el número secreto")
            .add_template(
                "equal_fields",
                "es",
                "signup-email-label = Correo\nsignup-repeat-label = Repetir",
            )
            .form_texts(&["en", "es"])
            .default_language("en")
            .build()
            .expect("the texts read");
        let app = App::builder()
            .mount::<SignupPage>("/")
            .mode(Mode::Development)
            .texts(texts)
            .build();
        let mut tester = Tester::new(app);
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<SignupPage>(()).await;

        tester
            .form("signup")
            .fill("email", "a@example.com")
            .fill("pin", "1")
            .fill("code", "x")
            .submit_with("save")
            .await;

        tester.assert_feedback("signup:feedback", &messages);
    }
}
