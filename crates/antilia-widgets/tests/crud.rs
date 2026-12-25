//! The CRUD panel (#155), driven with the tester, with the client and without: the products of a shop listed a page
//! at a time in its table, rendered on the server (#229), searched, sorted and paged; a new one added, one edited and one deleted in the panel's
//! dialogs; input the form or the panel's validator refuses, which keeps the dialog open; a record someone else
//! changed since it was opened, which is not overwritten; and keys the browser sends that are not those of the rows
//! it was shown, a made-up one, one of a record the user may not see and one of a record deleted since, which all
//! get the same answer. Once it wrote a record the panel announces it to the page, and a field of its dialog hears
//! what the page announces (#185).

use antilia_widgets::crud::{Changed, Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION, NEW_ACTION, Write};
use antilia_widgets::table::{
    ACTION_EVENT, Column, PLUS, ROWS_PER_PAGE_ACTION, Reading, Selection, TOP_CALL, TableData, ToolbarAction,
    link_event,
};
use antilia_widgets::{Icon, Notifications, Placement, WidgetTextsExt, WidgetsExt, fields};
use bails::data::{Identifiable, InRequest, MemoryCrud, Versioned};
use bails::form::ValidationError;
use bails::table::TableTextsExt;
use bails::{
    App, Button, Component, ComponentExt, Container, DataPage, EventContext, Form, Handle, InState, Label, Link,
    Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::json;

const CHANGES: Handle = Handle::new();
const SENT: Handle = Handle::new();

// The shop: 25 products, the 13th of which the users may not see.

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Product {
    id: u64,
    name: String,
    price: u32,
    #[serde(skip)]
    hidden: bool,
}

impl Identifiable for Product {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

/// The product with `id`: `Product 07`, its price `id * 37 % 100 + 1`, so that sorting by price is not sorting by
/// name.
fn product(id: u64) -> Product {
    Product {
        id,
        name: format!("Product {id:02}"),
        price: u32::try_from(id * 37 % 100 + 1).expect("a price fits"),
        hidden: id == 13,
    }
}

/// The shop's records, which the application puts into the requests' extensions, as it would a database pool.
fn store() -> MemoryCrud<Product> {
    MemoryCrud::builder(|product: &mut Product, id| product.id = id)
        .filter(|product: &Product, text: &String| product.name.to_lowercase().contains(&text.to_lowercase()))
        .sort("name", |a: &Product, b: &Product| a.name.cmp(&b.name))
        .sort("price", |a: &Product, b: &Product| a.price.cmp(&b.price))
        .scope(|product: &Product, _cx| !product.hidden)
        .records((1..=25).map(product))
        .build()
}

/// The records of the request's store, as the panel and the page hold them.
const PRODUCTS: InRequest<MemoryCrud<Product>> = InRequest::new();

// The page.

#[template("templates/shop.html")]
struct ShopView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    products: CrudState<Product>,
    /// What the page heard the panel announce (#185).
    changes: Vec<String>,
}

/// What the page announces to have the dialog's form suggest a name (#185).
struct Suggest;

struct Shown {
    products: TableData<Product>,
}

type View = Loaded<Shop, Shown>;

const PER_PAGE: u64 = 10;

fn crud(per_page: u64) -> Box<dyn Component<View>> {
    crud_shown(per_page, false)
}

/// The panel, its search and «New» in the table's navigation when `grid`, as Advanced Widgets' grids show them, with
/// the rows a page shows chosen and the rows selected.
fn crud_shown(per_page: u64, grid: bool) -> Box<dyn Component<View>> {
    crud_built(per_page, grid, None, false, false, None, false)
}

/// The panel, floating as `floating` says, its rows JSON (#455) when `json`, «Edit» and «New» icons and the actions
/// after the name when `icons`, its writes those `permits` permits, if given.
fn crud_built(
    per_page: u64,
    grid: bool,
    floating: Option<Placement>,
    json: bool,
    icons: bool,
    permits: Option<fn(Write) -> bool>,
    own_last: bool,
) -> Box<dyn Component<View>> {
    let mut shop = ShopView {
        notifications: Notifications::new(),
        changes: Label::new(|page: &View| page.changes.join("; ")).handle(CHANGES),
        suggest: Link::new(|_: &mut View, cx| cx.announce(Suggest)),
        products: Crud::new(PRODUCTS, InState(lens!(Shop => products)), |page: &View| {
            &page.data().products
        })
        .table(|table| table.resizable_columns(None))
        .rows_per_page(per_page)
        .with_children(shop_view::Products {
            columns: Columns::new(shop_view::products::Columns {
                // A column to choose, for the column chooser.
                name: if own_last {
                    Column::new(fields!(Product: name)).sortable("name").hideable()
                } else {
                    Column::new(fields!(Product: name)).sortable("name")
                },
                price: Column::new(fields!(Product: price)).sortable("price"),
            }),
            form: Container::new(shop_view::products::Form {
                name: TextField::new(lens!(Product => name)).required().on_announce(
                    |_: &Suggest, product: &mut Product, cx| {
                        product.name = format!("Suggested for {}", product.id);
                        cx.add(cx.path().clone());
                    },
                ),
                price: TextField::new(lens!(Product => price)),
            }),
        })
        .describe(|product: &Product| product.name.clone())
        .validator(|product: &Product| match product.price {
            0 => Err(ValidationError::new("price-zero").at("price")),
            _ => Ok(()),
        })
        .on_search(|page: &mut View, cx| {
            let found = format!("searched {}", page.products.table().filter());
            page.changes.push(found);
            cx.add(&CHANGES);
        }),
    };
    if let Some(permits) = permits {
        shop.products = shop.products.permits(permits);
    }
    if let Some(placement) = floating {
        shop.products = shop.products.floating(move |_: &View| placement);
    }
    if json {
        shop.products = shop.products.json_rows(|rows| rows);
    }
    if icons {
        shop.products = shop
            .products
            .action_icon(EDIT_ACTION, Icon::font("fa-solid fa-pen"))
            .actions_after("name");
    }
    if grid {
        shop.products = shop.products.in_navigation().table(|table| {
            table
                .rows_per_page([PER_PAGE, 20])
                .selection(Selection::Many)
                .selection_count()
        });
    }
    if icons {
        shop.products = shop.products.action_icon(NEW_ACTION, Icon::font("fa-solid fa-star"));
    }
    if own_last {
        shop.products = shop
            .products
            .row_action("copy", PLUS, |_: &mut View, _: &Product, _| {})
            .table(|table| {
                table
                    .column_chooser()
                    .toolbar_action(ToolbarAction::new("print", "copy", PLUS), |_: &mut View, _| {})
            })
            .own_actions_last();
    }
    Box::new(shop.on_announce(|changed: &Changed<Product>, page: &mut View, cx| {
        page.changes.push(match changed {
            Changed::Added { key, record } => format!("added {key} {}", record.name),
            Changed::Saved { key, record } => format!("saved {key} {}", record.name),
            Changed::Deleted { key } => format!("deleted {key}"),
            _ => return,
        });
        cx.add(&CHANGES);
    }))
}

struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud(PER_PAGE)
    }
}

