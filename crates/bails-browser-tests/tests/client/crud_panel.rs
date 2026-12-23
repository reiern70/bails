//! The CRUD panel (#155) in a browser, on the showcase's products in SQLite, `/crud`: the JSON grid of Advanced Widgets
//! (#790) shows them, with rows and with none, and searches, sorts and pages them by Ajax; the
//! dialogs create, edit and delete a product, keep a refused form open, refuse to overwrite a product saved since in
//! another tab, and a key the browser was not given gets a warning. With the widgets' scripts blocked the table's
//! links sort and page it, and the search still goes by Ajax; without JavaScript its links and the dialogs' forms do it
//! all, the browser loading each new version of the page. The line above the panel counts what the panel announces it
//! wrote (#185), by Ajax and without JavaScript.

use axum::Router;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use http::StatusCode;
use showcase::product::{Products, database, database_with, products};

/// The selector of the data table of Advanced Widgets.
const TABLE: &str = "[id=\"bails-tabs:products:crud:table\"]";

/// The JavaScript expression of the keys of the rows the data table of Advanced Widgets shows, in order.
const KEYS: &str = "Array.from(document.querySelectorAll('[id=\"bails-tabs:products:crud:table\"] tbody tr[data-key]'), \
                    (row) => row.dataset.key)";

/// The JavaScript expression of the text of the navigation of the data table of Advanced Widgets.
const LABEL: &str =
    "document.querySelector('[id=\"bails-tabs:products:crud:table\"] [data-bails-navigation=\"label\"]')?.textContent";

/// The JavaScript expression of the number of dialogs shown: their overlays in the page, not hidden.
const SHOWN: &str =
    "[...document.querySelectorAll('.modal-dialog-overlay')].filter((overlay) => !overlay.hidden).length";

/// The JavaScript expression of the texts of the notifications shown.
const NOTIFIED: &str = "[...document.querySelectorAll('.antilia-notification-body')].map((body) => body.textContent)";

/// Waits until the line above the panel says `text`.
async fn changes(tab: &Tab, text: &str) {
    tab.wait_for(&format!("byPath('changes')?.textContent === {text:?}"))
        .await;
}

/// The showcase on `products`.
fn shop(products: Products) -> Router {
    Router::new().bails(showcase::app_with_products(Mode::Development, products))
}

/// Opens the shop of `server`, once the client and the widgets started.
async fn started(browser: &Browser, server: &Server) -> Tab {
    let tab = browser.open(&server.url("/crud?tab=products")).await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('.antilia-notifications') !== null")
        .await;
    tab
}

/// Waits until the data table shows `count` rows, the first the row with key `first`.
async fn shows(tab: &Tab, count: usize, first: &str) {
    tab.wait_for(&format!("{KEYS}.length === {count} && {KEYS}[0] === '{first}'"))
        .await;
}

/// Waits until the notifications show `text`.
async fn notified(tab: &Tab, text: &str) {
    tab.wait_for(&format!("({NOTIFIED}).includes({text:?})")).await;
}

/// Sets the value of the form control with the id `id` to `value`, as typing it in place of what it held does.
async fn set(tab: &Tab, id: &str, value: &str) {
    tab.run(&format!(
        "(() => {{ const control = document.getElementById({id:?}); control.value = {value:?}; \
         control.dispatchEvent(new Event('input', {{ bubbles: true }})); \
         control.dispatchEvent(new Event('change', {{ bubbles: true }})); }})()"
    ))
    .await;
}

/// Chooses the category `text` in the drop-down of Advanced Widgets of the dialog's form.
async fn choose_category(tab: &Tab, text: &str) {
    choose_category_in(tab, "tabs:products:crud", text).await;
}

/// Chooses the category `text` in the drop-down of the form of the panel at `panel`.
async fn choose_category_in(tab: &Tab, panel: &str, text: &str) {
    choose(tab, &format!("{panel}:edit:form:fields:category"), text).await;
}

