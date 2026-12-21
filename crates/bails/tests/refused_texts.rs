//! The messages of a refused form (#1087), looked up by each render that shows them, with the labels they name.

use bails::form::{FeedbackPanel, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, Form, Mode, Page, PageContext, Result, Text, TextField, Texts, lens, template,
};
use bails_test::Tester;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

#[template("templates/refused_texts.html")]
struct RefusedView;

#[derive(Default, Serialize, Deserialize)]
struct Entry {
    name: String,
    age: Option<u32>,
    code: String,
    again: String,
}

struct RefusedPage;

impl Page for RefusedPage {
    type Params = ();
    type State = Entry;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Entry> {
        Ok(Entry::default())
    }

    fn build(_state: &Entry) -> Box<dyn Component<Entry>> {
        Box::new(RefusedView {
            messages: FeedbackPanel::new(),
            form: Form::new(refused_view::Form {
                name: TextField::new(lens!(Entry => name)).required(),
                age: TextField::new(lens!(Entry => age)).label(|_: &Entry| Text::new("years")),
                code: TextField::new(lens!(Entry => code)).validator(|code: &String| match code.as_str() {
                    "literal" => Err(ValidationError::text("As it is.")),
                    "odd" => Err(ValidationError::new("odd").with_text("unit", "unit")),
                    _ => Ok(()),
                }),
                again: TextField::new(lens!(Entry => again)),
                save: Button::new(|_: &mut Entry, _| {}),
            })
            .validator(|entry: &Entry| match entry.again == entry.code {
                true => Ok(()),
                false => Err(ValidationError::new("differs").with_label("other", "age").at("again")),
            }),
        })
    }
}

const EN: &str = "years = Years
unit = units
odd = { $label }: { $input } has odd { $unit }.
differs = { $label } differs, not { $other }.";
const ES: &str = "years = Edad
unit = unidades
required = Escriba { $label }.
not-an-integer = { $label } no es un entero: { $input }.
odd = { $label }: { $input } tiene { $unit } impares.
differs = { $label } difiere, no { $other }.";

fn tester(format: u8) -> Tester {
    let texts = Texts::builder()
        .add("en", EN)
        .add("es", ES)
        .add_template("refused_texts", "en", "form-name-label = Name")
        .add_template("refused_texts", "es", "form-name-label = el nombre")
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<RefusedPage>("/")
        .mode(Mode::Development)
        .texts(texts)
        .page_state_format(format)
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, "en").set_javascript(false);
    tester
}

#[tokio::test]
async fn a_refused_form_shown_again_in_another_language_has_its_messages_in_it() {
    let mut tester = tester(bails::state::PAGE_STATE_FORMAT);
    tester.start::<RefusedPage>(()).await;
    tester
        .form("form")
        .fill("age", "<b>x</b>")
        .fill("code", "odd")
        .submit_with("save")
        .await;
    // `required` and `not-an-integer` have no English text: Bails' default wording.
    let english = [
        "Name is required.",
        "Years must be a whole number.",
        "code: odd has odd units.",
    ];
    tester.assert_feedback("messages", &english);

    tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;
    tester
        .assert_feedback(
            "messages",
            &[
                "Escriba el nombre.",
                "Edad no es un entero: <b>x</b>.",
                "code: odd tiene unidades impares.",
            ],
        )
        .assert_value("form:code", "odd");

    tester.set_header(ACCEPT_LANGUAGE, "en").reload().await;
    tester.assert_feedback("messages", &english);
}

#[tokio::test]
async fn the_messages_of_a_forms_validator_name_their_labels_in_the_language_of_the_render() {
    let mut tester = tester(bails::state::PAGE_STATE_FORMAT);
    tester.start::<RefusedPage>(()).await;
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("code", "a")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["again differs, not Years."]);

    tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;
    tester.assert_feedback("messages", &["again difiere, no Edad."]);
}

#[tokio::test]
async fn a_literal_message_stays_as_it_is() {
    let mut tester = tester(bails::state::PAGE_STATE_FORMAT);
    tester.start::<RefusedPage>(()).await;
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("code", "literal")
        .submit_with("save")
        .await;

    tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;

    tester.assert_feedback("messages", &["As it is."]);
}

#[tokio::test]
async fn the_formats_before_keep_the_messages_as_they_read_when_they_were_added() {
    for format in 1..5 {
        let mut tester = tester(format);
        tester.start::<RefusedPage>(()).await;
        tester.form("form").submit_with("save").await;

        tester.set_header(ACCEPT_LANGUAGE, "es").reload().await;

        tester.assert_feedback("messages", &["Name is required."]);
    }
}