/// The panel whose rows are in one list that grows.
struct InfiniteShopPage;

impl DataPage for InfiniteShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        let reading = Reading::new().per_page(PER_PAGE).infinite();
        Ok(Shown {
            products: reading.load(&PRODUCTS, shop.products.table(), cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud(PER_PAGE)
    }
}

/// The page of a user who may only edit.
struct EditorShopPage;

impl DataPage for EditorShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud_built(
            PER_PAGE,
            false,
            None,
            false,
            false,
            Some(|write| write == Write::Edit),
            false,
        )
    }
}

/// The page whose `load` reads more rows a page than its panel shows.
struct GridShopPage;

impl DataPage for GridShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud_shown(PER_PAGE, true)
    }
}

/// The panel in the table's navigation whose rows are JSON, «Edit» and «New» drawn as icons (#606).
struct IconShopPage;

impl DataPage for IconShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud_built(PER_PAGE, true, None, true, true, None, false)
    }
}

/// The panel whose own actions come after the application's (#1059).
struct OwnLastShopPage;

impl DataPage for OwnLastShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud_built(PER_PAGE, true, None, false, false, None, true)
    }
}

/// The panel whose rows are JSON (#455).
struct JsonShopPage;

impl DataPage for JsonShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud_built(PER_PAGE, false, None, true, false, None, false)
    }
}

struct FloatingShopPage;

impl DataPage for FloatingShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud_built(PER_PAGE, false, Some(Placement::Page), false, false, None, false)
    }
}

struct MismatchedPage;

impl DataPage for MismatchedPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, 20, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        crud(PER_PAGE)
    }
}

/// The panel inside the page's form, whose submit leaves the panel's forms alone (#163).
#[template("templates/shop_in_form.html")]
struct ShopInFormView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    products: CrudState<Product>,
    note: String,
    sent: Option<String>,
}

type OrderView = Loaded<Order, Shown>;

struct ShopInFormPage;

impl DataPage for ShopInFormPage {
    type Params = ();
    type State = Order;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    async fn load(order: &Order, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: order.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &OrderView) -> Box<dyn Component<OrderView>> {
        Box::new(ShopInFormView {
            notifications: Notifications::new(),
            page: Form::new(shop_in_form_view::Page {
                note: TextField::new(InState(lens!(Order => note))),
                products: Crud::new(PRODUCTS, InState(lens!(Order => products)), |page: &OrderView| {
                    &page.data().products
                })
                .rows_per_page(PER_PAGE)
                .with_children(shop_in_form_view::page::Products {
                    columns: Columns::new(shop_in_form_view::page::products::Columns {
                        name: Column::new(fields!(Product: name)),
                    }),
                    form: Container::new(shop_in_form_view::page::products::Form {
                        name: TextField::new(lens!(Product => name)).required(),
                    }),
                }),
                send: Button::new(|page: &mut OrderView, cx: &mut EventContext<'_>| {
                    page.sent = Some(page.note.clone());
                    cx.add(&SENT);
                }),
            }),
            sent: Label::new(|page: &OrderView| page.sent.clone().unwrap_or_default()).handle(SENT),
        })
    }
}

const TEXTS: &str = "
name = Name
price = Price
price-zero = A product has a price.
copy = Copy
";

