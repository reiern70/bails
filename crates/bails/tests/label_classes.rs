//! The classes a field's state gives the labels that name it with `bails:for` (#1158).

use bails::{
    App, Button, Component, ComponentExt, Container, Form, Handle, Label, Link, Mode, Page, PageContext, Result,
    TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const EMAIL: Handle = Handle::new();
const FREE: Handle = Handle::new();
const NAME: Handle = Handle::new();
const PHONE: Handle = Handle::new();
const STAY: Handle = Handle::new();
const VAT: Handle = Handle::new();

#[template("templates/label_classes.html")]
struct GuestView;

#[derive(Default, Serialize, Deserialize)]
struct Guest {
    name: String,
    email: String,
    phone: String,
    vat: String,
    free: String,
    from: String,
    company: bool,
}

struct GuestPage;

impl Page for GuestPage {
    type Params = ();
    type State = Guest;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Guest> {
        Ok(Guest::default())
    }

    fn build(_guest: &Guest) -> Box<dyn Component<Guest>> {
        let company = |guest: &Guest| guest.company;
        Box::new(GuestView {
            form: Form::new(guest_view::Form {
                name: TextField::new(lens!(Guest => name)).required().handle(NAME),
                caption: Label::new(|_: &Guest| "Email"),
                email: TextField::new(lens!(Guest => email)).required().handle(EMAIL),
                phone: TextField::new(lens!(Guest => phone)).required().handle(PHONE),
                vat: TextField::new(lens!(Guest => vat)).required_when(company).handle(VAT),
                free: TextField::new(lens!(Guest => free)).enabled_when(company).handle(FREE),
                stay: Container::new(guest_view::form::Stay {
                    from: TextField::new(lens!(Guest => from)),
                })
                .enabled_when(company)
                .handle(STAY),
                save: Button::new(|_: &mut Guest, _| {}),
            })
            .on_error(|_: &mut Guest, cx| {
                for field in [&NAME, &EMAIL, &PHONE] {
                    cx.add(field);
                }
            }),
            check: Link::new(|guest: &mut Guest, cx| {
                guest.company = true;
                for field in [&VAT, &FREE, &STAY] {
                    cx.add(field);
                }
            }),
        })
    }
}

async fn started(mode: Mode) -> Tester {
    let mut tester = Tester::new(App::builder().mount::<GuestPage>("/").mode(mode).build());
    tester.start::<GuestPage>(()).await;
    tester
}

#[tokio::test]
async fn a_label_has_the_classes_of_its_field() {
    let tester = started(Mode::Production).await;

    for label in [
        r#"<label id="name-label" class="wide bails-required" for="bails-form:name">Name</label>"#,
        r#"class="bails-required" for="bails-form:phone""#,
        r#"<label for="bails-form:vat">VAT</label>"#,
        r#"<label class="bails-disabled" for="bails-form:free">Free</label>"#,
        r#"<label class="bails-disabled" for="bails-form:stay:from">From</label>"#,
    ] {
        tester.assert_contains(label);
    }
}

#[tokio::test]
async fn the_classes_follow_the_field_in_an_ajax_answer_that_leaves_the_label_out() {
    let mut tester = started(Mode::Development).await;
    tester
        .assert_attribute("form:caption", "class", "wide bails-required")
        .assert_attribute("form:caption", "for", "bails-form:email");

    tester
        .form("form")
        .fill("email", "ana@example.com")
        .submit_with("save")
        .await;
    tester
        .assert_updated("form:name")
        .assert_not_updated("form:caption")
        .assert_contains(r#"class="wide bails-required bails-invalid""#)
        .assert_attribute("form:caption", "class", "wide bails-required")
        .assert_contains(r#"class="bails-required bails-invalid" "#);

    tester.click("check").await;
    tester
        .assert_not_contains("bails-disabled")
        .assert_contains(r#"<label class="bails-required" for="bails-form:vat""#);

    tester
        .form("form")
        .fill("name", "Ana")
        .fill("phone", "1")
        .fill("vat", "2")
        .submit_with("save")
        .await;
    tester.assert_not_contains("bails-invalid");
}
