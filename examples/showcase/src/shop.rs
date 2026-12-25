//! The shop, `/shop`: its users, orders and products, each in a tab, in the same generic [`Crud`]; an order picks its
//! user and product in auto-completes, and creates them in dialogs over its own.

use antilia_widgets::crud::{Changed, Columns, Create, Crud, CrudState, Lookup, SearchLook};
use antilia_widgets::table::{self, Column, TableData};
use antilia_widgets::{Autocomplete, Dropdown, Tabs, fields};
use bails::form::{Range, ValidationError};
use bails::{
    Component, ComponentExt, ComponentPath, Container, DataPage, EventContext, InState, Lens, Link, Loaded,
    PageContext, Result, TextField, lens, template,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};
use crate::shop_records::{Item, MAX_EMAIL, MAX_NAME, MOST, Stock, Stocked};
use crate::store::{CITIES, Customer, MOST_PICKS, Order, Pick, Warehouse};

#[template("shop.html")]
struct ShopView;

const CUSTOMERS: Stock<Customer> = Stock::new();
const WAREHOUSES: Stock<Warehouse> = Stock::new();
const PRODUCTS: Stock<Item> = Stock::new();
const ORDERS: Stock<Order> = Stock::new();

const PER_PAGE: u64 = 10;

/// The most of a product an order takes.
const MOST_ORDERED: u32 = 999;

/// The tables of two tabs, by their paths: each is inside a `Crud`, which makes it, so no handle can be given to it.
const USERS_TABLE: &str = "tabs:users:crud:table";
const PRODUCTS_TABLE: &str = "tabs:products:crud:table";

/// What the page keeps between requests.
#[derive(Default, Serialize, Deserialize)]
pub struct ShopState {
    frame: Frame,
    tab: String,
    customers: CrudState<Customer, String>,
    orders: CrudState<Order, String>,
    products: CrudState<Item, String>,
    new_customer: CrudState<Customer, String>,
    new_product: CrudState<Item, String>,
    new_warehouse: CrudState<Warehouse, String>,
}

/// The records of the page each tab shows.
#[derive(Default)]
pub struct Shelves {
    customers: TableData<Customer>,
    orders: TableData<Order>,
    products: TableData<Item>,
    /// None: warehouses have no tab.
    warehouses: TableData<Warehouse>,
}

type View = Loaded<ShopState, Shelves>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Refuses a new record of a kind the session's shop is full of.
fn room<R: Stocked>(record: &R) -> std::result::Result<(), ValidationError> {
    let full = record.id().is_none()
        && bails::current::request()
            .and_then(|request| {
                request
                    .session::<Kept>()
                    .ok()?
                    .shop
                    .as_ref()
                    .map(|shop| R::table(shop).is_full())
            })
            .unwrap_or_default();
    if full {
        return Err(ValidationError::new("shop-full").with("max", MOST));
    }
    Ok(())
}

/// An auto-complete of the records `records` into the field at `lens`, which chooses the one another dialog created.
fn pick<R, L, T>(lens: L, records: Stock<T>, set: fn(&mut R, Pick), required: bool) -> impl Component<R>
where
    R: Send + Sync + 'static,
    L: Lens<R, Target = Option<Pick>> + 'static,
    T: Stocked,
{
    let field = Autocomplete::new(lens, Lookup::new(records, T::name)).max_choices(MOST_PICKS);
    let field = if required { field.required() } else { field };
    field.on_announce(move |changed: &Changed<T>, record: &mut R, cx| {
        if let Changed::Added { key, record: added } = changed {
            set(record, Pick::new(*key, added.name()));
            cx.add_self();
        }
    })
}

