//! The auto-complete of Advanced Widgets as a form field (#64): its choices come from a provider, at the component's
//! resource `choices`, which answers what was typed; the keys a form sends become the provider's choices in the
//! state, or the error `not-a-choice`; and a page that refuses the form shows the choices it keeps with their labels.

use antilia_widgets::{Autocomplete, ChoiceProvider, MultiAutocomplete, WidgetTextsExt, WidgetsExt};
use bails::form::Length;
use bails::{
    App, BoxFuture, Button, Component, FeedbackPanel, Form, Label, Mode, Page, PageContext, Result, TextField, Texts,
    lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Customer {
    id: u32,
    name: String,
}

/// The customers, as a database would find them: by a part of their names, regardless of case, and by their ids.
struct Customers;

const NAMES: [&str; 6] = [
    "Ana Pérez",
    "Andrés Gil",
    "Juana Ríos",
    "Luis Mora",
    "Mariana Paz",
    "Pedro Ana",
];

fn customer(id: u32) -> Option<Customer> {
    NAMES.get(id.checked_sub(1)? as usize).map(|name| Customer {
        id,
        name: (*name).to_owned(),
    })
}

impl<S: Sync> ChoiceProvider<S> for Customers {
    type Choice = Customer;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Customer>>> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            let term = term.to_lowercase();
            Ok((1..=NAMES.len() as u32)
                .filter_map(customer)
                .filter(|customer| customer.name.to_lowercase().contains(&term))
                .take(max)
                .collect())
        })
    }

    fn key(&self, customer: &Customer) -> String {
        customer.id.to_string()
    }

    fn label(&self, customer: &Customer) -> String {
        customer.name.clone()
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Customer>> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            key.parse().ok().and_then(customer)
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Invoice {
    customer: Option<Customer>,
    copies: Vec<Customer>,
    note: String,
}

#[template("templates/invoice.html")]
struct InvoiceView;

struct InvoicePage;

impl Page for InvoicePage {
    type Params = ();
    type State = Invoice;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Invoice> {
        Ok(Invoice {
            copies: vec![customer(4).unwrap()],
            ..Invoice::default()
        })
    }

    fn build(_invoice: &Invoice) -> Box<dyn Component<Invoice>> {
        Box::new(InvoiceView {
            customer_shown: Label::new(|invoice: &Invoice| {
                invoice.customer.as_ref().map(|c| c.name.clone()).unwrap_or_default()
            }),
            copies_shown: Label::new(|invoice: &Invoice| {
                invoice
                    .copies
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            }),
            messages: FeedbackPanel::new(),
            form: Form::new(invoice_view::Form {
                customer: Autocomplete::new(lens!(Invoice => customer), Customers)
                    .required()
                    .max_choices(2),
                copies: MultiAutocomplete::new(lens!(Invoice => copies), Customers)
                    .configure(|options| options.min_length = Some(2)),
                note: TextField::new(lens!(Invoice => note)).validator(Length::max(3)),
                save: Button::new(|_: &mut Invoice, cx| cx.success("Saved.")),
            }),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<InvoicePage>("/invoice")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn invoice() -> Tester {
    let mut tester = tester();
    tester.start::<InvoicePage>(()).await;
    tester
}

/// The options of the auto-complete at `path`, as JSON.
fn options(tester: &Tester, path: &str) -> serde_json::Value {
    let element = tester.element(path).expect("the wrapper is there");
    serde_json::from_str(
        element
            .attribute("data-antilia-options")
            .expect("the wrapper has options"),
    )
    .unwrap()
}

/// The token of the page's state.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

/// What the auto-complete at `path` answers for `term`, as the browser side asks for it.
async fn choices(tester: &mut Tester, path: &str, term: &str) -> (StatusCode, String) {
    let url = options(tester, path)["url"].as_str().unwrap().to_owned();
    let state = state(tester);
    let fetched = tester.fetch_url(format!("{url}&s={state}&term={term}")).await;
    (fetched.status(), fetched.text().to_owned())
}

#[tokio::test]
async fn the_auto_complete_writes_its_wrapper_with_the_url_of_its_choices_and_those_chosen() {
    let tester = invoice().await;

    let customer = tester.element("form:customer").unwrap();
    assert_eq!(customer.name(), "div");
    assert_eq!(customer.attribute("class"), Some("antilia-autocomplete"));
    assert_eq!(customer.attribute("data-antilia"), Some("autocomplete"));
    assert_eq!(
        options(&tester, "form:customer"),
        serde_json::json!({
            "url": "/invoice?r=form:customer.choices",
            "multiple": false,
            "chosen": [],
            "highlightMatch": true,
            "placeholder": "Type to search…",
            "noMatch": "No matches",
            "searching": "Searching…",
            "remove": "Remove {0}",
        })
    );
    let copies = options(&tester, "form:copies");
    assert_eq!(copies["multiple"], true);
    assert_eq!(copies["minLength"], 2);
    assert_eq!(
        copies["chosen"],
        serde_json::json!([{ "id": "4", "label": "Luis Mora" }])
    );
    tester
        .assert_value("form:customer", "")
        .assert_value("form:copies", "4")
        .assert_contains(r#"name="customer" value="" aria-required="true""#);
}

#[tokio::test]
async fn the_choices_answer_what_was_typed_as_json_the_first_of_them() {
    let mut tester = invoice().await;

    let (status, json) = choices(&mut tester, "form:customer", "%20ANA%20").await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        json, r#"[{"id":"1","label":"Ana Pérez"},{"id":"3","label":"Juana Ríos"}]"#,
        "the term trimmed, at most two"
    );

    let (_, json) = choices(&mut tester, "form:copies", "ana").await;
    assert_eq!(
        json,
        r#"[{"id":"1","label":"Ana Pérez"},{"id":"3","label":"Juana Ríos"},{"id":"5","label":"Mariana Paz"},{"id":"6","label":"Pedro Ana"}]"#
    );

    let (_, json) = choices(&mut tester, "form:copies", "zz").await;
    assert_eq!(json, "[]");
}

#[tokio::test]
async fn an_auto_complete_has_no_other_resource() {
    let mut tester = invoice().await;
    let url = format!("/invoice?r=form:customer.rows&s={}", state(&tester));

    let fetched = tester.fetch_url(url).await;

    assert_eq!(fetched.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_submit_writes_the_choices_of_the_keys_into_the_state() {
    let mut tester = invoice().await;

    tester
        .form("form")
        .fill("customer", r#"[{"id":"5","label":"Mariana Paz"}]"#)
        .fill("copies", r#"["4", "1"]"#)
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("customer-shown", "Mariana Paz")
        .assert_text("copies-shown", "Luis Mora, Ana Pérez")
        .assert_value("form:customer", "5")
        .assert_value("form:copies", "4, 1");
    assert_eq!(
        options(&tester, "form:copies")["chosen"],
        serde_json::json!([{ "id": "4", "label": "Luis Mora" }, { "id": "1", "label": "Ana Pérez" }])
    );
}

#[tokio::test]
async fn a_key_of_no_choice_is_refused_and_a_required_one_must_be_chosen() {
    let mut tester = invoice().await;

    tester
        .form("form")
        .fill("customer", "")
        .fill("copies", r#"["4","99"]"#)
        .submit_with("save")
        .await;

    tester
        .assert_feedback(
            "messages",
            &["customer is required.", "copies must be one of the choices."],
        )
        .assert_text("copies-shown", "Luis Mora")
        .assert_contains(r#"aria-invalid="true" class="bails-invalid" bails:path="form:customer">"#)
        .assert_contains(r#"aria-invalid="true" class="bails-invalid" bails:path="form:copies">"#);

    tester
        .form("form")
        .fill("customer", r#"["1","2"]"#)
        .fill("copies", "")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["customer must be one of the choices."]);
}

#[tokio::test]
async fn a_refused_form_shows_the_choices_it_keeps_with_their_labels() {
    let mut tester = invoice().await;

    tester
        .form("form")
        .fill("customer", r#"[{"id":"2","label":"Andrés Gil"}]"#)
        .fill("copies", r#"["4",{"id":"6","label":"Pedro Ana"},"3"]"#)
        .fill("note", "too long")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["note must be at most 3 characters long."])
        .assert_text("customer-shown", "")
        .assert_value("form:customer", "2");
    assert_eq!(
        options(&tester, "form:customer")["chosen"],
        serde_json::json!([{ "id": "2", "label": "Andrés Gil" }])
    );
    assert_eq!(
        options(&tester, "form:copies")["chosen"],
        serde_json::json!([
            { "id": "4", "label": "Luis Mora" },
            { "id": "6", "label": "Pedro Ana" },
            { "id": "3", "label": "3" },
        ]),
        "the label the form sent, else that of the state's choice, else the key"
    );
}

#[tokio::test]
async fn the_form_works_without_the_client_with_the_keys_typed() {
    let mut tester = invoice().await;
    tester.set_javascript(false);

    tester
        .form("form")
        .fill("customer", " 3 ")
        .fill("copies", "1, 2")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("customer-shown", "Juana Ríos")
        .assert_text("copies-shown", "Ana Pérez, Andrés Gil");
}
