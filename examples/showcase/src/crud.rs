//! The CRUD panels of a shop in SQLite, `/crud` (#155, #456, #536): its users, orders and products, each in a tab,
//! listed a page at a time in the JSON grid of Advanced Widgets (#790), searched, sorted, created and edited in a
//! dialog with the application's form, and deleted after a question; all with the same generic [`Crud`].
//!
//! The records are rows of tables of SQLite ([`product`](crate::product), [`store`](crate::store)), read and written
//! by `bails-sqlx`'s [`SqlCrud`](bails_sqlx::records::SqlCrud) at the version they were read at, so that an edit does
//! not overwrite what another user saved since. The products hold the database's pool, which the application puts into
//! every request's extensions; the page's components hold an [`InRequest`] that finds them in each request, and
//! [`BesideProducts`](crate::store::BesideProducts) for the other tables of their database.
//!
//! An order's user and product, and a product's warehouse, are auto-completes that ask the server for the records
//! whose names hold what was typed, or whose key it is ([`Lookup`]). The plus next to each opens a dialog over the
//! order's, which creates a user, a product or a warehouse; a product's has a plus of its own, so the dialogs stack
//! three deep. Each is a panel that [only creates](Crud::creates_only), opened by a [`Create`] the plus announces;
//! once it saved the record, the auto-complete hears the panel's [`Changed::Added`] and chooses it.
//!
//! Above the tabs, a line counts the records the user added, saved and deleted since opening the page: it hears what
//! the panels announce with [`on_announce`](bails::ComponentExt::on_announce), counts it and has itself rendered again.
//!
//! Without JavaScript, the server writes the same records, the tabs are links, and the dialogs are forms the browser
//! posts; only «New» waits for #1286.

use antilia_widgets::crud::{
    Changed, Charting, ColumnFilter, Columns, Create, Crud, CrudPart, CrudState, Facet, Lookup, SearchLook,
};
use antilia_widgets::table::{self, Column, Export, Fields, Reading, TableData};
use antilia_widgets::{Autocomplete, DatePicker, Dropdown, Tabs, fields};
use bails::data::{CrudProvider, Filters, Groups, Identifiable, InRequest, Searched};
use bails::form::{Range, ValidationError};
use bails::{
    Args, Component, ComponentExt, ComponentPath, Container, DataPage, EachChild, EventContext, InState, Keyed, Lens,
    Link, Loaded, Markup, PageContext, RenderContext, Result, TextField, lens, template,
};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};
use crate::json_grid::{GridOptions, KeptIn};
use crate::product::{Category, Product, Products};
use crate::store::{CITIES, CUSTOMERS, Customer, MOST_PICKS, ORDERS, Order, Pick, WAREHOUSES, Warehouse};
use crate::users::exported_day;
use crate::users_grid;

#[template("crud.html")]
struct CrudView;

/// The products of the request: those the application puts into its extensions, over the database's pool.
pub const PRODUCTS: InRequest<Products> = InRequest::new();

/// How many records a page of a table shows.
pub const PER_PAGE: u64 = 10;

/// The records a page of a grid may show, as the user chooses them.
pub const ROWS_PER_PAGE: [u64; 3] = [10, 25, 50];

/// The most of a product an order takes.
pub const MOST_ORDERED: u32 = 999;

/// The highest price of a toy.
pub fn toy_price_limit() -> Decimal {
    Decimal::new(20_000, 2)
}

/// What the page keeps between requests: its frame, the tab shown, each panel's state, and what the user changed since
/// opening the page. Never a page of records.
#[derive(Default, Serialize, Deserialize)]
pub struct Shop {
    /// The demo's frame.
    pub frame: Frame,
    /// The tab shown.
    pub tab: String,
    /// The users' panel.
    pub customers: CrudState<Customer, Filters>,
    /// The orders' panel.
    pub orders: CrudState<Order, Filters>,
    /// The products' panel.
    pub products: CrudState<Product, Filters>,
    /// The dialog that creates a user over another one.
    pub new_customer: CrudState<Customer, Filters>,
    /// The dialog that creates a product over another one.
    pub new_product: CrudState<Product, Filters>,
    /// The dialog that creates a warehouse over another one.
    pub new_warehouse: CrudState<Warehouse, Filters>,
    /// What the user changed since opening the page, as the panels announced it.
    pub changes: Changes,
}

/// The tab chosen, kept in the page's address.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Chosen {
    /// The tab shown.
    pub tab: Option<String>,
}

/// How many records the user added, saved and deleted since opening the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    /// The records added.
    pub added: u32,
    /// The records saved.
    pub saved: u32,
    /// The records deleted.
    pub deleted: u32,
}

