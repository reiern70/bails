//! The looks of a framework of CSS (#223) on the booking example: the look chosen in its `LookChoice` loads the page
//! anew with the framework's style sheet before every other, and the widgets the browser draws take the framework's
//! classes; back in Antilia's look, the page loads anew without the framework's sheet, and nothing of it is left.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};

/// The JavaScript expression of the URLs of the page's style sheets, in their order.
const SHEETS: &str = "Array.from(document.querySelectorAll('link[rel=\"stylesheet\"]')).map((link) => link.href)";

/// The JavaScript expression of Bootstrap's blue, a variable its sheet puts on the root: empty without the sheet.
const BOOTSTRAP_BLUE: &str = "getComputedStyle(document.documentElement).getPropertyValue('--bs-blue')";

/// Waits until the page's widgets are drawn: the country's drop-down has its toggle.
async fn started(tab: &Tab) {
    tab.wait_for(&format!(
        "window.Bails !== undefined && document.querySelector('{} .antilia-dropdown-toggle') !== null",
        by_id("bails-page:form:country")
    ))
    .await;
}

/// Chooses the look whose text is `text` in the look choice, and waits until the page that loaded anew is in `name`.
async fn choose(tab: &Tab, text: &str, name: &str) {
    tab.click(&format!("{} > button", by_id("bails-page:look"))).await;
    let options = "Array.from(document.querySelectorAll('[id=\"bails-page:look\"] [role=\"option\"]'))";
    tab.wait_for(&format!(
        "{options}.some((option) => option.textContent.trim() === '{text}')"
    ))
    .await;
    tab.run(&format!(
        "{options}.find((option) => option.textContent.trim() === '{text}').click()"
    ))
    .await;
    tab.wait_for(&format!("document.body.getAttribute('data-antilia-look') === '{name}'"))
        .await;
    started(tab).await;
}

/// The classes of the country's drop-down toggle, which the browser draws in the page's look.
async fn toggle(tab: &Tab) -> String {
    tab.eval(&format!(
        "document.querySelector('{} .antilia-dropdown-toggle').className",
        by_id("bails-page:form:country")
    ))
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_look_of_a_framework_brings_its_sheet_and_antilias_takes_it_away() {
    let server = Server::start(Router::new().bails(booking::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    started(&tab).await;
    let sheets: Vec<String> = tab.eval(SHEETS).await;
    assert!(
        !sheets.iter().any(|sheet| sheet.contains("/frameworks/")),
        "Antilia's look needs no framework: {sheets:?}"
    );
    assert!(!toggle(&tab).await.contains("form-select"));

    // Bootstrap's look: its sheet first, and the drop-down a Bootstrap select.
    choose(&tab, "Bootstrap", "bootstrap").await;
    let sheets: Vec<String> = tab.eval(SHEETS).await;
    assert!(
        sheets
            .first()
            .is_some_and(|sheet| sheet.contains("/_bails/frameworks/bootstrap.min-")),
        "Bootstrap's sheet goes first: {sheets:?}"
    );
    assert!(
        toggle(&tab)
            .await
            .split_whitespace()
            .any(|class| class == "form-select"),
        "the drop-down is drawn in Bootstrap's look: {}",
        toggle(&tab).await
    );
    // Bootstrap's own rules apply: its variables are on the root.
    assert_eq!(tab.eval::<String>(BOOTSTRAP_BLUE).await.trim(), "#0d6efd");

    // Back to Antilia's: no framework's sheet, and the drop-down Antilia's alone.
    choose(&tab, "Antilia", "antilia").await;
    let sheets: Vec<String> = tab.eval(SHEETS).await;
    assert!(
        !sheets.iter().any(|sheet| sheet.contains("/frameworks/")),
        "no framework's sheet is left: {sheets:?}"
    );
    assert!(
        !tab.eval::<bool>(
            "Array.from(document.styleSheets).some((sheet) => (sheet.href || '').includes('/frameworks/'))"
        )
        .await,
        "the document has no framework's sheet"
    );
    assert!(!toggle(&tab).await.contains("form-select"));
    assert_eq!(
        tab.eval::<String>(BOOTSTRAP_BLUE).await,
        "",
        "none of Bootstrap's rules is left"
    );
    // Closing the browser fails the test if the framework's sheet broke the Content Security Policy.
    browser.close().await;
}
