//! The CRUD panel (#155) in a browser, on the crud example's products in SQLite: the data table of Advanced Widgets
//! shows them, and the server's table, which a style sheet shows until that one has drawn its rows, is hidden, with
//! rows and with none; the dialogs create, edit and delete a product, keep a refused form open, refuse to overwrite a
//! product saved since in another tab, and a key the browser was not given gets a warning. With the widgets' scripts
//! blocked the server's table shows and pages, sorts and searches by Ajax; without JavaScript its links and the
//! dialogs' forms do it all, the browser loading each new version of the page. The line above the panel counts what
//! the panel announces it wrote (#185), by Ajax and without JavaScript.

use axum::Router;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use crud::Products;
use crud::product::{database, database_with, products};
use http::{HeaderValue, StatusCode};

use crate::no_client::{next_version, open, take_refused_scripts};

/// The selector of the data table of Advanced Widgets.
const TABLE: &str = "[id=\"bails-products:table\"]";

/// The selector of the server's table.
const PLAIN: &str = "[id=\"bails-products:plain\"]";

/// The JavaScript expression of the keys of the rows the data table of Advanced Widgets shows, in order.
const KEYS: &str = "Array.from(document.querySelectorAll('[id=\"bails-products:table\"] tbody tr[data-key]'), \
                    (row) => row.dataset.key)";

/// The JavaScript expression of the keys of the rows the server's table shows, in order.
const PLAIN_KEYS: &str = "Array.from(document.querySelectorAll('[id=\"bails-products:plain\"] > tbody > tr[id]'), \
                          (row) => row.id.slice('bails-products:plain:rows:'.length))";

/// The JavaScript expression of the text of the navigation of the data table of Advanced Widgets.
const LABEL: &str =
    "document.querySelector('[id=\"bails-products:table\"] [data-bails-navigation=\"label\"]')?.textContent";

/// The JavaScript expression of the number of dialogs shown: their overlays in the page, not hidden.
const SHOWN: &str =
    "[...document.querySelectorAll('.modal-dialog-overlay')].filter((overlay) => !overlay.hidden).length";

/// The JavaScript expression of the texts of the notifications shown.
const NOTIFIED: &str = "[...document.querySelectorAll('.antilia-notification-body')].map((body) => body.textContent)";

/// Waits until the line above the panel says `text`.
async fn changes(tab: &Tab, text: &str) {
    tab.wait_for(&format!(
        "document.getElementById('bails-changes')?.textContent === {text:?}"
    ))
    .await;
}

/// The JavaScript expression of the computed `display` of the element `selector` names.
fn display(selector: &str) -> String {
    format!("getComputedStyle(document.querySelector('{selector}')).display")
}

/// The application on `products`, as its `main.rs` serves it.
fn shop(products: Products) -> Router {
    Router::new().bails(crud::app(Mode::Development, products))
}

