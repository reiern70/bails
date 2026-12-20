//! A drop-down choice that writes its empty option itself (#1157).

use bails::form::{FeedbackPanel, FormTextsExt, ValidationError};
use bails::{
    App, Button, Component, DropDownChoice, Form, Label, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/optional_choice.html")]
struct AddressView;

#[derive(Default, Serialize, Deserialize)]
struct Address {
    country: Option<String>,
    size: Option<u8>,
}

struct AddressPage;

impl Page for AddressPage {
    type Params = ();
    type State = Address;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Address> {
        Ok(Address {
            // No choice any more.
            country: Some("Atlantis".to_owned()),
            size: None,
        })
    }

    fn build(_address: &Address) -> Box<dyn Component<Address>> {
        Box::new(AddressView {
            messages: FeedbackPanel::new(),
            address: Label::new(|address: &Address| format!("{:?} {:?}", address.country, address.size)),
            form: Form::new(address_view::Form {
                country: DropDownChoice::optional(lens!(Address => country), |_: &Address| {
                    ["PA", "ES"].map(str::to_owned).to_vec()
                })
                .required(),
                size: DropDownChoice::optional(lens!(Address => size), |_: &Address| vec![1, 2, 3])
                    .renderer((|size: &u8| size.to_string(), |size: &u8| format!("Size {size}")))
                    .disabled_when(|_: &Address, size: &u8| *size == 3)
                    .validator(|size: &u8| {
                        if *size == 2 {
                            Err(ValidationError::text("Not two."))
                        } else {
                            Ok(())
                        }
                    }),
                save: Button::new(|_: &mut Address, _| {}),
            }),
        })
    }
}

async fn tester(texts: Option<Texts>) -> Tester {
    let mut app = App::builder().mode(Mode::Development).mount::<AddressPage>("/address");
    if let Some(texts) = texts {
        app = app.texts(texts);
    }
    let mut tester = Tester::new(app.build());
    tester.start::<AddressPage>(()).await;
    tester
}

fn options(tester: &Tester, field: &str) -> String {
    let html = tester.element(field).unwrap().html().to_owned();
    let start = html.find("<option").unwrap();
    html[start..].trim_end_matches("</select>").to_owned()
}

#[tokio::test]
async fn a_required_field_offers_the_empty_option_while_none_is_chosen_and_an_optional_one_always() {
    let mut tester = tester(None).await;
    let countries = r#"<option value="PA">PA</option><option value="ES">ES</option>"#;
    assert_eq!(
        options(&tester, "form:country"),
        format!(r#"<option value="" selected="">Choose one</option>{countries}"#)
    );
    let sizes = r#"<option value="1">Size 1</option><option value="2">Size 2</option>"#;
    let sizes = format!(r#"{sizes}<option value="3" disabled="">Size 3</option>"#);
    assert_eq!(
        options(&tester, "form:size"),
        format!(r#"<option value="" selected="">Choose one</option>{sizes}"#)
    );

    tester.form("form").submit_with("save").await;
    tester.assert_feedback("messages", &["country is required."]);

    tester
        .form("form")
        .select("country", "ES")
        .select("size", "1")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("address", r#"Some("ES") Some(1)"#);
    assert_eq!(
        options(&tester, "form:country"),
        r#"<option value="PA">PA</option><option value="ES" selected="">ES</option>"#
    );
    assert_eq!(
        options(&tester, "form:size"),
        format!(
            r#"<option value="">Choose one</option>{}"#,
            sizes.replace(r#""1""#, r##""1" selected="""##)
        )
    );

    tester.form("form").select("size", "").submit_with("save").await;
    tester.assert_text("address", r#"Some("ES") None"#);
}

#[tokio::test]
async fn the_choice_is_checked_as_a_value_of_its_own_type() {
    let mut tester = tester(None).await;

    for (size, message) in [
        ("2", "Not two."),
        ("3", "size must be one of the choices."),
        ("9", "size must be one of the choices."),
    ] {
        tester
            .fire_with("form", "submit", &[("country", "PA"), ("size", size), ("save", "")])
            .await;
        tester.assert_feedback("messages", &[message]);
    }
}

#[tokio::test]
async fn the_label_of_a_required_field_says_so() {
    tester(None)
        .await
        .assert_contains(r#"<label class="bails-required" for="bails-form:country">Country</label>"#)
        .assert_contains(r#"<label for="bails-form:size">Size</label>"#);
}

#[tokio::test]
async fn the_empty_option_s_label_is_a_text_of_the_field() {
    let texts = Texts::builder()
        .add_template("optional_choice", "es", "form-size-empty-choice = Sin talla")
        .form_texts(&["es"])
        .default_language("es")
        .build()
        .unwrap();
    let tester = tester(Some(texts)).await;

    assert!(options(&tester, "form:country").starts_with(r#"<option value="" selected="">Elija una opción</option>"#));
    let sizes = options(&tester, "form:size");
    assert!(
        sizes.starts_with(r#"<option value="" selected="">Sin talla</option>"#),
        "{sizes}"
    );
}
