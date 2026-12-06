//! The inputs of Advanced Widgets (#64) in a browser, on the booking example: the date picker's calendar picks a day,
//! the auto-complete shows the guests the server finds for what is typed and takes one, the drop-down chooses a
//! country, and the form books with what each input holds; a refused form keeps the guest with its name.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Tab, by_id, by_path};

/// The selector of the wrapper of the booking form's input `field`.
fn input(field: &str) -> String {
    by_path(&format!("page:form:{field}"))
}

/// Clicks the option of the open list of the input `field` whose text is `text`, once it is there.
async fn choose(tab: &Tab, field: &str, text: &str) {
    let options = format!(
        "Array.from(document.querySelectorAll('{} [role=\"option\"]'))",
        input(field).replace('\\', "\\\\").replace('\'', "\\'")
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_inputs_pick_a_date_and_a_guest_the_server_finds_and_the_form_books_them() {
    let server = bails_browser_tests::Server::start(Router::new().bails(booking::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for(
        "document.getElementById('bails-page:form:guest-control')?.getAttribute('aria-hidden') === 'true' && \
         document.getElementById('bails-page:form:country-control')?.getAttribute('aria-hidden') === 'true'",
    )
    .await;

    // A refused form keeps the guest chosen, with its name.
    tab.type_into(&format!("{} input[role=\"combobox\"]", input("guest")), "mari")
        .await;
    choose(&tab, "guest", "Mariana Paz").await;
    let guest = format!(
        "document.querySelector('{} input[name]').value",
        input("guest").replace('\\', "\\\\").replace('\'', "\\'")
    );
    assert_eq!(
        tab.eval::<String>(&guest).await,
        r#"[{"id":"16","label":"Mariana Paz"}]"#
    );
    tab.click(&by_path("page:form:book")).await;
    tab.wait_for("document.querySelectorAll('[id=\"bails-page:messages\"] li').length === 2")
        .await;
    assert_eq!(
        tab.eval::<Vec<String>>(
            "Array.from(document.querySelectorAll('[id=\"bails-page:messages\"] li'), (li) => li.textContent)"
        )
        .await,
        ["Country is required.", "Arrival is required."]
    );
    tab.wait_for(&format!(
        "document.querySelector('{} [data-id=\"16\"]')?.textContent.includes('Mariana Paz')",
        input("guest").replace('\\', "\\\\").replace('\'', "\\'")
    ))
    .await;

    // The calendar opens on the month of the first day it takes, and picks a day.
    tab.click(&format!("{} button", input("arrival"))).await;
    // the open calendar is raised into the page's layer, out of the wrapper
    tab.click("[role=\"dialog\"] [data-value=\"2027-01-14\"]").await;
    let arrival = format!(
        "document.querySelector('{} input[name]').value",
        input("arrival").replace('\\', "\\\\").replace('\'', "\\'")
    );
    assert_eq!(tab.eval::<String>(&arrival).await, "2027-01-14");

    // The drop-down chooses a country among those of its continent's group.
    tab.click(&format!("{} > button", input("country"))).await;
    choose(&tab, "country", "Panama").await;
    assert_eq!(tab.value(&by_id("bails-page:form:country-control")).await, "PA");

    // The form books what each input holds.
    tab.click(&by_path("page:form:book")).await;
    tab.wait_for("byPath('page:summary').textContent.startsWith('Mariana Paz')")
        .await;
    assert_eq!(
        tab.text(&by_path("page:summary")).await,
        "Mariana Paz; from Panama; arriving January 14, 2027; extras: Breakfast"
    );

    browser.close().await;
}
