//! The fields of Bails drawn in the theme and the look (#1081): their classes, their style sheet, and what they keep.

use antilia_widgets::{FieldExt, Look, LookExt, WidgetsExt};
use bails::{
    App, Button, CheckBox, Component, Container, Form, Mode, Page, PageContext, PasswordField, Result, TextArea,
    TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/field.html")]
struct FieldsView;

#[derive(Default, Serialize, Deserialize)]
struct Person {
    name: String,
    password: String,
    active: bool,
    notes: String,
}

struct FieldsPage;

impl Page for FieldsPage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person::default())
    }

    fn build(_person: &Person) -> Box<dyn Component<Person>> {
        Box::new(FieldsView {
            form: Form::new(fields_view::Form {
                name: TextField::new(lens!(Person => name)).required().drawn_as_field(),
                password: PasswordField::new(lens!(Person => password)).drawn_as_field(),
                active: CheckBox::new(lens!(Person => active)).drawn_as_field(),
                notes: TextArea::new(lens!(Person => notes)).drawn_as_field(),
                framework: Container::new(fields_view::form::Framework {
                    text: TextField::new(lens!(Person => notes)).drawn_as_field(),
                    area: TextArea::new(lens!(Person => notes)).drawn_as_field(),
                    check: CheckBox::new(lens!(Person => active)).drawn_as_field(),
                })
                .look(|_: &Person| Look::BOOTSTRAP),
                daisy: Container::new(fields_view::form::Daisy {
                    text: TextField::new(lens!(Person => notes)).drawn_as_field(),
                    area: TextArea::new(lens!(Person => notes)).drawn_as_field(),
                    check: CheckBox::new(lens!(Person => active)).drawn_as_field(),
                })
                .look(|_: &Person| Look::DAISYUI),
                send: Button::new(|_: &mut Person, _| {}),
            }),
        })
    }
}

#[template("templates/field_range.html")]
struct RangeView;

/// A page that draws a range as a field.
struct RangePage;

impl Page for RangePage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person::default())
    }

    fn build(_person: &Person) -> Box<dyn Component<Person>> {
        Box::new(RangeView {
            volume: TextField::new(lens!(Person => name)).drawn_as_field(),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<FieldsPage>("/fields")
        .mount::<RangePage>("/range")
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<FieldsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn each_field_takes_its_class_beside_its_own_and_the_classes_of_the_look() {
    let tester = page().await;
    for (path, class) in [
        ("form:name", "mine antilia-input"),
        ("form:password", "antilia-input"),
        ("form:active", "antilia-checkbox"),
        ("form:notes", "antilia-textarea"),
        ("form:framework:text", "antilia-input form-control"),
        ("form:framework:area", "antilia-textarea form-control"),
        ("form:framework:check", "antilia-checkbox form-check-input"),
        ("form:daisy:text", "antilia-input input"),
        ("form:daisy:area", "antilia-textarea textarea"),
        ("form:daisy:check", "antilia-checkbox checkbox checkbox-sm"),
    ] {
        let html = tester.element(path).expect("the field is there").html().to_owned();
        assert!(html.contains(&format!(r#"class="{class}""#)), "{path}: {html}");
    }
    let html = tester.html();
    for sheet in ["/widgets/themes-", "/widgets/look-", "/widgets/field-"] {
        assert!(html.contains(sheet), "{sheet}: {html}");
    }
}

#[tokio::test]
async fn a_field_drawn_still_takes_its_value_and_says_when_it_is_invalid() {
    let mut tester = page().await;
    tester
        .form("form")
        .fill("name", "")
        .fill("notes", "kept")
        .submit()
        .await;
    let html = tester
        .element("form:name")
        .expect("the field is there")
        .html()
        .to_owned();
    assert!(html.contains(r#"aria-invalid="true""#), "{html}");
    assert!(html.contains("mine antilia-input"), "{html}");

    tester
        .form("form")
        .fill("name", "Ana")
        .check("active", true)
        .submit()
        .await;
    let html = tester
        .element("form:name")
        .expect("the field is there")
        .html()
        .to_owned();
    assert!(html.contains(r#"value="Ana""#), "{html}");
    assert!(!html.contains("aria-invalid"), "{html}");
    let html = tester
        .element("form:active")
        .expect("the field is there")
        .html()
        .to_owned();
    assert!(html.contains("checked"), "{html}");
}

#[tokio::test]
async fn an_input_that_is_no_text_nor_check_box_is_refused() {
    let mut tester = Tester::new(app());
    tester.start::<RangePage>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        tester.html().contains("a component drawn as a field is"),
        "{}",
        tester.html()
    );
}
