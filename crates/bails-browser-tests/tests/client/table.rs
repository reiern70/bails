//! The data table of Advanced Widgets (#62) in a browser, on the people example: the server renders its rows (#229),
//! with its navigation and its footer; the navigation's links, its headers and the search render other rows by Ajax,
//! keeping the focus where it was; a row's button greets its person; its check boxes select people, kept on the
//! server; and without JavaScript its links turn the pages and sort, and its buttons and check boxes are hidden.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Tab, by_path};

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
    tab.press("Enter").await;
    shows(&tab, 20, 21, "Showing 21 to 40 of 1000").await;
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
