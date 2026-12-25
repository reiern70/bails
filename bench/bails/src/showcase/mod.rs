//! The showcase's pages of the benchmarks (#38), written as Bails' own documentation writes them, and the same as the
//! Wicket application's: `/customers`, a data table of 10,000 customers, 20 a page, with paging, sorting and a search;
//! `/customer/{id}`, a form that edits one, with validation and feedback; `/button`, a link that updates one component
//! by Ajax; and `/fifty`, a list of 50 customers, which takes no events.

use bails::data::{DataProvider, Query};
use bails::form::{DropDownChoice, Email, Length, Range};
use bails::table::{DataTable, PanelColumn, PropertyColumn, TableRows, TableState, Toolbar};
use bails::{
    AppBuilder, BoxFuture, Button, Component, ComponentExt, ComponentPath, Constant, DataPage, Error, ErrorKind,
    EventContext, FeedbackPanel, Form, Handle, InState, Label, Link, ListView, Loaded, Page, PageContext, PageLink,
    Result, TextField, Texts, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::CITIES;
use crate::customers::{Customer, Customers};

/// How many customers a page of the table shows.
const PER_PAGE: u64 = 20;

fn customers(found: Option<&Customers>) -> Result<Customers> {
    found
        .cloned()
        .ok_or_else(|| Error::new(ErrorKind::Internal, "the application has no customers"))
}

struct Everyone;

impl DataProvider for Everyone {
    type Row = Customer;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        customers(cx.extension())?.count(filter).await
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Customer>> {
        customers(cx.extension())?.page(query).await
    }

    async fn row(&self, id: &i32, cx: &PageContext<'_>) -> Result<Option<Customer>> {
        customers(cx.extension())?.find(*id).await
    }
}

#[template("customers.html")]
struct CustomersView;

#[template("edit_link.html")]
struct EditLink;

#[derive(Default, Serialize, Deserialize)]
struct Listing {
    customers: TableState<String>,
    search: String,
}

struct Shown {
    customers: TableRows<Customer>,
}

type ListingView = Loaded<Listing, Shown>;

const CUSTOMERS: Handle = Handle::new();

struct CustomersPage;

impl DataPage for CustomersPage {
    type Params = ();
    type State = Listing;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Listing> {
        Ok(Listing::default())
    }

    async fn load(listing: &Listing, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            customers: TableRows::load(&Everyone, &listing.customers, PER_PAGE, cx).await?,
        })
    }

    async fn load_for_event(listing: &Listing, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Shown>> {
        // The search sets the table's filter, and reads no rows.
        let customers = match target.segments().next() {
            Some("search") => Some(TableRows::default()),
            _ => TableRows::load_for_event(&Everyone, &listing.customers, PER_PAGE, "customers", target, cx).await?,
        };
        Ok(customers.map(|customers| Shown { customers }))
    }

    fn build(_page: &ListingView) -> Box<dyn Component<ListingView>> {
        Box::new(CustomersView {
            search: Form::new(customers_view::Search {
                text: TextField::new(InState(lens!(Listing => search))),
                find: Button::new(|page: &mut ListingView, cx| {
                    let text = page.search.clone();
                    page.customers.set_filter(text);
                    cx.add(&CUSTOMERS);
                }),
            }),
            customers: DataTable::new(InState(lens!(Listing => customers)), |page: &ListingView| {
                &page.data().customers
            })
            .column(PropertyColumn::new("number", |customer: &Customer| customer.id))
            .column(PropertyColumn::new("name", lens!(Customer => name)).sortable("name"))
            .column(PropertyColumn::new("email", lens!(Customer => email)))
            .column(PropertyColumn::new("city", lens!(Customer => city)).sortable("city"))
            .column(PropertyColumn::new("credit", |customer: &Customer| customer.credit))
            .column(PanelColumn::new("edit", |customer: &Customer| EditLink {
                edit: PageLink::to::<CustomerPage>(Constant(CustomerId { id: customer.id })),
            }))
            .top_toolbars([Toolbar::Navigation, Toolbar::Headers])
            .bottom_toolbars([Toolbar::NoRecords])
            .handle(CUSTOMERS),
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct CustomerId {
    id: i32,
}

#[template("customer.html")]
struct CustomerView;

struct CustomerPage;

impl Page for CustomerPage {
    type Params = CustomerId;
    type State = Customer;

    async fn init(params: CustomerId, cx: &PageContext<'_>) -> Result<Customer> {
        customers(cx.extension())?
            .find(params.id)
            .await?
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "there is no such customer"))
    }

    fn build(_customer: &Customer) -> Box<dyn Component<Customer>> {
        Box::new(CustomerView {
            messages: FeedbackPanel::new(),
            form: Form::new(customer_view::Form {
                name: TextField::new(lens!(Customer => name))
                    .required()
                    .validator(Length::max(80))
                    .label(|_: &Customer| "Name"),
                email: TextField::new(lens!(Customer => email))
                    .required()
                    .validator(Email)
                    .label(|_: &Customer| "Email"),
                city: DropDownChoice::new(lens!(Customer => city), |_: &Customer| {
                    CITIES.map(str::to_owned).to_vec()
                })
                .required()
                .label(|_: &Customer| "City"),
                credit: TextField::new(lens!(Customer => credit))
                    .required()
                    .validator(Range::between(0, 10_000))
                    .label(|_: &Customer| "Credit"),
                save: Button::new_async(save),
                back: PageLink::to::<CustomersPage>(|_: &Customer| ()),
            }),
        })
    }
}

/// Saves the customer: the browser then loads the page again, which says so.
fn save<'a>(customer: &'a mut Customer, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        let saved = match customers(cx.extension()) {
            Ok(customers) => customers.save(customer).await,
            Err(error) => Err(error),
        };
        match saved {
            Ok(()) => cx.success(format!("{} was saved.", customer.name)),
            Err(error) => cx.fail(error),
        }
    })
}