/// Opens the shop of `server`, once the client and the widgets started and the data table drew its rows.
async fn started(browser: &Browser, server: &Server) -> Tab {
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for(
        "window.Bails !== undefined && document.querySelector('.antilia-notifications') !== null \
         && document.querySelector('tr.antilia-crud-waiting') === null",
    )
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
    let wrapper = by_id("bails-products:edit:form:fields:category");
    tab.click(&format!("{wrapper} > button")).await;
    let options = format!(
        "Array.from(document.querySelectorAll('{} [role=\"option\"]'))",
        wrapper.replace('\'', "\\'")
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

/// The selector of the button of the action `action` of the row with key `key` of the data table.
fn row_button(key: &str, action: &str) -> String {
    format!("{TABLE} tbody tr[data-key=\"{key}\"] [data-dt-action=\"{action}\"]")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_data_table_shows_the_products_and_the_server_s_table_is_hidden() {
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;

    // Once the data table drew its rows, it alone shows.
    shows(&tab, 10, "1").await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 10 of 40'")).await;
    assert_eq!(tab.eval::<String>(&display(PLAIN)).await, "none");
    assert_ne!(tab.eval::<String>(&display(TABLE)).await, "none");
    assert_eq!(
        tab.eval::<Vec<String>>(PLAIN_KEYS).await.len(),
        10,
        "the server's rows are in the page, hidden"
    );
    tab.run("window.marker = 'kept'").await;

    // The search keeps the products of the garden, and «The Patient Gardener».
    tab.type_into(&by_id("bails-products:toolbar:search:text"), "garden")
        .await;
    tab.click(&by_id("bails-products:toolbar:search:find")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 10 of 11'")).await;
    shows(&tab, 10, "2").await;

    // The price's header sorts them, the cheapest first, and the navigation pages.
    tab.click(&format!("{TABLE} th.number a.ant-data-table-sort")).await;
    shows(&tab, 10, "38").await;
    tab.click(&format!("{TABLE} [data-dt-action=\"_bails-next\"]")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 11 to 11 of 11'")).await;
    shows(&tab, 1, "26").await;
    assert_eq!(tab.eval::<String>(&display(PLAIN)).await, "none");

    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn with_no_rows_the_data_table_shows_and_the_server_s_table_stays_hidden() {
    // No products from the start: the data table draws none.
    let server = Server::start(shop(products(database_with(&[]).await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;
    assert_eq!(tab.eval::<usize>(&format!("{KEYS}.length")).await, 0);
    assert_eq!(tab.eval::<String>(&display(PLAIN)).await, "none");
    assert_ne!(tab.eval::<String>(&display(TABLE)).await, "none");
    browser.close().await;

    // A search that keeps none.
    let server = Server::start(shop(products(database().await))).await;
    let browser = Browser::launch().await;
    let tab = started(&browser, &server).await;
    shows(&tab, 10, "1").await;
    tab.type_into(&by_id("bails-products:toolbar:search:text"), "nothing like it")
        .await;
    tab.click(&by_id("bails-products:toolbar:search:find")).await;
    tab.wait_for(&format!("{KEYS}.length === 0")).await;
    assert_eq!(tab.eval::<String>(&display(PLAIN)).await, "none");
    assert_ne!(tab.eval::<String>(&display(TABLE)).await, "none");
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
    changes(&tab, "You have not changed any product since you opened the page.").await;

    // New: an empty dialog, its drop-down and date picker drawn by Advanced Widgets.
    tab.click(&by_id("bails-products:toolbar:new")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(tab.text(&by_id("bails-products:edit:title")).await, "New product");
    tab.wait_for(&format!(
        "document.querySelector('{} > button') !== null",
        by_id("bails-products:edit:form:fields:category").replace('\'', "\\'")
    ))
    .await;
    set(&tab, "bails-products:edit:form:fields:name", "Flower pot").await;
    set(&tab, "bails-products:edit:form:fields:price", "12.90").await;
    choose_category(&tab, "Garden").await;
    assert_eq!(
        tab.value(&by_id("bails-products:edit:form:fields:category-control"))
            .await,
        "Garden"
    );
    set(&tab, "bails-products:edit:form:fields:added-control", "2026-12-01").await;
    tab.click(&by_id("bails-products:edit:form:save")).await;
    notified(&tab, "“Flower pot” was added.").await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    tab.wait_for(&format!("{LABEL} === 'Showing 1 to 10 of 41'")).await;
    changes(&tab, "Since you opened the page: added 1, saved 0, deleted 0.").await;

    // Edit: refused, the dialog stays open with the message; then saved.
    tab.click(&row_button("8", "antilia-crud-edit")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(tab.value(&by_id("bails-products:edit:form:fields:name")).await, "Kite");
    set(&tab, "bails-products:edit:form:fields:price", "0").await;
    tab.click(&by_id("bails-products:edit:form:save")).await;
    tab.wait_for(
        "document.getElementById('bails-products:edit:form:messages')?.textContent\
         .includes('Price must be between 0.01 and 99999.99.')",
    )
    .await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1, "the dialog stays open");
    set(&tab, "bails-products:edit:form:fields:price", "17.50").await;
    tab.click(&by_id("bails-products:edit:form:save")).await;
    notified(&tab, "“Kite” was saved.").await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    tab.wait_for(&format!(
        "document.querySelector('{} td.number')?.textContent === '17.50'",
        format!("{TABLE} tbody tr[data-key=\"8\"]").replace('\'', "\\'")
    ))
    .await;

    // Delete: asked, then deleted.
    tab.click(&row_button("3", "antilia-crud-delete")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(
        tab.text(&by_id("bails-products:delete:confirm:question")).await,
        "Delete “Chef's knife”?"
    );
    tab.click(&by_id("bails-products:delete:confirm:yes")).await;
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
    set(&theirs, "bails-products:edit:form:fields:price", "9.99").await;
    theirs.click(&by_id("bails-products:edit:form:save")).await;
    notified(&theirs, "“Bread Baking Basics” was saved.").await;

    // Back in the first tab, which the browser draws again once it is in front.
    mine.page()
        .bring_to_front()
        .await
        .expect("the first tab comes to the front");
    set(&mine, "bails-products:edit:form:fields:price", "30.00").await;
    mine.click(&by_id("bails-products:edit:form:save")).await;
    mine.wait_for(
        "document.getElementById('bails-products:edit:form:messages')?.textContent\
         .includes('Someone else changed this record since you opened it')",
    )
    .await;
    assert_eq!(mine.eval::<usize>(SHOWN).await, 1, "the dialog stays open");
    mine.click(&by_id("bails-products:edit:form:cancel")).await;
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

/// `router`, whose widgets' scripts are answered `404`, as when they do not load: the client starts, Advanced Widgets
/// does not.
fn without_widgets(router: Router) -> Router {
    router.layer(from_fn(|request: Request, next: Next| async move {
        let path = request.uri().path();
        if path.starts_with("/_bails/widgets/") && path.ends_with(".js") {
            return StatusCode::NOT_FOUND.into_response();
        }
        let response: Response = next.run(request).await;
        response
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn with_the_widgets_scripts_blocked_the_server_s_table_shows_and_works() {
    let server = Server::start(without_widgets(shop(products(database().await)))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;

    // The data table never drew its rows: the server's table shows, the other is hidden.
    assert!(tab.has("tr.antilia-crud-waiting").await);
    assert_ne!(tab.eval::<String>(&display(PLAIN)).await, "none");
    assert_eq!(tab.eval::<String>(&display(TABLE)).await, "none");
    assert_eq!(
        tab.eval::<Vec<String>>(PLAIN_KEYS).await,
        (1..=10).map(|key| key.to_string()).collect::<Vec<_>>()
    );
    tab.run("window.marker = 'kept'").await;

    // Its header sorts by price, its navigation pages, and the toolbar searches, by Ajax.
    tab.click(&by_id("bails-products:plain:top:headers:price")).await;
    tab.wait_for(&format!("{PLAIN_KEYS}[0] === '32'")).await;
    assert_eq!(tab.eval::<Vec<String>>(PLAIN_KEYS).await[..3], ["32", "24", "16"]);
    tab.click(&by_id("bails-products:plain:top:navigation:next")).await;
    tab.wait_for(&format!("{PLAIN_KEYS}.length === 10 && !{PLAIN_KEYS}.includes('32')"))
        .await;
    tab.type_into(&by_id("bails-products:toolbar:search:text"), "kitchen")
        .await;
    tab.click(&by_id("bails-products:toolbar:search:find")).await;
    tab.wait_for(&format!(
        "{PLAIN_KEYS}.length === 10 && {PLAIN_KEYS}.every((key) => \
         ['3', '7', '11', '15', '19', '23', '27', '31', '35', '37', '39'].includes(key))"
    ))
    .await;
    assert_ne!(tab.eval::<String>(&display(PLAIN)).await, "none");
    assert_eq!(tab.eval::<String>("window.marker").await, "kept", "all by Ajax");
    browser.close().await;
}

/// `router`, whose pages let no script run, as a browser without JavaScript: neither the client nor the widgets.
fn without_scripts(router: Router) -> Router {
    router.layer(from_fn(|request: Request, next: Next| async move {
        let mut response: Response = next.run(request).await;
        response
            .headers_mut()
            .insert("content-security-policy", HeaderValue::from_static("script-src 'none'"));
        response
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_javascript_the_server_s_table_edits_and_deletes_with_links_and_posts() {
    let server = Server::start(without_scripts(shop(products(database().await)))).await;
    let (browser, tab) = open(&server, "/").await;
    assert_ne!(tab.eval::<String>(&display(PLAIN)).await, "none");
    assert_eq!(tab.eval::<String>(&display(TABLE)).await, "none");
    let first = tab.eval::<String>("location.href").await;

    // A row's link opens the dialog, in the page loaded again.
    tab.click(&format!("{} a.antilia-crud-edit", by_id("bails-products:plain:rows:2")))
        .await;
    let opened = next_version(&tab, &first).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(
        tab.value(&by_id("bails-products:edit:form:fields:name")).await,
        "Garden hose"
    );

    // Refused, the dialog is open again with the message; then saved, the message is in the panel.
    set(&tab, "bails-products:edit:form:fields:price", "0").await;
    tab.click(&by_id("bails-products:edit:form:save")).await;
    let refused = next_version(&tab, &opened).await;
    tab.wait_for(
        "document.getElementById('bails-products:edit:form:messages')?.textContent\
         .includes('Price must be between 0.01 and 99999.99.')",
    )
    .await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1);
    set(&tab, "bails-products:edit:form:fields:price", "29.99").await;
    tab.click(&by_id("bails-products:edit:form:save")).await;
    let saved = next_version(&tab, &refused).await;
    tab.wait_for(&format!(
        "{SHOWN} === 0 && document.getElementById('bails-products:messages')?.textContent\
         .includes('“Garden hose” was saved.')"
    ))
    .await;
    assert_eq!(tab.text(&by_id("bails-products:plain:rows:2:price")).await, "29.99");

    // A row's link asks before deleting; «Delete» deletes.
    tab.click(&format!(
        "{} a.antilia-crud-delete",
        by_id("bails-products:plain:rows:3")
    ))
    .await;
    let asked = next_version(&tab, &saved).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    tab.click(&by_id("bails-products:delete:confirm:yes")).await;
    next_version(&tab, &asked).await;
    tab.wait_for(
        "document.getElementById('bails-products:messages')?.textContent.includes('“Chef\\'s knife” was deleted.')",
    )
    .await;
    assert!(!tab.eval::<Vec<String>>(PLAIN_KEYS).await.contains(&"3".to_owned()));
    changes(&tab, "Since you opened the page: added 0, saved 1, deleted 1.").await;
    assert!(server.ajax().is_empty(), "no Ajax without the client");
    take_refused_scripts(&browser);
    browser.close().await;
}
