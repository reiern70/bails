//! What an Ajax event on a table, a CRUD panel or a tree grid loads before its handler runs (#1678): a sort, a search,
//! another page and the columns read the rows once, for the answer, and the handlers that read the rows still get them.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState, EDIT_ACTION};
use antilia_widgets::table::{
    ACTION_EVENT, AntiliaTable, Column, MOVE_COLUMN_ACTION, RESIZE_COLUMNS_ACTION, ROWS_PER_PAGE_ACTION, Reading,
    Resizing, SHOW_COLUMNS_ACTION, Selection, TableData, TableState, link_event,
};
use antilia_widgets::tree_grid::{SORT_EVENT, TOGGLE_EVENT, needs_nodes};
use antilia_widgets::{TreeGrid, TreeGridState, TreeProvider, WidgetTextsExt, fields};
use bails::data::{Criterion, DataProvider, Filters, Identifiable, InRequest, MemoryCrud, Query, SortOrder};
use bails::load::{Load, Loader};
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, ComponentPath, Container, DataPage, EventContext, Handle, InState, Keyed, Label,
    Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const OPENED: Handle = Handle::new();

#[derive(Clone, Serialize)]
struct Order {
    id: u64,
}

impl Keyed for Order {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Item {
    id: u64,
    name: String,
}

impl Identifiable for Item {
    type Id = u64;

    fn id(&self) -> Option<u64> {
        (self.id != 0).then_some(self.id)
    }
}

#[derive(Clone, Serialize)]
struct Taxon {
    name: &'static str,
}

/// How often a test's page counted its orders, read them, asked the filter of its items, and read its taxa.
#[derive(Clone, Default)]
struct Loads {
    counts: Arc<AtomicU64>,
    reads: Arc<AtomicU64>,
    kept: Arc<AtomicU64>,
    taxa: Arc<AtomicU64>,
}

impl Loads {
    fn of<'r>(cx: &PageContext<'r>) -> &'r Self {
        cx.extension::<Self>().expect("the tester adds it")
    }

    /// The counts and reads of the orders since the last time.
    fn orders(&self) -> (u64, u64) {
        (
            self.counts.swap(0, Ordering::Relaxed),
            self.reads.swap(0, Ordering::Relaxed),
        )
    }

    /// How often the items were counted or read since the last time: each asks the filter of every item.
    fn items(&self) -> u64 {
        self.kept.swap(0, Ordering::Relaxed) / ITEMS_HELD
    }

    fn taxa(&self) -> u64 {
        self.taxa.swap(0, Ordering::Relaxed)
    }
}

/// Thirty orders, those whose number holds the filter's text.
struct Orders;

impl Orders {
    fn kept(filter: &str) -> Vec<Order> {
        (1..=30)
            .filter(|id: &u64| id.to_string().contains(filter))
            .map(|id| Order { id })
            .collect()
    }
}

