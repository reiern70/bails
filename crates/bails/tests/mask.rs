//! A field whose text is written in a mask (#1586).

use bails::form::{FeedbackPanel, Mask};
use bails::{App, Button, Component, Form, Label, Mode, Page, PageContext, Result, TextField, lens, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/mask.html")]
struct PersonView;

#[derive(Serialize, Deserialize)]
struct Person {
    phone: String,
    plate: Option<String>,
}

struct PersonPage;

impl Page for PersonPage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person {
            phone: "5551234567".to_owned(),
            plate: None,
        })
    }

    fn build(_person: &Person) -> Box<dyn Component<Person>> {
        Box::new(PersonView {
            messages: FeedbackPanel::new(),
            form: Form::new(person_view::Form {
                phone: TextField::new(lens!(Person => phone)).converter(Mask::new("(###) ###-####").unwrap()),
                plate: TextField::new(lens!(Person => plate)).converter(Mask::new("UU-##").unwrap().keep_literals()),
                save: Button::new(|_: &mut Person, _| {}),
            }),
            saved: Label::new(|person: &Person| format!("{:?} {:?}", person.phone, person.plate)),
        })
    }
}

#[tokio::test]
async fn a_field_shows_and_reads_its_value_in_the_mask() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<PersonPage>("/person")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PersonPage>(()).await;
    tester
        .assert_value("form:phone", "(555) 123-4567")
        .assert_value("form:plate", "");

    tester
        .form("form")
        .fill("phone", "(555) 765-4321")
        .fill("plate", "ab12")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("saved", "\"5557654321\" Some(\"AB-12\")")
        .assert_value("form:phone", "(555) 765-4321")
        .assert_value("form:plate", "AB-12");

    tester.form("form").fill("phone", "555").submit_with("save").await;
    tester
        .assert_feedback("messages", &["phone must be written as (###) ###-####."])
        .assert_text("saved", "\"5557654321\" Some(\"AB-12\")")
        .assert_value("form:phone", "555");

    tester
        .form("form")
        .fill("phone", "")
        .fill("plate", "")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("saved", "\"\" None");
}