/// Chooses `text` in the drop-down of Advanced Widgets at `path`.
async fn choose(tab: &Tab, path: &str, text: &str) {
    let wrapper = by_path(path);
    tab.click(&format!("{wrapper} > button")).await;
    let options = format!(
        "Array.from(document.querySelectorAll('{} [role=\"option\"]'))",
        wrapper.replace('\\', "\\\\").replace('\'', "\\'")
    );
    tab.wait_for(&format!(
        "{options}.some((option) => option.textContent.trim() === '{text}')"
    ))
    .await;
    tab.run(&format!(
        "{options}.find((option) => option.textContent.trim() === '{text}').click()"
    ))
    .await;
}

/// Waits until the browser loaded another version of the page than the one at `before`, at its tab, and gives its URL.
async fn next_version(tab: &Tab, before: &str) -> String {
    tab.wait_for(&format!(
        "document.readyState === 'complete' && new URLSearchParams(location.search).has('s') && location.href !== '{before}'"
    ))
    .await;
    tab.eval("location.href").await
}

/// Closes the notifications shown, by their crosses, which may cover the rows' actions at the grid's right.
async fn dismiss(tab: &Tab) {
    tab.run("document.querySelectorAll('.antilia-notification-close').forEach((close) => close.click())")
        .await;
    tab.wait_for("document.querySelector('.antilia-notification') === null")
        .await;
}