impl DataProvider for Orders {
    type Row = Order;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        Loads::of(cx).counts.fetch_add(1, Ordering::Relaxed);
        Ok(Self::kept(filter).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Order>> {
        Loads::of(cx).reads.fetch_add(1, Ordering::Relaxed);
        let mut rows = Self::kept(query.filter);
        if query.sort.is_some_and(|sort| sort.order == SortOrder::Descending) {
            rows.reverse();
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u64, _cx: &PageContext<'_>) -> Result<Option<Order>> {
        Ok(Some(Order { id: *id }))
    }
}

const ITEMS: InRequest<MemoryCrud<Item, Filters>> = InRequest::new();
const ITEMS_HELD: u64 = 5;
const PER_PAGE: u64 = 2;

fn items(loads: &Loads) -> MemoryCrud<Item, Filters> {
    let kept = Arc::clone(&loads.kept);
    MemoryCrud::builder(|item: &mut Item, id| item.id = id)
        .filter(move |item: &Item, filters: &Filters| {
            kept.fetch_add(1, Ordering::Relaxed);
            filters.criteria().all(|(key, criterion)| match criterion {
                Criterion::Contains(text) if key == "name" => item.name.contains(text.as_str()),
                _ => true,
            })
        })
        .sort("name", |a, b| a.name.cmp(&b.name))
        .records(["Anvil", "Bucket", "Chisel", "Doormat", "Easel"].map(|name| Item {
            id: 0,
            name: name.to_owned(),
        }))
        .build()
}

struct Taxa;

impl TreeProvider<View> for Taxa {
    type Node = Taxon;

    fn roots(&self, page: &View) -> Result<Vec<Taxon>> {
        Ok(page.data().taxa.clone())
    }

    fn children(&self, _page: &View, _node: &Taxon) -> Result<Vec<Taxon>> {
        Ok(vec![Taxon { name: "Rose" }])
    }

    fn has_children(&self, _page: &View, node: &Taxon) -> bool {
        node.name == "Plants"
    }

    fn key(&self, node: &Taxon) -> String {
        node.name.to_lowercase()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    orders: TableState<String>,
    items: CrudState<Item, Filters>,
    taxa: TreeGridState,
    opened: String,
}

#[derive(Default)]
struct Data {
    orders: TableData<Order>,
    items: TableData<Item>,
    taxa: Vec<Taxon>,
}

type View = Loaded<Shown, Data>;

#[template("templates/event_loads.html")]
struct LoadsView;

struct LoadsPage;

fn reading() -> Reading {
    Reading::new().per_page(10)
}

impl DataPage for LoadsPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        assert!(cx.event().is_none(), "only `load_for_event` is told of the event");
        Loads::of(cx).taxa.fetch_add(1, Ordering::Relaxed);
        Ok(Data {
            orders: reading().load(&Orders, &shown.orders, cx).await?,
            items: shown.items.rows(&ITEMS, PER_PAGE, cx).await?,
            taxa: vec![Taxon { name: "Plants" }, Taxon { name: "Animals" }],
        })
    }

    async fn load_for_event(shown: &Shown, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Data>> {
        let orders = reading()
            .load_for_event(&Orders, &shown.orders, "orders", target, cx)
            .await?;
        if let Some(orders) = orders {
            return Ok(Some(Data {
                orders,
                ..Data::default()
            }));
        }
        let items = shown
            .items
            .rows_for_event(&ITEMS, PER_PAGE, "items", target, cx)
            .await?;
        if let Some(items) = items {
            return Ok(Some(Data {
                items,
                ..Data::default()
            }));
        }
        Ok((!needs_nodes("taxa", target, cx)).then(Data::default))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(LoadsView {
            orders: orders(),
            items: Crud::new(ITEMS, InState(lens!(Shown => items)), |page: &View| &page.data().items)
                .rows_per_page(PER_PAGE)
                .filter(ColumnFilter::text("name", "name"))
                .with_children(loads_view::Items {
                    columns: Columns::new(loads_view::items::Columns {
                        name: Column::new(fields!(Item: name)).sortable("name"),
                    }),
                    form: Container::new(loads_view::items::Form {
                        name: TextField::new(lens!(Item => name)).required(),
                    }),
                }),
            taxa: TreeGrid::new(InState(lens!(Shown => taxa)), Taxa)
                .columns(loads_view::Taxa {
                    name: Column::new(fields!(Taxon: name)).sortable("name"),
                })
                .sorted(|a: &Taxon, b: &Taxon, _key: &str| a.name.cmp(b.name)),
            opened: Label::new(InState(lens!(Shown => opened))).handle(OPENED),
        })
    }
}

fn orders() -> AntiliaTable<View, Order, String, loads_view::Orders<Column<Order>, Column<Order>>> {
    AntiliaTable::new(InState(lens!(Shown => orders)), |page: &View| &page.data().orders)
        .columns(loads_view::Orders {
            number: Column::new(fields!(Order: id)).sortable("number").hideable().movable(),
            open: Column::new(fields!(Order: id)).hideable().movable(),
        })
        .selection(Selection::Many)
        .search(20)
        .column_chooser()
        .movable_columns()
        .resizable_columns(Some(Resizing::Fit))
        .rows_per_page([10, 20])
        .action("open", |page: &mut View, order: &Order, cx: &mut EventContext<'_>| {
            page.opened = format!("{} of {}", order.id, page.data().orders.rows().len());
            cx.add(&OPENED);
        })
}

fn texts() -> Texts {
    Texts::builder()
        .add("en", "number = Number\nopen = Open\nname = Name\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .default_language("en")
        .build()
        .unwrap()
}

async fn started() -> (Tester, Loads) {
    let loads = Loads::default();
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<LoadsPage>("/loads")
        .texts(texts())
        .build();
    let mut tester = Tester::new(app)
        .with_extension(items(&loads))
        .with_extension(loads.clone());
    tester.start::<LoadsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!((loads.orders(), loads.items(), loads.taxa()), ((1, 1), 2, 1));
    (tester, loads)
}

async fn act<'t>(tester: &'t mut Tester, path: &str, action: &str, fields: &[(&str, &str)]) -> &'t Tester {
    let mut sent = vec![("action", action)];
    sent.extend_from_slice(fields);
    tester.fire_with(path, ACTION_EVENT, &sent).await;
    tester.assert_status(StatusCode::OK)
}