fn app() -> App {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<ShopPage>("/shop")
        .mount::<GridShopPage>("/grid")
        .mount::<EditorShopPage>("/editor")
        .mount::<InfiniteShopPage>("/infinite")
        .mount::<MismatchedPage>("/mismatched")
        .mount::<FloatingShopPage>("/floating")
        .mount::<JsonShopPage>("/json")
        .mount::<IconShopPage>("/icons")
        .mount::<OwnLastShopPage>("/own-last")
        .mount::<ShopInFormPage>("/order")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

/// A tester of the shop's page, with the client, and the store it shares with any other tester of it.
async fn shop() -> (Tester, MemoryCrud<Product>) {
    let store = store();
    let tester = shop_of(&store).await;
    (tester, store)
}

/// Another browser on the same store.
async fn shop_of(store: &MemoryCrud<Product>) -> Tester {
    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.start::<ShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The record of the store with `id`, if there is one, with its version.
fn stored(store: &MemoryCrud<Product>, id: u64) -> Option<Versioned<Product>> {
    store.all().into_iter().find(|versioned| versioned.record.id == id)
}

/// Whether the dialog at `path` is open: its element says what the browser does only then.
fn is_open(tester: &Tester, path: &str) -> bool {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute("data-close-label").is_some()
}

/// The keys of the rows the table of the panel at `panel` shows, in their order.
fn keys_of(tester: &Tester, panel: &str) -> Vec<u64> {
    let html = tester.html();
    let start = format!("<tr id=\"bails-{panel}:table-row-");
    html.match_indices(&start)
        .map(|(at, _)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the row's id ends")]
                .parse()
                .expect("a key")
        })
        .collect()
}

/// The keys of the rows the panel's table shows, in their order.
fn keys(tester: &Tester) -> Vec<u64> {
    keys_of(tester, "products")
}

/// What the navigation of the panel's table says it shows.
fn label(tester: &Tester) -> String {
    const LABEL: &str = "<div data-bails-navigation=\"label\" role=\"status\">";
    let html = tester.html();
    let start = html.find(LABEL).expect("the table has its navigation") + LABEL.len();
    html[start..start + html[start..].find('<').expect("the label ends")].to_owned()
}

/// Sends the panel's table the row action `action` of the row with `key`, as a click on its button does.
async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("products:table", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

/// The link of the action `action` of the row with `key` in the table of the panel at `panel`, as the browser
/// follows it without JavaScript.
fn link(tester: &Tester, panel: &str, action: &str, key: &str) -> String {
    link_of(tester, panel, action, Some(key))
}

/// The link of the action `action`, of the row with `key` or of the table, in the table of the panel at `panel`.
fn link_of(tester: &Tester, panel: &str, action: &str, key: Option<&str>) -> String {
    let html = tester.html();
    let target = format!("e={panel}:table.{}~", link_event(action, key));
    html.match_indices("href=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link {action} of the row {key:?}"))
}

/// The texts of the notifications the page's notifications show in their render, with their kinds (#278).
fn notified(tester: &Tester) -> Vec<(String, String)> {
    let Some(stack) = tester.element("notifications:dismiss:incoming") else {
        return Vec::new();
    };
    let html = stack.html().to_owned();
    let html = html.split("<template").next().unwrap_or_default();
    let between = |text: &str, start: &str, end: &str| {
        text.split_once(start)
            .and_then(|(_, rest)| rest.split_once(end))
            .map_or(String::new(), |(inside, _)| inside.to_owned())
    };
    html.split("<div class=\"antilia-notification ")
        .skip(1)
        .map(|notification| {
            (
                between(notification, "data-type=\"", "\""),
                between(notification, "class=\"antilia-notification-body\">", "</div>"),
            )
        })
        .collect()
}

/// Whether the last answer renders the panel's table again.
fn reloads(tester: &Tester) -> bool {
    tester.assert_updated("products:table");
    tester
        .calls()
        .iter()
        .any(|call| call.name == TOP_CALL && call.args[0] == json!({ "id": "bails-products:table" }))
}

const GONE: &str = "This record is no longer in the list. The list was loaded again.";

// The list.

#[tokio::test]
async fn the_panel_writes_its_toolbar_its_table_and_its_closed_dialogs() {
    let (tester, _store) = shop().await;

    let panel = tester.element("products").expect("the panel");
    assert!(panel.attribute("class").unwrap().contains("antilia-crud"));
    tester
        .assert_attribute("products:table", "data-antilia-table", "")
        .assert_attribute("products:table", "class", "ant-data-table antilia-crud-table")
        .assert_no_attribute("products:table", "data-antilia")
        .assert_visible("products:toolbar:search")
        .assert_visible("products:toolbar:new")
        .assert_text("products:toolbar:new", "New")
        .assert_not_contains("antilia-crud-plain")
        .assert_not_contains("antilia-crud-waiting");
    assert!(!is_open(&tester, "products:edit"));
    assert!(!is_open(&tester, "products:delete"));
    assert!(tester.element("products:edit:form").is_none());

    assert_eq!(label(&tester), "Showing 1 to 10 of 24", "product 13 is not the user's");
    assert_eq!(keys(&tester), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    let edit = link(&tester, "products", EDIT_ACTION, "1");
    tester.assert_contains(&format!(
        "<tr id=\"bails-products:table-row-1\" data-key=\"1\" data-number=\"1\" class=\"even\"><td>Product 01</td>\
         <td class=\"number\">38</td><td class=\"antilia-crud-actions\"><a role=\"button\" \
         class=\"ant-data-table-action ant-data-table-icon-action {EDIT_ACTION}\" data-dt-action=\"{EDIT_ACTION}\" \
         title=\"Edit\" aria-label=\"Edit\" href=\"{}\"><svg ",
        edit.replace('&', "&amp;")
    ));
    assert!(edit.contains("e=products:table.action-"), "{edit}");
    let delete = link(&tester, "products", DELETE_ACTION, "10");
    assert!(delete.contains("-3130~"), "the key 10, in hexadecimal: {delete}");
}

#[tokio::test]
async fn the_search_keeps_the_rows_that_hold_its_text() {
    let (mut tester, _store) = shop().await;

    tester
        .form("products:toolbar:search")
        .fill("text", " 2 ")
        .submit_with("find")
        .await;

    assert!(reloads(&tester));
    assert_eq!(keys(&tester), [2, 12, 20, 21, 22, 23, 24, 25]);
    tester.reload().await;
    assert_eq!(keys(&tester), [2, 12, 20, 21, 22, 23, 24, 25]);
    tester.assert_value("products:toolbar:search:text", "2");
}

#[tokio::test]
async fn the_table_sorts_by_its_sortable_columns_and_pages() {
    let (mut tester, _store) = shop().await;

    act(&mut tester, "_bails-sort:price", "").await;
    let by_price: Vec<u32> = keys(&tester).into_iter().map(|id| product(id).price).collect();
    let mut sorted = by_price.clone();
    sorted.sort_unstable();
    assert_eq!(by_price, sorted);

    act(&mut tester, "_bails-sort:name", "").await;
    act(&mut tester, "_bails-sort:name", "").await;
    assert_eq!(keys(&tester), [25, 24, 23, 22, 21, 20, 19, 18, 17, 16]);
    act(&mut tester, "_bails-next", "").await;
    assert_eq!(keys(&tester), [15, 14, 12, 11, 10, 9, 8, 7, 6, 5]);
    tester.reload().await;
    assert_eq!(keys(&tester), [15, 14, 12, 11, 10, 9, 8, 7, 6, 5], "the same state");

    let page = tester.url().to_owned();
    act(&mut tester, "_bails-sort:id", "").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    tester.get(&page).await;
    assert_eq!(
        keys(&tester),
        [15, 14, 12, 11, 10, 9, 8, 7, 6, 5],
        "no column sorts by `id`"
    );
}

// New, edit and delete, with the client.

#[tokio::test]
async fn new_opens_an_empty_dialog_and_save_adds_the_record() {
    let (mut tester, store) = shop().await;

    tester.click("products:toolbar:new").await;

    assert!(is_open(&tester, "products:edit"));
    tester
        .assert_text("products:edit:title", "New record")
        .assert_value("products:edit:form:fields:name", "")
        .assert_value("products:edit:form:fields:price", "0");

    tester
        .form("products:edit:form")
        .fill("fields:name", "Garden hose")
        .fill("fields:price", "25")
        .submit_with("save")
        .await;

    assert!(!is_open(&tester, "products:edit"));
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "“Garden hose” was added.".to_owned())]
    );
    assert!(reloads(&tester));
    let added = stored(&store, 26).expect("the record was added");
    assert_eq!((added.record.name.as_str(), added.record.price), ("Garden hose", 25));
    tester
        .assert_updated("changes")
        .assert_text("changes", "added 26 Garden hose");
    tester
        .form("products:toolbar:search")
        .fill("text", "hose")
        .submit_with("find")
        .await;
    assert_eq!(keys(&tester), [26]);
}