#[template("button.html")]
struct ButtonView;

const COUNT: Handle = Handle::new();

struct ButtonPage;

impl Page for ButtonPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(0)
    }

    fn build(_count: &u32) -> Box<dyn Component<u32>> {
        Box::new(ButtonView {
            count: Label::new(|count: &u32| *count).handle(COUNT),
            click: Link::new(|count: &mut u32, cx| {
                *count += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

#[template("fifty.html")]
struct FiftyView;

type Fifty = Loaded<(), Vec<Customer>>;

struct FiftyPage;

impl DataPage for FiftyPage {
    type Params = ();
    type State = ();
    type Data = Vec<Customer>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<Vec<Customer>> {
        customers(cx.extension())?
            .page(&Query::new(0, 50, None, &String::new()))
            .await
    }

    fn build(_page: &Fifty) -> Box<dyn Component<Fifty>> {
        Box::new(FiftyView {
            rows: ListView::new(
                |page: &Fifty| (0..page.data().len()).collect::<Vec<_>>(),
                |index: usize| fifty_view::Rows {
                    id: Label::new(move |page: &Fifty| page.data()[index].id),
                    name: Label::new(move |page: &Fifty| page.data()[index].name.clone()),
                    email: Label::new(move |page: &Fifty| page.data()[index].email.clone()),
                    city: Label::new(move |page: &Fifty| page.data()[index].city.clone()),
                    credit: Label::new(move |page: &Fifty| page.data()[index].credit),
                },
            ),
        })
    }

    fn stateless() -> bool {
        true
    }
}

const TEXTS: &str = "number = Number\nname = Name\nemail = Email\ncity = City\ncredit = Credit\nedit = Edit\n";

/// Mounts the showcase's pages, over `customers`.
pub fn mount(builder: AppBuilder, customers: Customers) -> AppBuilder {
    use bails::form::FormTextsExt;
    use bails::table::TableTextsExt;
    let texts = Texts::builder()
        .add("en", TEXTS)
        .form_texts(&["en"])
        .table_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    builder
        .mount::<CustomersPage>("/customers")
        .mount::<CustomerPage>("/customer/{id}")
        .mount::<ButtonPage>("/button")
        .mount::<FiftyPage>("/fifty")
        .texts(texts)
        .extension(customers)
}