#[tokio::test]
async fn a_table_reads_its_rows_once_for_its_own_events() {
    let (mut tester, loads) = started().await;

    act(&mut tester, "orders", "_bails-sort:number", &[]).await;
    act(&mut tester, "orders", "_bails-sort:number", &[])
        .await
        .assert_contains("data-key=\"30\"");
    assert_eq!(loads.orders(), (2, 2), "two sorts");

    act(&mut tester, "orders", "_bails-next", &[])
        .await
        .assert_contains("data-key=\"20\"")
        .assert_not_contains("data-key=\"30\"");
    assert_eq!(loads.orders(), (2, 1), "the next page counts the rows first");
    act(&mut tester, "orders", "_bails-last", &[])
        .await
        .assert_contains("data-key=\"1\"");
    assert_eq!(loads.orders(), (2, 1));
    act(&mut tester, "orders", "_antilia-page:1", &[])
        .await
        .assert_contains("data-key=\"20\"");
    assert_eq!(loads.orders(), (2, 1));
    act(&mut tester, "orders", ROWS_PER_PAGE_ACTION, &[("value", "20")])
        .await
        .assert_contains("data-key=\"30\"")
        .assert_contains("data-key=\"11\"");
    assert_eq!(loads.orders(), (2, 1), "the first row shown stays");

    for (action, value) in [
        (SHOW_COLUMNS_ACTION, "number,open"),
        (MOVE_COLUMN_ACTION, "1,0"),
        (RESIZE_COLUMNS_ACTION, "number:90"),
    ] {
        act(&mut tester, "orders", action, &[("value", value)]).await;
        let (counts, reads) = loads.orders();
        assert!(counts <= 1 && reads <= 1, "{action}: {counts}, {reads}");
    }
}

#[tokio::test]
async fn a_table_s_search_reads_its_rows_once() {
    let (mut tester, loads) = started().await;
    tester.form("orders:search:search").fill("text", "3").submit().await;
    tester
        .assert_contains("data-key=\"23\"")
        .assert_not_contains("data-key=\"20\"");
    assert_eq!(loads.orders(), (1, 1));
}

#[tokio::test]
async fn the_handlers_that_read_the_rows_get_them() {
    let (mut tester, loads) = started().await;

    act(&mut tester, "orders", "open", &[("key", "7")])
        .await
        .assert_text("opened", "7 of 10");
    assert_eq!(loads.orders(), (2, 2));

    act(&mut tester, "orders", "_antilia-select", &[("key", "7")])
        .await
        .assert_contains("aria-selected=\"true\"");
    assert_eq!(loads.orders(), (2, 2));
}

#[tokio::test]
async fn a_table_s_links_read_its_rows_once() {
    let (mut tester, loads) = started().await;
    tester.set_javascript(false).reload().await;
    loads.orders();
    let event = format!("e=orders.{}~", link_event("_bails-sort:number", None));
    let html = tester.html().replace("&amp;", "&");
    let link = html
        .split('"')
        .find(|url| url.contains(&event))
        .expect("a header's link");
    tester.set_follow_redirects(false).get(link).await;
    assert_eq!(loads.orders(), (1, 1), "after the handler alone");
}

#[tokio::test]
async fn an_event_the_table_refuses_is_still_refused() {
    for (action, status) in [
        ("_bails-sort:secret", StatusCode::NOT_FOUND),
        ("_antilia-page:x", StatusCode::BAD_REQUEST),
        ("_antilia-none", StatusCode::NOT_FOUND),
    ] {
        let (mut tester, _) = started().await;
        tester.fire_with("orders", ACTION_EVENT, &[("action", action)]).await;
        tester.assert_status(status);
    }
}

#[tokio::test]
async fn a_crud_panel_reads_its_rows_once_for_its_table_s_events_and_its_searches() {
    let (mut tester, loads) = started().await;

    act(&mut tester, "items:table", "_bails-sort:name", &[]).await;
    act(&mut tester, "items:table", "_bails-sort:name", &[])
        .await
        .assert_contains("Easel");
    assert_eq!(loads.items(), 4, "two sorts, each a count and a read");
    act(&mut tester, "items:table", "_bails-next", &[])
        .await
        .assert_contains("Chisel");
    assert_eq!(loads.items(), 3, "the next page counts the rows first");

    tester
        .form("items:filters:form")
        .fill("fields:name:value", "Buck")
        .submit()
        .await
        .assert_status(StatusCode::OK)
        .assert_contains("Bucket")
        .assert_not_contains("Chisel");
    assert_eq!(loads.items(), 2, "a filter");

    tester
        .form("items:toolbar:search")
        .submit()
        .await
        .assert_status(StatusCode::OK);
    assert_eq!(loads.items(), 2, "a search");

    act(&mut tester, "items:table", EDIT_ACTION, &[("key", "2")])
        .await
        .assert_visible("items:edit:form");
    assert!(loads.items() >= 4, "a row's action finds it among the rows");
}