#[tokio::test]
async fn input_the_form_or_the_validator_refuses_keeps_the_dialog_open() {
    let (mut tester, store) = shop().await;
    act(&mut tester, EDIT_ACTION, "2").await;
    assert!(is_open(&tester, "products:edit"));
    tester
        .assert_text("products:edit:title", "Edit Product 02")
        .assert_value("products:edit:form:fields:name", "Product 02");

    tester
        .form("products:edit:form")
        .fill("fields:name", "")
        .submit_with("save")
        .await;
    tester
        .assert_updated("products:edit:form")
        .assert_feedback("products:edit:form:messages", &["name is required."]);
    assert!(is_open(&tester, "products:edit"));

    tester
        .form("products:edit:form")
        .fill("fields:name", "Renamed")
        .fill("fields:price", "0")
        .submit_with("save")
        .await;
    tester
        .assert_updated("products:edit:form")
        .assert_feedback("products:edit:form:messages", &["A product has a price."]);
    assert!(is_open(&tester, "products:edit"));
    assert_eq!(
        stored(&store, 2).unwrap(),
        Versioned {
            record: product(2),
            version: 1
        }
    );
    assert!(notified(&tester).is_empty());
    tester.assert_text("changes", "");
}

#[tokio::test]
async fn a_field_of_the_open_dialog_hears_what_the_page_announces() {
    let (mut tester, store) = shop().await;

    tester.click("suggest").await;
    tester.assert_text("changes", "");

    act(&mut tester, EDIT_ACTION, "7").await;
    tester.click("suggest").await;
    tester
        .assert_updated("products:edit:form:fields:name")
        .assert_value("products:edit:form:fields:name", "Suggested for 7");
    assert!(is_open(&tester, "products:edit"));
    assert_eq!(
        stored(&store, 7).unwrap().record.name,
        "Product 07",
        "nothing is saved yet"
    );

    tester.form("products:edit:form").submit_with("save").await;
    tester.assert_text("changes", "saved 7 Suggested for 7");
}

#[tokio::test]
async fn the_panels_actions_drawn_as_icons_are_named_by_their_texts_in_its_rows_and_its_template() {
    let store = store();
    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.start::<IconShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html();
    let edit = format!("data-dt-action=\"{EDIT_ACTION}\" title=\"Edit\" aria-label=\"Edit\"");
    let template = &html[html.find("ant-data-table-row-template").expect("the row template")..];
    let template = &template[..template.find("</template>").expect("the template ends")];
    assert!(
        template.contains(&format!(
            "{edit}><i class=\"fa-solid fa-pen\" aria-hidden=\"true\"></i></a>"
        )),
        "{template}"
    );
    assert!(
        template.contains(&format!(
            "data-dt-action=\"{DELETE_ACTION}\" title=\"Delete\" aria-label=\"Delete\"><svg "
        )),
        "{template}"
    );
    assert_eq!(html.matches(&edit).count(), PER_PAGE as usize + 1);
    assert!(
        template.contains("<td data-dt-field=\"name\"></td><td class=\"antilia-crud-actions\"><a "),
        "the actions follow the name: {template}"
    );
    let header = |class: &str| html.find(&format!("<th class=\"{class}")).expect(class);
    assert!(
        header("antilia-crud-actions") < header("number"),
        "and so does their header"
    );
    let new = link_of(&tester, "products", NEW_ACTION, None).replace('&', "&amp;");
    tester.assert_contains(&format!(
        "data-dt-action=\"{NEW_ACTION}\" title=\"New record\" aria-label=\"New record\" href=\"{new}\">\
         <i class=\"fa-solid fa-star\" aria-hidden=\"true\"></i></a>"
    ));
    assert_eq!(html.matches(&format!("data-dt-action=\"{NEW_ACTION}\"")).count(), 1);

    act(&mut tester, EDIT_ACTION, "2").await;
    assert!(is_open(&tester, "products:edit"));
}

