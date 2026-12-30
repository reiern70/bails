//! The data table of Advanced Widgets (#62) in a browser, on the people example: the server renders its rows (#229),
//! with its navigation and its footer; the navigation's links, its headers and the search render other rows by Ajax,
//! keeping the focus where it was; a row's button greets its person; its check boxes select people, kept on the
//! server; and without JavaScript its links turn the pages and sort, and its buttons and check boxes are hidden. And
//! the page the module leaves is that of the states of the contract of `@antilia/rendered` (#400), whose table the
//! server scrolls back into sight by its id.

use antilia_widgets::table::{
    AntiliaTable, BodyHeight, Column, Confirmation, Footer, JsonRows, JsonRowsResource, MountedRows, Reading, Resizing,
    RowActions, RowsPush, Selection, TableData, TableState,
};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use axum::Router;
use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::push::TopicOf;
use bails::table::TableTextsExt;
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Texts, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Tab, by_path};
use serde::{Deserialize, Serialize};

use crate::markup_contract;

const PEOPLE: TopicOf<RowsPush> = TopicOf::new("people");

/// The JavaScript expression of the keys of the rows the table shows, in order.
const KEYS: &str =
    "Array.from(document.querySelectorAll('#bails-people tbody tr[data-key]'), (row) => row.dataset.key)";

/// The JavaScript expression of the text of the table's navigation.
const LABEL: &str = "document.querySelector('#bails-people [data-bails-navigation=\"label\"]').textContent";

/// The JavaScript expression of the texts of the cells of class `class` of the rows the table shows.
fn cells(class: &str) -> String {
    format!(
        "Array.from(document.querySelectorAll('#bails-people tbody tr[data-key] td.{class}'), (td) => td.textContent)"
    )
}