/// The selector of the button of the action `action` of the row with key `key` of the data table.
fn row_button(key: &str, action: &str) -> String {
    format!("{TABLE} tbody tr[data-key=\"{key}\"] [data-dt-action=\"{action}\"]")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_table_shows_the_products_and_searches_sorts_and_pages_them() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;

    // The rows the server wrote.
    shows(&tab, 10, "1").await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 10 of 40'")).await;
    tab.run("window.marker = 'kept'").await;

    // The search keeps the products of the garden, and «The Patient Gardener».
    tab.type_into(&by_path("tabs:products:crud:table:crud_search:search:text"), "garden")
        .await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 10 of 11'")).await;
    shows(&tab, 10, "2").await;

    // The price's header sorts them, the cheapest first, and the navigation pages.
    tab.click(&format!("{TABLE} th.number a.ant-data-table-sort")).await;
    shows(&tab, 10, "38").await;
    tab.click(&format!("{TABLE} [data-dt-action=\"_bails-next\"]")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 11 to 11 of 11'")).await;
    shows(&tab, 1, "26").await;

    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn in_a_narrow_window_each_column_keeps_a_sort_link_to_press() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;
    shows(&tab, 10, "1").await;
    tab.resize(800, 600).await;

    // The columns are scaled to the window (#1032), the price's to less than its header takes in any font (#1491).
    let links = format!("[...document.querySelectorAll('{TABLE} a.ant-data-table-sort')]");
    tab.wait_for(&format!(
        "{links}.length === 5 && {links}.some((link) => link.firstElementChild.scrollWidth > link.offsetWidth)"
    ))
    .await;
    tab.wait_for(&format!(
        "{links}.every((link) => {{ link.scrollIntoViewIfNeeded(true); const box = link.getBoundingClientRect(); \
         return box.width >= 12 && link.contains(document.elementFromPoint(box.left + box.width / 2, \
           box.top + box.height / 2)); }})"
    ))
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_grid_fills_its_rows_from_json_and_the_date_picker_is_one_field() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;
    shows(&tab, 10, "1").await;
    assert!(tab.has(&format!("{TABLE} [data-dt-rows]")).await);
    assert!(tab.has(".ant-data-table-column-chooser").await);
    tab.run("window.marker = 'kept'").await;

    // The next page comes as JSON, its cells filled by the module.
    tab.click(&format!("{TABLE} [data-dt-action=\"_bails-next\"]")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 11 to 20 of 40'")).await;
    shows(&tab, 10, "11").await;
    tab.wait_for(&format!(
        "document.querySelector('{} td[data-dt-field=\"name\"]')?.textContent !== ''",
        format!("{TABLE} tbody tr[data-key=\"11\"]").replace('\'', "\\'")
    ))
    .await;
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");

    // A row's «Edit» opens the dialog; its date picker is one field as high as the price's.
    tab.click(&row_button("11", "antilia-crud-edit")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    tab.wait_for(
        "byPath('tabs:products:crud:edit:form:fields:added')?.querySelector('.antilia-datepicker-field') != null",
    )
    .await;
    let look: Vec<f64> = tab
        .eval(
            "(() => { const picker = byPath('tabs:products:crud:edit:form:fields:added'); \
             const field = picker.querySelector('.antilia-datepicker-field').getBoundingClientRect(); \
             const text = getComputedStyle(picker.querySelector('.antilia-datepicker-text')); \
             const toggle = picker.querySelector('.antilia-datepicker-toggle').getBoundingClientRect(); \
             const price = document.getElementById('bails-tabs:products:crud:edit:form:fields:price').getBoundingClientRect(); \
             return [parseFloat(text.borderTopWidth), parseFloat(text.borderLeftWidth), \
               toggle.right <= field.right && toggle.top >= field.top && toggle.bottom <= field.bottom ? 1 : 0, \
               Math.abs(field.height - price.height), Math.abs(field.width - price.width)]; })()",
        )
        .await;
    assert_eq!(
        look[..3],
        [0.0, 0.0, 1.0],
        "one border, the calendar's button inside it"
    );
    assert!(look[3] <= 1.0, "as high as the price, {} px apart", look[3]);
    assert!(look[4] <= 1.0, "as wide as the price, {} px apart", look[4]);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn each_tabs_grid_has_what_the_json_grid_has_and_keeps_its_columns() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let json = browser.open(&server.url("/dynamic-data-table")).await;
    let controls = |table: &str| {
        format!(
            "[['input[type=\"search\"]', '.antilia-dropdown-toggle', '.ant-data-table-column-chooser', \
               '.ant-data-table-select-page', 'a.ant-data-table-export-csv', 'a.ant-data-table-export-xlsx', \
               '.antilia-col-resizer', '.antilia-col-mover', 'a.ant-data-table-sort', \
               'tbody tr[data-key] input[type=\"checkbox\"]', 'a.ant-data-table-icon-action'] \
              .filter((control) => !document.getElementById('{table}')?.querySelector(control))].flat().join()"
        )
    };
    let width = |table: &str| {
        format!(
            "document.getElementById('{table}').querySelector('input[type=\"search\"]').getBoundingClientRect().width"
        )
    };
    let grid = "bails-users:table";
    json.wait_for(&format!("{} === ''", controls(grid))).await;
    let field: f64 = json.eval(&width(grid)).await;

    for name in ["users", "orders", "products"] {
        let tab = browser.open(&server.url(&format!("/crud?tab={name}"))).await;
        let table = format!("bails-tabs:{name}:crud:table");
        tab.wait_for(&format!("{} === ''", controls(&table))).await;
        let own: f64 = tab.eval(&width(&table)).await;
        assert!(
            (own - field).abs() <= 1.0,
            "the search of {name} is {own} px wide, not {field}"
        );
    }

    let tab = started(&browser, &server).await;
    let columns = format!(
        "[...document.querySelectorAll('{TABLE} tr.ant-data-table-headers > th')] \
         .map((header) => header.dataset.dtColumnId).join()"
    );
    let first: String = tab.eval(&columns).await;
    let moved = first.replace("name,category", "category,name");
    assert_ne!(first, moved, "{first}");
    tab.run(&format!(
        "document.querySelector('{TABLE} th[data-dt-column-id=\"name\"] .antilia-col-mover').focus()"
    ))
    .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{columns} === '{moved}'")).await;
    tab.wait_for("!document.documentElement.classList.contains('bails-busy')")
        .await;
    let again = started(&browser, &server).await;
    again.wait_for(&format!("{columns} === '{moved}'")).await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn with_no_rows_the_table_shows_none() {
    // No products from the start.
    let server = Server::start(shop(products(database_with(&[]).await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;
    assert_eq!(tab.eval::<usize>(&format!("{KEYS}.length")).await, 0);
    assert!(tab.has(TABLE).await);
    browser.close().await;

    // A search that keeps none.
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;
    shows(&tab, 10, "1").await;
    tab.type_into(
        &by_path("tabs:products:crud:table:crud_search:search:text"),
        "nothing like it",
    )
    .await;
    tab.wait_for(&format!("{KEYS}.length === 0")).await;
    assert!(tab.has(TABLE).await);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_dialogs_create_edit_and_delete_a_product_and_keep_a_refused_form_open() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;
    shows(&tab, 10, "1").await;
    tab.run("window.marker = 'kept'").await;
    changes(&tab, "You have not changed anything since you opened the page.").await;

    // New: an empty dialog, its drop-down and date picker drawn by the server.
    tab.click(&format!("{TABLE} [data-dt-action=\"antilia-crud-new\"]"))
        .await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(tab.text(&by_path("tabs:products:crud:edit:title")).await, "New product");
    tab.wait_for("byPath('tabs:products:crud:edit:form:fields:category')?.querySelector(':scope > button') != null")
        .await;
    set(&tab, "bails-tabs:products:crud:edit:form:fields:name", "Flower pot").await;
    set(&tab, "bails-tabs:products:crud:edit:form:fields:price", "12.90").await;
    choose_category(&tab, "Garden").await;
    assert_eq!(
        tab.value(&by_id("bails-tabs:products:crud:edit:form:fields:category-control"))
            .await,
        "Garden"
    );
    set(
        &tab,
        "bails-tabs:products:crud:edit:form:fields:added-control",
        "2026-12-01",
    )
    .await;
    tab.click(&by_path("tabs:products:crud:edit:form:save")).await;
    notified(&tab, "“Flower pot” was added.").await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 10 of 41'")).await;
    changes(&tab, "Since you opened the page: added 1, saved 0, deleted 0.").await;

    // Edit: refused, the dialog stays open with the message; then saved.
    tab.click(&row_button("8", "antilia-crud-edit")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(
        tab.value(&by_path("tabs:products:crud:edit:form:fields:name")).await,
        "Kite"
    );
    set(&tab, "bails-tabs:products:crud:edit:form:fields:price", "0").await;
    tab.click(&by_path("tabs:products:crud:edit:form:save")).await;
    tab.wait_for(
        "byPath('tabs:products:crud:edit:form:messages')?.textContent\
         .includes('Price must be between 0.01 and 99,999.99.')",
    )
    .await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1, "the dialog stays open");
    set(&tab, "bails-tabs:products:crud:edit:form:fields:price", "17.50").await;
    tab.click(&by_path("tabs:products:crud:edit:form:save")).await;
    notified(&tab, "“Kite” was saved.").await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    tab.wait_for(&format!(
        "document.querySelector('{} td.number')?.textContent === '17.50'",
        format!("{TABLE} tbody tr[data-key=\"8\"]").replace('\'', "\\'")
    ))
    .await;

    // Delete: asked, then deleted.
    dismiss(&tab).await;
    tab.click(&row_button("3", "antilia-crud-delete")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(
        tab.text(&by_path("tabs:products:crud:delete:confirm:question")).await,
        "Delete “Chef's knife”? This cannot be undone."
    );
    tab.click(&by_path("tabs:products:crud:delete:confirm:yes")).await;
    notified(&tab, "“Chef's knife” was deleted.").await;
    tab.wait_for(&format!("{SHOWN} === 0 && !{KEYS}.includes('3')")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 10 of 40'")).await;
    changes(&tab, "Since you opened the page: added 1, saved 1, deleted 1.").await;

    assert_eq!(tab.eval::<String>("window.marker").await, "kept", "all by Ajax");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_product_saved_since_in_another_tab_is_not_overwritten_and_a_key_not_given_is_refused() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let mine = started(&browser, &server).await;
    shows(&mine, 10, "1").await;
    mine.click(&row_button("5", "antilia-crud-edit")).await;
    mine.wait_for(&format!("{SHOWN} === 1")).await;

    // Another tab saves the same product first.
    let theirs = started(&browser, &server).await;
    shows(&theirs, 10, "1").await;
    theirs.click(&row_button("5", "antilia-crud-edit")).await;
    theirs.wait_for(&format!("{SHOWN} === 1")).await;
    set(&theirs, "bails-tabs:products:crud:edit:form:fields:price", "9.99").await;
    theirs.click(&by_path("tabs:products:crud:edit:form:save")).await;
    notified(&theirs, "“Bread Baking Basics” was saved.").await;

    // Back in the first tab, which the browser draws again once it is in front.
    mine.page()
        .bring_to_front()
        .await
        .expect("the first tab comes to the front");
    set(&mine, "bails-tabs:products:crud:edit:form:fields:price", "30.00").await;
    mine.click(&by_path("tabs:products:crud:edit:form:save")).await;
    mine.wait_for(
        "byPath('tabs:products:crud:edit:form:messages')?.textContent\
         .includes('Someone else changed this record since you opened it')",
    )
    .await;
    assert_eq!(mine.eval::<usize>(SHOWN).await, 1, "the dialog stays open");
    mine.click(&by_path("tabs:products:crud:edit:form:cancel")).await;
    mine.wait_for(&format!("{SHOWN} === 0")).await;

    // A row whose key the page changed asks for a product the server did not give it.
    mine.run(&format!(
        "document.querySelector('{} tbody tr[data-key=\"2\"]').dataset.key = '999'",
        TABLE.replace('\'', "\\'")
    ))
    .await;
    mine.click(&row_button("999", "antilia-crud-edit")).await;
    notified(
        &mine,
        "This record is no longer in the list. The list was loaded again.",
    )
    .await;
    assert_eq!(mine.eval::<usize>(SHOWN).await, 0);
    shows(&mine, 10, "1").await;
    browser.close().await;
}

/// Whether `path` is the style sheet of the showcase's veil over a page loading, which only the widgets' scripts lift:
/// a browser without JavaScript reads its `<noscript>` sheet, which lifts it, but one whose scripts are blocked does
/// not, so these tests answer it `404` as well.
fn veil(path: &str) -> bool {
    path.starts_with("/_bails/widgets/page-loading-veil-") && path.ends_with(".css")
}

/// `router`, whose widgets' scripts are answered `404`, as when they do not load: the client starts, Advanced Widgets
/// does not.
fn without_widgets(router: Router) -> Router {
    router.layer(from_fn(|request: Request, next: Next| async move {
        let path = request.uri().path();
        if (path.starts_with("/_bails/widgets/") && path.ends_with(".js")) || veil(path) {
            return StatusCode::NOT_FOUND.into_response();
        }
        let response: Response = next.run(request).await;
        response
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn with_the_widgets_scripts_blocked_the_table_works_by_its_links() {
    let server = Server::start(without_widgets(shop(products(database().await)))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/crud?tab=products")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    assert_eq!(
        tab.eval::<Vec<String>>(KEYS).await,
        (1..=10).map(|key| key.to_string()).collect::<Vec<_>>()
    );
    let first = tab.eval::<String>("location.href").await;

    // Its header sorts by price and its navigation pages: links, the browser loading each new version.
    tab.click(&format!("{TABLE} th.number a.ant-data-table-sort")).await;
    let sorted = next_version(&tab, &first).await;
    assert_eq!(tab.eval::<Vec<String>>(KEYS).await[..3], ["32", "24", "16"]);
    tab.click(&format!("{TABLE} [data-dt-action=\"_bails-next\"]")).await;
    next_version(&tab, &sorted).await;
    tab.wait_for(&format!("{KEYS}.length === 10 && !{KEYS}.includes('32')"))
        .await;

    // The navigation searches by Ajax, once the typing pauses, and the table is rendered again.
    tab.run("window.marker = 'kept'").await;
    tab.type_into(&by_path("tabs:products:crud:table:crud_search:search:text"), "kitchen")
        .await;
    tab.wait_for(&format!(
        "{KEYS}.length === 10 && {KEYS}.every((key) => \
         ['3', '7', '11', '15', '19', '23', '27', '31', '35', '37', '39'].includes(key))"
    ))
    .await;
    assert_eq!(tab.eval::<String>("window.marker").await, "kept", "by Ajax");
    browser.close().await;
}

mod without_javascript {
    use http::HeaderValue;

    use super::*;
    use crate::no_client::{open, take_refused_scripts};

    /// `router`, whose pages let no script run, as a browser without JavaScript: neither the client nor the widgets.
    fn without_scripts(router: Router) -> Router {
        router.layer(from_fn(|request: Request, next: Next| async move {
            if veil(request.uri().path()) {
                return StatusCode::NOT_FOUND.into_response();
            }
            let mut response: Response = next.run(request).await;
            response
                .headers_mut()
                .insert("content-security-policy", HeaderValue::from_static("script-src 'none'"));
            response
        }))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
    async fn without_javascript_the_table_edits_and_deletes_with_links_and_posts() {
        let server = Server::start(without_scripts(shop(products(database().await)))).await;
        let (browser, tab) = open(&server, "/crud?tab=products").await;
        assert_eq!(tab.eval::<Vec<String>>(KEYS).await.len(), 10);
        let first = tab.eval::<String>("location.href").await;

        // A row's link opens the dialog, in the page loaded again.
        tab.click(&row_button("2", "antilia-crud-edit")).await;
        let opened = next_version(&tab, &first).await;
        tab.wait_for(&format!("{SHOWN} === 1")).await;
        assert_eq!(
            tab.value(&by_path("tabs:products:crud:edit:form:fields:name")).await,
            "Garden hose"
        );

        // Refused, the dialog is open again with the message; then saved, the message is in the panel.
        set(&tab, "bails-tabs:products:crud:edit:form:fields:price", "0").await;
        tab.click(&by_path("tabs:products:crud:edit:form:save")).await;
        let refused = next_version(&tab, &opened).await;
        tab.wait_for(
            "byPath('tabs:products:crud:edit:form:messages')?.textContent\
             .includes('Price must be between 0.01 and 99,999.99.')",
        )
        .await;
        assert_eq!(tab.eval::<usize>(SHOWN).await, 1);
        set(&tab, "bails-tabs:products:crud:edit:form:fields:price", "29.99").await;
        tab.click(&by_path("tabs:products:crud:edit:form:save")).await;
        let saved = next_version(&tab, &refused).await;
        tab.wait_for(&format!(
            "{SHOWN} === 0 && byPath('tabs:products:crud:messages')?.textContent\
             .includes('“Garden hose” was saved.')"
        ))
        .await;
        assert_eq!(
            tab.text(&format!("{TABLE} tbody tr[data-key=\"2\"] td.number")).await,
            "29.99"
        );

        // A row's link asks before deleting; «Delete» deletes.
        tab.click(&row_button("3", "antilia-crud-delete")).await;
        let asked = next_version(&tab, &saved).await;
        tab.wait_for(&format!("{SHOWN} === 1")).await;
        tab.click(&by_path("tabs:products:crud:delete:confirm:yes")).await;
        next_version(&tab, &asked).await;
        tab.wait_for("byPath('tabs:products:crud:messages')?.textContent.includes('“Chef\\'s knife” was deleted.')")
            .await;
        assert!(!tab.eval::<Vec<String>>(KEYS).await.contains(&"3".to_owned()));
        changes(&tab, "Since you opened the page: added 0, saved 1, deleted 1.").await;
        assert!(server.ajax().is_empty(), "no Ajax without the client");
        take_refused_scripts(&browser);
        browser.close().await;
    }
}

/// The JavaScript expression of whether the dialog of the panel at `panel` is the one on top: the element in the
/// middle of its frame is its own.
fn on_top(panel: &str) -> String {
    format!(
        "(() => {{ const dialog = byPath('{panel}:edit')?.querySelector('.modal-dialog'); if (!dialog) return false; \
         const box = dialog.getBoundingClientRect(); \
         return dialog.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)); }})()"
    )
}

/// Waits until the auto-complete of the order's or product's form at `path` shows `name` chosen.
async fn chosen(tab: &Tab, path: &str, name: &str) {
    tab.wait_for(&format!("byPath('{path}')?.textContent.includes({name:?})"))
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_dialogs_that_create_stack_over_the_order_and_choose_what_they_created() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/crud?tab=orders")).await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('.antilia-notifications') !== null")
        .await;
    let order = "tabs:orders:crud";

    tab.click("[id=\"bails-tabs:orders:crud:table\"] [data-dt-action=\"antilia-crud-new\"]")
        .await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(tab.text(&by_path(&format!("{order}:edit:title"))).await, "New order");

    // Level two: the user's plus, over the order.
    tab.click(&by_path(&format!("{order}:edit:form:fields:new_customer")))
        .await;
    tab.wait_for(&format!("{SHOWN} === 2")).await;
    tab.wait_for(&on_top("new_customer")).await;
    set(&tab, "bails-new_customer:edit:form:fields:name", "Iris Novak").await;
    set(&tab, "bails-new_customer:edit:form:fields:email", "iris@example.com").await;
    tab.click(&by_path("new_customer:edit:form:save")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    chosen(&tab, &format!("{order}:edit:form:fields:customer"), "Iris Novak").await;

    // Level three: the product's plus, then the warehouse's over it; Escape and Cancel close the one on top alone.
    tab.click(&by_path(&format!("{order}:edit:form:fields:new_product")))
        .await;
    tab.wait_for(&format!("{SHOWN} === 2")).await;
    tab.click(&by_path("new_product:edit:form:fields:new_warehouse")).await;
    tab.wait_for(&format!("{SHOWN} === 3")).await;
    tab.wait_for(&on_top("new_warehouse")).await;
    tab.press("Escape").await;
    tab.wait_for(&format!("{SHOWN} === 2")).await;
    tab.wait_for(&on_top("new_product")).await;
    tab.click(&by_path("new_product:edit:form:fields:new_warehouse")).await;
    tab.wait_for(&format!("{SHOWN} === 3")).await;
    tab.click(&by_path("new_warehouse:edit:form:cancel")).await;
    tab.wait_for(&format!("{SHOWN} === 2")).await;
    tab.click(&by_path("new_product:edit:form:fields:new_warehouse")).await;
    tab.wait_for(&format!("{SHOWN} === 3")).await;
    set(&tab, "bails-new_warehouse:edit:form:fields:name", "Airport").await;
    choose(&tab, "new_warehouse:edit:form:fields:city", "Santiago").await;
    tab.click(&by_path("new_warehouse:edit:form:save")).await;
    tab.wait_for(&format!("{SHOWN} === 2")).await;
    chosen(&tab, "new_product:edit:form:fields:warehouse", "Airport").await;

    tab.wait_for("byPath('new_product:edit:form:fields:category')?.querySelector(':scope > button') != null")
        .await;
    set(&tab, "bails-new_product:edit:form:fields:name", "Lantern").await;
    set(&tab, "bails-new_product:edit:form:fields:price", "19.90").await;
    choose_category_in(&tab, "new_product", "Garden").await;
    set(&tab, "bails-new_product:edit:form:fields:added-control", "2026-12-10").await;
    tab.click(&by_path("new_product:edit:form:save")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    tab.wait_for(&on_top(order)).await;
    chosen(&tab, &format!("{order}:edit:form:fields:product"), "Lantern").await;

    set(&tab, &format!("bails-{order}:edit:form:fields:quantity"), "3").await;
    tab.click(&by_path(&format!("{order}:edit:form:save"))).await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    notified(&tab, "“Lantern × 3” was added.").await;
    changes(&tab, "Since you opened the page: added 4, saved 0, deleted 0.").await;
    browser.close().await;
}