#[tokio::test]
async fn a_panel_of_json_rows_writes_its_row_template_answers_the_rows_and_edits_a_row() {
    let store = store();
    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.start::<JsonShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html();
    let template = &html[html
        .find("<template class=\"ant-data-table-row-template\"")
        .expect("the row template")..];
    let template = &template[..template.find("</template>").expect("the template ends")];
    assert!(template.contains("data-dt-item-count=\"24\""), "{template}");
    assert!(template.contains("data-dt-field=\"name\""), "{template}");
    assert!(
        template.contains(&format!("data-dt-action=\"{EDIT_ACTION}\"")),
        "{template}"
    );
    assert_eq!(keys(&tester), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    tester.assert_contains("data-dt-field=\"name\">Product 01</td>");

    const ROWS: &str = "data-dt-rows=\"";
    let start = html.find(ROWS).expect("the URL of the rows") + ROWS.len();
    let url = html[start..start + html[start..].find('"').expect("the URL ends")].replace("&amp;", "&");
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let at = html.find(META).expect("the page's state") + META.len();
    let state = html[at..at + html[at..].find('"').expect("the state ends")].to_owned();
    let answer: serde_json::Value = tester
        .fetch_url(format!("{url}&s={state}&first=10&count=10"))
        .await
        .json();
    assert_eq!(answer["itemCount"], json!(24));
    assert_eq!(answer["currentPage"], json!(1));
    let keys: Vec<&str> = answer["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["key"].as_str().expect("a key"))
        .collect();
    assert_eq!(keys, ["11", "12", "14", "15", "16", "17", "18", "19", "20", "21"]);
    assert_eq!(
        answer["rows"][0]["data"],
        json!({ "id": 11, "name": "Product 11", "price": 8 })
    );

    act(&mut tester, EDIT_ACTION, "2").await;
    assert!(is_open(&tester, "products:edit"));
}

#[tokio::test]
async fn the_rows_added_to_an_infinite_panel_have_its_actions() {
    let (mut tester, _store) = shop().await;
    tester.start::<InfiniteShopPage>(()).await;
    let shown = keys(&tester);
    let (count, last) = (shown.len().to_string(), shown[shown.len() - 1].to_string());
    let more = [("action", "_antilia-more"), ("shown", &*count), ("last", &*last)];
    tester.fire_with("products:table", ACTION_EVENT, &more).await;
    tester.assert_status(StatusCode::OK);
    let updates = &tester.ajax_answer().expect("an answer").updates;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].id, "bails-products:table:rows");
    let rows = updates[0].html.matches("<tr id=").count();
    assert!(rows > 0);
    for action in [EDIT_ACTION, DELETE_ACTION] {
        let written = format!("data-dt-action=\"{action}\"");
        assert_eq!(updates[0].html.matches(&written).count(), rows, "{action}");
    }
}

#[tokio::test]
async fn edit_saves_the_record_at_the_version_it_read() {
    let (mut tester, store) = shop().await;
    act(&mut tester, EDIT_ACTION, "2").await;

    tester
        .form("products:edit:form")
        .fill("fields:name", "Renamed")
        .submit_with("save")
        .await;

    assert!(!is_open(&tester, "products:edit"));
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "“Renamed” was saved.".to_owned())]
    );
    assert!(reloads(&tester));
    let saved = stored(&store, 2).unwrap();
    assert_eq!((saved.record.name.as_str(), saved.version), ("Renamed", 2));
    assert_eq!(saved.record.price, product(2).price);
    tester.assert_text("changes", "saved 2 Renamed");
}

#[tokio::test]
async fn cancel_closes_the_dialog_without_saving() {
    let (mut tester, store) = shop().await;
    act(&mut tester, EDIT_ACTION, "3").await;

    tester.click("products:edit:form:cancel").await;

    assert!(!is_open(&tester, "products:edit"));
    assert_eq!(stored(&store, 3).unwrap().version, 1);
}

#[tokio::test]
async fn delete_asks_first_and_deletes_the_record() {
    let (mut tester, store) = shop().await;
    act(&mut tester, DELETE_ACTION, "3").await;

    assert!(is_open(&tester, "products:delete"));
    tester.assert_text(
        "products:delete:confirm:question",
        "Delete “Product 03”? This cannot be undone.",
    );
    assert!(stored(&store, 3).is_some());

    tester.form("products:delete:confirm").submit_with("yes").await;

    assert!(!is_open(&tester, "products:delete"));
    assert_eq!(
        notified(&tester),
        [("success".to_owned(), "“Product 03” was deleted.".to_owned())]
    );
    assert!(reloads(&tester));
    assert!(stored(&store, 3).is_none());
    assert_eq!(keys(&tester)[..3], [1, 2, 4]);
    tester.assert_text("changes", "deleted 3");
}