impl Changes {
    /// Counts what a panel announced it wrote.
    pub fn count<R: Identifiable>(&mut self, changed: &Changed<R>) {
        match changed {
            Changed::Added { .. } => self.added += 1,
            Changed::Saved { .. } => self.saved += 1,
            Changed::Deleted { .. } => self.deleted += 1,
            // What a later version of the panel announces, which this line does not count.
            _ => {}
        }
    }
}

/// The line that tells what the user changed since opening the page: the text `changes` of the page, with the counts.
struct ChangesLine;

impl Component<View> for ChangesLine {
    fn render(&self, markup: &Markup, page: &View, cx: &mut RenderContext<'_>) -> Result<()> {
        let Changes { added, saved, deleted } = page.changes;
        let args = Args::new()
            .with("changes", added + saved + deleted)
            .with("added", added)
            .with("saved", saved)
            .with("deleted", deleted);
        let text = cx.text_with("changes", &args)?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// What the page loads for each request: the page of each tab's table.
#[derive(Default)]
pub struct Shown {
    /// The users of the page shown.
    pub customers: TableData<Customer>,
    /// The orders of the page shown.
    pub orders: TableData<Order>,
    /// The products of the page shown.
    pub products: TableData<Product>,
    /// The groups of the products' chart, when it shows.
    pub product_groups: Groups,
    /// No warehouses: they have no tab, only the dialog that creates one.
    pub warehouses: TableData<Warehouse>,
}

/// What the page's tree reads: its state, with the records loaded for it.
pub type View = Loaded<Shop, Shown>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The tables of the tabs, which a record added from another tab's dialog changes. By their paths: each is inside a
/// `Crud`, which makes it, so no handle can be given to it.
const USERS_TABLE: &str = "tabs:users:crud:table";
const PRODUCTS_TABLE: &str = "tabs:products:crud:table";

/// Counts what a panel of `R` wrote, and shows its tab's `table` again when another panel added to it.
fn heard<R: Identifiable>(changed: &Changed<R>, page: &mut View, cx: &mut EventContext<'_>, table: Option<&str>) {
    page.changes.count(changed);
    cx.add_self();
    if let (Changed::Added { .. }, Some(table)) = (changed, table)
        && cx.is_ajax()
    {
        table::reload(cx, table);
    }
}

/// An auto-complete of the records of `records`, named by `name`, into the field `lens` points at: it chooses the
/// record a panel of them added, which `set` writes.
fn pick<R, L, P>(
    lens: L,
    records: P,
    name: fn(&P::Row) -> String,
    set: fn(&mut R, Pick),
    required: bool,
) -> impl Component<R>
where
    R: Send + Sync + 'static,
    L: Lens<R, Target = Option<Pick>> + 'static,
    P: CrudProvider<Filter: Searched> + Clone + 'static,
    P::Row: Identifiable<Id = i64> + 'static,
{
    let field = Autocomplete::new(lens, Lookup::new(records, name)).max_choices(MOST_PICKS);
    let field = if required { field.required() } else { field };
    field.on_announce(move |changed: &Changed<P::Row>, record: &mut R, cx| {
        if let Changed::Added { key, record: added } = changed {
            set(record, Pick::new(*key, name(added)));
            cx.add_self();
        }
    })
}

/// The plus that asks the panel that only creates `R`s to open its dialog.
fn new<S: Send + Sync + 'static, R: Send + Sync + 'static>() -> impl Component<S> {
    Link::new(|_: &mut S, cx: &mut EventContext<'_>| cx.announce(Create::<R>::new()))
}

fn customer_name(customer: &Customer) -> String {
    customer.name.clone()
}

fn product_name(product: &Product) -> String {
    product.name.clone()
}

/// The columns the products' chart and groups group them by, and the number they sum.
fn product_charting() -> Charting {
    Charting::new()
        .by("category", "category")
        .by_date("added", "added")
        .by("warehouse_name", "warehouse")
        .number("price", "price-cents")
}

fn warehouse_name(warehouse: &Warehouse) -> String {
    warehouse.name.clone()
}

/// The fields of a user, in the template's struct `$form`.
macro_rules! customer_form {
    ($($form:ident)::+) => {
        Container::new($($form)::+ {
            name: TextField::new(lens!(Customer => name)).required(),
            email: TextField::new(lens!(Customer => email)).required(),
        })
    };
}

/// The fields of a warehouse, in the template's struct `$form`.
macro_rules! warehouse_form {
    ($($form:ident)::+) => {
        Container::new($($form)::+ {
            name: TextField::new(lens!(Warehouse => name)).required(),
            city: Dropdown::new(lens!(Warehouse => city), cities).required(),
        })
    };
}

/// The fields of a product, in the template's struct `$form`.
macro_rules! product_form {
    ($($form:ident)::+) => {
        Container::new($($form)::+ {
            name: TextField::new(lens!(Product => name)).required(),
            // The price as people type it in the request's locale: 12,50 in Spain (#244).
            price: TextField::new(lens!(Product => price))
                .localized()
                .required()
                .validator(Range::between(Decimal::new(1, 2), Decimal::new(9_999_999, 2)))
                .validator(|price: &Option<Decimal>| match price {
                    Some(price) if price.normalize().scale() > 2 => Err(ValidationError::new("cents")),
                    _ => Ok(()),
                }),
            category: Dropdown::new(lens!(Product => category), categories)
                .renderer((category_name, category_name))
                .required(),
            added: DatePicker::new(lens!(Product => added)).required(),
            warehouse: pick(
                lens!(Product => warehouse),
                WAREHOUSES,
                warehouse_name,
                |product: &mut Product, pick| product.warehouse = Some(pick),
                false,
            ),
            new_warehouse: new::<Product, Warehouse>(),
        })
    };
}

/// A product the panel checks whole: a toy costs at most 200.00.
fn toy_price(product: &Product) -> std::result::Result<(), ValidationError> {
    match (product.category, product.price) {
        (Some(Category::Toys), Some(price)) if price > toy_price_limit() => {
            Err(ValidationError::new("toy-too-expensive")
                .with("max", toy_price_limit())
                .at("price"))
        }
        _ => Ok(()),
    }
}

/// The keys the columns of the tabs' grids are kept under.
const CUSTOMERS_KEY: &str = "crud-users";
const ORDERS_KEY: &str = "crud-orders";
const PRODUCTS_KEY: &str = "crud-products";

/// Gives a panel's grid the columns, the rows a page and the sort the session keeps under `key`.
fn restore<R: Identifiable>(panel: &mut CrudState<R, Filters>, key: &'static str, cx: &PageContext<'_>) {
    let reading = Reading::new().per_page(PER_PAGE);
    KeptIn::Session
        .columns_under(key)
        .restore(panel.table_mut(), &reading, &ROWS_PER_PAGE, cx);
}

/// A grid of the JSON rows of a panel over `records`, set as the JSON grid's page sets its own (#544): its filter and
/// its plus in the navigation, its rows selected, numbered and exported to files named after `file`, its columns
/// chosen, moved, resized and kept under `key`.
fn grid<T, P, K>(crud: Crud<T, P, K>, records: P, key: &'static str, file: &'static str) -> Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: CrudProvider<Filter: Searched> + Clone + 'static,
    P::Row: Identifiable<Id = i64> + Keyed<Key = i64> + Clone + Default + Serialize + 'static,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    // As high as its rows, ten a page.
    let options = GridOptions {
        height: 0,
        ..GridOptions::default()
    };
    crud.table(|table| {
        users_grid::shared_grid(table, &options)
            .rows_per_page(ROWS_PER_PAGE)
            .keep_columns(KeptIn::Session.columns_under(key))
            .export(Export::csv(records.clone()).file_name(format!("{file}.csv")))
            .export(Export::xlsx(records).file_name(format!("{file}.xlsx")))
    })
    .json_rows(|rows| rows)
    .in_navigation()
    .search_look(SearchLook::new().label("grid-filter").without_button())
    .actions_after("number")
    .confirm_discard()
}

/// The label of a record another one names, as a cell of an export.
fn exported_pick(pick: &Option<Pick>) -> Option<String> {
    pick.as_ref().map(|pick| pick.label.clone())
}

/// The number of a row on its page.
fn number<R>(fields: Fields<R>) -> Column<R> {
    Column::new(fields).header("grid-number").fixed_width().not_exported()
}

/// The page of the shop, at `/crud`.
pub struct CrudPage;

impl DataPage for CrudPage {
    type Params = Chosen;
    type State = Shop;
    type Data = Shown;

    async fn init(chosen: Chosen, cx: &PageContext<'_>) -> Result<Shop> {
        let mut shop = Shop {
            frame: Frame::of(cx),
            tab: chosen.tab.unwrap_or_default(),
            ..Shop::default()
        };
        restore(&mut shop.customers, CUSTOMERS_KEY, cx);
        restore(&mut shop.orders, ORDERS_KEY, cx);
        restore(&mut shop.products, PRODUCTS_KEY, cx);
        Ok(shop)
    }

    fn params(shop: &Shop) -> Option<Chosen> {
        Some(Chosen {
            tab: Some(shop.tab.clone()).filter(|tab| !tab.is_empty()),
        })
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            customers: shop.customers.rows(&CUSTOMERS, PER_PAGE, cx).await?,
            orders: shop.orders.rows(&ORDERS, PER_PAGE, cx).await?,
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
            product_groups: shop.products.groups(&PRODUCTS, cx).await?,
            warehouses: TableData::default(),
        })
    }

