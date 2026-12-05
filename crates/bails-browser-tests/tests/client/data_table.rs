//! Bails' own data table (#32) in a browser, on the people example's `/table`: the server writes the rows of the page
//! shown, and the client sends the navigation's links, the headers and the filter row's buttons by Ajax and puts the
//! table it gets back in place of the old one, without loading the page again; a row's link greets its person.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Tab, by_id};

/// The JavaScript expression of the keys of the rows the table shows, in order.
const KEYS: &str = "Array.from(document.querySelectorAll('[id=\"bails-form:people\"] > tbody > tr'), (row) => \
                    row.id.slice('bails-form:people:rows:'.length))";

/// The JavaScript expression of the text of the navigation's label at the table's top.
const LABEL: &str = "document.getElementById('bails-form:people:top:navigation:label')?.textContent";

/// The JavaScript expression of the texts of the cells of the column `id`, in the rows the table shows.
fn cells(id: &str) -> String {
    format!(
        "Array.from(document.querySelectorAll('[id=\"bails-form:people\"] > tbody > tr > td > [id$=\":{id}\"]'), \
         (cell) => cell.textContent)"
    )
}

/// The selector of the element of the table's component at `path`, below the table.
fn at(path: &str) -> String {
    by_id(&format!("bails-form:people:{path}"))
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
async fn the_table_rendered_on_the_server_pages_sorts_filters_and_greets_by_ajax() {
    let server = bails_browser_tests::Server::start(Router::new().bails(people::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/table")).await;
    tab.wait_for("window.Bails !== undefined").await;

    // The first page, written by the server, in the look of Advanced Widgets' data table.
    shows(&tab, 20, 1, "Showing 1 to 20 of 1000").await;
    assert_eq!(tab.eval::<Vec<String>>(&cells("name")).await[0], people::person(1).name);
    assert!(
        tab.has(&format!("{}[aria-disabled=\"true\"]", at("top:navigation:first")))
            .await
    );
    tab.run("window.marker = 'kept'").await;

    // The navigation's links, at the top and at the bottom.
    tab.click(&at("top:navigation:next")).await;
    shows(&tab, 20, 21, "Showing 21 to 40 of 1000").await;
    tab.click(&at("bottom:navigation:last")).await;
    shows(&tab, 20, 981, "Showing 981 to 1000 of 1000").await;
    tab.click(&at("top:navigation:pages:45:page")).await;
    shows(&tab, 20, 881, "Showing 881 to 900 of 1000").await;

    // The name's header sorts the people by name, from the first page, and shows it.
    tab.click(&at("top:headers:name")).await;
    shows(&tab, 20, 460, "Showing 1 to 20 of 1000").await;
    assert!(tab.has("th.wicket_orderUp[aria-sort=\"ascending\"]").await);
    assert_eq!(
        tab.eval::<Vec<String>>(&cells("name")).await[..3],
        ["Ada Allen", "Ada Allen", "Ada Backus"]
    );

    // The filter keeps the people of Lima, still by name; Enter in its field applies it.
    tab.type_into(&at("top:filters:name:field"), "Lima").await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 20 of 91'")).await;
    assert!(
        tab.eval::<Vec<String>>(&cells("city"))
            .await
            .iter()
            .all(|city| city == "Lima")
    );
    let names = tab.eval::<Vec<String>>(&cells("name")).await;
    assert!(names.is_sorted(), "{names:?}");
    assert_eq!(tab.value(&at("top:filters:name:field")).await, "Lima");

    // A row's link greets its person.
    let third = tab.eval::<Vec<String>>(KEYS).await[2].clone();
    tab.click(&at(&format!("rows:{third}:greet:link"))).await;
    let person = people::person(third.parse().unwrap());
    tab.wait_for(&format!(
        "document.getElementById('bails-greeted').textContent === 'Hello, {}!'",
        person.name
    ))
    .await;

    // The filter's other button clears it.
    tab.click(&at("top:filters:greet:clear")).await;
    shows(&tab, 20, 460, "Showing 1 to 20 of 1000").await;
    assert_eq!(tab.value(&at("top:filters:name:field")).await, "");

    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    assert_eq!(server.ajax().len(), 7, "one Ajax request for each click and the Enter");
    browser.close().await;
}
