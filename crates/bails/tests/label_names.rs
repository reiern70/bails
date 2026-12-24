//! Fields named by the text of their labels in the markup, `<bails:label>` (#1583).

use bails::form::{FeedbackPanel, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, Form, Keyed, ListView, Mode, Page, PageContext, Result, TextField, Texts,
    keys, lens, template,
};
use bails_test::Tester;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

#[template("templates/label_names/survey.html")]
struct SurveyView;

#[derive(Default, Serialize, Deserialize)]
struct Survey {
    name: String,
    email: String,
    age: String,
    code: String,
    city: String,
    zip: String,
    plain: String,
    questions: Vec<Question>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Question {
    id: u32,
    answer: String,
}

impl Keyed for Question {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

struct SurveyPage;

impl Page for SurveyPage {
    type Params = ();
    type State = Survey;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Survey> {
        Ok(Survey {
            questions: vec![Question {
                id: 7,
                answer: String::new(),
            }],
            ..Survey::default()
        })
    }

    fn build(_survey: &Survey) -> Box<dyn Component<Survey>> {
        Box::new(SurveyView {
            messages: FeedbackPanel::new(),
            form: Form::new(survey_view::Form {
                name: TextField::new(lens!(Survey => name)).required(),
                email: TextField::new(lens!(Survey => email)).required(),
                age: TextField::new(lens!(Survey => age))
                    .required()
                    .label(|_: &Survey| "<Age>"),
                code: TextField::new(lens!(Survey => code)).required(),
                city: TextField::new(lens!(Survey => city)).required(),
                zip: TextField::new(lens!(Survey => zip)).required(),
                plain: TextField::new(lens!(Survey => plain)).required(),
                questions: ListView::new(keys(lens!(Survey => questions)), |key: u32| {
                    survey_view::form::Questions {
                        answer: TextField::new(lens!(Survey => questions[key].answer)).required(),
                    }
                }),
                save: Button::new(|_: &mut Survey, _| {}),
            })
            .validator(|_: &Survey| Err(ValidationError::new("clash").with_label("other", "city").at("name"))),
        })
    }
}

/// A page whose template's file has the name of the other's, and a field at the same path.
mod other {
    use super::*;

    #[template("templates/label_names/other/survey.html")]
    struct OtherView;

    #[derive(Default, Serialize, Deserialize)]
    pub struct Product {
        name: String,
        city: String,
    }

    pub struct OtherPage;

    impl Page for OtherPage {
        type Params = ();
        type State = Product;

        async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Product> {
            Ok(Product::default())
        }

        fn build(_product: &Product) -> Box<dyn Component<Product>> {
            Box::new(OtherView {
                messages: FeedbackPanel::new(),
                form: Form::new(other_view::Form {
                    name: TextField::new(lens!(Product => name)).required(),
                    city: TextField::new(lens!(Product => city)).required(),
                    save: Button::new(|_: &mut Product, _| {}),
                }),
            })
        }
    }
}

const EN: &str = "clash = { $label }, not { $other }.";
const ES: &str = "clash = { $label }, no { $other }.\nrequired = Escriba { $label }.";

fn tester(mode: Mode) -> Tester {
    let texts = Texts::builder()
        .add("en", EN)
        .add("es", ES)
        .add_template("survey", "en", "form-mail = E-mail\nform-code-label = Code")
        .add_template("survey", "es", "form-mail = Correo\nform-code-label = Código")
        .default_language("en")
        .build()
        .expect("the texts are right");
    let app = App::builder()
        .mode(mode)
        .texts(texts)
        .mount::<SurveyPage>("/survey")
        .mount::<other::OtherPage>("/other")
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, "en").set_javascript(false);
    tester
}

const ENGLISH: [&str; 8] = [
    "First & last name is required.",
    "E-mail is required.",
    "<Age> is required.",
    "Code is required.",
    "Town is required.",
    "Postcode is required.",
    "plain is required.",
    "Answer is required.",
];

#[tokio::test]
async fn the_text_of_a_label_names_its_field_in_messages_in_the_language_of_each_render() {
    let mut tester = tester(Mode::Development);
    tester.start::<SurveyPage>(()).await;
    tester.form("form").submit_with("save").await;
    tester.assert_feedback("messages", &ENGLISH);

    tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;
    tester.assert_feedback(
        "messages",
        &[
            "Escriba Nombre y apellido.",
            "Escriba Correo.",
            "Escriba <Age>.",
            "Escriba Código.",
            "Escriba Ciudad.",
            "Escriba Código postal.",
            "Escriba plain.",
            "Escriba Respuesta.",
        ],
    );

    tester.set_header(ACCEPT_LANGUAGE, "en").reload().await;
    tester.assert_feedback("messages", &ENGLISH);
}

#[tokio::test]
async fn the_text_of_a_label_names_its_field_in_the_message_of_another() {
    let mut tester = tester(Mode::Development);
    tester.start::<SurveyPage>(()).await;
    let mut form = tester.form("form");
    for field in [
        "name",
        "email",
        "age",
        "code",
        "city",
        "zip",
        "plain",
        "questions:7:answer",
    ] {
        form = form.fill(field, "1");
    }
    form.submit_with("save").await;
    tester.assert_feedback("messages", &["First & last name, not Town."]);
}

#[tokio::test]
async fn a_label_writes_what_names_its_field_else_its_own_text() {
    for mode in [Mode::Development, Mode::Production] {
        let mut tester = tester(mode);
        tester.start::<SurveyPage>(()).await;
        for written in [
            r#"for="bails-form:city">Town</label>"#,
            "First &amp; last\nname ",
            "</b> *</label>",
            r#"for="bails-form:email">E-mail</label>"#,
            r#"for="bails-form:age">&lt;Age&gt;</label>"#,
            r#"for="bails-form:code">Code</label>"#,
            r#"for="bails-form:plain"></label>"#,
            r#"for="bails-form:questions:7:answer">Answer</label>"#,
            ">Postcode <input",
        ] {
            tester.assert_contains(written);
        }
        // The empty label of the city too, named by the other one.
        assert_eq!(
            tester.html().matches(r#"for="bails-form:city">Town</label>"#).count(),
            2
        );
        assert!(!tester.html().contains("bails:label"));
    }
}

#[tokio::test]
async fn templates_of_the_same_file_name_keep_their_own_names() {
    let mut tester = tester(Mode::Development);
    tester.start::<other::OtherPage>(()).await;
    tester.form("form").submit_with("save").await;
    // Its city has no label: the other template's is not its name.
    tester.assert_feedback("messages", &["Product is required.", "city is required."]);
}
