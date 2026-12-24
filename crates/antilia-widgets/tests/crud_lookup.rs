//! A lookup over the records of another table (#868): an auto-complete over a `Lookup` finds the record whose id was
//! typed, then those the records' search finds, each with its label; it writes the record chosen as a `Reference`, and
//! refuses the id of a record out of the records' scope as one of none.

use std::sync::LazyLock;

use antilia_widgets::crud::Lookup;
use antilia_widgets::{Autocomplete, WidgetTextsExt, WidgetsExt};
use bails::data::{Identifiable, MemoryCrud, Reference};
use bails::{
    App, Button, Component, FeedbackPanel, Form, Label, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default)]
struct Customer {
    id: u64,
    name: String,
    hidden: bool,
}

impl Identifiable for Customer {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// Five customers, the fourth out of the scope, searched by their names.
static CUSTOMERS: LazyLock<MemoryCrud<Customer>> = LazyLock::new(|| {
    let customer = |name: &str, hidden| Customer {
        id: 0,
        name: name.to_owned(),
        hidden,
    };
    MemoryCrud::builder(|customer: &mut Customer, id| customer.id = id)
        .filter(|customer: &Customer, text: &String| customer.name.to_lowercase().contains(&text.to_lowercase()))
        .scope(|customer, _| !customer.hidden)
        .records([
            customer("Ana Pérez", false),
            customer("Luis Mora", false),
            customer("Juana Ríos", false),
            customer("Ana Oculta", true),
            customer("Customer 1", false),
        ])
        .build()
});

#[derive(Default, Serialize, Deserialize)]
struct Order {
    customer: Option<Reference<u64>>,
}

/// In the requests of a user who may not read the customers.
#[derive(Clone)]
struct NoCustomers;

#[template("templates/crud_lookup.html")]
struct OrderView;

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            chosen: Label::new(|order: &Order| {
                order
                    .customer
                    .as_ref()
                    .map(|customer| format!("{} {customer}", customer.id))
                    .unwrap_or_default()
            }),
            messages: FeedbackPanel::new(),
            form: Form::new(order_view::Form {
                customer: Autocomplete::new(
                    lens!(Order => customer),
                    Lookup::new(CUSTOMERS.clone(), |customer: &Customer| customer.name.clone())
                        .read_when(|cx| cx.extension::<NoCustomers>().is_none()),
                )
                .max_choices(3),
                save: Button::new(|_: &mut Order, _| {}),
            }),
        })
    }
}

async fn tester() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<OrderPage>(()).await;
    tester
}

fn app() -> App {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    App::builder()
        .mount::<OrderPage>("/order")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

/// The token of the page's state.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

/// What the customer's auto-complete answers for `term`.
async fn choices(tester: &mut Tester, term: &str) -> String {
    let url = tester
        .element("form:customer")
        .expect("the auto-complete is there")
        .attribute("data-url")
        .expect("the wrapper has the URL of its choices")
        .to_owned();
    let state = state(tester);
    tester
        .fetch_url(format!("{url}&term={term}&s={state}"))
        .await
        .text()
        .to_owned()
}

#[tokio::test]
async fn a_lookup_finds_the_id_typed_then_the_records_search_at_most_as_many_as_shown() {
    let mut tester = tester().await;

    assert_eq!(
        choices(&mut tester, "ana").await,
        r#"[{"id":"1","label":"Ana Pérez"},{"id":"3","label":"Juana Ríos"}]"#,
        "the search, in the scope"
    );
    assert_eq!(
        choices(&mut tester, "1").await,
        r#"[{"id":"1","label":"Ana Pérez"},{"id":"5","label":"Customer 1"}]"#,
        "the id first, then the search"
    );
    assert_eq!(
        choices(&mut tester, "4").await,
        "[]",
        "an id out of the scope finds nothing"
    );
    assert_eq!(
        choices(&mut tester, "u").await,
        r#"[{"id":"2","label":"Luis Mora"},{"id":"3","label":"Juana Ríos"},{"id":"5","label":"Customer 1"}]"#,
        "at most three"
    );
}

#[tokio::test]
async fn a_lookup_writes_the_record_chosen_as_a_reference_and_refuses_one_out_of_the_scope() {
    let mut tester = tester().await;

    tester.form("form").fill("customer", "3").submit().await;
    tester.assert_text("chosen", "3 Juana Ríos");

    tester.form("form").fill("customer", "4").submit().await;
    tester.assert_text("chosen", "3 Juana Ríos");
    let field = tester
        .element("form:customer")
        .expect("the auto-complete is there")
        .html()
        .to_owned();
    assert!(
        field.contains(r#"aria-invalid="true""#),
        "the id of a record out of the scope is no choice: {field}"
    );
}

#[tokio::test]
async fn who_may_not_read_the_records_chooses_one_by_its_id_and_sees_no_label() {
    let mut tester = Tester::new(app()).with_extension(NoCustomers);
    tester.start::<OrderPage>(()).await;

    assert_eq!(choices(&mut tester, "ana").await, "[]", "nothing is searched");
    assert_eq!(choices(&mut tester, "1").await, r#"[{"id":"1","label":"1"}]"#);
    assert_eq!(choices(&mut tester, "4").await, "[]", "out of the scope");

    tester.form("form").fill("customer", "3").submit().await;
    tester.assert_text("chosen", "3 3").assert_not_contains("Juana");
    tester.form("form").fill("customer", "4").submit().await;
    tester.assert_text("chosen", "3 3");
}