#[tokio::test]
async fn a_record_changed_since_it_was_opened_is_not_overwritten() {
    let (mut tester, store) = shop().await;
    act(&mut tester, EDIT_ACTION, "4").await;

    let mut other = shop_of(&store).await;
    act(&mut other, EDIT_ACTION, "4").await;
    other
        .form("products:edit:form")
        .fill("fields:name", "Theirs")
        .submit_with("save")
        .await;
    assert_eq!(stored(&store, 4).unwrap().version, 2);

    tester
        .form("products:edit:form")
        .fill("fields:name", "Mine")
        .submit_with("save")
        .await;

    assert!(is_open(&tester, "products:edit"), "the dialog stays open");
    tester.assert_feedback(
        "products:edit:form:messages",
        &[
            "Someone else changed this record since you opened it, so it was not saved. Close it and open it again to \
           see their changes.",
        ],
    );
    assert_eq!(stored(&store, 4).unwrap().record.name, "Theirs");

    act(&mut tester, DELETE_ACTION, "5").await;
    act(&mut other, EDIT_ACTION, "5").await;
    other.form("products:edit:form").submit_with("save").await;
    tester.form("products:delete:confirm").submit_with("yes").await;
    assert_eq!(
        notified(&tester),
        [(
            "warning".to_owned(),
            "Someone else changed this record since you asked to delete it, so it was not deleted.".to_owned()
        )]
    );
    assert!(stored(&store, 5).is_some());
    tester.assert_text("changes", "");
}

#[tokio::test]
async fn keys_not_of_the_rows_shown_get_the_same_answer() {
    let (mut tester, store) = shop().await;
    let mut other = shop_of(&store).await;
    act(&mut other, DELETE_ACTION, "6").await;
    other.form("products:delete:confirm").submit_with("yes").await;

    // A made-up key, a record the user may not see, a row of another page, a row deleted since and no number.
    for key in ["999", "13", "12", "6", "x", ""] {
        for action in [EDIT_ACTION, DELETE_ACTION] {
            act(&mut tester, action, key).await;
            assert_eq!(
                notified(&tester),
                [("warning".to_owned(), GONE.to_owned())],
                "{action} {key:?}"
            );
            assert!(reloads(&tester), "{action} {key:?}");
            assert!(!is_open(&tester, "products:edit"), "{action} {key:?}");
            assert!(!is_open(&tester, "products:delete"), "{action} {key:?}");
        }
    }
    assert_eq!(stored(&store, 13).unwrap().version, 1);
}

#[tokio::test]
async fn a_record_deleted_while_it_is_edited_closes_the_dialog() {
    let (mut tester, store) = shop().await;
    act(&mut tester, EDIT_ACTION, "7").await;
    let mut other = shop_of(&store).await;
    act(&mut other, DELETE_ACTION, "7").await;
    other.form("products:delete:confirm").submit_with("yes").await;

    tester
        .form("products:edit:form")
        .fill("fields:name", "Mine")
        .submit_with("save")
        .await;

    assert!(!is_open(&tester, "products:edit"));
    assert_eq!(notified(&tester), [("warning".to_owned(), GONE.to_owned())]);
    assert!(stored(&store, 7).is_none());
}

#[tokio::test]
async fn the_page_hears_the_search_of_the_toolbar_and_of_the_navigation() {
    for (grid, search) in [
        (false, "products:toolbar:search"),
        (true, "products:table:crud_search:search"),
    ] {
        for javascript in [true, false] {
            let mut tester = Tester::new(app()).with_extension(store());
            if grid {
                tester.start::<GridShopPage>(()).await;
            } else {
                tester.start::<ShopPage>(()).await;
            }
            tester.set_javascript(javascript);
            tester.form(search).fill("text", " 2 ").submit_with("find").await;
            tester
                .assert_status(StatusCode::OK)
                .assert_text("changes", "searched 2");
            assert_eq!(keys(&tester), [2, 12, 20, 21, 22, 23, 24, 25]);
            if javascript {
                tester.assert_updated("changes");
            }
        }
    }
}

#[tokio::test]
async fn the_panels_own_actions_come_after_the_applications_when_it_says_so() {
    let mut tester = Tester::new(app()).with_extension(store());
    tester.start::<OwnLastShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let place = |what: &str| {
        let html = tester.html();
        html.find(what).unwrap_or_else(|| panic!("no {what} in {html}"))
    };
    let action = |name: &str| place(&format!("data-dt-action=\"{name}\""));
    assert!(action("print") < place("ant-data-table-column-chooser"));
    assert!(place("ant-data-table-column-chooser") < action(NEW_ACTION));
    assert!(action("copy") < action(EDIT_ACTION));
    assert!(action(EDIT_ACTION) < action(DELETE_ACTION));

    tester
        .fire_with("products:table", ACTION_EVENT, &[("action", NEW_ACTION), ("key", "")])
        .await;
    assert!(is_open(&tester, "products:edit"));
}

// Without JavaScript.

#[tokio::test]
async fn without_javascript_the_table_searches_sorts_and_pages() {
    let (mut tester, _store) = shop().await;
    tester.set_javascript(false);

    tester
        .form("products:toolbar:search")
        .fill("text", "2")
        .submit_with("find")
        .await;
    assert_eq!(keys(&tester), [2, 12, 20, 21, 22, 23, 24, 25]);

    tester
        .form("products:toolbar:search")
        .fill("text", "")
        .submit_with("find")
        .await;
    for _ in 0..2 {
        tester
            .get(&link_of(&tester, "products", "_bails-sort:name", None))
            .await;
        tester.assert_status(StatusCode::OK);
    }
    assert_eq!(keys(&tester), [25, 24, 23, 22, 21, 20, 19, 18, 17, 16]);
    tester.get(&link_of(&tester, "products", "_bails-next", None)).await;
    assert_eq!(keys(&tester), [15, 14, 12, 11, 10, 9, 8, 7, 6, 5]);
}

