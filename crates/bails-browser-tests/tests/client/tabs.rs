//! The tabs of Advanced Widgets (#65) in a browser, on the account example: the tabs start with the page, a click on a
//! tab shows its panel, which the answer of its event brings, takes the panel left out and puts the tab into the
//! address bar, without loading the page; a handler in a panel updates it; and the page opens at the tab its URL names.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};

/// The JavaScript expression of the element of the panel of tab `key`.
fn panel(key: &str) -> String {
    format!("document.getElementById('bails-tabs:{key}')")
}

/// Waits until the tabs show tab `key`: its link is chosen, its panel shown and rendered, the others hidden.
async fn shows(tab: &Tab, key: &str) {
    tab.wait_for(&format!(
        "document.getElementById('bails-tabs-tab-{key}').getAttribute('aria-selected') === 'true' && \
         !{panel}.hidden && !{panel}.hasAttribute('data-load') && !{panel}.hasAttribute('aria-busy') && \
         Array.from(document.querySelectorAll('#bails-tabs .antilia-tabs-panel'))\
             .every((other) => other === {panel} || other.hidden)",
        panel = panel(key)
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_tab_clicked_shows_its_panel_by_ajax_and_goes_into_the_address_bar() {
    let server = Server::start(Router::new().bails(account::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;

    // The tabs start with the page, at the first tab, with the menu of all tabs.
    tab.wait_for("document.querySelector('#bails-tabs .antilia-tabs-overflow-button') !== null")
        .await;
    shows(&tab, "profile").await;
    assert_eq!(tab.text(&by_id("bails-tabs:profile:name")).await, "Ada Lovelace");
    assert!(
        tab.eval::<bool>(&format!("{}.hasAttribute('data-load')", panel("plan")))
            .await
    );
    tab.run("window.marker = 'kept'").await;

    // A click on the plan's tab brings its panel, and empties the profile's, without loading the page.
    tab.click(&by_id("bails-tabs-tab-plan")).await;
    shows(&tab, "plan").await;
    assert_eq!(tab.text(&by_id("bails-tabs:plan:current")).await, "Free");
    assert!(
        !tab.has(&by_id("bails-tabs:profile:name")).await,
        "the panel left is out of the page"
    );
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");
    assert_eq!(
        tab.eval::<String>("location.pathname + location.search.replace(/&s=.*/, '')")
            .await,
        "/?tab=plan"
    );

    // A link in the panel updates it.
    tab.click(&by_id("bails-tabs:plan:upgrade")).await;
    tab.wait_for("document.getElementById('bails-tabs:plan:current').textContent === 'Pro'")
        .await;

    // The invoices' tab shows the invoice the upgrade added.
    tab.click(&by_id("bails-tabs-tab-invoices")).await;
    shows(&tab, "invoices").await;
    assert_eq!(tab.text(&by_id("bails-tabs:invoices:rows:0:what")).await, "Pro plan");

    // Back to the plan, rendered again, by the keyboard: the arrow keys move between the tabs.
    tab.run("document.getElementById('bails-tabs-tab-invoices').focus()")
        .await;
    tab.press("ArrowLeft").await;
    shows(&tab, "plan").await;
    assert_eq!(tab.text(&by_id("bails-tabs:plan:current")).await, "Pro");
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");

    // The page loaded again opens at the tab its URL names.
    tab.run("location.reload()").await;
    tab.wait_for("window.marker === undefined && window.Bails !== undefined")
        .await;
    shows(&tab, "plan").await;
    assert_eq!(tab.text(&by_id("bails-tabs:plan:current")).await, "Pro");

    let other = browser.open(&server.url("/?tab=invoices")).await;
    shows(&other, "invoices").await;
    assert_eq!(other.text(&by_id("bails-tabs:invoices:none")).await, "No invoices yet.");
}
