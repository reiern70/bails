//! The showcase (#449) in a browser.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};

async fn page(path: &str) -> (Server, Browser, Tab) {
    let server = Server::start(Router::new().bails(showcase::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url(path)).await;
    started(&tab).await;
    (server, browser, tab)
}

/// Waits until the widgets started.
async fn started(tab: &Tab) {
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         [...document.querySelectorAll('select.antilia-dropdown-native, input.antilia-datepicker-native')]\
         .every((field) => field.getAttribute('aria-hidden') === 'true')",
    )
    .await;
}

fn opened(path: &str) -> String {
    format!("byPath({path:?})?.querySelector(':scope > .modal-dialog-overlay')?.hidden === false")
}

/// Chooses the option starting with `text`.
async fn choose(tab: &Tab, path: &str, text: &str) {
    tab.click(&by_id(&format!("bails-{path}-control-toggle"))).await;
    let id: String = tab
        .eval(&format!(
            "[...document.querySelectorAll('[id^=\"bails-{path}-control-option-\"]')]\
             .find((option) => option.textContent.trim().startsWith({text:?})).id"
        ))
        .await;
    tab.click(&by_id(&id)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_home_page_previews_the_demo_pointed_at_and_tells_its_details() {
    let (_server, browser, tab) = page("/").await;

    tab.wait_for("document.querySelector('.index__preview').classList.contains('index__preview--ready')")
        .await;
    tab.wait_for("document.querySelector('.index__preview-name').textContent === 'Address Book'")
        .await;
    tab.hover(&by_path("categories:forms:demos:dropdown:entry")).await;
    tab.wait_for("document.querySelector('.index__preview-name').textContent === 'Dropdown'")
        .await;
    assert!(
        tab.eval::<bool>(
            "document.querySelector('.index__preview-description').textContent.startsWith('A drop-down in the colors')"
        )
        .await
    );

    tab.click(&by_path("categories:forms:demos:dropdown:details_open"))
        .await;
    tab.wait_for(&opened("details")).await;
    tab.wait_for("byPath('details:details_title').textContent === 'Dropdown'")
        .await;
    assert_eq!(
        tab.eval::<String>("byPath('details:details_go').getAttribute('href')")
            .await,
        "/dropdown"
    );

    tab.press("Escape").await;
    tab.click(&by_path("runs_where_open")).await;
    tab.wait_for(&opened("runs_where")).await;
    assert_eq!(
        tab.eval::<usize>("byPath('runs_where').querySelectorAll('tbody tr').length")
            .await,
        showcase::catalog::DEMOS.len()
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_theme_and_a_language_chosen_load_the_page_anew_in_them() {
    let (_server, browser, tab) = page("/dropdown").await;

    choose(&tab, "theme", "Dark").await;
    tab.wait_for("document.documentElement.classList.contains('antilia-theme-dark')")
        .await;
    started(&tab).await;

    choose(&tab, "language", "Español").await;
    tab.wait_for("document.documentElement.lang === 'es'").await;
    started(&tab).await;
    tab.wait_for("byPath('demo_title').textContent === 'Lista desplegable'")
        .await;
    assert!(
        tab.eval::<bool>("document.documentElement.classList.contains('antilia-theme-dark')")
            .await,
        "the theme stays"
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_drop_downs_are_told_below_the_form_and_a_unit_is_chosen_in_a_dialog() {
    let (_server, browser, tab) = page("/dropdown").await;

    choose(&tab, "form:size", "XL").await;
    tab.wait_for("byPath('choices').textContent.startsWith('Size XL, country Germany')")
        .await;
    choose(&tab, "form:skills", "SQL").await;
    tab.wait_for("byPath('choices').textContent.includes('skills: Rust, Bails, SQL')")
        .await;

    tab.click(&by_path("choose_unit")).await;
    tab.wait_for(&opened("unit_dialog")).await;
    choose(&tab, "unit_dialog:unit_form:unit_choice", "Kilowatt-hour").await;
    tab.click(&by_path("unit_dialog:unit_form:choose")).await;
    tab.wait_for("byPath('unit').textContent.startsWith('Unit of measure: Kilowatt-hour (kWh)')")
        .await;
    tab.wait_for(&format!("!({})", opened("unit_dialog"))).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_dates_are_told_below_the_form_and_the_calendars_take_the_locale_chosen() {
    let (_server, browser, tab) = page("/date-picker").await;

    tab.click(&format!("{} .antilia-datepicker-toggle", by_id("bails-form:born")))
        .await;
    tab.wait_for("document.getElementById('bails-form:born-control-calendar').matches(':popover-open')")
        .await;
    tab.click(&format!(
        "{} [data-value=\"1990-05-20\"]",
        by_id("bails-form:born-control-calendar")
    ))
    .await;
    tab.wait_for("byPath('choices').textContent.startsWith('Born May 20, 1990;')")
        .await;

    // German calendars start on Monday.
    let first_day =
        "document.getElementById('bails-form:born-control-calendar').querySelector('th').getAttribute('abbr')";
    let before: String = tab.eval(first_day).await;
    assert_eq!(before, "Sunday");
    choose(&tab, "form:calendar_locale", "German").await;
    started(&tab).await;
    tab.click(&format!("{} .antilia-datepicker-toggle", by_id("bails-form:born")))
        .await;
    tab.wait_for("document.getElementById('bails-form:born-control-calendar').matches(':popover-open')")
        .await;
    let after: String = tab.eval(first_day).await;
    assert_eq!(after, "Monday", "the first day of the week changes with the locale");
    assert!(browser.take_violations().is_empty());
}