#[tokio::test]
async fn without_javascript_the_links_of_the_rows_edit_and_delete() {
    let (mut tester, store) = shop().await;
    tester.set_javascript(false);

    tester.get(&link(&tester, "products", EDIT_ACTION, "2")).await;
    tester.assert_status(StatusCode::OK);
    assert!(is_open(&tester, "products:edit"));
    tester.assert_value("products:edit:form:fields:name", "Product 02");

    tester
        .form("products:edit:form")
        .fill("fields:name", "")
        .submit_with("save")
        .await;
    assert!(is_open(&tester, "products:edit"));
    tester.assert_feedback("products:edit:form:messages", &["name is required."]);

    tester
        .form("products:edit:form")
        .fill("fields:name", "Renamed")
        .submit_with("save")
        .await;
    assert!(!is_open(&tester, "products:edit"));
    tester.assert_feedback("products:messages", &["“Renamed” was saved."]);
    assert_eq!(stored(&store, 2).unwrap().record.name, "Renamed");
    assert!(notified(&tester).is_empty(), "notifications need the client");

    tester.get(&link(&tester, "products", DELETE_ACTION, "3")).await;
    assert!(is_open(&tester, "products:delete"));
    tester.form("products:delete:confirm").submit_with("yes").await;
    tester.assert_feedback("products:messages", &["“Product 03” was deleted."]);
    assert!(stored(&store, 3).is_none());
    assert_eq!(keys(&tester)[..3], [1, 2, 4]);

    tester.click("products:toolbar:new").await;
    tester
        .form("products:edit:form")
        .fill("fields:name", "Garden hose")
        .fill("fields:price", "25")
        .submit_with("save")
        .await;
    tester.assert_feedback("products:messages", &["“Garden hose” was added."]);
    assert!(stored(&store, 26).is_some());
    tester.assert_text("changes", "saved 2 Renamed; deleted 3; added 26 Garden hose");
}

#[tokio::test]
async fn without_javascript_a_record_changed_since_it_was_opened_is_not_overwritten() {
    let (mut tester, store) = shop().await;
    tester.set_javascript(false);
    tester.get(&link(&tester, "products", EDIT_ACTION, "4")).await;
    let mut other = shop_of(&store).await;
    act(&mut other, EDIT_ACTION, "4").await;
    other
        .form("products:edit:form")
        .fill("fields:name", "Theirs")
        .submit_with("save")
        .await;

    tester
        .form("products:edit:form")
        .fill("fields:name", "Mine")
        .submit_with("save")
        .await;

    tester.assert_status(StatusCode::OK);
    assert!(is_open(&tester, "products:edit"), "the dialog stays open");
    tester.assert_feedback(
        "products:edit:form:messages",
        &[
            "Someone else changed this record since you opened it, so it was not saved. Close it and open it again to \
           see their changes.",
        ],
    );
    assert_eq!(stored(&store, 4).unwrap().record.name, "Theirs");
}

#[tokio::test]
async fn without_javascript_the_link_of_a_row_deleted_since_gets_the_same_answer() {
    let (mut tester, store) = shop().await;
    tester.set_javascript(false);
    let edit = link(&tester, "products", EDIT_ACTION, "6");
    let delete = link(&tester, "products", DELETE_ACTION, "6");
    let mut other = shop_of(&store).await;
    act(&mut other, DELETE_ACTION, "6").await;
    other.form("products:delete:confirm").submit_with("yes").await;

    for link in [edit, delete] {
        tester.get(&link).await;
        tester.assert_status(StatusCode::OK);
        assert!(!is_open(&tester, "products:edit"));
        assert!(!is_open(&tester, "products:delete"));
        tester.assert_feedback("products:messages", &[GONE]);
    }
}

#[tokio::test]
async fn without_javascript_a_link_to_a_key_the_panel_did_not_write_is_refused() {
    let (mut tester, store) = shop().await;
    tester.set_javascript(false);
    let edit = link(&tester, "products", EDIT_ACTION, "1");

    for key in ["999", "13", "11"] {
        let forged = edit.replace(&link_event(EDIT_ACTION, Some("1")), &link_event(EDIT_ACTION, Some(key)));
        tester.get(&forged).await;
        tester.assert_status(StatusCode::FORBIDDEN);
    }
    assert_eq!(stored(&store, 13).unwrap().version, 1);
}

#[tokio::test]
async fn without_javascript_a_key_added_to_a_row_s_link_targets_no_other_row() {
    let (mut tester, store) = shop().await;
    tester.set_javascript(false);

    tester
        .get(&format!("{}&key=3", link(&tester, "products", EDIT_ACTION, "2")))
        .await;
    tester.assert_status(StatusCode::OK);
    tester.assert_value("products:edit:form:fields:name", "Product 02");
    tester
        .form("products:edit:form")
        .fill("fields:name", "Renamed")
        .submit_with("save")
        .await;
    assert_eq!(stored(&store, 2).unwrap().record.name, "Renamed");
    assert_eq!(stored(&store, 3).unwrap().version, 1, "the panel reads no `key`");

    tester
        .get(&format!("{}&key=2", link(&tester, "products", DELETE_ACTION, "3")))
        .await;
    tester.assert_text(
        "products:delete:confirm:question",
        "Delete “Product 03”? This cannot be undone.",
    );
    tester.form("products:delete:confirm").submit_with("yes").await;
    assert!(stored(&store, 3).is_none());
    assert!(stored(&store, 2).is_some(), "the row of the link's event, not of `key`");
}

// In a form.