    async fn load_for_event(shop: &Shop, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Shown>> {
        let customers = shop
            .customers
            .rows_for_event(&CUSTOMERS, PER_PAGE, "tabs:users:crud", target, cx)
            .await?;
        if let Some(customers) = customers {
            return Ok(Some(Shown {
                customers,
                ..Shown::default()
            }));
        }
        let orders = shop
            .orders
            .rows_for_event(&ORDERS, PER_PAGE, "tabs:orders:crud", target, cx)
            .await?;
        if let Some(orders) = orders {
            return Ok(Some(Shown {
                orders,
                ..Shown::default()
            }));
        }
        let products = shop
            .products
            .rows_for_event(&PRODUCTS, PER_PAGE, "tabs:products:crud", target, cx)
            .await?;
        Ok(products.map(|products| Shown {
            products,
            ..Shown::default()
        }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        use crud_view::tabs;
        Box::new(CrudView {
            layout: demo(page.frame.notifications, Demo::shown_by("crud.rs")),
            changes: ChangesLine
                .with_markup_id()
                .on_announce(|changed: &Changed<Customer>, page: &mut View, cx| {
                    heard(changed, page, cx, Some(USERS_TABLE));
                })
                .on_announce(|changed: &Changed<Order>, page: &mut View, cx| heard(changed, page, cx, None))
                .on_announce(|changed: &Changed<Product>, page: &mut View, cx| {
                    heard(changed, page, cx, Some(PRODUCTS_TABLE));
                })
                .on_announce(|changed: &Changed<Warehouse>, page: &mut View, cx| heard(changed, page, cx, None)),
            tabs: Tabs::new("tab", InState(lens!(Shop => tab))).with_children(crud_view::Tabs {
                users: Container::new(tabs::Users {
                    crud: grid(
                        Crud::new(CUSTOMERS, InState(lens!(Shop => customers)), |page: &View| {
                            &page.data().customers
                        })
                        .rows_per_page(PER_PAGE)
                        .with_children(tabs::users::Crud {
                            columns: Columns::new(tabs::users::crud::Columns {
                                number: number(fields!(Customer: name)),
                                name: Column::new(fields!(Customer: name))
                                    .sortable("name")
                                    .hideable()
                                    .movable(),
                                email: Column::new(fields!(Customer: email))
                                    .sortable("email")
                                    .hideable()
                                    .movable(),
                            }),
                            form: customer_form!(tabs::users::crud::Form),
                        }),
                        CUSTOMERS,
                        CUSTOMERS_KEY,
                        "users",
                    )
                    .describe(customer_name),
                }),
                orders: Container::new(tabs::Orders {
                    crud: grid(
                        Crud::new(ORDERS, InState(lens!(Shop => orders)), |page: &View| {
                            &page.data().orders
                        })
                        .rows_per_page(PER_PAGE)
                        .with_children(tabs::orders::Crud {
                            columns: Columns::new(tabs::orders::crud::Columns {
                                number: number(fields!(Order: quantity)),
                                customer: Column::new(fields!(Order: customer))
                                    .export(|order: &Order| exported_pick(&order.customer))
                                    .sortable("customer")
                                    .hideable()
                                    .movable(),
                                product: Column::new(fields!(Order: product))
                                    .export(|order: &Order| exported_pick(&order.product))
                                    .sortable("product")
                                    .hideable()
                                    .movable(),
                                quantity: Column::new(fields!(Order: quantity))
                                    .sortable("quantity")
                                    .hideable()
                                    .movable(),
                            }),
                            form: Container::new(tabs::orders::crud::Form {
                                customer: pick(
                                    lens!(Order => customer),
                                    CUSTOMERS,
                                    customer_name,
                                    |order: &mut Order, pick| order.customer = Some(pick),
                                    true,
                                ),
                                new_customer: new::<Order, Customer>(),
                                product: pick(
                                    lens!(Order => product),
                                    PRODUCTS,
                                    product_name,
                                    |order: &mut Order, pick| order.product = Some(pick),
                                    true,
                                ),
                                new_product: new::<Order, Product>(),
                                quantity: TextField::new(lens!(Order => quantity))
                                    .required()
                                    .validator(Range::between(1, MOST_ORDERED)),
                            }),
                        }),
                        ORDERS,
                        ORDERS_KEY,
                        "orders",
                    )
                    .describe(|order: &Order| {
                        let name =
                            |pick: &Option<Pick>| pick.as_ref().map(|pick| pick.label.clone()).unwrap_or_default();
                        format!("{} × {}", name(&order.product), order.quantity.unwrap_or_default())
                    }),
                }),
                products: Container::new(tabs::Products {
                    crud: grid(
                        Crud::new(PRODUCTS, InState(lens!(Shop => products)), |page: &View| {
                            &page.data().products
                        })
                        .rows_per_page(PER_PAGE)
                        .filter(ColumnFilter::text("name", "name"))
                        .filter(ColumnFilter::values(
                            "category",
                            "category",
                            Category::ALL.map(|category| (category.name(), category.name())),
                        ))
                        .filter(ColumnFilter::dates("added", "added"))
                        .filter(ColumnFilter::refers(
                            "warehouse",
                            "warehouse",
                            Lookup::new(WAREHOUSES, |warehouse: &Warehouse| warehouse.name.clone()),
                        ))
                        .facet(Facet::values("categories", "category"))
                        .facet(Facet::values("warehouse_name", "warehouse").shown(3))
                        .facet(Facet::values("added_year", "added-year"))
                        .chart(product_charting(), |page: &View| &page.data().product_groups)
                        .grouped(product_charting(), |page: &View| &page.data().product_groups)
                        .with_children(tabs::products::Crud {
                            columns: Columns::new(tabs::products::crud::Columns {
                                number: number(fields!(Product: name)),
                                name: Column::new(fields!(Product: name))
                                    .sortable("name")
                                    .hideable()
                                    .movable(),
                                category: Column::new(fields!(Product: category))
                                    .sortable("category")
                                    .hideable()
                                    .movable(),
                                price: Column::new(fields!(Product: price))
                                    .export(|product: &Product| product.price.and_then(|price| price.to_f64()))
                                    .export_format("0.00")
                                    .sortable("price")
                                    .hideable()
                                    .movable(),
                                added: Column::new(fields!(Product: added))
                                    .export(|product: &Product| product.added.map(exported_day))
                                    .sortable("added")
                                    .hideable()
                                    .movable(),
                                warehouse: Column::new(fields!(Product: warehouse))
                                    .export(|product: &Product| exported_pick(&product.warehouse))
                                    .sortable("warehouse")
                                    .hideable()
                                    .movable(),
                            }),
                            form: product_form!(tabs::products::crud::Form),
                        }),
                        PRODUCTS,
                        PRODUCTS_KEY,
                        "products",
                    )
                    .describe(product_name)
                    .validator(toy_price),
                }),
            }),
            new_customer: Crud::new(CUSTOMERS, InState(lens!(Shop => new_customer)), |page: &View| {
                &page.data().customers
            })
            .creates_only()
            .with_children(crud_view::NewCustomer {
                form: customer_form!(crud_view::new_customer::Form),
            })
            .describe(customer_name),
            new_product: Crud::new(PRODUCTS, InState(lens!(Shop => new_product)), |page: &View| {
                &page.data().products
            })
            .creates_only()
            .with_children(crud_view::NewProduct {
                form: product_form!(crud_view::new_product::Form),
            })
            .describe(product_name)
            .validator(toy_price),
            new_warehouse: Crud::new(WAREHOUSES, InState(lens!(Shop => new_warehouse)), |page: &View| {
                &page.data().warehouses
            })
            .creates_only()
            .with_children(crud_view::NewWarehouse {
                form: warehouse_form!(crud_view::new_warehouse::Form),
            })
            .describe(warehouse_name),
        })
    }
}

/// The choices of the category's drop-down: none, which the form refuses, then each category.
/// The choices of a warehouse's city: none, which is refused, or one of [`CITIES`].
fn cities(_warehouse: &Warehouse) -> Vec<String> {
    let mut cities = vec![String::new()];
    cities.extend(CITIES.map(str::to_owned));
    cities
}

fn categories(_product: &Product) -> Vec<Option<Category>> {
    let mut categories = vec![None];
    categories.extend(Category::ALL.map(Some));
    categories
}

/// The name of a choice of the category's drop-down, its option's value and its label; empty for none.
fn category_name(category: &Option<Category>) -> String {
    category.map(Category::name).unwrap_or_default().to_owned()
}