/// The plus that opens the dialog that creates an `R`.
fn plus<S: Send + Sync + 'static, R: Send + Sync + 'static>() -> impl Component<S> {
    Link::new(|_: &mut S, cx: &mut EventContext<'_>| cx.announce(Create::<R>::new()))
}

/// Shows the `table` of a tab again once a dialog over another tab's added to it.
fn reload<R: Stocked>(changed: &Changed<R>, cx: &mut EventContext<'_>, table: &str) {
    if matches!(changed, Changed::Added { .. }) && cx.is_ajax() {
        table::reload(cx, table);
    }
}

/// The search and the plus in the table's bar, as Advanced Widgets' panel has them.
macro_rules! listed {
    ($crud:expr) => {
        $crud
            .rows_per_page(PER_PAGE)
            .json_rows(|rows| rows)
            .table(|table| table.resizable_columns(None))
            .in_navigation()
            .search_look(
                SearchLook::new()
                    .placeholder("shop-search")
                    .without_button()
                    .after_actions(),
            )
    };
}

macro_rules! customer_form {
    ($($form:ident)::+) => {
        Container::new($($form)::+ {
            name: TextField::new(lens!(Customer => name)).required().max_length(MAX_NAME),
            email: TextField::new(lens!(Customer => email)).required().max_length(MAX_EMAIL),
        })
    };
}

macro_rules! product_form {
    ($($form:ident)::+) => {
        Container::new($($form)::+ {
            name: TextField::new(lens!(Item => name)).required().max_length(MAX_NAME),
            price: TextField::new(lens!(Item => price))
                .localized()
                .required()
                .validator(Range::between(Decimal::new(1, 2), Decimal::new(9_999_999, 2))),
            warehouse: pick(
                lens!(Item => warehouse),
                WAREHOUSES,
                |item: &mut Item, pick| item.warehouse = Some(pick),
                false,
            ),
            new_warehouse: plus::<Item, Warehouse>(),
        })
    };
}

/// The name of the record picked.
fn named(pick: Option<&Pick>) -> String {
    pick.map(|pick| pick.label.clone()).unwrap_or_default()
}

/// The choices of a warehouse's city, after none while it has none.
fn cities(warehouse: &Warehouse) -> Vec<String> {
    let none = warehouse.city.is_empty().then(String::new);
    none.into_iter().chain(CITIES.map(str::to_owned)).collect()
}

/// The page of the shop, at `/shop`.
pub struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = ShopState;
    type Data = Shelves;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<ShopState> {
        Ok(ShopState {
            frame: Frame::of(cx),
            ..ShopState::default()
        })
    }

    async fn load(shop: &ShopState, cx: &PageContext<'_>) -> Result<Shelves> {
        Ok(Shelves {
            customers: shop.customers.rows(&CUSTOMERS, PER_PAGE, cx).await?,
            orders: shop.orders.rows(&ORDERS, PER_PAGE, cx).await?,
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
            warehouses: TableData::default(),
        })
    }

    async fn load_for_event(shop: &ShopState, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Shelves>> {
        let customers = shop
            .customers
            .rows_for_event(&CUSTOMERS, PER_PAGE, "tabs:users:crud", target, cx)
            .await?;
        if let Some(customers) = customers {
            return Ok(Some(Shelves {
                customers,
                ..Shelves::default()
            }));
        }
        let orders = shop
            .orders
            .rows_for_event(&ORDERS, PER_PAGE, "tabs:orders:crud", target, cx)
            .await?;
        if let Some(orders) = orders {
            return Ok(Some(Shelves {
                orders,
                ..Shelves::default()
            }));
        }
        let products = shop
            .products
            .rows_for_event(&PRODUCTS, PER_PAGE, "tabs:products:crud", target, cx)
            .await?;
        Ok(products.map(|products| Shelves {
            products,
            ..Shelves::default()
        }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        use shop_view::tabs;
        Box::new(ShopView {
            layout: demo(page.frame.notifications, Demo::shown_by("shop.rs")),
            tabs: Tabs::new("tab", InState(lens!(ShopState => tab)))
                .with_children(shop_view::Tabs {
                    users: Container::new(tabs::Users {
                        crud: listed!(
                            Crud::new(CUSTOMERS, InState(lens!(ShopState => customers)), |page: &View| {
                                &page.data().customers
                            })
                            .with_children(tabs::users::Crud {
                                columns: Columns::new(tabs::users::crud::Columns {
                                    name: Column::new(fields!(Customer: name)).header("shop-name"),
                                    email: Column::new(fields!(Customer: email)).header("shop-email"),
                                }),
                                form: customer_form!(tabs::users::crud::Form),
                            })
                        )
                        .describe(Stocked::name)
                        .validator(room::<Customer>),
                    }),
                    orders: Container::new(tabs::Orders {
                        crud: listed!(
                            Crud::new(ORDERS, InState(lens!(ShopState => orders)), |page: &View| {
                                &page.data().orders
                            })
                            .with_children(tabs::orders::Crud {
                                columns: Columns::new(tabs::orders::crud::Columns {
                                    customer: Column::new(fields!(Order: customer))
                                        .header("shop-customer")
                                        .shown(|order| named(order.customer.as_ref())),
                                    product: Column::new(fields!(Order: product))
                                        .header("shop-product")
                                        .shown(|order| named(order.product.as_ref())),
                                    quantity: Column::new(fields!(Order: quantity)).header("shop-quantity"),
                                }),
                                form: Container::new(tabs::orders::crud::Form {
                                    customer: pick(
                                        lens!(Order => customer),
                                        CUSTOMERS,
                                        |order: &mut Order, pick| order.customer = Some(pick),
                                        true,
                                    ),
                                    new_customer: plus::<Order, Customer>(),
                                    product: pick(
                                        lens!(Order => product),
                                        PRODUCTS,
                                        |order: &mut Order, pick| order.product = Some(pick),
                                        true,
                                    ),
                                    new_product: plus::<Order, Item>(),
                                    quantity: TextField::new(lens!(Order => quantity))
                                        .required()
                                        .validator(Range::between(1, MOST_ORDERED)),
                                }),
                            })
                        )
                        .describe(Stocked::name)
                        .validator(room::<Order>),
                    }),
                    products: Container::new(tabs::Products {
                        crud: listed!(
                            Crud::new(PRODUCTS, InState(lens!(ShopState => products)), |page: &View| {
                                &page.data().products
                            })
                            .with_children(tabs::products::Crud {
                                columns: Columns::new(tabs::products::crud::Columns {
                                    name: Column::new(fields!(Item: name)).header("shop-name"),
                                    price: Column::new(fields!(Item: price)).header("shop-price"),
                                    warehouse: Column::new(fields!(Item: warehouse))
                                        .header("shop-warehouse")
                                        .shown(|item| named(item.warehouse.as_ref())),
                                }),
                                form: product_form!(tabs::products::crud::Form),
                            })
                        )
                        .describe(Stocked::name)
                        .validator(room::<Item>),
                    }),
                })
                .on_announce(|changed: &Changed<Customer>, _: &mut View, cx| reload(changed, cx, USERS_TABLE))
                .on_announce(|changed: &Changed<Item>, _: &mut View, cx| reload(changed, cx, PRODUCTS_TABLE)),
            new_customer: Crud::new(CUSTOMERS, InState(lens!(ShopState => new_customer)), |page: &View| {
                &page.data().customers
            })
            .creates_only()
            .with_children(shop_view::NewCustomer {
                form: customer_form!(shop_view::new_customer::Form),
            })
            .describe(Stocked::name)
            .validator(room::<Customer>),
            new_product: Crud::new(PRODUCTS, InState(lens!(ShopState => new_product)), |page: &View| {
                &page.data().products
            })
            .creates_only()
            .with_children(shop_view::NewProduct {
                form: product_form!(shop_view::new_product::Form),
            })
            .describe(Stocked::name)
            .validator(room::<Item>),
            new_warehouse: Crud::new(WAREHOUSES, InState(lens!(ShopState => new_warehouse)), |page: &View| {
                &page.data().warehouses
            })
            .creates_only()
            .with_children(shop_view::NewWarehouse {
                form: Container::new(shop_view::new_warehouse::Form {
                    name: TextField::new(lens!(Warehouse => name)).required().max_length(MAX_NAME),
                    city: Dropdown::new(lens!(Warehouse => city), cities).required(),
                }),
            })
            .describe(Stocked::name)
            .validator(room::<Warehouse>),
        })
    }
}
