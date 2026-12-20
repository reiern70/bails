//! A detail panel scoped to a row of its master (#888): the rentals of the customer the page's state chose, read,
//! opened, saved and deleted only once the customers' records give that customer; and a rental's customer a link to
//! the page that opens that customer's record. Its rows are JSON, fetched within the same master (#933); a new rental
//! takes the chosen customer (#931).

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, Master, MemoryCrud, Reference};
use bails::table::TableTextsExt;
use bails::{
    App, Component, Container, DataPage, InState, Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Rental {
    id: u64,
    film: String,
    customer: Reference<u64>,
}

impl Identifiable for Rental {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

const CUSTOMERS: InRequest<MemoryCrud<Customer>> = InRequest::new();
const RENTALS: InRequest<MemoryCrud<Rental>> = InRequest::new();

#[derive(Serialize, Deserialize)]
struct Opened {
    customer: Option<u64>,
    chosen: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    customers: CrudState<Customer>,
    rentals: CrudState<Rental>,
    chosen: Option<u64>,
}

struct Shown {
    customers: TableData<Customer>,
    rentals: TableData<Rental>,
}

type View = Loaded<Shop, Shown>;

#[template("templates/crud_master.html")]
struct ShopView;

struct ShopPage;

impl DataPage for ShopPage {
    type Params = Opened;
    type State = Shop;
    type Data = Shown;

    async fn init(opened: Opened, cx: &PageContext<'_>) -> Result<Shop> {
        let mut shop = Shop {
            chosen: opened.chosen,
            ..Shop::default()
        };
        if let Some(id) = opened.customer {
            shop.customers.open(&CUSTOMERS, &id, cx).await?;
        }
        Ok(shop)
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            customers: shop.customers.rows(&CUSTOMERS, 25, cx).await?,
            rentals: shop
                .rentals
                .detail_rows(&RENTALS, 25, &CUSTOMERS, shop.chosen.as_ref(), cx)
                .await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(ShopView {
            notifications: Notifications::new(),
            customers: Crud::new(CUSTOMERS, InState(lens!(Shop => customers)), |page: &View| {
                &page.data().customers
            })
            .with_children(shop_view::Customers {
                columns: Columns::new(shop_view::customers::Columns {
                    name: Column::new(fields!(Customer: name)),
                }),
                form: Container::new(shop_view::customers::Form {
                    name: TextField::new(lens!(Customer => name)).required(),
                }),
            }),
            rentals: Crud::new(RENTALS, InState(lens!(Shop => rentals)), |page: &View| {
                &page.data().rentals
            })
            .detail_of(CUSTOMERS, |page: &View| page.chosen)
            .json_rows(|rows| rows)
            .on_new(|page: &View, rental: &mut Rental| {
                if let Some(customer) = page.chosen {
                    rental.customer = Reference::new(customer, "");
                }
            })
            .link_to::<ShopPage, _, _, _>(
                "customer",
                |rental: &Rental| Some(&rental.customer),
                |id: &u64| Opened {
                    customer: Some(*id),
                    chosen: None,
                },
            )
            .with_children(shop_view::Rentals {
                columns: Columns::new(shop_view::rentals::Columns {
                    film: Column::new(fields!(Rental: film)),
                    customer: Column::new(fields!(Rental: customer)),
                }),
                form: Container::new(shop_view::rentals::Form {
                    film: TextField::new(lens!(Rental => film)).required(),
                }),
            }),
        })
    }
}

/// Three customers, the third out of the scope; each with a rental, the rentals kept to the customer of the
/// context's master.
fn stores() -> (MemoryCrud<Customer>, MemoryCrud<Rental>) {
    let customer = |name: &str, hidden| Customer {
        id: 0,
        name: name.to_owned(),
        hidden,
    };
    let customers = MemoryCrud::builder(|customer: &mut Customer, id| customer.id = id)
        .scope(|customer, _| !customer.hidden)
        .records([
            customer("Ana", false),
            customer("Luis", false),
            customer("Hidden", true),
        ])
        .build();
    let rental = |film: &str, id: u64, name: &str| Rental {
        id: 0,
        film: film.to_owned(),
        customer: Reference::new(id, name),
    };
    let rentals = MemoryCrud::builder(|rental: &mut Rental, id| rental.id = id)
        .scope(|rental: &Rental, cx| Master::key::<u64>(cx).is_ok_and(|customer| customer == rental.customer.id))
        .records([
            rental("Alien", 1, "Ana"),
            rental("Brazil", 2, "Luis"),
            rental("Casablanca", 3, "Hidden"),
        ])
        .build();
    (customers, rentals)
}

async fn shop(opened: Opened) -> (Tester, MemoryCrud<Rental>) {
    let texts = Texts::builder()
        .add("en", "name = Name\nfilm = Film\ncustomer = Customer\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ShopPage>("/shop")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let (customers, rentals) = stores();
    let mut tester = Tester::new(app)
        .with_extension(customers)
        .with_extension(rentals.clone());
    tester.start::<ShopPage>(opened).await;
    tester.assert_status(StatusCode::OK);
    (tester, rentals)
}

fn chosen(chosen: u64) -> Opened {
    Opened {
        customer: None,
        chosen: Some(chosen),
    }
}

async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("rentals:table", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

fn is_open(tester: &Tester, path: &str) -> bool {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute("data-close-label").is_some()
}

fn films(rentals: &MemoryCrud<Rental>) -> Vec<String> {
    rentals.all().into_iter().map(|rental| rental.record.film).collect()
}

#[tokio::test]
async fn the_detail_lists_the_rows_of_its_master_alone() {
    let (tester, _) = shop(chosen(2)).await;
    let text = tester
        .element("rentals:table")
        .expect("the rentals' table")
        .text()
        .to_string();
    assert!(text.contains("Brazil"), "{text}");
    assert!(!text.contains("Alien"), "{text}");
}

#[tokio::test]
async fn a_master_out_of_its_scope_or_none_shows_no_details() {
    for opened in [
        chosen(3),
        chosen(9),
        Opened {
            customer: None,
            chosen: None,
        },
    ] {
        let (tester, _) = shop(opened).await;
        let text = tester
            .element("rentals:table")
            .expect("the rentals' table")
            .text()
            .to_string();
        for film in ["Alien", "Brazil", "Casablanca"] {
            assert!(!text.contains(film), "{text}");
        }
    }
}

#[tokio::test]
async fn the_detail_edits_and_deletes_within_its_master() {
    let (mut tester, rentals) = shop(chosen(2)).await;
    act(&mut tester, EDIT_ACTION, "2").await;
    assert!(is_open(&tester, "rentals:edit"));
    tester
        .form("rentals:edit:form")
        .fill("fields:film", "Brazil (1985)")
        .submit_with("save")
        .await;
    assert_eq!(films(&rentals), ["Alien", "Brazil (1985)", "Casablanca"]);

    act(&mut tester, DELETE_ACTION, "2").await;
    tester.form("rentals:delete:confirm").submit_with("yes").await;
    assert_eq!(films(&rentals), ["Alien", "Casablanca"]);
}

#[tokio::test]
async fn a_new_detail_takes_its_master_s_key() {
    let (mut tester, rentals) = shop(chosen(2)).await;
    tester.click("rentals:toolbar:new").await;
    tester
        .form("rentals:edit:form")
        .fill("fields:film", "Dune")
        .submit_with("save")
        .await;
    let added = rentals
        .all()
        .into_iter()
        .map(|rental| rental.record)
        .find(|rental| rental.film == "Dune")
        .expect("the rental is added");
    assert_eq!(added.customer.id, 2);
}

#[tokio::test]
async fn a_row_of_another_master_is_not_opened() {
    let (mut tester, _) = shop(chosen(2)).await;
    act(&mut tester, EDIT_ACTION, "1").await;
    assert!(!is_open(&tester, "rentals:edit"));
}

#[tokio::test]
async fn a_reference_links_to_the_page_that_opens_its_record() {
    let (mut tester, _) = shop(chosen(1)).await;
    act(&mut tester, "customer", "1").await;
    assert!(tester.url().contains("customer=1"), "{}", tester.url());
    assert!(is_open(&tester, "customers:edit"));
}

#[tokio::test]
async fn a_page_opens_no_record_out_of_the_scope() {
    let (tester, _) = shop(Opened {
        customer: Some(3),
        chosen: None,
    })
    .await;
    assert!(!is_open(&tester, "customers:edit"));
}

/// The rows the rentals' JSON resource answers `query` with, at the URL of their template, with the page's state.
async fn fetched(tester: &mut Tester, query: &str) -> serde_json::Value {
    let html = tester.html();
    const ROWS: &str = "data-dt-rows=\"";
    let start = html.find(ROWS).expect("the rentals' row template") + ROWS.len();
    let url = html[start..start + html[start..].find('"').expect("the URL ends")].replace("&amp;", "&");
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let at = html.find(META).expect("the page's state") + META.len();
    let state = html[at..at + html[at..].find('"').expect("the state ends")].to_owned();
    let separator = if url.contains('?') { '&' } else { '?' };
    let fetched = tester.fetch_url(format!("{url}{separator}s={state}&{query}")).await;
    assert_eq!(fetched.status(), StatusCode::OK);
    fetched.json()
}

/// The films of the rows of an answer.
fn answered(answer: &serde_json::Value) -> Vec<String> {
    answer["rows"]
        .as_array()
        .expect("the answer has rows")
        .iter()
        .map(|row| row["data"]["film"].as_str().expect("a film").to_owned())
        .collect()
}

#[tokio::test]
async fn the_json_rows_of_a_detail_are_those_of_its_master() {
    let (mut tester, _) = shop(chosen(2)).await;
    let answer = fetched(&mut tester, "first=0&count=10").await;
    assert_eq!(answered(&answer), ["Brazil"]);
    assert_eq!(answer["itemCount"], 1);
}

#[tokio::test]
async fn a_detail_without_its_master_answers_no_json_rows() {
    for opened in [
        chosen(3),
        chosen(9),
        Opened {
            customer: None,
            chosen: None,
        },
    ] {
        let (mut tester, _) = shop(opened).await;
        let answer = fetched(&mut tester, "first=0&count=10").await;
        assert!(answered(&answer).is_empty(), "{answer}");
        assert_eq!(answer["itemCount"], 0);
    }
}
