//! A drop-down in the filter row of a `DataTable` (#1390): a `ChoiceFilter` of a status and one of yes or no, which
//! apply themselves as the user chooses.

use bails::data::{DataProvider, Query};
use bails::table::{
    ChoiceFilter, DataTable, LinkColumn, PropertyColumn, TableRows, TableState, TableTextsExt, TextFilter, Toolbar,
};
use bails::{
    App, Component, DataPage, DropDownChoice, Form, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens,
    template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
struct Order {
    id: u32,
    customer: &'static str,
    status: &'static str,
    paid: bool,
}

impl Keyed for Order {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// Thirty orders: the even ones sent, those from 21 on paid.
fn orders() -> Vec<Order> {
    (1..=30)
        .map(|id| Order {
            id,
            customer: if id % 3 == 0 { "Ana" } else { "Bea" },
            status: if id % 2 == 0 { "sent" } else { "new" },
            paid: id > 20,
        })
        .collect()
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Search {
    customer: String,
    status: Option<String>,
    paid: Option<bool>,
}

impl Search {
    fn keeps(&self, order: &Order) -> bool {
        order.customer.contains(&self.customer)
            && self.status.as_ref().is_none_or(|status| status == order.status)
            && self.paid.is_none_or(|paid| paid == order.paid)
    }
}

struct Orders;

impl DataProvider for Orders {
    type Row = Order;
    type Filter = Search;

    async fn count(&self, filter: &Search, _cx: &PageContext<'_>) -> Result<u64> {
        let kept = orders().iter().filter(|order| filter.keeps(order)).count();
        Ok(u64::try_from(kept).expect("thirty fits"))
    }

    async fn rows(&self, query: &Query<'_, Search>, _cx: &PageContext<'_>) -> Result<Vec<Order>> {
        let mut kept = orders();
        kept.retain(|order| query.filter.keeps(order));
        Ok(query.slice(&kept).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Order>> {
        Ok(orders().into_iter().find(|order| order.id == *id))
    }
}

#[template("templates/choice_filter.html")]
struct OrdersView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    orders: TableState<Search>,
}

type View = Loaded<Shown, TableRows<Order>>;

struct OrdersPage;

impl DataPage for OrdersPage {
    type Params = ();
    type State = Shown;
    type Data = TableRows<Order>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<TableRows<Order>> {
        TableRows::load(&Orders, &shown.orders, 5, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let statuses = DropDownChoice::optional(InState(lens!(Shown => orders.filter.status)), |_: &View| {
            vec!["new".to_owned(), "sent".to_owned()]
        });
        let orders = DataTable::new(InState(lens!(Shown => orders)), |page: &View| page.data())
            .column(
                PropertyColumn::new("customer", |order: &Order| order.customer)
                    .filter(TextFilter::new(InState(lens!(Shown => orders.filter.customer)))),
            )
            .column(PropertyColumn::new("status", |order: &Order| order.status).filter(ChoiceFilter::new(statuses)))
            .column(
                PropertyColumn::new("paid", |order: &Order| order.paid.to_string()).filter(
                    ChoiceFilter::yes_or_no(InState(lens!(Shown => orders.filter.paid)))
                        .all("paid-or-not")
                        .label("filter-paid"),
                ),
            )
            .column(LinkColumn::new("open", |_: &mut View, _: &Order, _| {}).filter_buttons())
            .top_toolbars([Toolbar::Navigation, Toolbar::Headers, Toolbar::Filters]);
        Box::new(OrdersView {
            form: Form::new(orders_view::Form { orders }),
        })
    }
}

const ENGLISH: &str = "
customer = Customer
status = Status of the order
paid = Paid
open = Open
paid-or-not = Paid or not
filter-paid = Filter by paid
";

const TABLE: &str = "form:orders";

/// The path of `rest` in the table.
fn at(rest: &str) -> String {
    format!("{TABLE}:{rest}")
}

/// The keys of the rows the page shows, in their order.
fn shown(tester: &Tester) -> Vec<u32> {
    let html = tester.html();
    let row = format!("bails:path=\"{TABLE}:rows:");
    html.split(&row)
        .skip(1)
        .filter_map(|rest| rest.split('"').next()?.parse().ok())
        .collect()
}

async fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", ENGLISH)
        .table_texts(&["en"])
        .default_language("en")
        .build()
        .unwrap();
    let app = App::builder()
        .mount::<OrdersPage>("/orders")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<OrdersPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// Chooses `value` in the filter of `column`, as the user does with the JavaScript client.
async fn choose(tester: &mut Tester, column: &str, value: &str) {
    let field = at(&format!("top:filters:{column}:field"));
    let form = tester
        .form("form")
        .select(&format!("orders:top:filters:{column}:field"), value);
    form.submit_by(&field, "change").await;
}

#[tokio::test]
async fn a_choice_filters_from_the_first_page_as_it_is_made() {
    let mut tester = tester().await;
    tester.click(&at("top:navigation:last")).await;
    assert_eq!(shown(&tester), [26, 27, 28, 29, 30]);

    choose(&mut tester, "status", "sent").await;
    tester
        .assert_updated(TABLE)
        .assert_value(&at("top:filters:status:field"), "sent");
    assert_eq!(shown(&tester), [2, 4, 6, 8, 10]);

    choose(&mut tester, "paid", "true").await;
    assert_eq!(shown(&tester), [22, 24, 26, 28, 30]);
    choose(&mut tester, "paid", "false").await;
    assert_eq!(shown(&tester), [2, 4, 6, 8, 10]);

    // The empty option keeps them all.
    choose(&mut tester, "paid", "").await;
    choose(&mut tester, "status", "").await;
    assert_eq!(shown(&tester), [1, 2, 3, 4, 5]);
}

#[tokio::test]
async fn it_takes_the_filters_typed_beside_it_too() {
    let mut tester = tester().await;
    tester
        .form("form")
        .fill("orders:top:filters:customer:field", "Ana")
        .select("orders:top:filters:status:field", "new")
        .submit_by(&at("top:filters:status:field"), "change")
        .await;
    assert_eq!(shown(&tester), [3, 9, 15, 21, 27]);
    tester.assert_value(&at("top:filters:customer:field"), "Ana");
}

#[tokio::test]
async fn without_javascript_the_button_applies_it() {
    let mut tester = tester().await;
    tester
        .set_javascript(false)
        .form("form")
        .select("orders:top:filters:status:field", "new")
        .submit_with("orders:top:filters:open:go")
        .await;
    assert_eq!(shown(&tester), [1, 3, 5, 7, 9]);
}

#[tokio::test]
async fn it_is_named_after_the_header_and_its_empty_option_says_all() {
    let tester = tester().await;
    tester
        .assert_attribute(&at("top:filters:status:field"), "aria-label", "Status of the order")
        .assert_attribute(&at("top:filters:paid:field"), "aria-label", "Filter by paid")
        .assert_contains(">All</option>")
        .assert_contains(">Paid or not</option>")
        .assert_contains(">Yes</option>")
        .assert_contains(">No</option>")
        .assert_not_contains("Choose one");
}