/// Waits until the table shows `count` rows, the first the row with key `first`, and its navigation says `label`.
async fn shows(tab: &Tab, count: usize, first: u32, label: &str) {
    tab.wait_for(&format!(
        "{KEYS}.length === {count} && {KEYS}[0] === '{first}' && {LABEL} === '{label}'"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_table_shows_a_thousand_people_and_pages_sorts_and_searches_them() {
    let server = bails_browser_tests::Server::start(Router::new().bails(people::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;

    // The rows of the first page, written by the server: twenty of a thousand, with the footer.
    shows(&tab, 20, 1, "Showing 1 to 20 of 1000").await;
    assert_eq!(tab.eval::<Vec<String>>(&cells("name")).await[0], people::person(1).name);
    assert_eq!(tab.eval::<Vec<String>>(&cells("city")).await[0], "Cairo");
    assert_eq!(tab.eval::<Vec<String>>(&cells("number")).await[19], "20");
    assert_eq!(
        tab.text("#bails-people tr.ant-data-table-footer td.name").await,
        "1000 people"
    );
    assert!(
        tab.has("#bails-people [data-dt-action=\"_bails-first\"][aria-disabled=\"true\"]")
            .await
    );
    tab.run("window.marker = 'kept'").await;

    // The navigation's links render the next page and the last.
    tab.click("#bails-people [data-dt-action=\"_bails-next\"]").await;
    shows(&tab, 20, 21, "Showing 21 to 40 of 1000").await;
    tab.click("#bails-people [data-dt-action=\"_bails-last\"]").await;
    shows(&tab, 20, 981, "Showing 981 to 1000 of 1000").await;
    assert!(
        tab.has("#bails-people [data-dt-action=\"_bails-next\"][aria-disabled=\"true\"]")
            .await
    );

    // The name's header sorts the people by name from the first page, and shows it.
    tab.click("#bails-people th.name a.ant-data-table-sort").await;
    shows(&tab, 20, 460, "Showing 1 to 20 of 1000").await;
    assert!(
        tab.has("#bails-people th.name.wicket_orderUp[aria-sort=\"ascending\"]")
            .await
    );
    assert_eq!(
        tab.eval::<Vec<String>>(&cells("name")).await[..3],
        ["Ada Allen", "Ada Allen", "Ada Backus"]
    );

    // The search keeps the people of Lima, still by name.
    tab.type_into(&by_path("search:text"), "Lima").await;
    tab.click(&by_path("search:find")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 20 of 91'")).await;
    assert!(
        tab.eval::<Vec<String>>(&cells("city"))
            .await
            .iter()
            .all(|city| city == "Lima")
    );
    let names = tab.eval::<Vec<String>>(&cells("name")).await;
    assert!(names.is_sorted(), "{names:?}");
    assert_eq!(
        tab.text("#bails-people tr.ant-data-table-footer td.name").await,
        "91 people"
    );
    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_rows_button_greets_its_person_and_its_check_box_selects_it() {
    let server = bails_browser_tests::Server::start(Router::new().bails(people::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    shows(&tab, 20, 1, "Showing 1 to 20 of 1000").await;

    // A row's action goes to the server with the row's key.
    tab.click("#bails-people tbody tr[data-key=\"3\"] button[data-dt-action=\"greet\"]")
        .await;
    tab.wait_for(&format!(
        "byPath('greeted').textContent === 'Hello, {}!'",
        people::person(3).name
    ))
    .await;

    // The selection is kept on the server: two rows checked, one unchecked, and the page's count tells it.
    for key in [5, 7, 5] {
        tab.click(&format!(
            "#bails-people tbody tr[data-key=\"{key}\"] input.ant-data-table-select"
        ))
        .await;
    }
    tab.click(&by_path("count")).await;
    tab.wait_for("byPath('selected').textContent === '1'").await;

    // And comes back with the rows of a page shown again.
    tab.click("#bails-people [data-dt-action=\"_bails-next\"]").await;
    shows(&tab, 20, 21, "Showing 21 to 40 of 1000").await;
    tab.click("#bails-people [data-dt-action=\"_bails-previous\"]").await;
    shows(&tab, 20, 1, "Showing 1 to 20 of 1000").await;
    assert!(
        tab.eval::<bool>(
            "document.querySelector('#bails-people tbody tr[data-key=\"7\"] input.ant-data-table-select').checked"
        )
        .await
    );
    assert!(
        !tab.eval::<bool>(
            "document.querySelector('#bails-people tbody tr[data-key=\"5\"] input.ant-data-table-select').checked"
        )
        .await
    );
    browser.close().await;
}

/// A line for each of `exchanges`: a link the browser followed itself is a `GET` with the event, answered with 303.
fn requests(exchanges: &[Exchange]) -> String {
    let line = |exchange: &Exchange| {
        let status = exchange
            .status
            .map_or("unanswered".to_owned(), |status| status.as_u16().to_string());
        let sender = if exchange.is_ajax() { "client" } else { "browser" };
        let reload = exchange.answer.as_ref().and_then(|answer| answer.get("reload"));
        let reload = reload.map_or(String::new(), |reload| format!(", reload: {reload}"));
        format!(
            "  {} {} by the {sender}: {status}{reload}",
            exchange.method, exchange.uri
        )
    };
    exchanges.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The scripts the page loaded, each with the status of its answer, 0 when it got none.
const SCRIPTS: &str = "performance.getEntriesByType('resource').filter((entry) => entry.initiatorType === 'script')\
    .map((entry) => `  ${entry.name}: ${entry.responseStatus}`).join('\\n')";

/// The JavaScript expression of whether the focused element is the table's element at `selector`, below the table.
fn focused(selector: &str) -> String {
    format!("document.activeElement === document.querySelector('#bails-people {selector}')")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_focus_stays_on_the_link_that_turned_the_page_or_goes_to_the_table() {
    let server = bails_browser_tests::Server::start(Router::new().bails(people::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    shows(&tab, 20, 1, "Showing 1 to 20 of 1000").await;

    // The link the keyboard followed keeps the focus once the table is rendered again.
    let next = "[data-dt-action=\"_bails-next\"]";
    tab.run(&format!("document.querySelector('#bails-people {next}').focus()"))
        .await;
    // The focus comes back in the task that applies the answer, so it is never late; a page loaded anew has lost it (#993).
    tab.run("window.turnedHere = true").await;
    let scripts = tab.eval::<String>(SCRIPTS).await;
    tab.press("Enter").await;
    shows(&tab, 20, 21, "Showing 21 to 40 of 1000").await;
    // The browser follows the link itself when the table's module is missing, as when the machine's network changed
    // while it loaded (#1492).
    assert!(
        tab.eval::<bool>("window.turnedHere === true").await,
        "the page turned in place, not loaded anew; its scripts:\n{scripts}\nthe requests:\n{}",
        requests(&server.exchanges())
    );
    assert!(
        tab.eval::<bool>(&focused(next)).await,
        "the link «next» keeps the focus"
    );

    // A link the new page disables gives the focus to the table.
    let last = "[data-dt-action=\"_bails-last\"]";
    tab.run(&format!("document.querySelector('#bails-people {last}').focus()"))
        .await;
    tab.press("Enter").await;
    shows(&tab, 20, 981, "Showing 981 to 1000 of 1000").await;
    tab.wait_for("document.activeElement === document.getElementById('bails-people')")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_javascript_the_links_turn_the_pages_and_sort_and_the_buttons_are_hidden() {
    let server = bails_browser_tests::Server::start(Router::new().bails(people::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/")).await;
    shows(&tab, 20, 1, "Showing 1 to 20 of 1000").await;
    let display = |selector: &str| {
        format!("getComputedStyle(document.querySelector('#bails-people tbody tr[data-key=\"1\"] {selector}')).display")
    };
    assert_eq!(tab.eval::<String>(&display("button[data-dt-action]")).await, "none");
    assert_eq!(tab.eval::<String>(&display("input[data-dt-action]")).await, "none");

    // The navigation's links, followed with the keyboard: the browser loads each new version of the page.
    tab.run("document.querySelector('#bails-people [data-dt-action=\"_bails-next\"]').focus()")
        .await;
    tab.press("Enter").await;
    shows(&tab, 20, 21, "Showing 21 to 40 of 1000").await;

    // The name's header sorts the people by name, from the first page.
    tab.run("document.querySelector('#bails-people th.name a.ant-data-table-sort').focus()")
        .await;
    tab.press("Enter").await;
    shows(&tab, 20, 460, "Showing 1 to 20 of 1000").await;
    browser.close().await;
}

// The page the module leaves, against the contract of `@antilia/rendered` (#400), on a table three rows a page of the
// people of its fixtures.

/// A person of the contract's table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Person {
    id: u32,
    name: String,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// The people of the contract's fixtures: a thousand, `Person <id * 37 % 1000>`, but those whose id ends in 0.
struct People;

impl People {
    fn all(filter: &str) -> Vec<Person> {
        (1..=1000)
            .filter(|id| id % 10 != 0)
            .map(|id| Person {
                id,
                name: format!("Person {:03}", id * 37 % 1000),
            })
            .filter(|person| person.name.contains(filter))
            .collect()
    }
}

impl DataProvider for People {
    type Row = Person;
    type Filter = String;

    async fn count(&self, filter: &String, _cx: &PageContext<'_>) -> bails::Result<u64> {
        Ok(u64::try_from(Self::all(filter).len()).expect("a thousand fits"))
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> bails::Result<Vec<Person>> {
        let mut rows = Self::all(query.filter);
        if let Some(Sort { key, order }) = query.sort
            && key == "name"
        {
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            if *order == SortOrder::Descending {
                rows.reverse();
            }
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> bails::Result<Option<Person>> {
        Ok(Self::all("").into_iter().find(|person| person.id == *id))
    }
}

/// How many people the filter keeps, for the footer.
struct Counted;

impl Footer<String> for Counted {
    async fn footer(&self, _filter: &String, count: u64, _cx: &PageContext<'_>) -> bails::Result<serde_json::Value> {
        Ok(serde_json::json!({ "count": count }))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
}

struct Shows {
    people: TableData<Person>,
}

#[template("table_contract.html")]
struct TableContractView;

/// A table three rows a page, whose rows may be selected many at once, as the contract's fixtures have it.
struct ContractPage;

impl DataPage for ContractPage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        let people = Reading::new()
            .per_page(3)
            .sortable(["name"])
            .load_with_footer(&People, &shown.people, &Counted, cx)
            .await?;
        Ok(Shows { people })
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        Box::new(TableContractView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
                &page.data().people
            })
            .resizable_columns(None)
            .selection(Selection::Many)
            .page_links(0)
            .columns(table_contract_view::People {
                name: Column::new(fields!(Person: name)).sortable("name"),
                id: Column::new(fields!(Person: id)).header("number"),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {}),
        })
    }
}

/// The contract's table, whose action `greet` asks first.
struct AskPage;

impl DataPage for AskPage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        Box::new(TableContractView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
                &page.data().people
            })
            .columns(table_contract_view::People {
                name: Column::new(fields!(Person: name)),
                id: Column::new(fields!(Person: id)).header("number"),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {})
            .confirm("greet", Confirmation::new("greet", "greet")),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_question_takes_the_focus_and_escape_cancels_it() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<AskPage>("/people")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/people")).await;
    tab.wait_for("window.Bails !== undefined").await;
    let greet = "#bails-people tbody tr[data-key=\"1\"] button[data-dt-action=\"greet\"]";
    let cancel = "caption.ant-data-table-overlay [data-dt-action=\"_antilia-close-overlay\"]";
    let closed = "document.querySelector('caption.ant-data-table-overlay:not([hidden])') === null";

    for _ in 0..2 {
        tab.click(greet).await;
        tab.wait_for(&focused(cancel)).await;
        tab.press("Escape").await;
        tab.wait_for(closed).await;
    }
    tab.click(greet).await;
    tab.wait_for(&focused(cancel)).await;
    tab.click("caption.ant-data-table-overlay [data-dt-action=\"_antilia-confirm\"]")
        .await;
    tab.wait_for(closed).await;
    browser.close().await;
}

/// The texts of the contract's table.
const TEXTS: &str = "
busy = Busy now
name = Name
number = Number
greet = Greet
    .title = Say \"hello\" & wave
";

/// `html` with the URL of each link of the table put as the contract's fixtures have it, `/people?action=<action>`:
/// the URL holds the page's state and the event's token, which only a render knows.
fn neutral(html: &str) -> String {
    const EVENT: &str = "e=people.action-";
    let mut neutral = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("href=\"") {
        let (before, after) = rest.split_at(at + "href=\"".len());
        neutral.push_str(before);
        let end = after.find('"').expect("the href ends");
        match after[..end].split_once(EVENT) {
            Some((_, event)) => {
                let hex = event.split(['-', '~']).next().unwrap_or_default();
                let bytes: Vec<u8> = (0..hex.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("the action's digits"))
                    .collect();
                let action = String::from_utf8(bytes).expect("the action's name");
                neutral.push_str(&format!("/people?action={}", action.replace(':', "%3A")));
            }
            None => neutral.push_str(&after[..end]),
        }
        rest = &after[end..];
    }
    neutral.push_str(rest);
    neutral
}

/// The JavaScript expression of the top of the table, from the window's.
const TOP: &str = "document.getElementById('bails-people').getBoundingClientRect().top";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_the_module_leaves_keeps_the_states_of_the_contract_of_advanced_widgets() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ContractPage>("/people")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/people")).await;
    tab.wait_for("window.Bails !== undefined").await;
    shows(&tab, 3, 1, "Showing 1 to 3 of 900").await;

    // The server scrolls the table it turns back into sight, which it names.
    tab.run("window.scrollTo(0, 200)").await;
    assert!(tab.eval::<f64>(TOP).await < 0.0);
    tab.click("#bails-people [data-dt-action=\"_bails-next\"]").await;
    shows(&tab, 3, 4, "Showing 4 to 6 of 900").await;
    tab.wait_for(&format!("{TOP} >= 0")).await;

    // Back on the first page, the link that turned it is disabled: the focus goes to the table.
    let previous = "#bails-people [data-dt-action=\"_bails-previous\"]";
    tab.run(&format!("document.querySelector('{previous}').focus()")).await;
    tab.press("Enter").await;
    shows(&tab, 3, 1, "Showing 1 to 3 of 900").await;
    tab.wait_for("document.activeElement === document.getElementById('bails-people')")
        .await;
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(
        markup_contract::check(
            &markup_contract::contract("data-table"),
            "refocused",
            "refocused.html",
            &neutral(&html),
            "#bails-people"
        ),
        Vec::<String>::new(),
        "{html}"
    );
    browser.close().await;
}

/// The contract's table, as wide as its parent, whose first two columns have a minimum width.
struct NarrowPage;

impl DataPage for NarrowPage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(params: (), cx: &PageContext<'_>) -> bails::Result<Shown> {
        ContractPage::init(params, cx).await
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        Box::new(TableContractView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
                &page.data().people
            })
            .full_width(true)
            .resizable_columns(Some(Resizing::Stretch))
            .columns(table_contract_view::People {
                name: Column::new(fields!(Person: name)).min_width(300),
                id: Column::new(fields!(Person: id)).header("number").min_width(200),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {}),
        })
    }
}

/// The JavaScript expression of the width of the header cell of the column `id`.
fn width(id: &str) -> String {
    format!("document.querySelector('#bails-people th[data-dt-column-id=\"{id}\"]').getBoundingClientRect().width")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn on_a_phone_the_columns_keep_their_minimum_widths_and_the_table_scrolls_sideways() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<NarrowPage>("/people")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/people")).await;
    tab.resize(390, 844).await;
    tab.wait_for("window.Bails !== undefined && window.innerWidth === 390")
        .await;

    tab.wait_for(&format!("{} >= 299.5 && {} >= 199.5", width("name"), width("id")))
        .await;
    tab.wait_for("document.documentElement.scrollWidth > 500").await;

    // The edge of a column stops at its minimum.
    tab.run("document.querySelector('#bails-people th[data-dt-column-id=\"name\"] .antilia-col-resizer').focus()")
        .await;
    tab.press_shifted("ArrowLeft").await;
    tab.wait_for("document.querySelector('#bails-people col[data-dt-width]') !== null")
        .await;
    assert!(tab.eval::<f64>(&width("name")).await >= 299.5);
    assert!(tab.eval::<f64>(&width("id")).await >= 199.5);
}

/// The contract's table, as wide as its parent, whose columns share its width, two of them with a minimum width.
struct SharedPage;

impl DataPage for SharedPage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(params: (), cx: &PageContext<'_>) -> bails::Result<Shown> {
        ContractPage::init(params, cx).await
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        Box::new(TableContractView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
                &page.data().people
            })
            .full_width(true)
            .selection(Selection::Many)
            .resizable_columns(Some(Resizing::Stretch))
            .columns(table_contract_view::People {
                name: Column::new(fields!(Person: name))
                    .sortable("name")
                    .proportion(2.0)
                    .min_width(300),
                id: Column::new(fields!(Person: id))
                    .header("number")
                    .proportion(1.0)
                    .min_width(200),
                greet: Column::new(fields!(Person: name)).proportion(1.0),
            })
            .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {}),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn columns_that_share_the_width_keep_their_minimum_widths_and_their_shares_where_there_is_room() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<SharedPage>("/people")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/people")).await;
    // Exactly the least widths: those of the layout before the page got narrower are wider.
    let held = format!(
        "Math.abs({} - 300) < 1 && Math.abs({} - 200) < 1 && {} >= 31.5",
        width("name"),
        width("id"),
        width("_selection")
    );
    tab.resize(390, 844).await;
    tab.wait_for("window.Bails !== undefined && window.innerWidth === 390")
        .await;
    tab.wait_for(&held).await;
    tab.wait_for("document.documentElement.scrollWidth > 500").await;
    // Their cells wrap, unlike those of columns laid out by their content (#1074).
    tab.wait_for("getComputedStyle(document.querySelector('#bails-people td.name')).whiteSpace === 'normal'")
        .await;

    // The table the server draws again, its shares in percent, keeps them.
    tab.click("#bails-people th.name a.ant-data-table-sort").await;
    tab.wait_for(&format!(
        "document.querySelector('#bails-people th.name[aria-sort=\"ascending\"]') !== null && {held}"
    ))
    .await;

    // With room for the shares, the name gets twice the number's, and the table is as wide as the page.
    tab.resize(1600, 900).await;
    tab.wait_for(&format!(
        "Math.abs({} - 2 * {}) < 3 && {} > 600 && document.documentElement.scrollWidth <= window.innerWidth",
        width("name"),
        width("id"),
        width("name")
    ))
    .await;
    tab.resize(390, 844).await;
    tab.wait_for(&held).await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

/// The contract's table, whose columns the user resizes and chooses (#719).
struct ResizedPage;

impl DataPage for ResizedPage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(params: (), cx: &PageContext<'_>) -> bails::Result<Shown> {
        ContractPage::init(params, cx).await
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        resized_table(false)
    }
}

/// [`ResizedPage`]'s table as wide as its parent (#762).
struct FilledPage;

impl DataPage for FilledPage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(params: (), cx: &PageContext<'_>) -> bails::Result<Shown> {
        ContractPage::init(params, cx).await
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        resized_table(true)
    }
}

/// The contract's table with columns that stretch it, as wide as its parent when `fill`.
fn resized_table(fill: bool) -> Box<dyn Component<Loaded<Shown, Shows>>> {
    Box::new(TableContractView {
        people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
            &page.data().people
        })
        .page_links(0)
        .column_chooser()
        .full_width(fill)
        .resizable_columns(Some(Resizing::Stretch))
        .columns(table_contract_view::People {
            name: Column::new(fields!(Person: name)).hideable(),
            id: Column::new(fields!(Person: id)).header("number").hideable(),
            greet: Column::new(fields!(Person: name)),
        })
        .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {}),
    })
}

/// A table whose rows need more room than its headers, for the pages it opens empty in.
#[template("table_later.html")]
struct TableLaterView;

/// The table searched by a name nobody has as it opens, as wide as its parent when `FILL` (#1832).
struct EmptyPage<const FILL: bool>;

impl<const FILL: bool> DataPage for EmptyPage<FILL> {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(params: (), cx: &PageContext<'_>) -> bails::Result<Shown> {
        let mut shown = ContractPage::init(params, cx).await?;
        shown.people.set_filter("nobody".to_owned());
        Ok(shown)
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        Box::new(TableLaterView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
                &page.data().people
            })
            .search(100)
            .full_width(FILL)
            .columns(table_later_view::People {
                name: Column::new(fields!(Person: name)),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {}),
        })
    }
}

/// Shows the rows of a table that opened with none, whose cells then show all they hold.
async fn rows_come_later<const FILL: bool>() {
    let (_server, browser, tab) = page_of::<EmptyPage<FILL>>().await;
    tab.wait_for("document.querySelector('#bails-people.antilia-resizable-columns-laid-out') !== null")
        .await;
    assert_eq!(tab.eval::<usize>(&format!("{KEYS}.length")).await, 0);
    let narrow = tab.eval::<f64>(&width("greet")).await;
    tab.run(
        "(() => { const text = document.querySelector('#bails-people input[type=\"search\"]'); text.value = ''; \
           text.form.requestSubmit(); })()",
    )
    .await;
    tab.wait_for(&format!("{KEYS}.length === 3")).await;
    tab.wait_for(
        "[...document.querySelectorAll('#bails-people tr[data-key] td')].every((cell) => \
           cell.scrollWidth <= cell.clientWidth)",
    )
    .await;
    if !FILL {
        let wide = tab.eval::<f64>(&width("greet")).await;
        assert!(wide > narrow, "the column grew from {narrow} to {wide}");
    }
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_columns_of_a_table_that_opened_empty_grow_for_the_rows_that_come() {
    rows_come_later::<false>().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn so_do_those_of_a_table_as_wide_as_its_parent() {
    rows_come_later::<true>().await;
}

/// The JavaScript expression of the widths the table's `colgroup` sets, by comma.
const COL_WIDTHS: &str = "Array.from(document.querySelectorAll('#bails-people > colgroup > col'))\
    .map((col) => col.getAttribute('data-dt-width')).join(',')";

/// Widens the name's column by the keys, ten pixels a press, `presses` times, and gives its width after.
async fn widen_name(tab: &Tab, presses: usize) -> f64 {
    let before = tab.eval::<f64>(&width("name")).await;
    tab.run("document.querySelector('#bails-people th[data-dt-column-id=\"name\"] .antilia-col-resizer').focus()")
        .await;
    for _ in 0..presses {
        tab.press("ArrowRight").await;
    }
    let after = tab.eval::<f64>(&width("name")).await;
    assert!(
        after > before + 5.0,
        "the keys widened the name from {before} to {after}"
    );
    after
}

/// Shows or hides the column `id` by the chooser.
async fn choose(tab: &Tab, id: &str) {
    tab.click("#bails-people details.ant-data-table-column-chooser > summary")
        .await;
    tab.click(&format!("#bails-people button[data-dt-column=\"{id}\"]"))
        .await;
    tab.click("#bails-people button[data-dt-apply]").await;
}

async fn resized_page() -> (bails_browser_tests::Server, Browser, Tab) {
    page_of::<ResizedPage>().await
}

async fn page_of<P: DataPage + 'static>() -> (bails_browser_tests::Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<P>("/people")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/people")).await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('#bails-people .antilia-col-resizer') !== null")
        .await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_column_shown_again_keeps_the_widths_the_user_gave_the_others() {
    let (_server, browser, tab) = resized_page().await;
    choose(&tab, "id").await;
    tab.wait_for("document.querySelector('#bails-people th[data-dt-column-id=\"id\"]') === null")
        .await;
    let widened = widen_name(&tab, 3).await;
    tab.wait_for(&format!("{COL_WIDTHS}.includes('{}px')", widened.round()))
        .await;
    // The kept widths go to the server once the keys stop.
    tokio::time::sleep(std::time::Duration::from_millis(1000)).await;

    choose(&tab, "id").await;
    tab.wait_for("document.querySelector('#bails-people th[data-dt-column-id=\"id\"]') !== null")
        .await;
    tab.wait_for(&format!("Math.abs({} - {widened}) < 1.5", width("name")))
        .await;
    let widths = tab.eval::<String>(COL_WIDTHS).await;
    assert!(
        widths.split(',').all(|width| width.ends_with("px")),
        "every column has a width: {widths}"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn widths_the_keys_gave_go_before_a_call_that_draws_the_table_again() {
    let (_server, browser, tab) = resized_page().await;
    let widened = widen_name(&tab, 4).await;
    // At once, before the widths would go by themselves.
    tab.click("#bails-people [data-dt-action=\"_bails-next\"]").await;
    tab.wait_for(&format!("{KEYS}[0] === '4'")).await;
    tab.wait_for(&format!("Math.abs({} - {widened}) < 1.5", width("name")))
        .await;

    tab.reload().await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('#bails-people > colgroup') !== null")
        .await;
    tab.wait_for(&format!("Math.abs({} - {widened}) < 1.5", width("name")))
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_table_as_wide_as_its_parent_keeps_that_width_its_empty_last_column_taking_the_rest() {
    let (_server, browser, tab) = page_of::<FilledPage>().await;
    const TABLE: &str = "document.querySelector('#bails-people')";
    let gap = format!("{TABLE}.parentElement.clientWidth - {TABLE}.getBoundingClientRect().width");
    let filler = format!("{TABLE}.querySelector('th.ant-data-table-filler').getBoundingClientRect().width");
    let before = tab.eval::<f64>(&filler).await;
    tab.run("document.querySelector('#bails-people th[data-dt-column-id=\"name\"] .antilia-col-resizer').focus()")
        .await;
    for _ in 0..3 {
        tab.press("ArrowLeft").await;
    }
    tab.wait_for(&format!("{filler} > {before} + 20")).await;
    assert!(
        tab.eval::<f64>(&gap).await.abs() < 1.5,
        "the table is as wide as its parent"
    );

    tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
    tab.reload().await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('#bails-people > colgroup') !== null")
        .await;
    tab.wait_for(&format!("{filler} > {before} + 20")).await;
    assert!(
        tab.eval::<f64>(&gap).await.abs() < 1.5,
        "the table drawn again is as wide as its parent"
    );

    // Wider than its parent, the empty column keeps its own width.
    tab.run("document.querySelector('#bails-people th[data-dt-column-id=\"name\"] .antilia-col-resizer').focus()")
        .await;
    for _ in 0..150 {
        tab.press("ArrowRight").await;
    }
    tab.wait_for(&format!("{gap} < -10")).await;
    let kept = tab.eval::<f64>(&filler).await;
    assert!(kept >= 47.5, "the empty column keeps its width: {kept}");

    tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
    tab.reload().await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('#bails-people > colgroup') !== null")
        .await;
    tab.wait_for(&format!("{gap} < -10")).await;
    let kept = tab.eval::<f64>(&filler).await;
    assert!(kept >= 47.5, "the empty column drawn again keeps its width: {kept}");
    browser.close().await;
}

/// The people of the contract, but none of their rows read: what a table's JSON rows fail to load from.
struct Failing;

impl DataProvider for Failing {
    type Row = Person;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> bails::Result<u64> {
        People.count(filter, cx).await
    }

    async fn rows(&self, _query: &Query<'_, String>, _cx: &PageContext<'_>) -> bails::Result<Vec<Person>> {
        Err(bails::Error::new(bails::ErrorKind::Internal, "the rows are not there"))
    }

    async fn row(&self, _id: &u32, _cx: &PageContext<'_>) -> bails::Result<Option<Person>> {
        Ok(None)
    }
}

#[template("table_json.html")]
struct TableJsonView;

/// The contract's table of JSON rows (#455), whose rows the module fetches when `LAZY`, and fetches again every second
/// from where they fail to load when `FAILING`, its second row selected, or from the people when `POLLED`.
struct JsonPage<const LAZY: bool, const FAILING: bool, const POLLED: bool = false>;

impl<const LAZY: bool, const FAILING: bool, const POLLED: bool> DataPage for JsonPage<LAZY, FAILING, POLLED> {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(params: (), cx: &PageContext<'_>) -> bails::Result<Shown> {
        let mut shown = ContractPage::init(params, cx).await?;
        if FAILING {
            shown.people.select(&2);
        }
        Ok(shown)
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        let reading = Reading::new().per_page(3).sortable(["name"]);
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
            &page.data().people
        })
        .resizable_columns(None)
        .selection(Selection::Many)
        .page_links(0)
        .navigator_always();
        let table = match (LAZY, FAILING) {
            (true, _) => table.json_rows(JsonRows::new(reading, People).footer(Counted).lazy()),
            (false, true) => table.json_rows(JsonRows::new(reading, Failing).poll(std::time::Duration::from_secs(1))),
            (false, false) if POLLED => {
                table.json_rows(JsonRows::new(reading, People).poll(std::time::Duration::from_secs(1)))
            }
            (false, false) => table.json_rows(JsonRows::new(reading, People)),
        };
        Box::new(TableJsonView {
            people: table
                .columns(table_json_view::People {
                    name: Column::new(fields!(Person: name)).sortable("name"),
                    number: Column::new(fields!(Person: id)),
                    greet: Column::new(fields!(Person: name)),
                })
                .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {})
                .row_actions(|person: &Person| match person.id {
                    1 => RowActions::new().disable("greet", "busy"),
                    3 => RowActions::new().hide("greet"),
                    _ => RowActions::new(),
                }),
        })
    }
}

/// `html` as [`neutral`] has it, with the URL of the rows as the contract's fixtures have it, `/people/rows`, and
/// without the page's poll, which they do not have.
fn json_neutral(html: &str) -> String {
    let html = neutral(html).replace(" data-dt-poll=\"1000\"", "");
    const ROWS: &str = "data-dt-rows=\"";
    match html.find(ROWS) {
        Some(at) => {
            let start = at + ROWS.len();
            let end = start + html[start..].find('"').expect("the URL ends");
            format!("{}/people/rows{}", &html[..start], &html[end..])
        }
        None => html,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_module_fills_the_json_rows_it_fetches_and_tells_when_they_fail_to_load() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<JsonPage<true, false>>("/people")
        .mount::<JsonPage<false, true>>("/failing")
        .mount::<JsonPage<false, false>>("/paged")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let check = |state: &str, name: &str, html: &str| {
        markup_contract::check(
            &markup_contract::contract("data-table"),
            state,
            name,
            &json_neutral(html),
            "#bails-people",
        )
    };

    // The lazy table fetches its rows as the page starts: the module fills them as the server would have.
    let tab = browser.open(&server.url("/people")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.wait_for(&format!(
        "{KEYS}.length === 3 && !document.getElementById('bails-people').hasAttribute('aria-busy')"
    ))
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>(&cells("name")).await,
        ["Person 037", "Person 074", "Person 111"]
    );
    assert_eq!(
        tab.text("#bails-people tbody tr[data-key=\"1\"] button[data-dt-action=\"greet\"]")
            .await,
        "Greet Person 037"
    );
    assert_eq!(
        tab.eval::<String>(
            "document.querySelector('#bails-people tbody tr[data-key=\"1\"] button').getAttribute('aria-description')"
        )
        .await,
        "Busy now"
    );
    assert_eq!(
        tab.text("#bails-people tr.ant-data-table-footer td.number").await,
        "900"
    );

    // Selected by the server, the row the module wrote again keeps the contract.
    tab.click("#bails-people tbody tr[data-key=\"2\"] input.ant-data-table-select")
        .await;
    tab.wait_for("document.querySelector('#bails-people tbody tr[data-key=\"2\"]').classList.contains('selected')")
        .await;

    // The paged table's rows are the server's, which the module fetches again on a turn of the page.
    let paged = browser.open(&server.url("/paged")).await;
    paged.wait_for("window.Bails !== undefined").await;
    shows(&paged, 3, 1, "Showing 1 to 3 of 900").await;
    paged.click("#bails-people [data-dt-action=\"_bails-next\"]").await;
    shows(&paged, 3, 4, "Showing 4 to 6 of 900").await;

    // The rows that fail to load leave those shown, and the table tells.
    let failing = browser.open(&server.url("/failing")).await;
    failing.wait_for("window.Bails !== undefined").await;
    failing
        .wait_for("document.querySelector('#bails-people tr.ant-data-table-rows-error:not([hidden])') !== null")
        .await;
    failing
        .wait_for(
            "document.querySelector('#bails-people tr.ant-data-table-rows-error:not([hidden])') !== null \
             && !document.getElementById('bails-people').hasAttribute('aria-busy')",
        )
        .await;
    let html: String = failing.eval("document.documentElement.outerHTML").await;
    assert_eq!(
        check("json-error", "json-error.html", &html),
        Vec::<String>::new(),
        "{html}"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_row_of_json_rows_fetched_again_while_its_action_is_pressed_keeps_the_click() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<JsonPage<false, false, true>>("/polled")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/polled")).await;
    tab.wait_for("window.Bails !== undefined").await;
    shows(&tab, 3, 1, "Showing 1 to 3 of 900").await;
    let action = "#bails-people tbody tr[data-key=\"2\"] button[data-dt-action=\"greet\"]";

    // An attribute the rows answered again no longer have tells that the poll has written the row.
    tab.mouse_down(action).await;
    tab.run(&format!(
        "window.row = document.querySelector({action:?}).closest('tr'); window.row.setAttribute('data-stale', ''); \
         window.called = 0; \
         Bails.Event.subscribe('/ajax/call/init', () => window.called++)"
    ))
    .await;
    tab.wait_for("!window.row.hasAttribute('data-stale')").await;
    tab.mouse_up(action).await;

    tab.wait_for("window.called > 0").await;
    assert!(
        tab.eval::<bool>(&format!(
            "document.querySelector({action:?}).closest('tr') === window.row"
        ))
        .await,
        "the row keeps its elements"
    );
    assert_eq!(tab.eval::<Vec<String>>(KEYS).await, ["1", "2", "3"]);
    browser.close().await;
}

/// The contract's table of JSON rows, infinite, three rows at a time up to nine, whose rows pushes to `people` update
/// (#660).
struct JsonInfinitePage;

impl DataPage for JsonInfinitePage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        let people = JsonInfinitePage::reading().load(&People, &shown.people, cx).await?;
        Ok(Shows { people })
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        Box::new(TableJsonView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
                &page.data().people
            })
            .selection(Selection::Many)
            .json_rows(JsonRows::new(JsonInfinitePage::reading(), People))
            .rows_topic(PEOPLE)
            .columns(table_json_view::People {
                name: Column::new(fields!(Person: name)).sortable("name"),
                number: Column::new(fields!(Person: id)),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {}),
        })
    }
}

impl JsonInfinitePage {
    fn reading() -> Reading {
        Reading::new().per_page(3).sortable(["name"]).infinite().most(9)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_infinite_table_of_json_rows_loads_them_as_they_come_into_sight_and_takes_pushed_rows_in_place() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<JsonInfinitePage>("/people")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app.clone())).await;
    let browser = Browser::launch().await;

    // The last row comes into sight at once: the module loads the next rows until the list ends at nine.
    let tab = browser.open(&server.url("/people")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.wait_for(&format!(
        "{KEYS}.length === 9 && document.querySelector('#bails-people tr.ant-data-table-more') === null"
    ))
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>(&cells("number")).await,
        ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
    );

    // The page's state follows them: the server shows the nine rows again, which the module need not fetch.
    tab.run(
        "document.getElementById('bails-people').dataset.kept = 'yes'; window.fetched = 0; \
         const fetching = window.fetch; window.fetch = (...args) => { \
         if (!String(args[0]).includes('?e=')) window.fetched++; return fetching(...args); }",
    )
    .await;
    tab.click("#bails-people tbody tr[data-key=\"8\"] input.ant-data-table-select")
        .await;
    tab.wait_for(&format!(
        "{KEYS}.length === 9 && document.getElementById('bails-people').dataset.kept === undefined \
         && document.querySelector('#bails-people tbody tr[data-key=\"8\"]').classList.contains('selected')"
    ))
    .await;
    assert_eq!(tab.eval::<u32>("window.fetched").await, 0);

    // A push of a row shown has the module write that row again, and the table stays.
    tab.run(
        "window.row = document.querySelector('#bails-people tbody tr[data-key=\"2\"]'); \
         document.getElementById('bails-people').dataset.kept = 'yes'",
    )
    .await;
    server.wait_for_connections(1).await;
    app.pusher().send(PEOPLE, RowsPush::changed([2]).fire_of(PEOPLE));
    tab.wait_for(
        "document.querySelector('#bails-people tbody tr[data-key=\"2\"]') === window.row \
         && document.querySelector('#bails-people tbody tr[data-key=\"2\"] td.name').textContent === 'Person 074'",
    )
    .await;
    assert_eq!(
        tab.eval::<String>("document.getElementById('bails-people').dataset.kept ?? ''")
            .await,
        "yes",
        "the table is not rendered again"
    );
    assert_eq!(tab.eval::<Vec<String>>(KEYS).await.len(), 9);
    browser.close().await;
}

/// The contract's table, infinite, three rows at a time up to nine, in a body of its own height or not.
struct InfinitePage<const HEIGHT: bool>;

impl<const HEIGHT: bool> DataPage for InfinitePage<HEIGHT> {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        JsonInfinitePage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
            &page.data().people
        })
        .resizable_columns(Some(Resizing::Stretch))
        .selection(Selection::Many)
        .columns(table_contract_view::People {
            name: Column::new(fields!(Person: name)).sortable("name"),
            id: Column::new(fields!(Person: id)).header("number"),
            greet: Column::new(fields!(Person: name)),
        })
        .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {});
        Box::new(TableContractView {
            people: if HEIGHT {
                table.body_height(Some(BodyHeight::Pixels(400)))
            } else {
                table
            },
        })
    }
}