#[tokio::test]
async fn a_form_around_the_panel_leaves_its_forms_alone() {
    for javascript in [true, false] {
        let store = store();
        let mut tester = Tester::new(app()).with_extension(store.clone());
        tester.set_javascript(javascript);
        tester.start::<ShopInFormPage>(()).await;
        tester.get(&link(&tester, "page:products", EDIT_ACTION, "2")).await;
        assert!(is_open(&tester, "page:products:edit"));

        // The browser sends the dialog's field with the form around it; the panel's form takes no part.
        tester
            .form("page")
            .fill("note", "Gift wrap")
            .fill("products:edit:form:fields:name", "")
            .submit_with("send")
            .await;

        tester.assert_text("sent", "Gift wrap");
        assert!(is_open(&tester, "page:products:edit"), "the dialog is left alone");
        tester.assert_value("page:products:edit:form:fields:name", "Product 02");

        tester
            .form("page:products:edit:form")
            .fill("fields:name", "")
            .submit_with("save")
            .await;
        tester.assert_feedback("page:products:edit:form:messages", &["name is required."]);
        tester
            .form("page:products:edit:form")
            .fill("fields:name", "Wrapped")
            .submit_with("save")
            .await;
        assert!(!is_open(&tester, "page:products:edit"));
        assert_eq!(stored(&store, 2).unwrap().record.name, "Wrapped");
        tester.reload().await;
        tester.assert_value("page:note", "Gift wrap");
    }
}

// Mistakes of the application.

#[tokio::test]
async fn a_page_that_loads_other_pages_than_the_panel_shows_is_an_error() {
    let mut tester = Tester::new(app()).with_extension(store());

    tester.start::<MismatchedPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(tester.html().contains("CrudState::rows"), "{}", tester.html());
}

#[tokio::test]
async fn in_the_navigation_the_search_filters_new_opens_the_dialog_and_the_rows_a_page_are_chosen() {
    let store = store();
    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.start::<GridShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    assert!(
        !tester.html().contains("antilia-crud-toolbar"),
        "no toolbar above the table"
    );
    tester
        .assert_contains("-rows\"><div bails:id=\"prefix\" class=\"antilia-crud-prefix\"")
        .assert_contains("data-dt-action=\"antilia-crud-new\" title=\"New record\" aria-label=\"New record\"");

    tester
        .form("products:table:crud_search:search")
        .fill("text", " 2 ")
        .submit_with("find")
        .await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(keys(&tester), [2, 12, 20, 21, 22, 23, 24, 25]);
    tester.reload().await;
    tester.assert_value("products:table:crud_search:search:text", "2");

    tester
        .fire_with("products:table", ACTION_EVENT, &[("action", NEW_ACTION)])
        .await;
    tester.assert_status(StatusCode::OK);
    assert!(is_open(&tester, "products:edit"));
    tester.assert_text("products:edit:title", "New record");

    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.start::<GridShopPage>(()).await;
    tester
        .fire_with(
            "products:table",
            ACTION_EVENT,
            &[("action", ROWS_PER_PAGE_ACTION), ("value", "20")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(keys(&tester).len(), 20);
}

#[tokio::test]
async fn a_floating_panel_edits_and_deletes_in_place_of_the_dialogs() {
    let (mut tester, _store) = shop().await;
    tester.get("/floating").await;
    let open = |tester: &Tester, path: &str| {
        let html = tester.element(path).expect("the panel's part").html().to_owned();
        html.contains("antilia-floating-overlay-window")
    };
    assert!(
        tester
            .element("products")
            .expect("the panel")
            .attribute("class")
            .unwrap()
            .contains("antilia-crud-floating")
    );
    assert!(!open(&tester, "products:edit"));

    tester.click("products:toolbar:new").await;
    assert!(open(&tester, "products:edit"));
    tester
        .assert_contains("antilia-floating-overlay-page")
        .assert_contains(">New record</span>")
        .assert_not_contains("modal-dialog-header");
    tester.click("products:edit:form:cancel").await;
    assert!(!open(&tester, "products:edit"));

    tester.click("products:toolbar:new").await;
    let modified = |tester: &Tester| {
        let form = tester.element("products:edit:form").expect("the form");
        form.attribute("data-modified").map(str::to_owned)
    };
    assert_eq!(modified(&tester), None);
    tester
        .form("products:edit:form")
        .fill("fields:name", "Garden hose")
        .fill("fields:price", "0")
        .submit_with("save")
        .await;
    assert!(open(&tester, "products:edit"), "refused input keeps it open");
    assert_eq!(modified(&tester).as_deref(), Some("true"), "Escape keeps it open too");
    tester.fire("products:edit", "close").await;
    assert!(!open(&tester, "products:edit"));
}

#[tokio::test]
async fn a_panel_permitted_only_to_edit_shows_no_new_nor_delete_and_refuses_them() {
    let store = store();
    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.start::<EditorShopPage>(()).await;
    tester.assert_status(StatusCode::OK);
    assert!(tester.element("products:toolbar:new").is_none(), "no «New»");
    tester.assert_contains(&format!("data-dt-action=\"{EDIT_ACTION}\""));
    tester.assert_not_contains(&format!("data-dt-action=\"{DELETE_ACTION}\""));

    act(&mut tester, DELETE_ACTION, "3").await;
    assert_eq!(tester.status(), StatusCode::FORBIDDEN);
    assert!(stored(&store, 3).is_some());

    let mut tester = Tester::new(app()).with_extension(store.clone());
    tester.start::<EditorShopPage>(()).await;
    act(&mut tester, EDIT_ACTION, "3").await;
    assert!(is_open(&tester, "products:edit"));
    tester
        .form("products:edit:form")
        .fill("fields:name", "Renamed")
        .submit_with("save")
        .await;
    assert_eq!(stored(&store, 3).expect("still there").record.name, "Renamed");
}