#[template("templates/event_loads_endless.html")]
struct EndlessView;

/// A page whose panel shows its rows as an infinite [`Reading`] of the page's own gives them.
struct EndlessPage;

fn endless() -> Reading {
    Reading::new().per_page(PER_PAGE).infinite()
}

impl DataPage for EndlessPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            items: endless().load(&ITEMS, shown.items.table(), cx).await?,
            ..Data::default()
        })
    }

    async fn load_for_event(shown: &Shown, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Data>> {
        let items = shown
            .items
            .rows_for_event_with(&ITEMS, &endless(), "items", target, cx)
            .await?;
        Ok(items.map(|items| Data {
            items,
            ..Data::default()
        }))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(EndlessView {
            items: Crud::new(ITEMS, InState(lens!(Shown => items)), |page: &View| &page.data().items)
                .rows_per_page(PER_PAGE)
                .filter(ColumnFilter::text("name", "name"))
                .with_children(endless_view::Items {
                    columns: Columns::new(endless_view::items::Columns {
                        name: Column::new(fields!(Item: name)).sortable("name"),
                    }),
                    form: Container::new(endless_view::items::Form {
                        name: TextField::new(lens!(Item => name)).required(),
                    }),
                }),
        })
    }
}

#[tokio::test]
async fn a_crud_panel_with_a_reading_of_the_page_s_reads_its_rows_once_for_its_searches() {
    let (_, loads) = started().await;
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<EndlessPage>("/endless")
        .texts(texts())
        .build();
    let mut tester = Tester::new(app)
        .with_extension(items(&loads))
        .with_extension(loads.clone());
    tester.start::<EndlessPage>(()).await;
    tester.assert_status(StatusCode::OK).assert_contains("Bucket");
    let once = loads.items();
    assert!(once > 0);

    act(&mut tester, "items:table", "_bails-sort:name", &[]).await;
    assert_eq!(loads.items(), once, "a sort");

    tester
        .form("items:toolbar:search")
        .submit()
        .await
        .assert_status(StatusCode::OK);
    assert_eq!(loads.items(), once, "a search of the toolbar");

    tester
        .form("items:filters:form")
        .fill("fields:name:value", "Easel")
        .submit()
        .await
        .assert_status(StatusCode::OK)
        .assert_contains("Easel")
        .assert_not_contains("Bucket");
    assert_eq!(loads.items(), once, "a filter");

    act(&mut tester, "items:table", EDIT_ACTION, &[("key", "5")])
        .await
        .assert_visible("items:edit:form");
    assert!(loads.items() > once, "a row's action finds it among the rows");
}

#[tokio::test]
async fn a_tree_grid_reads_its_nodes_once_for_a_sort_and_its_widths() {
    let (mut tester, loads) = started().await;
    tester
        .fire_with("taxa", SORT_EVENT, &[("key", "name")])
        .await
        .assert_status(StatusCode::OK)
        .assert_updated("taxa")
        .assert_contains("Plants");
    assert_eq!(loads.taxa(), 1, "a sort");
    act(&mut tester, "taxa", RESIZE_COLUMNS_ACTION, &[("value", "name:90")]).await;
    assert!(loads.taxa() <= 1, "the widths");
    tester
        .fire_with("taxa", TOGGLE_EVENT, &[("key", "plants")])
        .await
        .assert_contains("Rose");
    assert_eq!(loads.taxa(), 2, "a toggle finds its node");
}

/// The double of an order's number, loaded by the cell that shows it.
#[derive(Clone)]
struct Double(u64);

impl Loader<View> for Double {
    type Key = u64;
    type Value = u64;

    fn key(&self, _page: &View) -> u64 {
        self.0
    }

    async fn load(&self, id: &u64, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(id * 2)
    }
}

fn double(id: u64) -> impl Component<View> {
    Label::new(Load::new(Double(id), |double: &u64| *double)).loads(Double(id))
}

#[test]
fn a_table_knows_whether_its_components_load() {
    assert!(orders().is_loadless());
    assert!(
        !orders()
            .component_cells("open", |order: &Order| double(order.id))
            .is_loadless()
    );
    assert!(orders().bottom_toolbar(Label::new(bails::Constant(1))).is_loadless());
    assert!(!orders().bottom_toolbar(double(1)).is_loadless());
}