/// The table grows to its nine rows as its last one comes into sight, each answer's rows put after those shown.
async fn grows<const HEIGHT: bool>() {
    let (_server, browser, tab) = page_of::<InfinitePage<HEIGHT>>().await;
    tab.run("document.querySelector('#bails-people tr[data-key=\"1\"]').dataset.kept = 'yes'")
        .await;
    tab.wait_for(&format!(
        "{KEYS}.length === 9 && document.querySelector('#bails-people tr.ant-data-table-more') === null"
    ))
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>(KEYS).await,
        ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
    );
    assert!(
        tab.eval::<bool>(
            "document.getElementById('bails-people:rows') === null \
             && document.querySelector('#bails-people tr[data-key=\"1\"]').dataset.kept === 'yes' \
             && new Set([...document.querySelectorAll('#bails-people tr[data-key]')].map((row) => row.parentElement)).size === 1"
        )
        .await,
        "the rows shown stay, the others after them in the same body"
    );
    tab.click("#bails-people tbody tr[data-key=\"8\"] input.ant-data-table-select")
        .await;
    tab.wait_for("document.querySelector('#bails-people tbody tr[data-key=\"8\"]').classList.contains('selected')")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_infinite_table_adds_its_next_rows_after_those_it_shows() {
    grows::<false>().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_infinite_table_with_a_body_of_its_own_height_adds_its_next_rows_in_it() {
    grows::<true>().await;
}

/// The people at `/api/people` (#673), three a page, sorted by name alone.
struct PeopleRows;

impl MountedRows for PeopleRows {
    type Provider = People;

    fn rows() -> JsonRows<People> {
        JsonRows::new(Reading::new().per_page(3).sortable(["name"]), People).footer(Counted)
    }
}

/// A lazy table whose rows the module fetches from [`PeopleRows`], filtered by `Person 1`, sorted by name down.
struct MountedPage;

impl DataPage for MountedPage {
    type Params = ();
    type State = Shown;
    type Data = Shows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Shown> {
        let mut people = TableState::new("Person 1".to_owned());
        people.set_sort(Some(Sort::descending("name")));
        Ok(Shown { people })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> bails::Result<Shows> {
        ContractPage::load(shown, cx).await
    }

    fn build(_page: &Loaded<Shown, Shows>) -> Box<dyn Component<Loaded<Shown, Shows>>> {
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &Loaded<Shown, Shows>| {
            &page.data().people
        })
        .page_links(0)
        .navigator_always()
        .json_rows(PeopleRows::rows().lazy().mounted::<PeopleRows>());
        Box::new(TableJsonView {
            people: table
                .columns(table_json_view::People {
                    name: Column::new(fields!(Person: name)).sortable("name"),
                    number: Column::new(fields!(Person: id)),
                    greet: Column::new(fields!(Person: name)),
                })
                .action("greet", |_: &mut Loaded<Shown, Shows>, _: &Person, _| {}),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_module_fetches_the_json_rows_from_a_mounted_resource_in_the_tables_sort_and_filter() {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<MountedPage>("/mounted")
        .mount_resource::<JsonRowsResource<PeopleRows>>("/api/people")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = bails_browser_tests::Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/mounted")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.wait_for(&format!(
        "{KEYS}.length === 3 && !document.getElementById('bails-people').hasAttribute('aria-busy')"
    ))
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>(&cells("name")).await,
        ["Person 199", "Person 198", "Person 197"]
    );
    assert_eq!(tab.text("#bails-people tr.ant-data-table-footer td.number").await, "90");
    browser.close().await;
}
