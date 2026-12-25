//! Fields required only while the state says so (#1155).

use bails::form::{FeedbackPanel, ValidationError};
use bails::{
    App, Button, CheckBox, Component, ComponentExt, DropDownChoice, FieldPanel, Form, Handle, Label, Mode, Page,
    PageContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const SAVED: Handle = Handle::new();

#[template("templates/required_when.html")]
struct CustomerView;

#[derive(Default, Serialize, Deserialize)]
struct Customer {
    name: String,
    tax: String,
    country: String,
    phone: Phone,
    company: bool,
    saved: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Phone {
    prefix: String,
    number: String,
}

#[template("templates/required_when_phone.html")]
struct PhoneView;

struct CustomerPage;

impl Page for CustomerPage {
    type Params = ();
    type State = Customer;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Customer> {
        Ok(Customer::default())
    }

    fn build(_customer: &Customer) -> Box<dyn Component<Customer>> {
        let company = |customer: &Customer| customer.company;
        Box::new(CustomerView {
            messages: FeedbackPanel::new(),
            saved: Label::new(|customer: &Customer| format!("{} {}", customer.saved, customer.tax)).handle(SAVED),
            form: Form::new(customer_view::Form {
                name: TextField::new(lens!(Customer => name)).required(),
                tax: TextField::new(lens!(Customer => tax))
                    .validator(|tax: &String| {
                        if tax == "0" {
                            Err(ValidationError::text("No tax number."))
                        } else {
                            Ok(())
                        }
                    })
                    .required_when(company)
                    .on_update("change", |_: &mut Customer, cx| cx.add(&SAVED)),
                country: DropDownChoice::new(lens!(Customer => country), |_: &Customer| {
                    ["", "es", "pa"].map(str::to_owned).to_vec()
                })
                .required_when(company),
                phone: FieldPanel::new(
                    lens!(Customer => phone),
                    PhoneView {
                        prefix: TextField::new(lens!(Phone => prefix)),
                        number: TextField::new(lens!(Phone => number))
                            .required_when(|phone: &Phone| !phone.prefix.is_empty()),
                    },
                    Phone::clone,
                    Ok,
                )
                .required_when(company),
                company: CheckBox::new(lens!(Customer => company)),
                save: Button::new(|customer: &mut Customer, _| customer.saved += 1),
            }),
        })
    }
}

async fn tester() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<CustomerPage>("/customer")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<CustomerPage>(()).await;
    tester
}

#[tokio::test]
async fn the_submit_reads_the_rule_with_the_values_sent_wherever_the_markup_has_them() {
    let mut tester = tester().await;
    tester.assert_no_attribute("form:tax", "aria-required");

    // The check box comes after the fields its value requires.
    tester.form("form").check("company", true).submit_with("save").await;
    tester
        .assert_feedback(
            "messages",
            &[
                "name is required.",
                "tax is required.",
                "country is required.",
                "phone is required.",
            ],
        )
        .assert_attribute("form:tax", "aria-invalid", "true")
        .assert_text("saved", "0");

    tester
        .form("form")
        .fill("name", "Ana")
        .check("company", true)
        .fill("tax", "0")
        .select("country", "es")
        .fill("phone:prefix", "34")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["No tax number.", "number is required."]);

    tester
        .form("form")
        .fill("tax", "B1")
        .fill("phone:number", "600")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("saved", "1 B1")
        .assert_attribute("form:tax", "aria-required", "true")
        .assert_attribute("form:country", "aria-required", "true")
        .assert_no_attribute("form:phone:prefix", "aria-required");

    // Unchecked, it requires nothing any more.
    tester
        .form("form")
        .fill("tax", "")
        .select("country", "")
        .fill("phone:prefix", "")
        .fill("phone:number", "")
        .check("company", false)
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &[]).assert_text("saved", "2");
}

#[tokio::test]
async fn a_field_s_ajax_behavior_reads_the_rule_with_the_state() {
    let mut tester = tester().await;
    tester.fire_with("form:tax", "change", &[("tax", "")]).await;
    tester.assert_feedback("messages", &[]);

    tester
        .form("form")
        .fill("name", "Ana")
        .check("company", true)
        .fill("tax", "B1")
        .select("country", "es")
        .fill("phone:prefix", "34")
        .fill("phone:number", "600")
        .submit_with("save")
        .await;
    tester.fire_with("form:tax", "change", &[("tax", "")]).await;
    tester.assert_text("saved", "1 B1");
    tester.assert_feedback("messages", &["tax is required."]);
}
