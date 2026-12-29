//! What an Ajax event loads before its handler runs (#1655): a page that says what its events need loads its rows
//! once, for the answer, and the handlers, the listeners and the presence hooks still get all they read.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use bails::data::{DataProvider, Query, SortOrder};
use bails::hooks::HookContext;
use bails::lifecycle::RequestListener;
use bails::load::{Load, Loader};
use bails::table::{DataTable, LinkColumn, PanelColumn, PropertyColumn, TableRows, TableState, TableTextsExt};
use bails::{
    AjaxAnswer, App, Button, Component, ComponentExt, ComponentPath, Constant, DataPage, Form, Handle, InState, Keyed,
    Label, Link, Loaded, Mode, PageContext, Result, TextField, Texts, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const HEARD: Handle = Handle::new();
const ORDERS: Handle = Handle::new();

#[derive(Clone)]
struct Order {
    id: u64,
}

impl Keyed for Order {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

/// How often each test's page counted its rows and read them, a page per test so tests running at once count apart.
static COUNTS: [AtomicU64; TESTS] = [const { AtomicU64::new(0) }; TESTS];
static READS: [AtomicU64; TESTS] = [const { AtomicU64::new(0) }; TESTS];
/// How many orders the page of the test of the ones gone has.
static LEFT: AtomicU64 = AtomicU64::new(30);
static HOOKS: Mutex<Vec<String>> = Mutex::new(Vec::new());

const LINKS: usize = 0;
const TOLD: usize = 1;
const HOOKED: usize = 2;
const CELLS: usize = 3;
const GONE: usize = 4;
/// The applications of these announce their Ajax answers.
const ANSWERED: usize = 5;
const ANSWERED_HOOKED: usize = 6;
const ANSWERED_CHANGED: usize = 7;
const ANSWERED_SESSION: usize = 8;
const ANSWERED_COMMITTED: usize = 9;
const TESTS: usize = 10;

/// Thirty orders, those whose number holds the filter's text.
struct Orders<const T: usize>;

impl<const T: usize> Orders<T> {
    fn kept(filter: &str) -> Vec<Order> {
        let last = if T == GONE { LEFT.load(Ordering::Relaxed) } else { 30 };
        (1..=last)
            .filter(|id: &u64| id.to_string().contains(filter))
            .map(|id| Order { id })
            .collect()
    }
}

impl<const T: usize> DataProvider for Orders<T> {
    type Row = Order;
    type Filter = String;

    async fn count(&self, filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        COUNTS[T].fetch_add(1, Ordering::Relaxed);
        Ok(Self::kept(filter).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Order>> {
        READS[T].fetch_add(1, Ordering::Relaxed);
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

/// How often the rows were counted and read since the last time.
fn loads<const T: usize>() -> (u64, u64) {
    (
        COUNTS[T].swap(0, Ordering::Relaxed),
        READS[T].swap(0, Ordering::Relaxed),
    )
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    orders: TableState<String>,
    text: String,
    heard: String,
}

type View = Loaded<Shown, TableRows<Order>>;

struct Told;

/// What the session keeps: how many answers were heard.
#[derive(Default, PartialEq, Serialize, Deserialize)]
struct Heard(u32);

/// A request listener, which might commit what the request wrote.
struct Commits;

impl RequestListener for Commits {}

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

#[template("templates/event_loads.html")]
struct OrdersView;

fn table<const T: usize>() -> DataTable<View, Order, String> {
    let orders = DataTable::new(InState(lens!(Shown => orders)), |page: &View| page.data())
        .column(PropertyColumn::new("number", |order: &Order| order.id).sortable("number"))
        .column(
            LinkColumn::new("open", |page: &mut View, order: &Order, cx| {
                page.heard = format!("{} of {}", order.id, page.data().rows().len());
                cx.add(&HEARD);
            })
            .text("open"),
        );
    match T {
        HOOKED | ANSWERED_HOOKED => orders.column(PanelColumn::new("hooked", |order: &Order| {
            let told = |what: &'static str| {
                move |_: &View, cx: &mut HookContext<'_>| {
                    if T == HOOKED {
                        HOOKS.lock().unwrap().push(format!("{what} {}", cx.path()));
                    }
                }
            };
            Label::new(Constant(order.id))
                .on_initialize(told("initialized"))
                .on_remove(told("removed"))
        })),
        CELLS => orders.column(PanelColumn::new("double", |order: &Order| {
            Label::new(Load::new(Double(order.id), |double: &u64| *double)).loads(Double(order.id))
        })),
        _ => orders,
    }
}

struct OrdersPage<const T: usize>;

impl<const T: usize> DataPage for OrdersPage<T> {
    type Params = ();
    type State = Shown;
    type Data = TableRows<Order>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<TableRows<Order>> {
        TableRows::load(&Orders::<T>, &shown.orders, 10, cx).await
    }

    async fn load_for_event(
        shown: &Shown,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<TableRows<Order>>> {
        match target.segments().next() {
            Some("search" | "tell") => Ok(Some(TableRows::default())),
            _ => TableRows::load_for_event(&Orders::<T>, &shown.orders, 10, "orders", target, cx).await,
        }
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(OrdersView {
            search: Form::new(orders_view::Search {
                text: TextField::new(InState(lens!(Shown => text))),
                find: Button::new(|page: &mut View, cx| {
                    let text = page.text.clone();
                    page.orders.set_filter(text);
                    cx.add(&ORDERS);
                }),
            }),
            tell: Link::new(|_: &mut View, cx| cx.announce(Told)),
            orders: table::<T>().handle(ORDERS),
            heard: Label::new(InState(lens!(Shown => heard)))
                .handle(HEARD)
                .on_announce(|_: &Told, page: &mut View, cx| {
                    page.heard = format!("heard {}", page.data().rows().len());
                    cx.add_self();
                })
                .on_announce(|_: &AjaxAnswer, page: &mut View, cx| {
                    match T {
                        ANSWERED_CHANGED => page.orders.set_filter("3".to_owned()),
                        ANSWERED_SESSION => cx.session::<Heard>().unwrap().0 += 1,
                        _ => {}
                    }
                    cx.add_self();
                }),
        })
    }
}

fn tester<const T: usize>() -> Tester {
    let texts = Texts::builder()
        .add("en", "number = Number\nopen = Open\nhooked = Hooked\ndouble = Double\n")
        .table_texts(&["en"])
        .default_language("en")
        .build()
        .unwrap();
    let mut app = App::builder()
        .mode(Mode::Development)
        .mount::<OrdersPage<T>>("/orders")
        .session::<Heard>()
        .announce_ajax_answers(T >= ANSWERED)
        .texts(texts);
    if T == ANSWERED_COMMITTED {
        app = app.request_listener(Commits);
    }
    Tester::new(app.build())
}

async fn started<const T: usize>() -> Tester {
    let mut tester = tester::<T>();
    tester.start::<OrdersPage<T>>(()).await;
    assert_eq!(loads::<T>(), (1, 1));
    tester
}

#[tokio::test]
async fn the_links_of_a_table_and_its_search_load_its_rows_once() {
    let mut tester = started::<LINKS>().await;

    tester.click("orders:top:headers:number").await;
    tester.assert_updated("orders");
    tester.click("orders:top:headers:number").await;
    tester.assert_visible("orders:rows:30");
    assert_eq!(loads::<LINKS>(), (2, 2), "two sorts");

    tester.click("orders:top:navigation:next").await;
    tester
        .assert_visible("orders:rows:20")
        .assert_invisible("orders:rows:30");
    assert_eq!(loads::<LINKS>(), (2, 1), "the navigator counts the rows first");

    let form = tester.form("search").fill("text", "3");
    form.submit_with("find").await;
    tester
        .assert_visible("orders:rows:23")
        .assert_invisible("orders:rows:20");
    assert_eq!(loads::<LINKS>(), (1, 1), "a search");

    tester.click("orders:rows:23:open:link").await;
    tester.assert_text("heard", "23 of 4");
    assert_eq!(loads::<LINKS>(), (2, 2), "a row's handler gets the rows");
}

#[tokio::test]
async fn a_navigator_hidden_since_takes_no_event() {
    let mut tester = started::<GONE>().await;
    LEFT.store(5, Ordering::Relaxed);
    tester.click("orders:top:navigation:next").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_invisible("orders:top:navigation");
    assert_eq!(loads::<GONE>(), (2, 1), "the event's count, then the page as it is now");
}

#[tokio::test]
async fn a_listener_of_an_announcement_reads_all_the_data() {
    let mut tester = started::<TOLD>().await;
    tester.click("tell").await;
    tester.assert_text("heard", "heard 10");
}

#[tokio::test]
async fn an_announced_answer_loads_the_rows_once() {
    let mut tester = started::<ANSWERED>().await;

    tester.click("orders:top:headers:number").await;
    tester.assert_updated("orders").assert_updated("heard");
    assert_eq!(loads::<ANSWERED>(), (1, 1), "a sort");

    tester.click("orders:top:navigation:next").await;
    tester.assert_visible("orders:rows:20").assert_updated("heard");
    assert_eq!(loads::<ANSWERED>(), (2, 1), "the navigator counts the rows first");

    let form = tester.form("search").fill("text", "3");
    form.submit_with("find").await;
    tester
        .assert_visible("orders:rows:23")
        .assert_invisible("orders:rows:20")
        .assert_updated("heard");
    assert_eq!(loads::<ANSWERED>(), (1, 1), "a search");
}

#[tokio::test]
async fn an_announced_answer_and_the_presence_of_the_rows_load_them_once() {
    let mut tester = started::<ANSWERED_HOOKED>().await;
    tester.click("orders:top:headers:number").await;
    tester.assert_updated("orders").assert_updated("heard");
    assert_eq!(loads::<ANSWERED_HOOKED>(), (1, 1));
}

#[tokio::test]
async fn a_listener_of_an_announced_answer_that_changes_the_state_has_the_rows_loaded_again() {
    let mut tester = started::<ANSWERED_CHANGED>().await;
    tester.click("orders:top:headers:number").await;
    tester
        .assert_visible("orders:rows:23")
        .assert_invisible("orders:rows:20");
    assert_eq!(loads::<ANSWERED_CHANGED>(), (2, 2));
}

#[tokio::test]
async fn a_listener_of_an_announced_answer_that_changes_the_session_has_the_rows_loaded_again() {
    let mut tester = started::<ANSWERED_SESSION>().await;
    tester.click("orders:top:headers:number").await;
    tester.assert_updated("orders");
    assert_eq!(loads::<ANSWERED_SESSION>(), (2, 2));
}

#[tokio::test]
async fn the_rows_are_loaded_again_after_a_request_listener_may_have_committed() {
    let mut tester = started::<ANSWERED_COMMITTED>().await;
    tester.click("orders:top:headers:number").await;
    tester.assert_updated("orders");
    assert_eq!(loads::<ANSWERED_COMMITTED>(), (2, 2));
}

#[tokio::test]
async fn the_components_of_the_rows_hear_that_they_come_and_go() {
    let mut tester = started::<HOOKED>().await;
    assert_eq!(std::mem::take(&mut *HOOKS.lock().unwrap()).len(), 10);

    let form = tester.form("search").fill("text", "10");
    form.submit_with("find").await;
    assert_eq!(
        loads::<HOOKED>().1,
        2,
        "those before are read for the hooks of those that left"
    );
    let heard = std::mem::take(&mut *HOOKS.lock().unwrap());
    assert_eq!(heard.len(), 9, "{heard:?}");
    assert!(
        heard.iter().all(|heard| heard.starts_with("removed orders:rows:")),
        "{heard:?}"
    );

    let form = tester.form("search").fill("text", "11");
    form.submit_with("find").await;
    let heard = std::mem::take(&mut *HOOKS.lock().unwrap());
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].starts_with("removed orders:rows:10"), "{heard:?}");
    assert!(heard[1].starts_with("initialized orders:rows:11"), "{heard:?}");
}

#[tokio::test]
async fn a_cell_of_a_table_loads_its_data() {
    let mut tester = tester::<CELLS>();
    tester.start::<OrdersPage<CELLS>>(()).await;
    tester.assert_text("orders:rows:7:double", "14");
    tester.click("orders:top:navigation:next").await;
    tester.assert_text("orders:rows:17:double", "34");
}

#[test]
fn a_table_knows_whether_its_cells_hear_or_load() {
    let quiet = |table: DataTable<View, Order, String>| (table.is_deaf(), table.is_loadless());
    assert_eq!(quiet(table::<LINKS>()), (true, true));
    assert_eq!(quiet(table::<HOOKED>()), (false, false));
    assert_eq!(quiet(table::<CELLS>()), (true, false));
    let caption = Label::new(Load::new(Double(1), |double: &u64| *double)).loads(Double(1));
    assert_eq!(quiet(table::<LINKS>().caption(caption)), (true, false));

    let page = Loaded::new(Shown::default(), TableRows::default());
    assert!(OrdersPage::<LINKS>::build(&page).is_deaf());
    assert!(!OrdersPage::<HOOKED>::build(&page).is_deaf());
}
