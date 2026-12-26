//! The showcase (#449) in a browser.

use std::sync::atomic::{AtomicUsize, Ordering};

use antilia_widgets::table::RowsPush;
use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use bails::Mode;
use bails::socket::SOCKET_PATH;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path, eventually, saved};
use chromiumoxide::cdp::browser_protocol::emulation::{
    ClearDeviceMetricsOverrideParams, SetDeviceMetricsOverrideParams,
};
use chromiumoxide::cdp::browser_protocol::input::{DispatchMouseEventParams, DispatchMouseEventType};
use chromiumoxide::layout::Point;
use chromiumoxide::page::ScreenshotParams;

use crate::file_fields::{PNG, choose as chosen};

async fn page(path: &str) -> (Server, Browser, Tab) {
    let server = Server::start(Router::new().bails(showcase::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url(path)).await;
    started(&tab).await;
    (server, browser, tab)
}

/// The resumable uploads' page over a store of its own, since the store's limit counts what every run left in it.
async fn uploads_page() -> (Server, Browser, Tab, Scratch) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-browser-uploads-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let folder = Scratch(folder);
    let app = showcase::app_keeping_uploads(Mode::Development, &folder.0);
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/resumable-upload")).await;
    started(&tab).await;
    (server, browser, tab, folder)
}

/// A folder removed when dropped.
struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Waits until the widgets started and the veil over the page loading is lifted (#420).
async fn started(tab: &Tab) {
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         !document.documentElement.classList.contains('antilia-page-loading') && \
         !document.documentElement.classList.contains('bails-busy') && \
         [...document.querySelectorAll('select.antilia-dropdown-native, \
         input.antilia-datepicker-native:not([type=time]), input.antilia-autocomplete-native')]\
         .every((field) => field.getAttribute('aria-hidden') === 'true')",
    )
    .await;
}

/// The JavaScript expression of whether no request waits or is on its way: until then the veil may take a click.
const IDLE: &str = "!document.documentElement.classList.contains('bails-busy')";

fn opened(path: &str) -> String {
    format!("byPath({path:?})?.querySelector(':scope > .modal-dialog-overlay')?.hidden === false")
}

/// The JavaScript expression of whether the floating panel at `path` is open.
fn floating(path: &str) -> String {
    format!("byPath({path:?})?.querySelector(':scope > .antilia-floating-overlay-window') != null")
}

/// Chooses the option starting with `text`.
async fn choose(tab: &Tab, path: &str, text: &str) {
    choose_in(tab, &format!("bails-{path}"), text).await;
}

/// Chooses the option starting with `text` of the drop-down whose `<select>` has the id `select`.
async fn choose_in(tab: &Tab, select: &str, text: &str) {
    tab.wait_for(IDLE).await;
    tab.click(&by_id(&format!("{select}-control-toggle"))).await;
    let id: String = tab
        .eval(&format!(
            "[...document.querySelectorAll('[id^=\"{select}-control-option-\"]')]\
             .find((option) => option.textContent.trim().startsWith({text:?})).id"
        ))
        .await;
    tab.click(&by_id(&id)).await;
    tab.wait_for(IDLE).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_home_page_previews_the_demo_pointed_at_and_tells_its_details() {
    let (_server, browser, tab) = page("/").await;

    tab.wait_for("getComputedStyle(document.querySelector('.ws-status__live')).display !== 'none'")
        .await;
    assert!(
        tab.eval::<bool>("getComputedStyle(document.querySelector('.ws-status__connecting')).display === 'none'")
            .await
    );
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
async fn the_palettes_move_and_order_the_choices_told_below_the_form() {
    let (_server, browser, tab) = page("/palette").await;
    tab.wait_for(
        "[...document.querySelectorAll('select.antilia-palette-native')].every((select) => select.tabIndex === -1)",
    )
    .await;

    // A double click adds a skill.
    tab.double_click(&format!(
        "{} [data-value=\"sql\"]",
        by_id("bails-form:cases:unordered_case:skills-control-available")
    ))
    .await;
    tab.wait_for("byPath('choices').textContent.startsWith('Skills: Rust, Bails, SQL;')")
        .await;

    tab.click("[data-tab=\"ordered_case\"] > [role=\"tab\"]").await;
    // Up moves the column highlighted.
    tab.click(&format!(
        "{} [data-value=\"email\"]",
        by_id("bails-form:cases:ordered_case:columns-control-selected")
    ))
    .await;
    tab.click(&format!(
        "{} .antilia-palette-up",
        by_path("form:cases:ordered_case:columns")
    ))
    .await;
    tab.wait_for("byPath('choices').textContent.endsWith('columns: Name, Email, Country.')")
        .await;

    tab.click("[data-tab=\"match_case\"] > [role=\"tab\"]").await;
    // The words typed at the start of the words of a name.
    tab.click(&format!(
        "{} .antilia-palette-filter",
        by_path("form:cases:match_case:match_words")
    ))
    .await;
    tab.type_text("s ge").await;
    tab.wait_for(&format!(
        "[...document.querySelectorAll({:?})].map((row) => row.textContent).join() === 'South Georgia & South Sandwich Islands'",
        format!("{} .antilia-palette-available .antilia-palette-item:not([hidden])", by_path("form:cases:match_case:match_words"))
    ))
    .await;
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
    // Marks the old form, to wait for the one drawn in the locale chosen.
    tab.run("byPath('form').dataset.drawnBefore = ''").await;
    choose(&tab, "form:calendar_locale", "German").await;
    tab.wait_for("byPath('form').dataset.drawnBefore === undefined").await;
    started(&tab).await;
    tab.click(&format!("{} .antilia-datepicker-toggle", by_id("bails-form:born")))
        .await;
    tab.wait_for("document.getElementById('bails-form:born-control-calendar').matches(':popover-open')")
        .await;
    let after: String = tab.eval(first_day).await;
    assert_eq!(
        after, "Montag",
        "the first day of the week and its name change with the locale"
    );
    let shown: String = tab
        .eval("document.getElementById('bails-form:born-control-text').value")
        .await;
    assert_eq!(shown, "20.05.1990");

    // A date typed as Germany writes it is sent as ISO text.
    tab.run(
        "const box = document.getElementById('bails-form:born-control-text'); box.value = '3.2.1991'; \
         box.dispatchEvent(new Event('change', { bubbles: true }))",
    )
    .await;
    tab.wait_for("byPath('choices').textContent.startsWith('Born Feb 3, 1991;')")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_time_alone_is_told_and_a_moment_shows_on_the_clock_of_the_zone_chosen() {
    let (_server, browser, tab) = page("/date-picker").await;

    let hour = format!("{} .antilia-datepicker-hour", by_id("bails-form:opens"));
    tab.click(&hour).await;
    tab.run(&format!("document.querySelector({hour:?}).select()")).await;
    tab.type_text("11").await;
    tab.press("Tab").await;
    tab.wait_for("/The shop opens at 11:30\\sAM/.test(byPath('choices').textContent)")
        .await;

    tab.run(
        "const box = document.getElementById('bails-form:call-control-text'); box.value = '02/03/2030, 09:30 AM'; \
         box.dispatchEvent(new Event('change', { bubbles: true }))",
    )
    .await;
    tab.wait_for("/in UTC: Feb 3, 2030, 8:30\\sAM/.test(byPath('choices').textContent)")
        .await;
    choose(&tab, "form:call_zone", "Asia/Tokyo").await;
    tab.wait_for("document.getElementById('bails-form:call-control-text')?.value === '02/03/2030, 05:30 PM'")
        .await;
    assert_eq!(
        tab.text(&format!("{} .antilia-datepicker-zone", by_id("bails-form:call")))
            .await,
        "Asia/Tokyo"
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn notifications_chosen_show_in_their_corners_at_once_and_the_feedback_messages_as_notifications() {
    let (_server, browser, tab) = page("/notifications").await;

    choose(&tab, "show_form:kind", "Warning").await;
    choose(&tab, "show_form:timeout", "Until closed").await;
    tab.click(&by_path("show_form:show")).await;
    tab.wait_for(
        "[...document.querySelectorAll('.antilia-notification-warning .antilia-notification-body')]\
         .some((body) => body.textContent === 'The changes were saved.')",
    )
    .await;

    // Another place at the same time, the first still in its own.
    choose(&tab, "show_form:position", "Bottom left").await;
    tab.click(&by_path("show_form:show")).await;
    tab.wait_for(
        "document.querySelector('.antilia-notifications-stack-bottom-left > .antilia-notification-warning') !== null \
         && document.querySelector('.antilia-notifications-stack-top-right > .antilia-notification-warning') !== null",
    )
    .await;

    tab.click(&by_path("save_form:save")).await;
    tab.wait_for(
        "[...document.querySelectorAll('.antilia-notification-error .antilia-notification-body')]\
         .some((body) => body.textContent === \"'Name' is required.\")",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_member_is_added_in_a_dialog_and_the_nested_dialogs_close_one_by_one() {
    let (_server, browser, tab) = page("/modal-dialog").await;

    // Over changes, the dialog asks first: kept, then discarded. Before a name is saved, as
    // Chrome then lists it under the field and takes the first Escape.
    tab.click(&by_path("add")).await;
    tab.wait_for(&opened("member_dialog")).await;
    tab.type_into(&by_path("member_dialog:member_form:name"), "Nobody")
        .await;
    tab.press("Escape").await;
    let asked = "[...document.querySelectorAll('[role=dialog], [role=alertdialog]')].some((dialog) => \
                 dialog.getClientRects().length > 0 && dialog.textContent.includes('Discard the changes?'))";
    tab.wait_for(asked).await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!({asked})")).await;
    assert!(tab.eval::<bool>(&opened("member_dialog")).await, "kept, it stays");
    tab.press("Escape").await;
    tab.wait_for(asked).await;
    tab.click(&by_path("member_dialog:confirm-discard:discard")).await;
    tab.wait_for(&format!("!({})", opened("member_dialog"))).await;

    tab.click(&by_path("add")).await;
    tab.wait_for(&opened("member_dialog")).await;
    tab.type_into(&by_path("member_dialog:member_form:name"), "Barbara Liskov")
        .await;
    tab.type_into(&by_path("member_dialog:member_form:email"), "barbara@example.com")
        .await;
    tab.click(&by_path("member_dialog:member_form:save")).await;
    tab.wait_for("byPath('team').textContent.includes('Barbara Liskov')")
        .await;
    tab.wait_for(&format!("!({})", opened("member_dialog"))).await;

    tab.click(&by_path("team:members:1:edit")).await;
    tab.wait_for(&opened("member_dialog")).await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!({})", opened("member_dialog"))).await;

    tab.click(&by_path("options:open")).await;
    tab.wait_for(&opened("dialog_1")).await;
    tab.click(&by_path("dialog_1:nested")).await;
    tab.wait_for(&opened("dialog_1:dialog_2")).await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!({})", opened("dialog_1:dialog_2"))).await;
    assert!(tab.eval::<bool>(&opened("dialog_1")).await, "the dialog below stays");
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_double_click_issues_one_invoice() {
    for address in ["/double-submit", "/double-submit?veil=off"] {
        issues_one_invoice(address).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_double_click_without_the_veil_is_refused_with_a_message() {
    let (_server, browser, tab) = page("/double-submit?veil=off").await;

    tab.double_click(&by_path("form:issue")).await;
    tab.wait_for("byPath('form:errors').textContent.includes('already sent')")
        .await;
    assert_eq!(
        tab.eval::<usize>("byPath('issued').querySelectorAll('tbody tr').length")
            .await,
        1
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_double_click_with_both_protections_off_issues_two_invoices() {
    let (_server, browser, tab) = page("/double-submit?veil=off&version=off").await;

    tab.double_click(&by_path("form:issue")).await;
    tab.wait_for("byPath('issued').querySelectorAll('tbody tr').length === 2")
        .await;
    assert!(browser.take_violations().is_empty());
}

/// A double click on the page at `address` issues one invoice.
async fn issues_one_invoice(address: &str) {
    let (_server, browser, tab) = page(address).await;

    tab.double_click(&by_path("form:issue")).await;
    tab.wait_for("byPath('issued').querySelectorAll('tbody tr').length === 1")
        .await;
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
    assert_eq!(
        tab.eval::<usize>("byPath('issued').querySelectorAll('tbody tr').length")
            .await,
        1
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_tab_chosen_is_kept_in_the_address_and_a_lazy_panel_loads_when_chosen() {
    let (_server, browser, tab) = page("/tabs").await;

    tab.click("[data-tab=\"lazy_case\"] > [role=\"tab\"]").await;
    tab.wait_for("location.search.includes('case=lazy_case')").await;
    tab.click("[data-tab=\"live\"] > [role=\"tab\"]").await;
    tab.wait_for("byPath('cases:lazy_case:reports:live')?.textContent.includes('panel 1 created') === true")
        .await;
    tab.wait_for("location.search.includes('report=live')").await;

    tab.click("[data-tab=\"months_case\"] > [role=\"tab\"]").await;
    tab.wait_for("byPath('cases:months_case:months:january').textContent.startsWith('The figures of January.')")
        .await;
    assert!(browser.take_violations().is_empty());
}

/// The selector of the head of tab `key` of the tabs at `path`.
fn head(path: &str, key: &str) -> String {
    format!("{} [data-tab={key:?}]", by_id(&format!("bails-{path}")))
}

/// The JavaScript expression of whether the tabs at `path` show tab `key`: its head chosen, titled `title`, and its
/// panel shown.
fn shown(path: &str, key: &str, title: &str) -> String {
    format!(
        "(() => {{ const head = document.querySelector({head:?}); \
         const panel = byPath({panel:?}); \
         return head !== null && head.querySelector('[role=\"tab\"]').getAttribute('aria-selected') === 'true' \
         && head.textContent.trim() === {title:?} && panel !== null && !panel.hidden; }})()",
        head = head(path, key),
        panel = format!("{path}:{key}"),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_server_adds_inserts_renames_and_closes_tabs_and_what_was_typed_stays() {
    let (_server, browser, tab) = page("/tabs").await;
    let documents = "cases:documents_case:documents";
    let notes = &by_path(&format!("{documents}:notes:form:text"));

    tab.click(&format!("{} > [role=\"tab\"]", head(documents, "notes")))
        .await;
    tab.wait_for(&shown(documents, "notes", "notes.txt")).await;
    tab.type_into(notes, " and bread").await;
    // Each key typed is a call: their veil may come up as the next click goes, and take it (#1426).
    tab.wait_for(IDLE).await;
    tab.click(&by_path("cases:documents_case:new_document")).await;
    tab.wait_for(&shown(documents, "untitled-1", "untitled-1.txt")).await;
    tab.wait_for("location.search.includes('document=untitled-1')").await;
    assert!(
        tab.eval::<bool>(&format!(
            "document.querySelector({notes:?}).value.endsWith(' and bread')"
        ))
        .await,
        "what was typed in the other documents stays"
    );
    tab.type_into(&by_path(&format!("{documents}:untitled-1:form:text")), "A new idea")
        .await;
    tab.wait_for(IDLE).await;
    tab.click(&by_path(&format!("{documents}:untitled-1:form:save"))).await;
    tab.wait_for("byPath('cases:documents_case:status').textContent === 'Saved untitled-1.txt.'")
        .await;

    let drafts = "cases:documents_case:drafts";
    let closing = "byPath('cases:documents_case:closing').textContent";
    tab.click(&format!(
        "{} > .antilia-tab-actions > button",
        head(documents, "untitled-1")
    ))
    .await;
    tab.wait_for(
        "byPath('cases:documents_case:info').textContent.includes('untitled-1.txt: 1 lines, 10 characters; all saved.')",
    )
    .await;
    tab.press("Escape").await;
    tab.click(&format!("{} > [role=\"tab\"]", head(drafts, "export"))).await;
    tab.click(&by_path(&format!("{drafts}:export:toggle"))).await;
    tab.wait_for(&format!(
        "byPath('{drafts}:export:toggle').textContent === 'Stop the export'"
    ))
    .await;
    tab.click(&format!("{} .antilia-tab-close", head(drafts, "export")))
        .await;
    tab.wait_for(&format!("{closing}.startsWith('The export is running')"))
        .await;
    assert!(tab.has(&head(drafts, "export")).await, "the export stays");
    tab.click(&by_path(&format!("{drafts}:export:toggle"))).await;
    tab.wait_for(&format!(
        "byPath('{drafts}:export:toggle').textContent === 'Start the export'"
    ))
    .await;
    tab.click(&format!("{} .antilia-tab-close", head(drafts, "export")))
        .await;
    tab.wait_for(&format!("{closing} === 'The server forgot Export, closed.'"))
        .await;
    tab.wait_for(&format!(
        "document.querySelector({:?}) === null",
        head(drafts, "export")
    ))
    .await;
    tab.wait_for(&shown(drafts, "notes", "Notes")).await;
    tab.click(&format!("{} > [role=\"tab\"]", head(drafts, "letter"))).await;
    tab.wait_for(&shown(drafts, "letter", "Letter")).await;

    // The notes typed in above are not saved yet: the page asks until they are.
    assert!(tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    tab.click(&format!("{} > [role=\"tab\"]", head(documents, "notes")))
        .await;
    tab.click(&by_path(&format!("{documents}:notes:form:save"))).await;
    tab.wait_for("byPath('cases:documents_case:status').textContent === 'Saved notes.txt.'")
        .await;
    assert!(!tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    tab.type_into(&by_path(&format!("{drafts}:letter:form:text")), " Bring the plans.")
        .await;
    // The page asks before it is left while a tab that closes has changes (#685).
    assert!(tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    tab.wait_for(IDLE).await;
    tab.click(&format!("{} .antilia-tab-close", head(drafts, "letter")))
        .await;
    tab.wait_for(&opened("cases:documents_case:drafts:-confirm")).await;
    tab.click("[id=\"bails-cases:documents_case:drafts:-confirm\"] [data-confirm=\"discard\"]")
        .await;
    tab.wait_for(&format!("{closing} === 'The server forgot Letter, closed.'"))
        .await;
    tab.wait_for(&format!(
        "document.querySelector({:?}) === null",
        head(drafts, "letter")
    ))
    .await;
    assert!(!tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    tab.wait_for(&shown(drafts, "notes", "Notes")).await;

    let settings = "cases:designs_case:settings";
    tab.click("[data-tab=\"designs_case\"] > [role=\"tab\"]").await;
    tab.click(&by_path("cases:designs_case:new_alert")).await;
    tab.click(&by_path("cases:designs_case:new_alert")).await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent.trim() === 'Alerts (2)'",
        head(settings, "alerts")
    ))
    .await;
    tab.click(&by_path("cases:designs_case:add_section")).await;
    tab.wait_for(&shown(settings, "security", "Security")).await;
    tab.wait_for(
        "[...document.querySelectorAll('[id=\"bails-cases:designs_case:settings\"] .antilia-tab')]\
         .map((head) => head.dataset.tab).join() === 'profile,security,alerts,privacy'",
    )
    .await;
    tab.wait_for("byPath('cases:designs_case:add_section')?.tagName !== 'BUTTON'")
        .await;

    let reports = "cases:lazy_case:reports";
    tab.click("[data-tab=\"lazy_case\"] > [role=\"tab\"]").await;
    tab.click(&format!("{} > [role=\"tab\"]", head(reports, "report")))
        .await;
    let says =
        |panel: &str, text: &str| format!("byPath('{reports}:{panel}')?.textContent.includes({text:?}) === true");
    tab.wait_for(&says("report", "panel 1 created")).await;
    tab.click(&format!("{} > [role=\"tab\"]", head(reports, "live"))).await;
    tab.wait_for(&says("live", "panel 2 created")).await;
    tab.click(&format!("{} > [role=\"tab\"]", head(reports, "report")))
        .await;
    tab.wait_for(&shown(reports, "report", "Report")).await;
    tab.wait_for(&format!("!({})", says("live", "panel 2 created"))).await;
    assert!(
        tab.eval::<bool>(&says("report", "panel 1 created")).await,
        "the report is kept"
    );
    tab.click(&format!("{} > [role=\"tab\"]", head(reports, "live"))).await;
    tab.wait_for(&says("live", "panel 3 created")).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_item_of_a_submenu_is_told_and_the_side_bar_marks_the_view_chosen() {
    let (_server, browser, tab) = page("/menus").await;
    let application = by_path("cases:application_case:application");

    tab.click(&format!("{application} [data-menu-item=\"file\"]")).await;
    tab.click(&format!("{application} [data-menu-item=\"save\"]")).await;
    tab.wait_for(
        "byPath('cases:application_case:application_status').textContent === \
         'You chose File › Save, via Ajax.'",
    )
    .await;

    tab.click("[data-tab=\"sidebar_case\"] > [role=\"tab\"]").await;
    tab.click(&format!(
        "{} [data-menu-item=\"inventory\"]",
        by_path("cases:sidebar_case:sidebar")
    ))
    .await;
    tab.wait_for("byPath('cases:sidebar_case:content:heading').textContent === 'Reports › Inventory'")
        .await;
    tab.wait_for(
        "byPath('cases:sidebar_case:sidebar').querySelector('[aria-current=\"page\"]')?.dataset.menuItem === 'inventory'",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_key_of_mosquitoes_leads_to_a_mosquito_by_the_answers() {
    let (_server, browser, tab) = page("/wizard").await;

    tab.click(&by_id("bails-key:form:body:couplet_1:answer.0")).await;
    tab.click(&by_path("key:form:next")).await;
    tab.wait_for("byPath('key:form:title').textContent === 'Anopheles'")
        .await;
    tab.click(&by_path("key:form:previous")).await;
    tab.wait_for("byPath('key:form:title').textContent === 'Couplet 1'")
        .await;
    tab.click(&by_id("bails-key:form:body:couplet_1:answer.1")).await;
    tab.click(&by_path("key:form:next")).await;
    tab.wait_for("byPath('key:form:title').textContent === 'Couplet 2'")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_wizards_take_an_image_go_back_by_their_trail_suggest_a_text_go_to_the_last_step_and_cancel() {
    let (_server, browser, tab) = page("/wizard").await;
    let title = |wizard: &str, text: &str| format!("byPath('{wizard}:form:title')?.textContent === {text:?}");
    let shown = |path: &str, width: u32| {
        format!("byPath('{path}')?.complete === true && byPath('{path}').naturalWidth === {width}")
    };

    let field = by_path("card:form:body:upload:image");
    chosen(
        &tab,
        &format!("{field} input[type=file]"),
        &[("sunny_hills.png", "image/png", HILLS.to_vec())],
    )
    .await;
    let done = format!("{field} [data-state=\"done\"]");
    tab.wait_for(&format!("document.querySelector({done:?}) !== null"))
        .await;
    tab.click(&by_path("card:form:next")).await;
    tab.wait_for(&title("card", "What to do with sunny_hills.png")).await;
    tab.wait_for(&shown("card:form:body:way:thumbnail", 3)).await;
    tab.click(&by_id("bails-card:form:body:way:choice.1")).await;
    tab.click(&by_path("card:form:next")).await;
    tab.wait_for(&title("card", "A text over sunny_hills.png")).await;
    tab.click(&by_path("card:form:own:suggest")).await;
    tab.wait_for("byPath('card:form:body:caption:text')?.value.startsWith('sunny hills · 3 × 2 px · ')")
        .await;
    tab.click(&by_path("card:form:before:crumb:way:link")).await;
    tab.wait_for(&title("card", "What to do with sunny_hills.png")).await;
    tab.click(&by_path("card:form:last")).await;
    tab.wait_for(&title("card", "Preview of sunny_hills.png")).await;
    tab.wait_for(&shown("card:form:body:preview:picture", 3)).await;
    tab.click(&by_path("card:form:cancel")).await;
    notified(&tab, "info", "The card was cancelled.").await;
    tab.wait_for(&title("card", "Upload an image")).await;

    choose(&tab, "settings:buttons", "Above the body").await;
    tab.wait_for(
        "byPath('key:form')?.querySelector(':scope > .antilia-wizard-buttons-top > .antilia-wizard-next') != null",
    )
    .await;
    choose(&tab, "settings:trail", "In place of the title").await;
    tab.click(&by_id("bails-key:form:body:couplet_1:answer.1")).await;
    tab.click(&by_path("key:form:next")).await;
    tab.wait_for(&title("key", "Couplet 2")).await;
    tab.wait_for(
        "byPath('key:form:before')?.classList.contains('antilia-wizard-breadcrumb-in-title') && \
         byPath('key:form:title').classList.contains('antilia-wizard-title-hidden')",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_wizards_open_in_dialogs_of_their_own_closed_by_finish_and_by_cancel() {
    let (_server, browser, tab) = page("/wizard").await;
    let title = |wizard: &str, text: &str| format!("byPath('{wizard}:form:title')?.textContent === {text:?}");

    tab.click(&by_path("open_key")).await;
    tab.wait_for(&title("key_dialog:wizard", "Couplet 1")).await;
    tab.wait_for("document.activeElement?.closest('.modal-dialog') != null")
        .await;
    tab.click(&by_id("bails-key_dialog:wizard:form:body:couplet_1:answer.0"))
        .await;
    tab.click(&by_path("key_dialog:wizard:form:next")).await;
    tab.wait_for(&title("key_dialog:wizard", "Anopheles")).await;
    tab.click(&by_path("key_dialog:wizard:form:finish")).await;
    notified(&tab, "success", "Identified as Anopheles.").await;
    tab.wait_for("byPath('key_dialog:wizard:form') == null").await;

    tab.click(&by_path("open_card")).await;
    tab.wait_for(&title("card_dialog:wizard", "Upload an image")).await;
    let field = by_path("card_dialog:wizard:form:body:upload:image");
    chosen(
        &tab,
        &format!("{field} input[type=file]"),
        &[("sunny_hills.png", "image/png", HILLS.to_vec())],
    )
    .await;
    let done = format!("{field} [data-state=\"done\"]");
    tab.wait_for(&format!("document.querySelector({done:?}) !== null"))
        .await;
    tab.click(&by_path("card_dialog:wizard:form:next")).await;
    tab.wait_for(&title("card_dialog:wizard", "What to do with sunny_hills.png"))
        .await;
    tab.wait_for(
        "byPath('card_dialog:wizard:form:body:way:thumbnail')?.complete === true && \
         byPath('card_dialog:wizard:form').getAttribute('data-modified') === 'true'",
    )
    .await;
    // Past the first step, it asks before it discards what was entered (#513).
    tab.click(&by_path("card_dialog:wizard:form:cancel")).await;
    tab.wait_for("byPath('card_dialog:confirm-discard:discard')?.checkVisibility() === true")
        .await;
    tab.click(&by_path("card_dialog:confirm-discard:discard")).await;
    notified(&tab, "info", "The card was cancelled.").await;
    tab.wait_for("byPath('card_dialog:wizard:form') == null").await;
    assert!(browser.take_violations().is_empty());
}

/// An image of 3 × 2 pixels.
const HILLS: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x03\x00\x00\x00\x02\x08\x02\x00\x00\x00\x12\x16\xf1\x4d\x00\x00\x00\x10\x49\x44\x41\x54\x78\xda\x63\xb0\xea\xaf\x85\x20\x06\x38\x0b\x00\x4a\xea\x07\xa5\x9a\x05\xd6\x7e\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

/// Waits until a notification of `level` says `text`.
async fn notified(tab: &Tab, level: &str, text: &str) {
    tab.wait_for(&format!(
        "[...document.querySelectorAll('.antilia-notification-{level} .antilia-notification-body')]\
         .some((body) => body.textContent.includes({text:?}))"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_file_and_a_report_are_saved_and_told() {
    let (_server, browser, tab) = page("/downloads").await;
    let folder = browser.allow_downloads().await;

    tab.click(&by_path("cases:ajax_case:locations:blob")).await;
    let file = saved(&folder, "countries.csv").await;
    assert!(file.starts_with(b"\"Code\",\"Name\"\r\n"));
    notified(&tab, "success", "countries.csv: Into the browser.").await;

    tab.click("[data-tab=\"form_case\"] > [role=\"tab\"]").await;
    tab.run("byPath('cases:form_case:report:title').value = ''").await;
    tab.click(&by_path("cases:form_case:report:download")).await;
    notified(&tab, "error", "'Title' is required.").await;
    tab.type_into(&by_path("cases:form_case:report:title"), "Seas").await;
    tab.click(&by_path("cases:form_case:report:download")).await;
    let file = saved(&folder, "seas.pdf").await;
    assert!(file.starts_with(b"%PDF-1.4\n"));
    notified(&tab, "success", "seas.pdf: Into the browser.").await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_files_chosen_and_the_images_dropped_are_received() {
    let (_server, browser, tab) = page("/upload").await;

    chosen(
        &tab,
        "#upload-files-control",
        &[
            ("notes.txt", "text/plain", b"Sunny.".to_vec()),
            ("beach.png", "image/png", PNG.to_vec()),
        ],
    )
    .await;
    tab.wait_for("byPath('cases:form_case:form:selection')?.textContent.startsWith('Chosen: 2 · ')")
        .await;
    tab.wait_for("document.querySelectorAll('#upload-files .antilia-file-picker-file').length === 2")
        .await;
    tab.click(&by_path("cases:form_case:form:ajax_submit")).await;
    notified(&tab, "info", "Files received: 2.").await;
    tab.wait_for("byPath('received').querySelectorAll('tbody tr').length === 2")
        .await;

    tab.click("[data-tab=\"drop_case\"] > [role=\"tab\"]").await;
    chosen(
        &tab,
        &format!("{} input[type=file]", by_path("cases:drop_case:drop_form:images")),
        &[("sea.png", "image/png", PNG.to_vec())],
    )
    .await;
    tab.click(&by_path("cases:drop_case:drop_form:send")).await;
    notified(&tab, "info", "Files received: 1.").await;
    tab.wait_for(
        "[...byPath('received').querySelectorAll('tbody tr')].some((row) => row.textContent.includes('Dropped into a form'))",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

/// Chooses a text file of `size` bytes in the picker of the form the page posts.
async fn choose_sized(tab: &Tab, size: usize) {
    tab.run(&format!(
        "(() => {{
            const files = new DataTransfer();
            files.items.add(new File([new Uint8Array({size})], 'notes.txt', {{ type: 'text/plain' }}));
            const input = document.querySelector('#upload-files-control');
            input.files = files.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()"
    ))
    .await;
    tab.wait_for("byPath('cases:form_case:form:selection')?.textContent.startsWith('Chosen: 1 · ')")
        .await;
    tab.wait_for(IDLE).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_form_posted_whole_stays_while_its_files_break_a_limit_and_shows_its_bar_while_they_go() {
    let (server, browser, tab) = page("/upload").await;
    let posts = || {
        server
            .exchanges()
            .iter()
            .filter(|exchange| exchange.method == http::Method::POST && !exchange.is_ajax())
            .count()
    };
    let bar = "byPath('cases:form_case:form:progress')";
    tab.run("window.unloaded = false").await;

    choose_sized(&tab, 11 * 1024 * 1024).await;
    tab.click(&by_path("cases:form_case:form:submit")).await;
    tab.wait_for(&format!(
        "{bar}.hidden === false && {bar}.getAttribute('data-state') === 'failed' && \
         {bar}.textContent.includes('notes.txt')"
    ))
    .await;
    assert_eq!(posts(), 0, "no byte of the file went");
    assert!(tab.eval::<bool>("window.unloaded === false").await, "the page stays");

    // The tests' server takes the whole body before the application reads it, at the speed chosen here.
    tab.click(&by_id("bails-speed:upload-control-toggle")).await;
    tab.click(&by_id("bails-speed:upload-control-option-3")).await;
    tab.wait_for("document.getElementById('bails-speed:upload-control').value === 'slow'")
        .await;
    tab.wait_for(IDLE).await;

    choose_sized(&tab, 400_000).await;
    // No script of the test runs while the browser waits for the answer, so the page that posts keeps what its bar
    // shows, which the assertions read once the next page is there.
    tab.run(&format!(
        "(() => {{
            const shown = [];
            new MutationObserver(() => {{
                const progress = {bar}.querySelector('progress');
                shown.push([{bar}.getAttribute('data-state'), progress.hasAttribute('value'), progress.value,
                    {bar}.querySelector('.antilia-upload-status').textContent]);
                sessionStorage.setItem('shown', JSON.stringify(shown));
            }}).observe({bar}, {{ subtree: true, childList: true, attributes: true }});
        }})()"
    ))
    .await;
    crate::uploads::throttle(&tab, Some(100_000.0)).await;
    tab.click(&by_path("cases:form_case:form:submit")).await;
    // A look into the page may go unanswered while it posts (#1541): the server tells that the body came, then that it
    // answered.
    eventually(
        "the posted form",
        || async { (posts() == 1).then_some(()) },
        || format!("{} came", posts()),
    )
    .await;
    crate::uploads::throttle(&tab, None).await;
    let answered = || {
        server
            .exchanges()
            .iter()
            .any(|exchange| exchange.method == http::Method::POST && !exchange.is_ajax() && exchange.status.is_some())
    };
    eventually(
        "the answer to the posted form",
        || async { answered().then_some(()) },
        || "it was not answered".to_owned(),
    )
    .await;
    tab.wait_for("window.unloaded === undefined && document.readyState === 'complete'")
        .await;
    started(&tab).await;
    tab.wait_for("byPath('received').querySelectorAll('tbody tr').length === 1")
        .await;
    assert_eq!(posts(), 1);
    let shown: Vec<(Option<String>, bool, f64, String)> = tab.eval("JSON.parse(sessionStorage.getItem('shown'))").await;
    let running = |state: &Option<String>| state.as_deref() == Some("running");
    assert!(
        shown
            .iter()
            .find(|(state, ..)| running(state))
            .is_some_and(|(_, valued, ..)| !valued),
        "it starts without a percentage: {shown:?}"
    );
    assert!(
        shown.iter().any(|(state, valued, value, status)| running(state)
            && *valued
            && (1.0..100.0).contains(value)
            && status.contains("/s · ")),
        "the percentage, the rate and the time left: {shown:?}"
    );
    assert!(
        shown.is_sorted_by(|(_, _, one, _), (_, _, next, _)| one <= next),
        "{shown:?}"
    );
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of the hooks the log shows, by their names.
const HOOKS: &str = "[...document.querySelectorAll('#upload-hook-log li code')].map((hook) => hook.textContent).join()";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_files_uploaded_to_the_resource_are_listed_and_its_hooks_logged() {
    let (_server, browser, tab) = page("/upload").await;
    tab.click("[data-tab=\"resource_case\"] > [role=\"tab\"]").await;
    chosen(
        &tab,
        "#upload-resource-files-control",
        &[("notes.txt", "text/plain", b"Sunny.".to_vec())],
    )
    .await;
    tab.click(&by_path("cases:resource_case:buttons:upload")).await;
    notified(&tab, "info", "Files received: 1.").await;
    tab.wait_for(&format!(
        "{HOOKS} === 'antilia-upload:before-send,antilia-upload:success,on_success(state, files, cx)'"
    ))
    .await;
    tab.wait_for("byPath('cases:resource_case:resource_progress').getAttribute('data-state') === 'done'")
        .await;
    tab.wait_for(
        "[...byPath('received').querySelectorAll('tbody tr')].some((row) => row.textContent.includes('Resource'))",
    )
    .await;
    tab.wait_for("byPath('cases:resource_case:buttons:upload').disabled === false")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn while_uploading_the_guard_stops_a_request_lets_the_bypassing_one_go_and_the_upload_cancels() {
    let (_server, browser, tab) = page("/upload").await;
    tab.click("[data-tab=\"resource_case\"] > [role=\"tab\"]").await;
    tab.click(&by_path("cases:resource_case:block_requests")).await;
    crate::uploads::throttle(&tab, Some(20_000.0)).await;
    chosen(
        &tab,
        "#upload-resource-files-control",
        &[("large.bin", "application/octet-stream", vec![0; 400_000])],
    )
    .await;
    tab.click(&by_path("cases:resource_case:buttons:upload")).await;
    tab.wait_for("byPath('cases:resource_case:resource_progress').getAttribute('data-state') === 'running'")
        .await;
    tab.wait_for("byPath('cases:resource_case:buttons:cancel').disabled === false")
        .await;

    tab.click(&by_path("cases:resource_case:blocked")).await;
    tab.wait_for("byPath('cases:resource_case:resource_progress').textContent.includes('Wait for the upload to end')")
        .await;
    tab.click(&by_path("cases:resource_case:bypassing")).await;
    tab.wait_for("byPath('cases:resource_case:bypassing_count').textContent === 'Clicks: 1'")
        .await;
    assert_eq!(
        tab.text(&by_path("cases:resource_case:blocked_count")).await,
        "Clicks: 0"
    );

    tab.click(&by_path("cases:resource_case:buttons:cancel")).await;
    notified(&tab, "info", "The upload was canceled.").await;
    tab.wait_for(&format!(
        "{HOOKS} === 'antilia-upload:before-send,antilia-upload:cancel,on_cancel(state, cx)'"
    ))
    .await;
    tab.wait_for("byPath('cases:resource_case:resource_progress').getAttribute('data-state') === 'canceled'")
        .await;
    crate::uploads::throttle(&tab, None).await;
    tab.click(&by_path("cases:resource_case:blocked")).await;
    tab.wait_for("byPath('cases:resource_case:blocked_count').textContent === 'Clicks: 1'")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_file_sent_in_chunks_is_received_with_its_sha256() {
    let (_server, browser, tab, _uploads) = uploads_page().await;

    tab.run(&format!(
        "(() => {{
            const chosen = new DataTransfer();
            chosen.items.add(new File([new Uint8Array(300000).fill(97)], 'large.txt', {{ type: 'text/plain' }}));
            const input = document.querySelector({:?});
            input.files = chosen.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()",
        format!("{} input[type=file]", by_path("form:uploads"))
    ))
    .await;
    tab.wait_for(
        "byPath('received').querySelector('tbody tr')?.textContent.includes(\
         '12e1b9b179b29a4f7e5889b185d7ac71bff0ad1f49a7b391d0911b737a0f5381') === true",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn two_files_go_at_once_and_those_unfinished_are_listed_after_a_reload_and_discarded() {
    let (_server, browser, tab, _uploads) = uploads_page().await;
    crate::uploads::throttle(&tab, Some(100_000.0)).await;

    tab.run(&format!(
        "(() => {{
            const chosen = new DataTransfer();
            for (const name of ['a.txt', 'b.txt', 'c.txt']) {{
                chosen.items.add(new File([new Uint8Array(3000000).fill(97)], name, {{ type: 'text/plain' }}));
            }}
            const input = document.querySelector({:?});
            input.files = chosen.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()",
        format!("{} input[type=file]", by_path("form:uploads"))
    ))
    .await;
    let states = format!(
        "[...document.querySelectorAll({:?})].map((item) => item.dataset.state).sort().join()",
        format!("{} li.antilia-resumable-upload-item", by_path("form:uploads"))
    );
    tab.wait_for(&format!("{states} === 'queued,uploading,uploading'"))
        .await;

    tab.reload().await;
    started(&tab).await;
    tab.wait_for("byPath('tracked').querySelectorAll('li').length === 2")
        .await;
    let listed = tab.text(&by_path("tracked")).await;
    assert!(
        listed.contains("a.txt") && listed.contains("b.txt") && !listed.contains("c.txt"),
        "{listed}"
    );
    tab.run("byPath('tracked').querySelector('li button').click()").await;
    tab.wait_for("byPath('tracked').querySelectorAll('li').length === 1")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_looks_change_framework_and_a_column_tells_its_button_and_opens_its_dialog() {
    let (_server, browser, tab) = page("/looks").await;

    tab.click(&by_path("daisyui_link")).await;
    tab.wait_for("location.search.includes('framework=daisyui')").await;
    started(&tab).await;
    tab.wait_for(
        "byPath('framework')?.dataset.antiliaLook === 'daisyui' && \
         [...document.styleSheets].some((sheet) => sheet.href?.includes('/_bails/frameworks/daisyui-')) && \
         ![...document.styleSheets].some((sheet) => sheet.href?.includes('/_bails/frameworks/bootstrap'))",
    )
    .await;

    tab.click(&by_path("framework:sample:primary")).await;
    notified(&tab, "info", "Clicked: Save").await;
    tab.click(&by_path("framework:sample:open_popover")).await;
    tab.wait_for("byPath('framework:sample:popover').querySelector(':popover-open') !== null")
        .await;
    tab.press("Escape").await;
    tab.wait_for("document.querySelector('.antilia-popover:popover-open') === null")
        .await;
    tab.click(&by_path("mixed:sample:open_dialog")).await;
    tab.wait_for(&opened("mixed:sample:dialog")).await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!({}) && {IDLE}", opened("mixed:sample:dialog")))
        .await;

    // The parts of the dialog its template writes are the framework's (#1202): the cross a round daisyUI button, the
    // footer its actions.
    tab.click(&by_path("framework:sample:open_dialog")).await;
    tab.wait_for(&opened("framework:sample:dialog")).await;
    tab.wait_for(
        "byPath('framework:sample:dialog').querySelector('.modal-dialog-close.btn-circle') !== null && \
         byPath('framework:sample:dialog').querySelector('.modal-dialog-footer.modal-action') !== null && \
         getComputedStyle(byPath('framework:sample:dialog').querySelector('.modal-dialog-header')).backgroundColor \
         === 'rgba(0, 0, 0, 0)'",
    )
    .await;
    // By script: the notification above may cover it.
    tab.run("byPath('framework:sample:dialog').querySelector('.modal-dialog-close').click()")
        .await;
    tab.wait_for(&format!("!({}) && {IDLE}", opened("framework:sample:dialog")))
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_preview_takes_the_color_chosen_and_its_grids_dialog_and_notifications_work() {
    let (_server, browser, tab) = page("/theme-editor").await;

    tab.click("[data-tab=\"json_grid\"] > [role=\"tab\"]").await;
    tab.wait_for(&format!(
        "byPath('preview:tabs:json_grid')?.checkVisibility() === true && {IDLE}"
    ))
    .await;
    tab.type_into(&by_path("preview:tabs:json_grid:users:search:search:text"), "zimmer")
        .await;
    tab.wait_for(
        "byPath('preview:tabs:json_grid:users')?.textContent.includes('Zimmermann') === true && \
         !byPath('preview:tabs:json_grid:users').textContent.includes('of 1000')",
    )
    .await;
    tab.wait_for(&format!(
        "{IDLE} && document.activeElement === byPath('preview:tabs:json_grid:users:search:search:text') && \
         document.activeElement.value === 'zimmer'"
    ))
    .await;

    tab.click("[data-tab=\"panels\"] > [role=\"tab\"]").await;
    tab.wait_for(&format!(
        "byPath('preview:tabs:panels')?.checkVisibility() === true && {IDLE}"
    ))
    .await;
    let dialog = "preview:tabs:panels:dialog:dialog";
    tab.click(&format!("{} summary", by_path("preview:tabs:panels:dialog")))
        .await;
    tab.click(&by_path("preview:tabs:panels:dialog:open")).await;
    tab.wait_for(&format!("{} && {IDLE}", opened(dialog))).await;
    tab.run(&format!(
        "byPath({dialog:?}).querySelector('[data-modal-close]').click()"
    ))
    .await;
    tab.wait_for(&format!("!({}) && {IDLE}", opened(dialog))).await;

    tab.click("[data-tab=\"notifications_tab\"] > [role=\"tab\"]").await;
    tab.wait_for(&format!(
        "byPath('preview:tabs:notifications_tab')?.checkVisibility() === true && {IDLE}"
    ))
    .await;
    let in_preview = "[...byPath('preview:tabs:notifications_tab:stack')\
                      .querySelectorAll('.antilia-notification:not(.antilia-notification-leaving)')]\
                      .map((notification) => notification.dataset.type).join() === 'success,error,warning,info'";
    tab.wait_for(in_preview).await;
    tab.click(&by_path("preview:tabs:notifications_tab:again")).await;
    tab.wait_for(&format!("{in_preview} && {IDLE}")).await;
    for level in ["info", "warning", "error", "success"] {
        notified(&tab, level, &format!("--antilia-theme-{level} color")).await;
    }
    tab.wait_for("document.querySelectorAll('.antilia-notification').length === 4")
        .await;

    // The browser's own dialog of a color is out of reach: the swatch is set as it sets it.
    tab.run(
        "const primary = byPath('editor:form:properties:primary:picker'); primary.value = '#1f2a5c'; \
         primary.dispatchEvent(new Event('input', { bubbles: true }))",
    )
    .await;
    tab.wait_for(
        "getComputedStyle(byPath('preview')).getPropertyValue('--antilia-theme-primary').trim() === '#1f2a5c'",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of the texts of the suggestions the auto-complete at `path` shows, while it shows them.
fn suggestions(path: &str) -> String {
    format!(
        "(() => {{ const text = document.getElementById('bails-{path}-control-text'); \
         const menu = document.getElementById(text.getAttribute('aria-controls')).closest('.antilia-autocomplete-menu'); \
         return text.getAttribute('aria-expanded') === 'true' \
         ? [...menu.querySelectorAll('[role=\"option\"]')].map((option) => option.textContent) : []; }})()"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_owner_and_the_countries_are_chosen_told_and_sent_and_the_owner_is_required() {
    let (_server, browser, tab) = page("/autocomplete").await;

    tab.type_into(&by_id("bails-form:owner-control-text"), "alb").await;
    tab.wait_for(&format!(
        "{0}.length === 10 && {0}[0].startsWith('Alba Schmidt')",
        suggestions("form:owner")
    ))
    .await;
    tab.press("Enter").await;
    tab.wait_for("byPath('choices').textContent === 'Owner: Alba Schmidt; team: nobody; countries: nobody.'")
        .await;

    tab.type_into(&by_id("bails-form:countries-control-text"), "jap").await;
    tab.wait_for(&format!(
        "{0}.length === 1 && {0}[0].endsWith('Japan') && \
         document.querySelector('.antilia-autocomplete-menu:popover-open mark')?.textContent === 'Jap'",
        suggestions("form:countries")
    ))
    .await;
    tab.press("Enter").await;
    tab.wait_for("byPath('choices').textContent === 'Owner: Alba Schmidt; team: nobody; countries: Japan.'")
        .await;

    tab.click(&by_path("form:send")).await;
    notified(
        &tab,
        "info",
        "Sent: Owner: Alba Schmidt; team: nobody; countries: Japan.",
    )
    .await;

    tab.run("byPath('form:owner').querySelector('.antilia-chip-remove').click()")
        .await;
    notified(&tab, "error", "'Owner (required)' is required.").await;
    tab.wait_for(
        "byPath('choices').textContent === 'Owner: Alba Schmidt; team: nobody; countries: Japan.' && \
         byPath('form:owner').querySelector('.antilia-chip-text') === null",
    )
    .await;
    assert!(
        tab.eval::<bool>("document.getElementById('bails-form:markets-control-text').disabled")
            .await
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_link_counts_via_ajax_or_loading_the_page_and_a_disabled_one_runs_nothing() {
    let (_server, browser, tab) = page("/links").await;

    tab.click(&by_path("by_ajax")).await;
    tab.wait_for("byPath('counts')?.textContent === '1 via Ajax, 0 loading the page.'")
        .await;
    tab.click(&by_path("by_page")).await;
    tab.wait_for(
        "location.search.includes('s=') && byPath('counts')?.textContent === '1 via Ajax, 1 loading the page.'",
    )
    .await;
    started(&tab).await;
    tab.click(&by_path("switch")).await;
    tab.wait_for(
        "byPath('guarded')?.getAttribute('aria-disabled') === 'true' && !byPath('guarded').hasAttribute('href')",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_link_opens_a_window_its_own_link_closes_and_the_page_shows_it_heard() {
    let (_server, browser, tab) = page("/links").await;

    for heard in ["The window was closed once.", "The window was closed 2 times."] {
        let window = browser
            .opened_by(&tab, "document.querySelector('[data-bails-popup]').click()")
            .await;
        started(&window).await;
        assert_eq!(
            window.eval::<String>("`${location.pathname} ${window.name}`").await,
            "/links/window links-window"
        );
        // The window goes with its click, whose answer would not come.
        window
            .run("setTimeout(() => document.querySelector('[data-bails-popup-close]').click())")
            .await;
        tab.wait_for(&format!("byPath('closings')?.textContent === {heard:?}"))
            .await;
    }
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_field_is_checked_as_it_is_typed_keeping_the_focus_and_a_member_signs_up() {
    let (_server, browser, tab) = page("/validation").await;

    tab.type_into(&by_path("form:username"), "Admin").await;
    tab.wait_for("byPath('form:username_feedback')?.textContent.includes('lowercase letters') === true")
        .await;
    assert_eq!(
        tab.eval::<String>("document.activeElement.getAttribute('bails:path')")
            .await,
        "form:username"
    );
    assert_eq!(tab.eval::<String>("byPath('form:username').value").await, "Admin");
    assert_eq!(
        tab.eval::<String>("byPath('form:username').getAttribute('aria-invalid')")
            .await,
        "true"
    );

    // A password typed stays while the form is checked as the user types elsewhere, which the server never writes back.
    tab.type_into(&by_path("form:password"), "correct horse").await;
    tab.type_into(&by_path("form:repeat"), "correct horse").await;
    tab.type_into(&by_path("form:email"), "ada@example.com").await;
    tab.run("byPath('form:username').value = ''").await;
    tab.type_into(&by_path("form:username"), "ada_l").await;
    tab.wait_for("byPath('form:username_feedback')?.textContent === ''")
        .await;
    assert_eq!(
        tab.eval::<String>("byPath('form:password').value").await,
        "correct horse"
    );
    assert_eq!(
        tab.eval::<String>("byPath('form:password').getAttribute('value')")
            .await,
        ""
    );

    tab.run("byPath('form:terms').checked = true;").await;
    tab.click(&by_path("form:sign_up")).await;
    tab.wait_for("byPath('members')?.textContent.includes('ada@example.com') === true")
        .await;
    assert_eq!(tab.eval::<String>("byPath('form:password').value").await, "");
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_answers_bring_the_variants_the_text_typed_the_clock_and_the_cart_alone() {
    let (_server, browser, tab) = page("/partial-updates").await;

    tab.run("const select = byPath('choice:product'); select.value = 'shoes'; select.dispatchEvent(new Event('change', { bubbles: true }));")
        .await;
    tab.wait_for(
        "byPath('price')?.textContent === 'Shoes, 38: €60.00' && byPath('choice:variant').options.length === 8",
    )
    .await;
    tab.type_into(&by_path("echo_form:typed"), "hello").await;
    tab.wait_for("byPath('echo:shouted')?.textContent === 'HELLO'").await;
    assert_eq!(
        tab.eval::<String>("document.activeElement.getAttribute('bails:path')")
            .await,
        "echo_form:typed"
    );
    tab.wait_for("/^[2-9] ticks|^\\d\\d ticks/.test(byPath('clock:ticks')?.textContent ?? '')")
        .await;
    tab.click(&by_path("shop:hat:add")).await;
    tab.wait_for("byPath('cart')?.textContent === 'One product in the cart.' && byPath('last_added')?.textContent === 'Last: Hat'")
        .await;
    tab.click(&by_path("details_switch")).await;
    tab.wait_for("byPath('details')?.textContent.includes('Shipping') === true")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_grid_copies_a_phone_sorts_and_adds_a_user_in_its_dialog() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    tab.run(
        "Object.defineProperty(navigator.clipboard, 'writeText', \
         { configurable: true, value: async (text) => void (window.copied ??= []).push(text) })",
    )
    .await;
    rows_pushed(&tab).await;
    tab.double_click("[data-antilia-copy*='-555-']").await;
    tab.wait_for("window.copied?.length === 1 && window.copied[0].includes('-555-')")
        .await;

    tab.click("th a[data-dt-action='_bails-sort:last_name']").await;
    tab.wait_for("[...document.querySelectorAll('td b')].some((name) => name.textContent === 'Alvarez')")
        .await;

    // A dialog, which asks before it closes over a change.
    tab.click("[data-dt-action='antilia-crud-new']").await;
    tab.wait_for("byPath('users:edit:form:fields:first_name') != null")
        .await;
    tab.type_into(&by_path("users:edit:form:fields:first_name"), "Wilma")
        .await;
    tab.press("Escape").await;
    tab.wait_for("document.body.innerText.includes('Discard the changes?')")
        .await;
    tab.press("Escape").await;
    tab.wait_for("!document.body.innerText.includes('Discard the changes?')")
        .await;
    tab.type_into(&by_path("users:edit:form:fields:last_name"), "Browsergrid")
        .await;
    choose(&tab, "users:edit:form:fields:country", "Norway").await;
    tab.type_into(&by_path("users:edit:form:fields:city"), "Bergen").await;
    tab.type_into(&by_path("users:edit:form:fields:address"), "2 Harbour Road")
        .await;
    tab.click(&by_path("users:edit:form:save")).await;
    tab.wait_for("document.body.textContent.includes('Wilma Browsergrid')")
        .await;
    tab.wait_for("byPath('users:edit:form:fields:first_name') == null")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_grid_draws_its_actions_with_font_awesome_and_fills_its_rows_from_json() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    choose_in(&tab, "grid-option-icons", "Icon::font").await;
    tab.wait_for("document.querySelector('#bails-users a.antilia-crud-edit i.fa-pen') !== null")
        .await;
    tab.wait_for(
        "[...document.fonts].some((face) => face.family.includes('Font Awesome') && face.status === 'loaded')",
    )
    .await;

    choose_in(&tab, "grid-option-rows", "a mounted resource").await;
    tab.wait_for(&format!(
        "document.querySelector('#bails-users [data-dt-rows^=\"/api/users\"]') !== null && {IDLE}"
    ))
    .await;
    let keys = "[...document.querySelectorAll('#bails-users tbody tr[data-key]')].map((row) => row.dataset.key)";
    let first: Vec<String> = tab.eval(keys).await;
    assert_eq!(first.len(), 25);
    tab.click("#bails-users [data-dt-action='_bails-next']").await;
    tab.wait_for(&format!(
        "(() => {{ const keys = {keys}; return keys.length === 25 && !keys.includes({:?}); }})()",
        first[0]
    ))
    .await;
    tab.wait_for(&format!(
        "[...document.querySelectorAll('#bails-users tbody tr[data-key]')].every((row) => \
         row.querySelector('progress').hasAttribute('value') && row.querySelector('a.antilia-crud-edit i.fa-pen')) && \
         {IDLE}"
    ))
    .await;

    tab.click("#bails-users tbody tr[data-key] a.antilia-crud-edit").await;
    tab.wait_for("byPath('users:edit:form:fields:first_name') != null")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_grid_chooses_its_rows_selects_every_user_and_lays_out_its_body_as_its_options_say() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    let body = "document.querySelector('.ant-data-table-body')";
    tab.wait_for(&format!(
        "{body}.getBoundingClientRect().height === 800 && {body}.scrollHeight > {body}.clientHeight"
    ))
    .await;

    choose_in(&tab, "bails-users:table-rows-top", "50").await;
    // A click before the call is done may be taken by the veil, so each wait before one is for IDLE too.
    tab.wait_for(&format!(
        "document.body.textContent.includes('Showing 1 to 50 of') && \
         document.querySelectorAll('tr[data-key]').length === 50 && {IDLE}"
    ))
    .await;
    tab.click(".ant-data-table-select-page").await;
    tab.wait_for(&format!(
        "document.querySelector('.ant-data-table-selection-toolbar a')?.textContent.startsWith('Select all') && {IDLE}"
    ))
    .await;
    tab.click(".ant-data-table-selection-toolbar a").await;
    tab.wait_for(&format!(
        "document.body.textContent.includes('rows are selected.') && \
         document.querySelector('.ant-data-table-selection-count')?.textContent.includes(' selected') && {IDLE}"
    ))
    .await;

    choose_in(&tab, "grid-option-navigation", "both").await;
    tab.wait_for(&format!(
        "document.querySelectorAll('.ant-data-table-page-size').length === 2 && {IDLE}"
    ))
    .await;
    choose_in(&tab, "grid-option-unit", "percent of the parent").await;
    tab.wait_for(&format!(
        "{body}.getAttribute('data-dt-body-height') === '100%' && \
         document.querySelector('#grid-option-body_height').value === '100' && \
         document.querySelector('.ant-dataview-sized').getBoundingClientRect().height === 600 && {IDLE}"
    ))
    .await;
    tab.click("[data-dt-action='slow']").await;
    tab.wait_for("document.body.textContent.includes('The slow action is done.')")
        .await;
    assert!(browser.take_violations().is_empty());
}

/// The ids of the header cells of the JSON grid, joined by commas, as a script.
const GRID_COLUMNS: &str = "[...document.querySelectorAll('tr.ant-data-table-headers > th:not(.ant-data-table-filler)')]\
     .map((th) => th.getAttribute('data-dt-column-id')).join()";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_grids_columns_are_moved_resized_chosen_kept_and_reset() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    let first = "_selection,number,_actions,id,first_name,last_name,born,address,phones,progress";
    tab.wait_for(&format!("{GRID_COLUMNS} === '{first}'")).await;
    tab.run(
        "window.answered = 0; Bails.Event.subscribe(Bails.Event.Topic.AJAX_CALL_DONE, (_, call) => { \
         if (call.e === 'action') { window.answered += 1; } })",
    )
    .await;

    tab.run("document.querySelector(\"th[data-dt-column-id='first_name'] .antilia-col-mover\").focus()")
        .await;
    // Another call, such as a push, ending before the move is answered leaves the focus to give back (#587).
    tab.run(
        "document.addEventListener('keydown', () => Bails.Event.publish(Bails.Event.Topic.AJAX_CALL_DONE, null, \
         { e: 'push' }), { once: true })",
    )
    .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!(
        "{GRID_COLUMNS} === '_selection,number,_actions,id,last_name,first_name,born,address,phones,progress' && \
         document.activeElement.closest('th')?.getAttribute('data-dt-column-id') === 'first_name' && \
         window.answered === 1 && {IDLE}"
    ))
    .await;

    let born = "th[data-dt-column-id='born'] .antilia-col-mover";
    let distance: f64 = tab
        .eval(&format!(
            "(() => {{ const mover = document.querySelector(\"{born}\").getBoundingClientRect(); \
             const last = document.querySelector(\"th[data-dt-column-id='last_name']\").getBoundingClientRect(); \
             return last.left + 10 - (mover.left + mover.width / 2); }})()"
        ))
        .await;
    tab.drag(born, distance, 0.0).await;
    tab.wait_for(&format!(
        "{GRID_COLUMNS} === '_selection,number,_actions,id,born,last_name,first_name,address,phones,progress' && \
         !document.querySelector('.antilia-col-drop-marker, .antilia-col-move-ghost') && \
         window.answered === 2 && {IDLE}"
    ))
    .await;

    let address = "document.querySelector(\"th[data-dt-column-id='address']\").getBoundingClientRect().width";
    let before: f64 = tab.eval(address).await;
    tab.drag("th[data-dt-column-id='address'] > .antilia-col-resizer", 60.0, 0.0)
        .await;
    // The answer to the resize, the third, renders the column chooser again, so the chooser waits for it.
    tab.wait_for(&format!(
        "window.answered === 3 && {IDLE} && Math.abs({address} - {before} - 60) < 3"
    ))
    .await;

    tab.click("details.ant-data-table-column-chooser > summary").await;
    tab.click("[data-dt-column='city']").await;
    tab.click("[data-dt-apply]").await;
    let arranged = "_selection,number,_actions,id,born,last_name,first_name,address,phones,progress,city";
    tab.wait_for(&format!("{GRID_COLUMNS} === '{arranged}' && {IDLE}"))
        .await;

    // The old document shows the same columns, so its mark has to be gone before the new one is read.
    tab.reload().await;
    started(&tab).await;
    tab.wait_for(&format!("{GRID_COLUMNS} === '{arranged}'")).await;

    tab.click(&by_path("reset_columns")).await;
    tab.wait_for(&format!("{GRID_COLUMNS} === '{first}'")).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_column_dragged_by_its_title_moves_under_a_copy_of_its_header_and_does_not_sort() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    let first = "_selection,number,_actions,id,first_name,last_name,born,address,phones,progress";
    tab.wait_for(&format!("{GRID_COLUMNS} === '{first}' && {IDLE}")).await;
    let born = "th[data-dt-column-id='born']";
    let title = format!("{born} .ant-data-table-sort-title");
    // What a header cell and each element in it look like.
    tab.run(
        "window.lookOf = (cell) => [cell, ...cell.querySelectorAll('*')] \
         .filter((each) => !each.matches('.antilia-col-resizer')).map((each) => { \
         const { color, backgroundColor, font, textDecorationLine, padding } = getComputedStyle(each); \
         const { width, height } = each.getBoundingClientRect(); \
         return [each.localName, color, backgroundColor, font, textDecorationLine, padding, Math.round(width), \
         Math.round(height)].join(' '); }).join('\\n')",
    )
    .await;
    let look: String = tab.eval(&format!("lookOf(document.querySelector(\"{born}\"))")).await;
    let distance: f64 = tab
        .eval(&format!(
            "(() => {{ const title = document.querySelector(\"{title}\").getBoundingClientRect(); \
             const last = document.querySelector(\"th[data-dt-column-id='last_name']\").getBoundingClientRect(); \
             return last.left + 10 - (title.left + title.width / 2); }})()"
        ))
        .await;
    let held = tab.drag_and_hold(&title, distance, 0.0).await;
    let ghost = "document.querySelector('.antilia-col-move-ghost')";
    assert_eq!(
        tab.eval::<String>(&format!("lookOf({ghost}.firstElementChild)")).await,
        look
    );
    assert!(
        tab.eval::<bool>(&format!(
            "{ghost}.inert && {ghost}.textContent.includes(document.querySelector(\"{title}\").textContent) && \
             !{ghost}.querySelector('[id], [name], [href], [data-dt-action], [data-dt-column-id], [tabindex]')"
        ))
        .await,
        "the copy takes no part in the page"
    );
    tab.drop_at(held).await;
    tab.wait_for(&format!(
        "{GRID_COLUMNS} === '_selection,number,_actions,id,first_name,born,last_name,address,phones,progress' && \
         !{ghost} && {IDLE}"
    ))
    .await;
    let sorted = format!("document.querySelector(\"{born}\").getAttribute('aria-sort')");
    assert_eq!(tab.eval::<String>(&sorted).await, "none", "the drop is not a click");
    tab.click(&title).await;
    tab.wait_for(&format!("{sorted} === 'ascending' && {IDLE}")).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_grid_exports_its_users_as_csv_and_excel_without_leaving_the_page() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    let folder = browser.allow_downloads().await;
    tab.run("window.kept = true").await;

    tab.click("a.ant-data-table-export-csv").await;
    let csv = String::from_utf8(saved(&folder, "users.csv").await).expect("a CSV file in UTF-8");
    assert!(
        csv.starts_with("\"ID\",\"First Name\",\"Last Name\",\"Born\",\"Address\",\"Phones\",\"Progress\"\r\n"),
        "{csv}"
    );
    let footer = csv.lines().last().unwrap_or_default();
    assert!(footer.contains(" users\",\"\",\"Average age "), "{footer}");

    tab.click("a.ant-data-table-export-xlsx").await;
    assert!(saved(&folder, "users.xlsx").await.starts_with(b"PK"));
    assert!(tab.eval::<bool>("window.kept === true").await, "the page stayed");
    assert!(browser.take_violations().is_empty());
}

/// Keeps the calls on their way in `window.calls`, and every topic published in `window.topics`.
const CALLS: &str = "window.calls = []; window.topics = []; \
     Bails.Event.subscribe('*', (event, attrs) => { window.topics.push(event.type); \
     if (event.type === '/ajax/call/init') window.calls.push(attrs); \
     if (event.type === '/ajax/call/done') window.calls = window.calls.filter((call) => call !== attrs); })";

/// Waits until a push of a grid's rows has landed: the next is seconds away, so it does not hold the queue of a click
/// (#880).
async fn rows_pushed(tab: &Tab) {
    tab.run(CALLS).await;
    tab.wait_for(&format!(
        "window.topics.includes('/ajax/call/done') && window.calls.length === 0 && {IDLE}"
    ))
    .await;
}

/// Waits until the download the click on the page at `path` ordered came, as the client tells: its call went and its
/// answer ordered the download, which the browser then fetched.
async fn downloaded(tab: &Tab, path: &str) {
    let seen = std::sync::Mutex::new(String::new());
    eventually(
        &format!("{path}: the download of the click"),
        || async {
            let topics: Vec<String> = tab.eval("window.topics").await;
            let done = topics.iter().any(|topic| topic == "/download/success");
            *seen.lock().unwrap() = topics.join(" ");
            done.then_some(())
        },
        || format!("the client published {}", seen.lock().unwrap()),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_rows_action_of_either_grid_downloads_its_user_as_a_jcard() {
    for (path, button) in [
        ("/dynamic-data-table", "a.grid-jcard"),
        ("/bean-dynamic-data-table", "a.grid-jcard"),
    ] {
        let (_server, browser, tab) = page(path).await;
        let folder = browser.allow_downloads().await;
        // With room for the actions side by side: a narrow page scales their column as the others (#1032).
        tab.resize(1600, 900).await;
        tab.run("window.kept = true").await;
        let row = "document.querySelectorAll('tr[data-key]')[1]";
        let key: String = tab.eval(&format!("{row}.dataset.key")).await;
        let shown: String = tab.eval(&format!("{row}.textContent")).await;

        // As in Advanced Widgets: the actions right after the row's number, icon buttons on one line, named (#785).
        let each = "true,true,true,true,true";
        let actions = format!(
            "(() => {{ const cell = {row}.cells[2]; const box = cell.getBoundingClientRect(); \
                 const buttons = [...cell.querySelectorAll('a.ant-data-table-action.ant-data-table-icon-action')]; \
                 const top = buttons[0]?.getBoundingClientRect().top; \
                 return buttons.map((a) => {{ const own = a.getBoundingClientRect(); \
                 return [own.left >= box.left - 1 && own.right <= box.right + 1, Math.abs(own.top - top) < 1, \
                 a.querySelector('svg') !== null, a.title !== '' && a.getAttribute('aria-label') !== '', \
                 a.textContent.trim() === ''].join(); }}).join(' '); }})()"
        );
        // The columns are fitted to their content a moment after the page is ready.
        tab.wait_for(&format!("{actions} === '{}'", [each; 3].join(" "))).await;
        if path == "/dynamic-data-table" {
            rows_pushed(&tab).await;
        } else {
            tab.run(CALLS).await;
        }
        tab.run("window.topics = []").await;
        tab.click(&format!("tr[data-key=\"{key}\"] {button}")).await;
        downloaded(&tab, path).await;
        let file = saved(&folder, &format!("user-{key}.json")).await;
        let card: serde_json::Value = serde_json::from_slice(&file).expect("a jCard in JSON");
        assert_eq!(card[0], "vcard");
        let value = |name: &str| {
            card[1]
                .as_array()
                .and_then(|properties| properties.iter().find(|property| property[0] == name))
                .map(|property| property[3].clone())
                .unwrap_or_default()
        };
        for text in [&value("n")[0], &value("n")[1], &value("adr")[2], &value("adr")[3]] {
            let text = text.as_str().unwrap_or_default();
            assert!(
                !text.is_empty() && shown.contains(text),
                "{path}: {text} not in {shown}"
            );
        }
        assert!(tab.eval::<bool>("window.kept === true").await, "the page stayed");
        assert!(browser.take_violations().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_row_of_the_json_grid_pushed_while_its_action_is_pressed_keeps_the_click() {
    let (path, button) = ("/dynamic-data-table", "a.grid-jcard");
    let app = showcase::app(Mode::Development);
    let server = Server::start(Router::new().bails(app.clone())).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url(path)).await;
    started(&tab).await;
    let folder = browser.allow_downloads().await;
    rows_pushed(&tab).await;
    let key: String = tab
        .eval("document.querySelectorAll('tr[data-key]')[1].dataset.key")
        .await;
    let bar = format!("document.querySelector('tr[data-key=\"{key}\"] progress')");
    let action = format!("tr[data-key=\"{key}\"] {button}");

    // A value no user has, which the row written again by the push no longer shows.
    tab.mouse_down(&action).await;
    let left = format!("document.querySelector({action:?}).getBoundingClientRect().left");
    tab.run(&format!(
        "window.topics = []; window.left = {left}; {bar}.setAttribute('value', '0.5')"
    ))
    .await;
    app.pusher().send(
        showcase::progress::TOPIC,
        RowsPush::changed([key.as_str()]).fire_of(showcase::progress::TOPIC),
    );
    // The columns are laid out again before the next paint (#991): the action stays where it was pressed.
    tab.wait_for(&format!("{bar}.getAttribute('value') !== '0.5'")).await;
    assert!(
        tab.eval::<bool>(&format!("{left} === window.left")).await,
        "the action stayed in place"
    );
    tab.mouse_up(&action).await;

    downloaded(&tab, path).await;
    saved(&folder, &format!("user-{key}.json")).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn either_grid_keeps_its_columns_laid_out_as_the_server_draws_it_again() {
    // A push of the JSON grid's rows; the bean grid's whole table, drawn again as its page is selected.
    for (path, click) in [
        ("/dynamic-data-table", None),
        ("/bean-dynamic-data-table", Some("input.ant-data-table-select-page")),
    ] {
        let app = showcase::app(Mode::Development);
        let server = Server::start(Router::new().bails(app.clone())).await;
        let browser = Browser::launch().await;
        let tab = browser.open(&server.url(path)).await;
        started(&tab).await;
        tab.resize(1600, 900).await;
        let table = "document.querySelector('table.antilia-resizable-columns-laid-out')";
        tab.wait_for(&format!("{table} !== null && {IDLE}")).await;
        // The JSON grid subscribed to the pushes of its rows, the first of which has landed.
        if click.is_none() {
            rows_pushed(&tab).await;
        } else {
            tab.run(CALLS).await;
        }
        // Sampled on every frame: a table without its layout, or a column of another width (#991). The widths the
        // table takes once it has fitted the window are those it keeps.
        tab.run(
            "window.widths = () => { const table = document.querySelector('table[data-antilia-table]'); \
             return (table.classList.contains('antilia-resizable-columns-laid-out') ? '' : 'not laid out: ') + \
             [...table.tHead.rows[0].cells].map((cell) => Math.round(cell.getBoundingClientRect().width)).join(); }; \
             window.laid = null; window.lost = []; window.same = 0; window.last = ''; \
             const sample = () => { const widths = window.widths(); \
             if (window.laid === null) { window.same = widths === window.last ? window.same + 1 : 0; \
             window.last = widths; if (window.same === 10) window.laid = widths; } \
             else if (widths !== window.laid) window.lost.push(widths); requestAnimationFrame(sample); }; \
             requestAnimationFrame(sample)",
        )
        .await;
        tab.wait_for(&format!("window.laid !== null && {IDLE}")).await;
        for _ in 0..4 {
            tab.run("window.topics = []").await;
            match click {
                Some(click) => tab.click(click).await,
                None => {
                    let key: String = tab.eval("document.querySelector('tr[data-key]').dataset.key").await;
                    app.pusher().send(
                        showcase::progress::TOPIC,
                        RowsPush::changed([key.as_str()]).fire_of(showcase::progress::TOPIC),
                    );
                }
            }
            tab.wait_for(&format!(
                "window.topics.includes('/ajax/call/done') && window.calls.length === 0 && {IDLE}"
            ))
            .await;
        }
        let lost: Vec<String> = tab.eval("window.lost").await;
        assert!(
            lost.is_empty(),
            "{path}: laid out {}, then {lost:?}",
            tab.eval::<String>("window.laid").await
        );
        assert!(browser.take_violations().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_grid_repaints_in_place_the_rows_the_server_pushes() {
    repaints_pushed_rows("/dynamic-data-table").await;
}

async fn repaints_pushed_rows(path: &str) {
    let (_server, browser, tab) = page(path).await;
    tab.wait_for("document.documentElement.hasAttribute('data-bails-connected')")
        .await;
    assert_eq!(
        tab.eval::<u32>("document.querySelectorAll('tr[data-key] progress').length")
            .await,
        25
    );
    tab.run(
        "window.rows = [...document.querySelectorAll('tr[data-key]')]; \
         window.progress = window.rows.map((row) => row.querySelector('progress').value).join()",
    )
    .await;

    // Users shown make progress, which comes within a few seconds, and their rows are the same elements.
    tab.wait_for(
        "[...document.querySelectorAll('tr[data-key] progress')].map((bar) => bar.value).join() !== window.progress",
    )
    .await;
    assert!(
        tab.eval::<bool>("window.rows.every((row) => row.isConnected)").await,
        "repainted in place"
    );

    let keys = "[...document.querySelectorAll('tr[data-key]')].map((row) => row.dataset.key).join()";
    let shown: String = tab.eval(keys).await;
    tab.click(&by_path("push_rows")).await;
    let mut reversed: Vec<&str> = shown.split(',').collect();
    reversed.reverse();
    tab.wait_for(&format!("{keys} === '{}'", reversed.join(","))).await;
    tab.wait_for("document.body.innerText.includes('Pushed the rows of this page in reverse order via web sockets.')")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_pushed_update_leaves_the_open_column_chooser_and_its_ticks() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    tab.wait_for("document.documentElement.hasAttribute('data-bails-connected')")
        .await;
    tab.click("details.ant-data-table-column-chooser > summary").await;
    tab.click("[data-dt-column='city']").await;
    let kept = "document.querySelector('details.ant-data-table-column-chooser').open && \
         document.querySelector(\"[data-dt-column='city']\").getAttribute('aria-pressed') === 'true'";
    assert!(tab.eval::<bool>(kept).await);

    tab.run("window.progress = [...document.querySelectorAll('tr[data-key] progress')].map((bar) => bar.value).join()")
        .await;
    tab.wait_for(&format!(
        "[...document.querySelectorAll('tr[data-key] progress')].map((bar) => bar.value).join() !== window.progress \
         && {IDLE}"
    ))
    .await;
    assert!(tab.eval::<bool>(kept).await, "the push left the chooser alone");

    // Applying changes what the server renders in the chooser, which is then the new one, closed.
    tab.click("[data-dt-apply]").await;
    tab.wait_for(&format!(
        "{GRID_COLUMNS}.split(',').includes('city') && \
         !document.querySelector('details.ant-data-table-column-chooser').open && {IDLE}"
    ))
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bean_grid_edits_a_user_from_the_link_of_their_last_name() {
    let (_server, browser, tab) = page("/bean-dynamic-data-table").await;
    tab.click("a[data-dt-action='antilia-crud-edit']:not(.ant-data-table-icon-action)")
        .await;
    tab.wait_for(&floating("users:edit")).await;
    tab.type_into(&by_path("users:edit:form:fields:city"), " Nord").await;
    tab.click(&by_path("users:edit:form:save")).await;
    tab.wait_for(&format!(
        "!({}) && document.body.textContent.includes(' Nord, ')",
        floating("users:edit")
    ))
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bean_grid_veils_its_rows_for_a_rows_call_and_itself_for_the_others() {
    let (_server, browser, tab) = page("/bean-dynamic-data-table").await;
    // Each veil's height, as it is put over the page.
    tab.run(
        "Bails.configure({ veilDelay: 0 }); window.veils = []; \
         new MutationObserver((changes) => changes.forEach((change) => change.addedNodes.forEach((node) => { \
         if (/^bails-(local-)?veil$/.test(node.className)) { \
         veils.push(node.className + ' ' + Math.round(parseFloat(node.style.height || '0'))); } }))) \
         .observe(document.body, { childList: true })",
    )
    .await;
    for (step, (click, element)) in [
        ("input.ant-data-table-select", "[data-antilia-table] [id$='-rows']"),
        ("input.ant-data-table-select-page", "[data-antilia-table]"),
    ]
    .into_iter()
    .enumerate()
    {
        // The height before the call, whose answer may change it.
        tab.run(&format!(
            "window.expected = Math.round(document.querySelector(\"{element}\").getBoundingClientRect().height)"
        ))
        .await;
        tab.click(click).await;
        tab.wait_for(&format!(
            "veils.length === {} && veils[{step}] === 'bails-local-veil ' + expected && {IDLE}",
            step + 1
        ))
        .await;
    }
    tab.wait_for("document.querySelector('.bails-local-veil') === null")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bean_grids_floating_panel_shows_over_the_page_or_the_table_takes_the_focus_moves_and_closes_on_escape() {
    let (_server, browser, tab) = page("/bean-dynamic-data-table").await;
    let window = "[bails\\:path='users:edit'] > .antilia-floating-overlay-window";

    // Over the page by default, fixed to the browser's window; the first field takes the focus; Escape closes it.
    tab.click("[data-dt-action='antilia-crud-new']").await;
    tab.wait_for(&floating("users:edit")).await;
    assert_eq!(
        tab.eval::<String>("getComputedStyle(byPath('users:edit')).position")
            .await,
        "fixed"
    );
    tab.wait_for("document.activeElement === byPath('users:edit:form:fields:first_name')")
        .await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!({})", floating("users:edit"))).await;

    // Over the table, the veil covers the grid only; the header moves the window.
    choose_in(&tab, "grid-option-unit", "percent of the parent").await;
    tab.wait_for("document.querySelector('.ant-dataview-sized')?.getBoundingClientRect().height === 600")
        .await;
    choose_in(&tab, "grid-option-unit", "pixels").await;
    tab.wait_for("!document.querySelector('.ant-dataview-sized')").await;
    choose_in(&tab, "grid-option-overlay", "over the table").await;
    tab.click("[data-dt-action='antilia-crud-new']").await;
    tab.wait_for(&floating("users:edit")).await;
    assert_eq!(
        tab.eval::<String>("getComputedStyle(byPath('users:edit')).position")
            .await,
        "absolute"
    );
    let veiled = tab
        .eval::<bool>(
            "(() => { const veil = byPath('users:edit').getBoundingClientRect(); \
             const grid = byPath('users').getBoundingClientRect(); \
             return veil.top === grid.top && veil.height === grid.height; })()",
        )
        .await;
    assert!(veiled);
    let left = format!("document.querySelector({window:?}).getBoundingClientRect().left");
    let before = tab.eval::<f64>(&left).await;
    tab.drag(&format!("{window} .antilia-floating-panel-title"), 60.0, 20.0)
        .await;
    tab.wait_for(&format!("Math.abs({left} - {before} - 60) < 2")).await;

    // The close link closes it, and the server follows.
    tab.click(&format!("{window} a.antilia-floating-panel-close")).await;
    tab.wait_for(&format!("!({})", floating("users:edit"))).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn escape_leaves_the_bean_grids_floating_form_open_over_changes_and_over_errors() {
    let (_server, browser, tab) = page("/bean-dynamic-data-table").await;
    let open = floating("users:edit");
    tab.run(
        "window.closes = 0; document.addEventListener('click', (event) => { \
         if (event.target.closest('a.antilia-floating-panel-close')) { window.closes += 1; } }, true)",
    )
    .await;

    // A user's form not touched closes.
    tab.click("a[data-dt-action='antilia-crud-edit']:not(.ant-data-table-icon-action)")
        .await;
    tab.wait_for(&open).await;
    tab.wait_for("document.activeElement === byPath('users:edit:form:fields:first_name')")
        .await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!({open})")).await;
    assert_eq!(tab.eval::<u32>("window.closes").await, 1);

    // Changed, it stays, with what was typed.
    tab.click("[data-dt-action='antilia-crud-new']").await;
    tab.wait_for(&open).await;
    tab.type_into(&by_path("users:edit:form:fields:first_name"), "Ada")
        .await;
    tab.press("Escape").await;
    assert_eq!(tab.eval::<u32>("window.closes").await, 1);

    // Refused, its fields are written with what was typed, and it stays.
    tab.run("byPath('users:edit:form').noValidate = true").await;
    tab.click(&by_path("users:edit:form:save")).await;
    tab.wait_for("byPath('users:edit:form')?.dataset.modified === 'true'")
        .await;
    assert_eq!(
        tab.eval::<String>("byPath('users:edit:form:fields:first_name').defaultValue")
            .await,
        "Ada"
    );
    tab.press("Escape").await;
    assert_eq!(tab.eval::<u32>("window.closes").await, 1);

    // The close link closes it all the same.
    tab.click("[bails\\:path='users:edit'] a.antilia-floating-panel-close")
        .await;
    tab.wait_for(&format!("!({open})")).await;
    assert!(browser.take_violations().is_empty());
}

/// The grids that should look and behave alike (#543), by name, page and markup id of their table: the JSON grid, whose
/// rows the page fills from JSON, and the bean grid, whose rows the server renders.
const TWIN_GRIDS: [(&str, &str, &str); 2] = [
    ("json", "/dynamic-data-table", "bails-users:table"),
    ("bean", "/bean-dynamic-data-table", "bails-users:table"),
];

/// What the grid of the page shows, as a script whose value is a string: its rows by number and key, those selected
/// marked, its sorting, navigation, selection bar, rows per page, disabled actions, column chooser and the element of
/// it the focus is on.
const GRID_SEEN: &str = r#"(() => {
    const table = document.querySelector('table[data-antilia-table]');
    const text = (element) => element.innerText.replace(/\s+/g, ' ').trim();
    const menu = table.querySelector('.ant-data-table-column-chooser-menu');
    const outside = (element) => element.contains(menu)
        ? text(element).replace(text(menu), ' ').replace(/\s+/g, ' ').trim()
        : text(element);
    const box = table.querySelector('.ant-data-table-select-page');
    const focused = document.activeElement;
    return JSON.stringify({
        rows: [...table.querySelectorAll('tr[data-key]')].map((row) =>
            `${row.dataset.number}:${row.dataset.key}${row.querySelector('input[type=checkbox]')?.checked ? '+' : ''}`)
            .join(' '),
        sorted: [...table.querySelectorAll('th[aria-sort]')]
            .map((th) => `${th.dataset.dtColumnId} ${th.getAttribute('aria-sort')}`).join(),
        navigation: [...table.querySelectorAll('.ant-data-table-navigation')].map(outside),
        selection: [...table.querySelectorAll('.ant-data-table-selection-toolbar')].map(text),
        page: box ? `${box.checked}${box.indeterminate ? ' indeterminate' : ''}` : 'none',
        perPage: [...table.querySelectorAll('select[data-dt-action="_antilia-rows-per-page"]')]
            .map((select) => select.value),
        disabled: [...table.querySelectorAll('[data-dt-action]')]
            .filter((action) => action.matches(':disabled, [aria-disabled="true"], .ant-data-table-action-disabled'))
            .map((action) => action.dataset.dtAction).join(),
        chooser: table.querySelector('details.ant-data-table-column-chooser')?.open ?? null,
        columns: [...table.querySelectorAll('.ant-data-table-column-chooser-column')]
            .map((column) => `${column.lastElementChild.textContent} ${column.getAttribute('aria-pressed')}`).join(),
        focus: focused === table ? 'the table'
            : focused && table.contains(focused)
            ? [focused.tagName.toLowerCase(), focused.type, focused.dataset.dtAction,
               focused.getAttribute('aria-label'), focused.closest('tr[data-key]')?.dataset.number,
               focused.closest('th')?.dataset.dtColumnId]
                .filter(Boolean).join(' ')
            : `outside the table, on ${focused?.tagName.toLowerCase()}${focused?.id ? '#' + focused.id : ''}`,
    });
})()"#;

/// Marks what the grid shows before a step, for [`grid_after`].
async fn grid_before(tab: &Tab) {
    tab.run(&format!("window.gridBefore = {GRID_SEEN}; window.gridSame = 0"))
        .await;
}

/// What the grid shows once it changed from before the step `step`, no request waits for the server and it stayed so
/// for a few looks.
async fn grid_after(tab: &Tab, step: &str) -> String {
    let script = format!(
        "(() => {{ const seen = {GRID_SEEN}; \
         window.gridSame = seen !== window.gridBefore && seen === window.gridLast && \
         !document.documentElement.classList.contains('bails-busy') && !document.querySelector('[aria-busy=\"true\"]') \
         ? window.gridSame + 1 : 0; \
         window.gridLast = seen; return [window.gridSame >= 5, seen]; }})()"
    );
    let last = std::sync::Mutex::new(String::new());
    eventually(
        &format!("the grid after {step}"),
        || async {
            let (settled, seen) = tab.eval::<(bool, String)>(&script).await;
            *last.lock().unwrap() = seen.clone();
            settled.then_some(seen)
        },
        || format!("it showed {}", last.lock().unwrap()),
    )
    .await
}

/// The steps done on a grid, by name, with what the grid showed after each.
type GridSteps = Vec<(&'static str, String)>;

/// Keeps what the grid shows after the step `step`, once it did (see [`grid_after`]).
async fn grid_done(tab: &Tab, steps: &mut GridSteps, step: &'static str) {
    let seen = grid_after(tab, step).await;
    steps.push((step, seen));
}

/// Searches the grid in `tab`, whose table's markup id is `table`, for the users with a z in their names, which those
/// other tests add have not: its counts stay while those tests run.
async fn search_z(tab: &Tab, table: &str) {
    tab.type_into(&format!("{} input[type='search']", by_id(table)), "z")
        .await;
    grid_before(tab).await;
    tab.press("Enter").await;
    grid_after(tab, "a search").await;
}

async fn focus(tab: &Tab, selector: &str) {
    tab.run(&format!("document.querySelector({selector:?}).focus()")).await;
}

/// The same steps on the grid in `tab`, whose table's markup id is `table`, with the mouse and with the keys, and what
/// the grid showed after each.
async fn grid_steps(tab: &Tab, table: &str) -> GridSteps {
    let mut steps = GridSteps::new();

    search_z(tab, table).await;
    steps.push(("a search", tab.eval(GRID_SEEN).await));

    grid_before(tab).await;
    choose_in(tab, &format!("{table}-rows-top"), "50").await;
    grid_done(tab, &mut steps, "50 rows a page").await;

    for (step, element) in [
        ("the next page", "[data-dt-action='_bails-next']"),
        ("the last page", "[data-dt-action='_bails-last']"),
        ("the second page", "[data-dt-action='_antilia-page:1']"),
        ("the first page", "[data-dt-action='_bails-first']"),
        ("sorted by birth", "[data-dt-action='_bails-sort:born']"),
        (
            "sorted by birth, the youngest first",
            "[data-dt-action='_bails-sort:born']",
        ),
        ("every row of the page selected", ".ant-data-table-select-page"),
        (
            "every row selected from the navigation",
            ".ant-data-table-selection-toolbar a",
        ),
    ] {
        grid_before(tab).await;
        tab.click(element).await;
        grid_done(tab, &mut steps, step).await;
    }

    for (step, element, key) in [
        (
            "a row unselected by Space",
            ".ant-data-table-rows tr[data-key] input[type='checkbox']",
            " ",
        ),
        ("the next page by Enter", "[data-dt-action='_bails-next']", "Enter"),
        (
            "sorted by last name by Enter",
            "a.ant-data-table-sort[data-dt-action='_bails-sort:last_name']",
            "Enter",
        ),
    ] {
        focus(tab, element).await;
        grid_before(tab).await;
        tab.press(key).await;
        grid_done(tab, &mut steps, step).await;
    }

    let toggle = by_id(&format!("{table}-rows-top-control-toggle"));
    focus(tab, &toggle).await;
    tab.press("ArrowDown").await;
    tab.wait_for(&format!(
        "document.querySelector({toggle:?}).getAttribute('aria-expanded') === 'true'"
    ))
    .await;
    tab.press("ArrowDown").await;
    grid_before(tab).await;
    tab.press("Enter").await;
    grid_done(tab, &mut steps, "100 rows a page by the arrows and Enter").await;

    let chooser = "details.ant-data-table-column-chooser";
    focus(tab, &format!("{chooser} > summary")).await;
    tab.press("Enter").await;
    tab.wait_for(&format!("document.querySelector('{chooser}').open")).await;
    steps.push(("the column chooser opened by Enter", tab.eval(GRID_SEEN).await));
    tab.press("Escape").await;
    tab.wait_for(&format!("!document.querySelector('{chooser}').open"))
        .await;
    steps.push(("the column chooser closed by Escape", tab.eval(GRID_SEEN).await));
    steps
}

#[tokio::test]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_focus_put_on_a_grid_stays_when_it_is_rendered_again() {
    let server = Server::start(Router::new().bails(showcase::app(Mode::Development))).await;
    let browser = Browser::launch().await;

    for (grid, path, table) in TWIN_GRIDS {
        let tab = browser.open(&server.url(path)).await;
        started(&tab).await;
        search_z(&tab, table).await;
        grid_before(&tab).await;
        tab.click("[data-dt-action='_bails-last']").await;
        grid_after(&tab, "the last page").await;

        // A click from a script leaves the focus where it is, so only the render could move it.
        grid_before(&tab).await;
        tab.run("document.querySelector(\"a.ant-data-table-sort[data-dt-action='_bails-sort:born']\").click()")
            .await;
        grid_after(&tab, "sorted by birth").await;
        let kept: bool = tab
            .eval("document.activeElement === document.querySelector('table[data-antilia-table]')")
            .await;
        assert!(kept, "the {grid} grid lost the focus");
    }
}

/// How the grid of the page looks, as a script whose value is a string: the colors, fonts and spacing of its
/// navigation, headers, rows, the first selected, footer and selection count, and where its actions are.
const GRID_LOOK: &str = r#"(() => {
    const table = document.querySelector('table[data-antilia-table]');
    const box = (element) => element.getBoundingClientRect();
    const look = (selector, properties) => {
        const element = table.querySelector(selector);
        if (!element) {
            return `${selector}: none`;
        }
        const style = getComputedStyle(element);
        return `${selector}: ` + properties.map((property) => property === 'height'
            ? Math.round(box(element).height)
            : style.getPropertyValue(property)).join(' / ');
    };
    const colors = ['color', 'background-color', 'border-bottom-color', 'border-bottom-width', 'font-family',
        'font-size', 'font-weight'];
    const spacing = ['padding-top', 'padding-left'];
    const header = table.querySelector('tr.ant-data-table-headers > th:nth-child(3)');
    const title = header.querySelector('.ant-data-table-sort-title');
    const buttons = [...table.querySelectorAll('.ant-data-table-rows tr[data-key]:nth-of-type(2) a.ant-data-table-icon-action')];
    const navigation = table.querySelector('.ant-data-table-navigation');
    return [
        `the table: ${Math.round(box(table).width)} px wide, its navigation's parts \
${[...navigation.children].map((part) => Math.round(box(part).width)).join(', ')} px`,
        look('.ant-data-table-navigation', [...colors, ...spacing, 'height']),
        look('.ant-data-table-navigation input[type="search"]', [...colors, ...spacing, 'height']),
        look('.ant-data-table-navigation .antilia-dropdown-toggle', [...colors, ...spacing, 'height']),
        look('.ant-data-table-navigation .navigator a', colors),
        look('.ant-data-table-navigation .ant-data-table-action', [...colors, ...spacing, 'height']),
        look('.ant-data-table-selection-count', colors),
        look('tr.ant-data-table-headers > th[data-dt-column-id="first_name"]', [...colors, ...spacing, 'height']),
        look('tr.ant-data-table-headers > th[data-dt-column-id="first_name"] a.ant-data-table-sort', colors),
        look('.ant-data-table-rows tr[data-key]:nth-of-type(1)', ['background-color', 'height']),
        look('.ant-data-table-rows tr[data-key]:nth-of-type(1) > td:nth-child(4)', [...colors, ...spacing]),
        look('.ant-data-table-rows tr[data-key]:nth-of-type(2)', ['background-color']),
        look('.ant-data-table-rows tr[data-key]:nth-of-type(2) > td:nth-child(4)', [...colors, ...spacing]),
        look('.ant-data-table-rows tr[data-key]:nth-of-type(2) > td:nth-child(7)', ['white-space', 'text-align']),
        look('.ant-data-table-rows tr[data-key]:nth-of-type(2) a.ant-data-table-icon-action', [...colors, ...spacing, 'height']),
        look('tr.ant-data-table-footer > td:nth-child(4)', [...colors, ...spacing, 'height']),
        `the actions' header: ${title.textContent}, ${Math.round(box(header).right - box(title).right)} px from its \
right, ${header.querySelector('.antilia-col-resizer') ? 'resized' : 'not resized'}`,
        `the actions: ${buttons.map((button) => button.title).join(' and ')}, on \
${new Set(buttons.map((button) => Math.round(box(button).top))).size} line, \
to the ${getComputedStyle(buttons[0].parentElement).textAlign}`,
    ].join('\n');
})()"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bean_grid_does_and_looks_as_the_json_grid_in_light_and_dark() {
    let server = Server::start(Router::new().bails(showcase::app(Mode::Development))).await;
    let browser = Browser::launch().await;

    let mut done = Vec::new();
    for (_, path, table) in TWIN_GRIDS {
        let tab = browser.open(&server.url(path)).await;
        started(&tab).await;
        done.push(grid_steps(&tab, table).await);
    }
    for ((step, json), (_, bean)) in done[0].iter().zip(&done[1]) {
        assert_eq!(
            bean, json,
            "after {step}, the bean grid shows otherwise than the JSON grid"
        );
    }

    // Each grid with its first row selected, in a light theme and in the dark one, saved as a picture of its page.
    let pictures = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("twin-grids");
    std::fs::create_dir_all(&pictures).expect("a folder for the pictures");
    for (theme, choice, class) in [("light", "Default", "default"), ("dark", "Dark", "dark")] {
        let mut looks = Vec::new();
        for (grid, path, table) in TWIN_GRIDS {
            // The theme chosen on a first page is the site's, which both grids are then opened in.
            if grid == "json" {
                let first = browser.open(&server.url(path)).await;
                started(&first).await;
                choose(&first, "theme", choice).await;
                first
                    .wait_for(&format!(
                        "document.documentElement.classList.contains('antilia-theme-{class}')"
                    ))
                    .await;
            }
            let tab = browser.open(&server.url(path)).await;
            started(&tab).await;
            tab.wait_for(&format!(
                "document.documentElement.classList.contains('antilia-theme-{class}')"
            ))
            .await;
            started(&tab).await;
            search_z(&tab, table).await;
            grid_before(&tab).await;
            tab.click(".ant-data-table-rows tr[data-key] input[type='checkbox']")
                .await;
            grid_after(&tab, "the first row selected").await;
            // The mouse away from the rows, which it would light up.
            tab.hover(&by_path("demo_title")).await;
            // Before the picture of the whole page, which leaves the window wider, its columns not yet fitted to it.
            looks.push(tab.eval::<String>(GRID_LOOK).await);
            let picture = tab
                .page()
                .screenshot(ScreenshotParams::builder().full_page(true).build())
                .await
                .expect("a picture of the page");
            std::fs::write(pictures.join(format!("{grid}-{theme}.png")), picture).expect("the picture saved");
        }
        assert_eq!(
            looks[1], looks[0],
            "in the {theme} theme, the bean grid looks otherwise than the JSON grid"
        );
    }
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_table_is_measured_again_once_what_holds_it_changes_its_width() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    let table = "document.querySelector('table[data-antilia-table]')";
    let wider = format!("{table}.classList.contains('antilia-resizable-columns-wider')");
    let excess = format!("({table}.offsetWidth - {table}.parentElement.clientWidth)");
    let address = format!("{table}.querySelector('th[data-dt-column-id=\"address\"]')");
    tab.wait_for(&format!("{address} !== null")).await;
    // The columns are scaled to their parent, but for one with a least width, which it then does not fit (#1032).
    for (least, width, is_wider) in [
        ("0", "2400px", false),
        ("0", "300px", false),
        ("400", "2400px", false),
        ("400", "300px", true),
        ("400", "2400px", false),
    ] {
        tab.run(&format!(
            "{address}.setAttribute('data-min-width', '{least}'); {table}.parentElement.style.width = '{width}'"
        ))
        .await;
        tab.wait_for(&format!("{wider} === {is_wider} && {excess} > 1 === {is_wider}"))
            .await;
    }
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn on_a_phone_the_grids_laid_out_by_their_content_are_as_wide_as_the_page() {
    for (_, path, _) in TWIN_GRIDS {
        let (_server, browser, tab) = page(path).await;
        tab.wait_for("document.querySelector('.ant-data-table-rows tr[data-key]') !== null")
            .await;
        tab.resize(390, 844).await;
        tab.wait_for(
            "window.innerWidth === 390 && document.documentElement.scrollWidth <= 390 \
             && !document.querySelector('table[data-antilia-table]')\
             .classList.contains('antilia-resizable-columns-wider')",
        )
        .await;
        assert!(browser.take_violations().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn columns_stretching_the_grid_are_laid_out_by_their_content_and_fixed() {
    let (_server, browser, tab) = page("/dynamic-data-table").await;
    let table = "document.querySelector('table[data-antilia-table]')";
    tab.wait_for(&format!(
        "{table}.classList.contains('antilia-resizable-columns-stretch') \
         && {table}.classList.contains('antilia-resizable-columns-laid-out') \
         && getComputedStyle({table}).tableLayout === 'fixed'"
    ))
    .await;
    let width =
        |id: &str| format!("{table}.querySelector('th[data-dt-column-id=\"{id}\"]').getBoundingClientRect().width");
    // Once the rows came, which the JSON grid loads after the page.
    // In a parent with room for them, as the demo's at 1600 pixels.
    tab.run(&format!("{table}.parentElement.style.width = '1568px'")).await;
    // Measured as Advanced Widgets measures them: by the rows and the headers' text, not the head's handles.
    tab.wait_for(&format!(
        "{} > {} * 3 && {} < {}",
        width("address"),
        width("born"),
        width("born"),
        width("first_name")
    ))
    .await;
    assert!(
        tab.eval::<f64>(&format!(
            "{table}.getBoundingClientRect().width - {table}.parentElement.clientWidth"
        ))
        .await
        .abs()
            < 1.5,
        "as wide as its parent"
    );
    let address = format!(
        "document.querySelector('.ant-data-table-rows tr[data-key]').cells[{table}\
         .querySelector('th[data-dt-column-id=\"address\"]').cellIndex]"
    );
    assert_eq!(
        tab.eval::<String>(&format!("getComputedStyle({address}).whiteSpace"))
            .await,
        "nowrap",
        "an address on one line"
    );
    assert!(browser.take_violations().is_empty());
}

/// The check box of the row of the country `code` in the master.
fn country_box(code: &str) -> String {
    format!("[id='bails-tables:countries-row-{code}'] input[type=checkbox]")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_master_shows_a_countrys_users_and_the_tables_go_side_by_side() {
    let (_server, browser, tab) = page("/master-detail").await;
    let title = "document.querySelectorAll('.master-detail__title')[1].textContent";
    let checked = "document.querySelectorAll('.ant-data-table-selection input:checked').length";
    tab.click(&country_box("CA")).await;
    tab.wait_for(&format!("{title} === 'Users in Canada' && {checked} === 1"))
        .await;
    tab.click(&country_box("JP")).await;
    tab.wait_for(&format!("{title} === 'Users in Japan' && {checked} === 1"))
        .await;
    tab.click(&country_box("JP")).await;
    tab.wait_for(&format!("{title} === 'All users' && {checked} === 0"))
        .await;
    choose(&tab, "options:layout", "side by side").await;
    tab.wait_for("document.getElementById('bails-tables').classList.contains('master-detail--sideBySide')")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_master_and_detail_show_their_rows_320_pixels_high_under_their_navigation() {
    let (_server, browser, tab) = page("/master-detail").await;
    for table in ["bails-tables:countries", "bails-tables:users"] {
        let table = format!("document.getElementById('{table}')");
        tab.wait_for(&format!(
            "{table}.querySelector('.ant-data-table-body').getBoundingClientRect().height === 320 && \
             {table}.querySelector('tr.navigation').getBoundingClientRect().bottom <= \
             {table}.querySelector('tr.ant-data-table-headers').getBoundingClientRect().top && \
             {table}.querySelector('tfoot') === null"
        ))
        .await;
    }
    let users = "document.getElementById('bails-tables:users')";
    tab.click(&country_box("JP")).await;
    tab.wait_for(&format!(
        "document.querySelectorAll('.master-detail__title')[1].textContent === 'Users in Japan' && \
         {users}.querySelector('.ant-data-table-body').getBoundingClientRect().height === 320"
    ))
    .await;
    tab.wait_for(&format!("{users}.classList.contains('antilia-resizable-columns')"))
        .await;
    choose(&tab, "options:resize", "not").await;
    tab.wait_for(&format!(
        "!document.getElementById('bails-tables').querySelector('.antilia-resizable-columns') && \
         {users}.querySelector('.ant-data-table-body').getBoundingClientRect().height === 320"
    ))
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_masters_column_dragged_wider_keeps_its_width_on_the_server() {
    drags_wider("/master-detail", "bails-tables:countries", "code").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_details_column_dragged_wider_keeps_its_width_on_the_server() {
    drags_wider("/master-detail", "bails-tables:users", "city").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bean_grids_column_dragged_wider_keeps_its_width_on_the_server() {
    drags_wider("/bean-dynamic-data-table", "bails-users:table", "address").await;
}

/// Drags the edge of the column `column` of the table with the id `table` 60 pixels right with the mouse, and sees
/// the column that much wider once the server answered and after a reload (#735).
async fn drags_wider(path: &str, table: &str, column: &str) {
    let (_server, browser, tab) = page(path).await;
    let header = format!("document.getElementById('{table}').querySelector(\"th[data-dt-column-id='{column}']\")");
    let width = format!("{header}.getBoundingClientRect().width");
    tab.wait_for(&format!(
        "{header}?.querySelector(':scope > .antilia-col-resizer') != null"
    ))
    .await;
    let before: f64 = tab.eval(&width).await;
    tab.run(
        "window.answered = 0; Bails.Event.subscribe(Bails.Event.Topic.AJAX_CALL_DONE, (_, call) => { \
         if (call.e === 'action') { window.answered += 1; } })",
    )
    .await;
    tab.drag(
        &format!("[id='{table}'] th[data-dt-column-id='{column}'] > .antilia-col-resizer"),
        60.0,
        0.0,
    )
    .await;
    tab.wait_for(&format!(
        "window.answered === 1 && {IDLE} && Math.abs({width} - {before} - 60) < 3"
    ))
    .await;
    let resized: f64 = tab.eval(&width).await;

    tab.reload().await;
    started(&tab).await;
    tab.wait_for(&format!("Math.abs({width} - {resized}) < 3")).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_address_book_filters_by_a_box_ticked_and_a_value_found_and_shows_a_card() {
    let (_server, browser, tab) = page("/address-book").await;
    let count = "document.querySelector('.contacts__count').textContent";
    tab.click(&by_id(
        "bails-split:first:filters:facets:country:collapsible:list:values:DE:chosen",
    ))
    .await;
    tab.wait_for(&format!("{count} === '285 of 2,500 contacts'")).await;

    tab.type_into("input[placeholder='Find a profession…']", "pil").await;
    let pilot = "[...document.querySelectorAll('[role=option]')].find((option) => /^Pilot\\d+$/.test(option.textContent.trim()))";
    tab.wait_for(&format!("{pilot} !== undefined")).await;
    let found = tab
        .eval::<String>(&format!(
            "{pilot}.querySelector('.contacts-facet__suggestion > .contacts-facet__count').textContent"
        ))
        .await;
    tab.run(&format!("{pilot}.click()")).await;
    tab.wait_for(&format!(
        "{count} !== '285 of 2,500 contacts' && document.querySelectorAll('.contacts__chip').length === 2"
    ))
    .await;
    assert_eq!(
        tab.eval::<String>(count).await,
        format!("{found} of 2,500 contacts"),
        "the count suggested is what choosing the value leaves"
    );
    tab.wait_for("document.querySelectorAll('.contacts-facet__list.antilia-scrollbar-host').length === 3")
        .await;

    tab.click("[data-dt-action='contacts-card']").await;
    tab.wait_for(&opened("card_dialog")).await;
    tab.wait_for("document.getElementById('card-dialog-title').textContent.length > 0")
        .await;

    // The search counts the filters again, as it is typed; on a phone the names stay readable, the table scrolling.
    let (_server, other, tab) = page("/address-book").await;
    tab.type_into("input[placeholder='Name or email']", "dario.alvarez102")
        .await;
    tab.wait_for(&format!(
        "{count} === '1 of 2,500 contacts' && document.querySelectorAll('.contacts__filters input[type=checkbox]').length === 3"
    ))
    .await;
    tab.resize(390, 844).await;
    tab.wait_for(
        "Math.abs(document.querySelector('.contacts__crud th[data-dt-column-id=name]').getBoundingClientRect().width - 130) < 1 \
         && document.documentElement.scrollWidth <= window.innerWidth",
    )
    .await;
    assert!(other.take_violations().is_empty());
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_tree_grid_shows_the_card_of_a_row_clicked_and_takes_its_options() {
    let (_server, browser, tab) = page("/tree-grid").await;
    tab.wait_for("byPath('details:none') !== null").await;

    tab.click("[id$=taxa] tr[data-key=theropods] a.antilia-tree-toggle")
        .await;
    tab.wait_for("document.querySelector('[id$=taxa] tr[data-key=tyrannosaurus]') !== null")
        .await;
    tab.click("[id$=taxa] tr[data-key=tyrannosaurus] a.antilia-tree-content")
        .await;
    tab.wait_for("byPath('details:species:name')?.textContent === 'Tyrannosaurus rex'")
        .await;
    assert_eq!(
        tab.eval::<String>("byPath('details:group:name').textContent").await,
        "Theropods"
    );
    assert!(tab.eval::<bool>("byPath('details:none') === null").await);

    guide_ends_with_the_rows_shown(&tab).await;
    choose(&tab, "options:resize", "stretching").await;
    tab.wait_for("document.querySelector('[id$=taxa] table')?.dataset.dtResize === 'stretch'")
        .await;
    choose(&tab, "options:icons", "Icon::svg").await;
    tab.wait_for("document.querySelector('[id$=taxa] .antilia-tree-icon svg.antilia-svg-icon') !== null")
        .await;
    assert!(
        tab.eval::<bool>("document.querySelector('[id$=taxa] tr[data-key=tyrannosaurus]') !== null")
            .await,
        "the grid keeps its branches open"
    );
    guide_ends_with_the_rows_shown(&tab).await;
    choose(&tab, "options:icons", "Icon::font").await;
    tab.wait_for("document.querySelector('[id$=taxa] .antilia-tree-icon i.fa-solid') !== null")
        .await;
    tab.wait_for(
        "[...document.fonts].some((face) => face.family.includes('Font Awesome') && face.status === 'loaded')",
    )
    .await;
    assert_eq!(
        tab.eval::<String>("getComputedStyle(document.querySelector('[id$=taxa] i.fa-folder'), '::before').fontFamily")
            .await,
        "\"Font Awesome 7 Free\""
    );
    guide_ends_with_the_rows_shown(&tab).await;
    assert!(browser.take_violations().is_empty());
}

/// Holds the Name column of the tree grid by its edge and expects the guide and the shading to end where the rows
/// stop showing.
async fn guide_ends_with_the_rows_shown(tab: &Tab) {
    assert!(
        tab.eval::<bool>(
            "(() => { const resizer = document.querySelector(\"[id$=taxa] th[data-dt-column-id='name'] > \
             .antilia-col-resizer\"); const at = resizer.getBoundingClientRect(); \
             const pointer = (type) => new PointerEvent(type, { bubbles: true, pointerId: 1, button: 0, buttons: 1, \
             clientX: at.left, clientY: at.top }); resizer.dispatchEvent(pointer('pointerdown')); \
             const table = resizer.closest('table'); const shown = table.closest('.antilia-tree--scrolling'); \
             const end = shown.getBoundingClientRect().top + shown.clientTop + shown.clientHeight; \
             const ends = ['.antilia-col-resize-guide', '.antilia-col-resize-band'] \
             .map((each) => document.querySelector(each).getBoundingClientRect().bottom); \
             resizer.dispatchEvent(pointer('pointercancel')); \
             return table.getBoundingClientRect().bottom > end + 1 && ends.every((each) => Math.abs(each - end) < 1); })()"
        )
        .await
    );
}

/// The JavaScript expression of the size the element at `path` has, `[width, height]`.
fn size_of(path: &str) -> String {
    format!("[byPath({path:?}).offsetWidth, byPath({path:?}).offsetHeight]")
}

/// The JavaScript expression of whether the sizes the server knows say `text`.
fn known(text: &str) -> String {
    format!("byPath('sizes')?.textContent.includes({text:?}) && {IDLE}")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_resizables_are_dragged_keyed_reset_and_their_sizes_kept_by_the_server() {
    let (_server, browser, tab) = page("/resizable").await;
    let handle = |path: &str| format!("{} > .antilia-resizable-handle", by_path(path));
    tab.wait_for("document.querySelectorAll('.antilia-resizable > .antilia-resizable-handle').length === 3")
        .await;
    assert_eq!(
        tab.eval::<Vec<String>>(
            "(() => { const handle = byPath('note').lastElementChild; return [handle.getAttribute('role'), \
             handle.getAttribute('aria-orientation'), handle.getAttribute('aria-valuenow'), \
             handle.getAttribute('aria-valuemin'), handle.getAttribute('aria-valuemax'), \
             handle.getAttribute('aria-label'), String(handle.tabIndex)]; })()"
        )
        .await,
        [
            "separator",
            "horizontal",
            "120",
            "80",
            "480",
            "Drag, or use the arrow keys, to resize",
            "0"
        ]
    );
    let note = size_of("note");

    tab.drag(&handle("note"), 0.0, 100.0).await;
    tab.wait_for(&format!("{note}[1] === 220 && {}", known("the note 220 px high")))
        .await;

    tab.run(&format!("document.querySelector({:?}).focus()", handle("note")))
        .await;
    tab.press("ArrowDown").await;
    tab.press_shifted("ArrowDown").await;
    tab.wait_for(&format!("{note}[1] === 280 && {}", known("the note 280 px high")))
        .await;
    tab.press("End").await;
    tab.wait_for(&format!("{note}[1] === 480 && {}", known("the note 480 px high")))
        .await;
    tab.press("Home").await;
    tab.wait_for(&format!("{note}[1] === 80 && {}", known("the note 80 px high")))
        .await;

    tab.run(&format!(
        "(() => {{ const handle = document.querySelector({:?}); const at = handle.getBoundingClientRect(); \
         const pointer = (type, y) => new PointerEvent(type, {{ bubbles: true, pointerId: 7, button: 0, buttons: 1, \
         clientX: at.left + 5, clientY: y }}); handle.dispatchEvent(pointer('pointerdown', at.top)); \
         document.dispatchEvent(pointer('pointermove', at.top + 150)); }})()",
        handle("note")
    ))
    .await;
    tab.wait_for(&format!("{note}[1] === 230")).await;
    tab.press("Escape").await;
    tab.wait_for(&format!("{note}[1] === 80")).await;

    // An answer that arrives while a key is held leaves the size the key gave, which goes when the key is let go.
    tab.run(&format!(
        "(() => {{ const handle = document.querySelector({:?}); \
         const key = (type) => new KeyboardEvent(type, {{ bubbles: true, key: 'ArrowDown' }}); \
         handle.dispatchEvent(key('keydown')); Bails.Event.publish(Bails.Event.Topic.AJAX_CALL_DONE); \
         handle.dispatchEvent(key('keyup')); }})()",
        handle("note")
    ))
    .await;
    tab.wait_for(&format!("{note}[1] === 90 && {}", known("the note 90 px high")))
        .await;

    tab.double_click(&handle("note")).await;
    tab.wait_for(&format!(
        "{note}[1] === 120 && {}",
        known("the note as the page makes it high")
    ))
    .await;

    let side = size_of("side");
    tab.drag(&handle("side"), 60.0, 0.0).await;
    tab.wait_for(&format!("{side}[0] === 260 && {}", known("the side panel 260 px wide")))
        .await;

    let card = size_of("place:card");
    tab.drag(&handle("place:card"), 80.0, 40.0).await;
    tab.wait_for(&format!(
        "{card}[0] === 400 && {card}[1] === 220 && {}",
        known("the card 400 px × 220 px")
    ))
    .await;
    tab.double_click(&handle("place:card")).await;
    tab.wait_for(&format!(
        "{card}[0] === 320 && {card}[1] === 180 && {}",
        known("the card 320 px × 180 px")
    ))
    .await;
    tab.drag(&handle("place:card"), 80.0, 40.0).await;
    tab.wait_for(&known("the card 400 px × 220 px")).await;
    tab.click(&by_path("toggle")).await;
    tab.wait_for(&format!(
        "byPath('place:card') === null && {}",
        known("the card taken away")
    ))
    .await;
    tab.click(&by_path("toggle")).await;
    tab.wait_for(&format!(
        "byPath('place:card') !== null && {card}[0] === 400 && {card}[1] === 220"
    ))
    .await;
    tab.wait_for("byPath('place:card').lastElementChild?.classList.contains('antilia-resizable-handle')")
        .await;

    let loaded = |card: u32| {
        format!(
            "document.readyState === 'complete' && \
             byPath('side')?.lastElementChild?.classList.contains('antilia-resizable-handle') && \
             {side}[0] === 260 && {note}[1] === 120 && {card_size}[0] === {card} && {}",
            known("the side panel 260 px wide"),
            card_size = size_of("place:card"),
        )
    };
    // The old document satisfies the wait, so its mark has to be gone before the new one is read.
    tab.reload().await;
    started(&tab).await;
    tab.wait_for(&loaded(400)).await;
    tab.run("location.assign('/resizable')").await;
    tab.wait_for(&loaded(320)).await;
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of where the box at `path` is scrolled to: from its top and from its left.
fn scrolled(path: &str) -> String {
    format!("[byPath({path:?}).scrollTop, byPath({path:?}).scrollLeft]")
}

/// The JavaScript expression of whether line `line` of the growing box starts at its top, the box scrolled no more.
fn at_line(line: u32) -> String {
    format!(
        "(() => {{ const box = byPath('growing'); const line = byPath('growing:lines:{line}'); \
         return line !== null && Math.abs(line.getBoundingClientRect().top - box.getBoundingClientRect().top \
         - box.clientTop) < 1; }})()"
    )
}

/// The point at `x` and `y` of the box of the element the JavaScript expression `element` gives, from 0 to 1 across.
async fn point_in(tab: &Tab, element: &str, x: f64, y: f64) -> Point {
    let (left, top): (f64, f64) = tab
        .eval(&format!(
            "(() => {{ const box = {element}.getBoundingClientRect(); \
             return [box.left + box.width * {x}, box.top + box.height * {y}]; }})()"
        ))
        .await;
    Point { x: left, y: top }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_boxes_scroll_in_bars_dragged_paged_wheeled_and_keyed_and_the_server_scrolls_the_one_it_grows() {
    let (_server, browser, tab) = page("/scrollbar").await;
    tab.wait_for("document.querySelectorAll('.scrollbar-demo .antilia-scrollbar-host').length === 4")
        .await;
    // Each box's bars, by axis: the first keeps the browser's.
    let bars: Vec<String> = tab
        .eval(
            "[...document.querySelectorAll('.scrollbar-demo__box')].map((box) => \
             box.classList.contains('antilia-scrollbar-host') ? \
             [...box.parentElement.querySelectorAll(':scope > .antilia-scrollbar-track:not([hidden])')]\
             .map((track) => track.classList.contains('antilia-scrollbar-track--y') ? 'y' : 'x').sort().join('+') \
             : 'native')",
        )
        .await;
    assert_eq!(bars, ["native", "y", "x", "x+y", "y"]);
    let hidden: Vec<f64> = tab
        .eval(
            "['vertical', 'both', 'growing'].map((path) => byPath(path).offsetWidth - byPath(path).clientWidth \
             - parseFloat(getComputedStyle(byPath(path)).borderLeftWidth) \
             - parseFloat(getComputedStyle(byPath(path)).borderRightWidth))",
        )
        .await;
    assert!(
        hidden.iter().all(|width| width.abs() < 0.5),
        "the browser's bars are hidden: {hidden:?}"
    );

    // The thumb dragged scrolls the box, and the box scrolled moves the thumb.
    let thumb = |path: &str, axis: &str| {
        format!("[id='bails-{path}'] ~ .antilia-scrollbar-track--{axis} .antilia-scrollbar-thumb")
    };
    tab.drag(&thumb("vertical", "y"), 0.0, 40.0).await;
    let [top, _]: [f64; 2] = tab.eval(&scrolled("vertical")).await;
    assert!(top > 100.0, "dragging the thumb scrolls the box: {top}");
    tab.run("byPath('vertical').scrollTop = 0").await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).getBoundingClientRect().top - \
         document.querySelector({:?}).parentElement.getBoundingClientRect().top < 0.5",
        thumb("vertical", "y"),
        thumb("vertical", "y")
    ))
    .await;

    // A click on the track below the thumb pages down: nine tenths of the box.
    let track = format!("document.querySelector({:?}).parentElement", thumb("vertical", "y"));
    let below = point_in(&tab, &track, 0.5, 0.95).await;
    // The box scrolls smoothly, and its last frames come after it is within 2 px of the end: a wheel turned
    // meanwhile is lost to that scroll's end (#699). The test waits for the end itself.
    tab.run(
        "window.paged = false; byPath('vertical').addEventListener('scrollend', (event) => { \
         if (event.target.scrollTop > 0) { window.paged = true; } })",
    )
    .await;
    tab.page().click(below).await.expect("a click on the track");
    tab.wait_for(
        "window.paged && \
         Math.abs(byPath('vertical').scrollTop - Math.round(byPath('vertical').clientHeight * 0.9)) < 2",
    )
    .await;

    // The wheel and the keys scroll natively.
    // The wheel is routed by the last frame the browser drew: one sent before the frame that follows the scroll is
    // aimed at where the box was (#654).
    tab.run(
        "byPath('both').scrollIntoView({ block: 'center' }); \
         new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))",
    )
    .await;
    let middle = point_in(&tab, "byPath('both')", 0.5, 0.5).await;
    let wheel = DispatchMouseEventParams::builder()
        .r#type(DispatchMouseEventType::MouseWheel)
        .x(middle.x)
        .y(middle.y)
        .delta_x(120.0)
        .delta_y(120.0)
        .build()
        .expect("a wheel event has its type and its point");
    tab.page().execute(wheel).await.expect("the wheel turned");
    tab.wait_for(&format!("{0}[0] > 0 && {0}[1] > 0", scrolled("both")))
        .await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).getBoundingClientRect().left > \
         document.querySelector({:?}).parentElement.getBoundingClientRect().left",
        thumb("both", "x"),
        thumb("both", "x")
    ))
    .await;
    tab.run("byPath('vertical').scrollTop = 0; byPath('vertical').focus()")
        .await;
    // A key scrolls smoothly: one pressed before the scroll of the last ended is lost to it (#631). The listener comes
    // two frames after the scroll to the top, whose own end it would otherwise hear.
    tab.run(
        "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))).then(() => { \
         window.ended = false; byPath('vertical').addEventListener('scrollend', () => { window.ended = true; }); })",
    )
    .await;
    tab.press("End").await;
    tab.wait_for(
        "window.ended && \
         byPath('vertical').scrollTop + byPath('vertical').clientHeight >= byPath('vertical').scrollHeight - 1",
    )
    .await;
    tab.press("Home").await;
    tab.wait_for("byPath('vertical').scrollTop === 0").await;

    // The server renders the growing box again with 20 lines more, its bar takes the new size, and it scrolls the box
    // to the first of them; then to its bottom, its top, 100 px and line 10.
    let thumb_height = format!(
        "document.querySelector({:?}).getBoundingClientRect().height",
        thumb("growing", "y")
    );
    let before: f64 = tab.eval(&thumb_height).await;
    tab.click(&by_path("add_lines")).await;
    tab.wait_for(&format!("byPath('growing:lines:40') !== null && {}", at_line(21)))
        .await;
    tab.wait_for(&format!("{thumb_height} < {before} - 5")).await;
    assert_eq!(
        tab.eval::<Vec<u32>>(
            "[document.querySelectorAll('.scrollbar-demo .antilia-scrollbar').length, \
             byPath('growing').parentElement.querySelectorAll(':scope > .antilia-scrollbar-track').length, \
             byPath('growing').parentElement.querySelectorAll(':scope > .antilia-scrollbar-track:not([hidden])').length]"
        )
        .await,
        [4, 2, 1],
        "the box keeps its bars, one shown, in one wrapper"
    );
    tab.click(&by_path("to_bottom")).await;
    tab.wait_for("byPath('growing').scrollTop + byPath('growing').clientHeight >= byPath('growing').scrollHeight - 1")
        .await;
    tab.click(&by_path("to_top")).await;
    tab.wait_for("byPath('growing').scrollTop === 0").await;
    tab.click(&by_path("to_position")).await;
    tab.wait_for("Math.abs(byPath('growing').scrollTop - 100) < 1").await;
    tab.click(&by_path("to_line")).await;
    tab.wait_for(&at_line(10)).await;

    // In a light theme and in the dark one, the bars take the theme's colors; each saved as a picture of the page.
    let pictures = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("scrollbar");
    std::fs::create_dir_all(&pictures).expect("a folder for the pictures");
    let colors = format!(
        "(() => {{ const thumb = document.querySelector({:?}); \
         return [getComputedStyle(thumb).backgroundColor, getComputedStyle(thumb.parentElement).backgroundColor]; }})()",
        thumb("vertical", "y")
    );
    let mut looks = Vec::new();
    for (theme, choice, class) in [("light", "Default", "default"), ("dark", "Dark", "dark")] {
        choose(&tab, "theme", choice).await;
        tab.wait_for(&format!(
            "document.documentElement.classList.contains('antilia-theme-{class}')"
        ))
        .await;
        started(&tab).await;
        tab.wait_for("document.querySelectorAll('.scrollbar-demo .antilia-scrollbar-host').length === 4")
            .await;
        // The page 1024 px wide, as high as it is, at twice the pixels.
        let metrics = |height: i64, scale: f64| SetDeviceMetricsOverrideParams::new(1024, height, scale, false);
        tab.page()
            .execute(metrics(768, 1.0))
            .await
            .expect("the page 1024 px wide");
        let height: i64 = tab.eval("document.documentElement.scrollHeight").await;
        tab.page()
            .execute(metrics(height, 2.0))
            .await
            .expect("the page as high as it is");
        tab.run(
            "byPath('vertical').scrollTop = 160; byPath('both').scrollTop = 120; byPath('both').scrollLeft = 140; \
             byPath('horizontal').scrollLeft = 300; byPath('growing').scrollTop = 100;",
        )
        .await;
        tab.hover(&by_path("demo_title")).await;
        looks.push(tab.eval::<Vec<String>>(&colors).await);
        let picture = tab
            .page()
            .screenshot(ScreenshotParams::builder().build())
            .await
            .expect("a picture of the page");
        std::fs::write(pictures.join(format!("scrollbar-{theme}.png")), picture).expect("the picture saved");
        tab.page()
            .execute(ClearDeviceMetricsOverrideParams::default())
            .await
            .expect("the page as the window is");
    }
    assert_ne!(looks[0], looks[1], "the bars follow the theme");
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of whether the page asks before it is left (#685): a `beforeunload` it cancels.
const ASKS_BEFORE_LEAVING: &str = "!window.dispatchEvent(new Event('beforeunload', { cancelable: true }))";

/// The folder of the contract of the states of `data-modified` (#685), which `widgets/test/unsaved.test.mjs` checks.
fn unsaved_contracts() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../widgets/test/contracts")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_states_of_the_unsaved_contract_ask_before_the_page_is_left_over_a_desktop_window() {
    let (_server, browser, tab) = page("/desktop").await;
    tab.click(".antilia-desktop-pane[data-pane='1']").await;
    tab.wait_for(&format!("!{}.hidden", desktop_window("dropdowns"))).await;
    tab.click("[data-action=launcher]").await;
    tab.click("[data-launcher] [data-kind=notes]").await;
    let notes = desktop_window("notes-1");
    tab.wait_for(&format!(
        "{notes} !== null && !{notes}.hidden && {notes}.hasAttribute('data-asks')"
    ))
    .await;
    tab.click(&in_window("notes-1", "textarea")).await;
    assert!(!tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);

    let read = |name: &str| {
        let path = unsaved_contracts().join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    };
    let contract: serde_json::Value = serde_json::from_str(&read("unsaved.json")).expect("the contract");
    let states = contract["states"].as_object().expect("its states");
    for (name, state) in states {
        let fixture = read(&format!(
            "unsaved/{}",
            state["fixtures"][0].as_str().expect("a fixture")
        ));
        let edits = state.get("edits").cloned().unwrap_or_else(|| serde_json::json!([]));
        // The window's body holds the fixture alone, its fields edited as the state says, as the user would.
        tab.run(&format!(
            "(() => {{ const body = {notes}.querySelector('.antilia-window-body'); body.innerHTML = {fixture}; \
             for (const edit of {edits}) {{ const field = body.querySelector(edit.field); \
             if ('checked' in edit) {{ field.checked = edit.checked; }} else {{ field.value = edit.value; }} }} }})()",
            fixture = serde_json::Value::from(fixture.trim()),
        ))
        .await;
        assert_eq!(
            tab.eval::<bool>(ASKS_BEFORE_LEAVING).await,
            state["modified"].as_bool().expect("whether it is modified"),
            "{name}"
        );
    }

    // A form the browser sends leaves the page at once, without a question; a while after, the page asks again.
    tab.run(&format!(
        "{notes}.querySelector('.antilia-window-body').innerHTML = '<input name=\"title\" value=\"Draft\">'; \
         {notes}.querySelector('[name=title]').value = 'Final'; \
         document.body.append(Object.assign(document.createElement('form'), {{ id: 'sent' }}))"
    ))
    .await;
    assert!(tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    assert!(
        !tab.eval::<bool>(&format!(
            "document.getElementById('sent').dispatchEvent(new Event('submit', {{ bubbles: true, cancelable: true }})) \
             && {ASKS_BEFORE_LEAVING}"
        ))
        .await
    );
    tab.wait_for(ASKS_BEFORE_LEAVING).await;

    // The window closed by its question, its changes dropped, leaves nothing to ask about.
    tab.click(&in_window("notes-1", "[data-action=close]")).await;
    tab.wait_for("!document.querySelector('[data-desktop-dialog=confirm]').hidden")
        .await;
    tab.click("[data-desktop-dialog=confirm] [data-confirm=discard]").await;
    tab.wait_for(&format!("{notes} === null")).await;
    assert!(!tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_window_the_launcher_opens_comes_in_front_active_over_the_windows_of_its_pane() {
    let (_server, browser, tab) = page("/desktop").await;
    let bean = desktop_window("bean");
    tab.wait_for(&format!("!{bean}.hidden && {bean}.hasAttribute('data-active')"))
        .await;
    tab.click("[data-action=launcher]").await;
    tab.click("[data-launcher] [data-kind=notes]").await;
    let notes = desktop_window("notes-1");
    tab.wait_for(&format!(
        "{notes} !== null && !{notes}.hidden && {notes}.hasAttribute('data-active') && \
         !{bean}.hasAttribute('data-active') && document.activeElement === {notes} && \
         Number({notes}.getAttribute('data-z')) > Number({bean}.getAttribute('data-z')) && \
         {}",
        desktop_knows("Notes at 200, 40, 360 × 240 in Grids")
    ))
    .await;
    tab.click(&in_window("notes-1", "[data-action=close]")).await;
    tab.wait_for(&format!("{notes} === null && !{}", desktop_knows("Notes")))
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_keys_of_the_desktops_panes_are_the_texts_while_the_user_writes_in_a_window() {
    let (_server, browser, tab) = page("/desktop").await;
    let bean = desktop_window("bean");
    tab.wait_for(&format!("!{bean}.hidden && {bean}.hasAttribute('data-active')"))
        .await;
    // Whether the page leaves `key` with Ctrl and Shift to the browser.
    let left_alone = |target: &str, key: &str| {
        format!(
            "{target}.dispatchEvent(new KeyboardEvent('keydown', {{ key: '{key}', ctrlKey: true, \
             shiftKey: true, bubbles: true, cancelable: true }}))"
        )
    };
    let pane = "document.querySelector('[data-antilia-desktop]').getAttribute('data-pane')";

    let search = format!("{bean}.querySelector(\"input[name$='text']\")");
    for key in ["ArrowRight", "ArrowDown"] {
        assert!(tab.eval::<bool>(&left_alone(&search, key)).await, "{key}");
        assert_eq!(tab.eval::<String>(pane).await, "0", "{key}");
    }

    for (key, shown) in [
        ("ArrowRight", "1"),
        ("ArrowLeft", "0"),
        ("ArrowDown", "1"),
        ("ArrowUp", "0"),
    ] {
        assert!(!tab.eval::<bool>(&left_alone(&bean, key)).await, "{key}");
        assert_eq!(tab.eval::<String>(pane).await, shown, "{key}");
    }

    tab.run("[...document.querySelectorAll('.antilia-desktop-pane')].slice(1).forEach((button) => button.remove())")
        .await;
    assert!(tab.eval::<bool>(&left_alone(&bean, "ArrowDown")).await);
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_desktops_grid_edits_a_user_by_its_last_name_and_asks_before_its_window_closes_with_changes() {
    let (_server, browser, tab) = page("/desktop").await;
    let bean = desktop_window("bean");
    tab.wait_for(&format!("!{bean}.hidden && {bean}.hasAttribute('data-active')"))
        .await;
    // What is typed in the search is nothing to lose.
    let search = in_window("bean", "input[name$='text']");
    tab.run(&format!(
        "(() => {{ const search = document.querySelector({search:?}); const events = Bails.Event; \
         search.addEventListener('input', () => {{ window.typed = performance.now(); }}); \
         events.subscribe(events.Topic.AJAX_CALL_BEFORE, (_event, call) => \
         {{ if (call?.c === search.id) window.asked = performance.now(); }}); \
         events.subscribe(events.Topic.AJAX_CALL_DONE, (_event, call) => \
         {{ if (call?.c === search.id) window.found = window.asked; }}); }})()"
    ))
    .await;
    tab.click(&search).await;
    tab.type_text("al").await;
    assert!(!tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    // As a user waits for the rows found: an answer that redraws them under the pointer takes the click (#1259).
    tab.wait_for("window.found > window.typed").await;

    let field = "document.querySelector('.user-edit input')";
    let form_open = format!("{field} !== null && {field}.checkVisibility()");
    tab.click(&in_window(
        "bean",
        "tbody td a[data-dt-action='antilia-crud-edit']:not(.ant-data-table-action)",
    ))
    .await;
    tab.wait_for(&form_open).await;
    assert!(!tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    tab.click(".user-edit input").await;
    tab.type_text("Zoe").await;
    let asks = tab.eval::<bool>(ASKS_BEFORE_LEAVING).await;
    // It failed twice in CI only (#1259): a failure tells whether the text or the question was lost.
    let seen: String = tab
        .eval(&format!(
            "JSON.stringify({{ value: {field}?.value, written: {field}?.defaultValue, \
             focused: document.activeElement?.outerHTML.slice(0, 200), \
             window: {bean}.cloneNode(false).outerHTML }})"
        ))
        .await;
    assert!(asks, "the page does not ask: {seen}");

    // The form covers the page: the window closes by its own button, as the keyboard presses it.
    tab.run(&format!("{bean}.querySelector('[data-action=close]').click()"))
        .await;
    tab.wait_for("!document.querySelector('[data-desktop-dialog=confirm]').hidden")
        .await;
    tab.run("document.querySelector('[data-desktop-dialog=confirm] [data-confirm=discard]').click()")
        .await;
    tab.wait_for(&format!(
        "{bean}.hidden && {}",
        desktop_knows("Bean grid at 56, 56, 900 × 460 in Grids, closed")
    ))
    .await;
    assert!(!tab.eval::<bool>(ASKS_BEFORE_LEAVING).await);
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_columns_of_a_desktops_grid_are_as_wide_as_their_text() {
    let (_server, browser, tab) = page("/desktop").await;
    let table = format!(
        "document.querySelector('{}')",
        in_window("bean", "table.antilia-resizable-columns-laid-out")
    );
    tab.page()
        .execute(SetDeviceMetricsOverrideParams::new(1280, 900, 1.0, false))
        .await
        .expect("the page 1280 px wide");
    tab.wait_for(&format!("{table} !== null")).await;
    tab.wait_for(&format!("{table}.querySelectorAll('td').length > 20"))
        .await;
    let cut: Vec<String> = tab
        .eval(
            &r#"[...TABLE.querySelectorAll(':not(th)')].flatMap((each) => {
                const style = getComputedStyle(each);
                const text = each.textContent.trim();
                if (style.textOverflow !== 'ellipsis' || text === '' || !each.checkVisibility()) {
                    return [];
                }
                const range = document.createRange();
                range.selectNodeContents(each);
                const needed = range.getBoundingClientRect().width;
                const room = each.getBoundingClientRect().width - parseFloat(style.paddingLeft)
                    - parseFloat(style.paddingRight) - parseFloat(style.borderLeftWidth)
                    - parseFloat(style.borderRightWidth);
                return needed > room + 0.02 ? [`${text}: ${needed} in ${room}`] : [];
            })"#
            .replace("TABLE", &table),
        )
        .await;
    assert_eq!(cut, Vec::<String>::new());
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of the window `key` of the desktop.
fn desktop_window(key: &str) -> String {
    format!("document.getElementById('bails-desktop:{key}-window')")
}

/// The CSS selector of what `inside` names in the window `key` of the desktop.
fn in_window(key: &str, inside: &str) -> String {
    format!("{} {inside}", by_id(&format!("bails-desktop:{key}-window")))
}

/// The JavaScript expression of whether the desktop's dialog `kind` is shown, titled `title`.
fn desktop_asks(kind: &str, title: &str) -> String {
    format!(
        "!document.querySelector('[data-desktop-dialog={kind}]').hidden && \
         document.querySelector('[data-desktop-dialog={kind}] h1').textContent\
         .replace(/[\\u2068\\u2069]/g, '') === {title:?}"
    )
}

/// The JavaScript expression of whether what the server knows of the desktop says `text`.
fn desktop_knows(text: &str) -> String {
    format!("byPath('states')?.textContent.includes({text:?})")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_desktops_windows_move_minimize_tile_and_launch_in_panes_and_the_server_keeps_them() {
    let (_server, browser, tab) = page("/desktop").await;
    let json = desktop_window("json");
    let bean = desktop_window("bean");
    let dropdowns = desktop_window("dropdowns");
    let keyboard = desktop_window("keyboard");
    tab.wait_for(&format!(
        "{bean}.style.getPropertyValue('--antilia-window-x') === '56px' && {bean}.hasAttribute('data-active') && \
         {keyboard}.hidden && {dropdowns}.hidden"
    ))
    .await;

    tab.drag(&in_window("bean", ".antilia-window-title"), 100.0, 50.0).await;
    tab.wait_for(&format!(
        "{bean}.style.getPropertyValue('--antilia-window-x') === '156px' && {}",
        desktop_knows("Bean grid at 156, 106, 900 × 460 in Grids")
    ))
    .await;

    tab.click(&in_window("json", "[data-action=minimize]")).await;
    tab.wait_for(&format!(
        "{json}.hidden && {}",
        desktop_knows("JSON grid at 16, 16, 900 × 460 in Grids, minimized")
    ))
    .await;
    tab.click(".antilia-desktop-task[data-window=json]").await;
    tab.wait_for(&format!(
        "!{json}.hidden && {json}.hasAttribute('data-active') && !{}",
        desktop_knows("JSON grid at 16, 16, 900 × 460 in Grids, minimized")
    ))
    .await;

    tab.click(".antilia-desktop-pane[data-pane='1']").await;
    tab.wait_for(&format!(
        "!{dropdowns}.hidden && {json}.hidden && {bean}.hidden && {}",
        desktop_knows("showing Dropdowns")
    ))
    .await;

    tab.click("[data-action=launcher]").await;
    tab.click("[data-launcher] [data-kind=notes]").await;
    let notes = desktop_window("notes-1");
    tab.wait_for(&format!(
        "{notes} !== null && !{notes}.hidden && {notes}.getAttribute('data-pane') === '1' && {}",
        desktop_knows("Notes at 200, 40, 360 × 240 in Dropdowns")
    ))
    .await;
    tab.click(&in_window("notes-1", "textarea")).await;
    tab.type_text("A note").await;
    tab.click(&in_window("notes-1", "[data-action=close]")).await;
    tab.wait_for(&desktop_asks("confirm", "Close Notes?")).await;
    tab.click("[data-desktop-dialog=confirm] [data-confirm=discard]").await;
    tab.wait_for(&format!("{notes} === null && !{}", desktop_knows("Notes")))
        .await;

    tab.click("[data-action=rename-pane]").await;
    tab.wait_for(&desktop_asks("prompt", "Rename Dropdowns")).await;
    tab.click("[data-desktop-dialog=prompt] [data-confirm=cancel]").await;

    let panes = "document.querySelectorAll('.antilia-desktop-pane[data-pane]')";
    let number: u32 = tab.eval(&format!("{panes}.length + 1")).await;
    let suggested = format!("Pane {number}");
    let name = "document.querySelector('[data-desktop-dialog=prompt] input')";
    tab.click("[data-action=add-pane]").await;
    tab.wait_for(&format!(
        "{} && {name}.value === {suggested:?}",
        desktop_asks("prompt", "New pane")
    ))
    .await;
    tab.run(&format!("{name}.value = ' '")).await;
    tab.click("[data-desktop-dialog=prompt] [data-confirm=ok]").await;
    tab.wait_for(&format!(
        "{panes}.length === {number} && {panes}[{number} - 1].textContent === {suggested:?} && {}",
        desktop_knows(&format!("showing {suggested}"))
    ))
    .await;
    tab.click("[data-action=remove-pane]").await;
    tab.wait_for(&format!("{panes}.length === {number} - 1")).await;

    tab.click(".antilia-desktop-pane[data-pane='0']").await;
    tab.wait_for(&format!("!{json}.hidden && !{bean}.hidden && {dropdowns}.hidden"))
        .await;
    tab.click("[data-action=tile][data-layout=columns]").await;
    tab.wait_for(&format!(
        "{json}.style.getPropertyValue('--antilia-window-y') === '0px' && \
         {bean}.style.getPropertyValue('--antilia-window-y') === '0px' && \
         Math.abs({bean}.getBoundingClientRect().left - {json}.getBoundingClientRect().left) > 100 && {}",
        desktop_knows(" at 0, 0, ")
    ))
    .await;
    let places = format!(
        "JSON.stringify([{json}, {bean}].map((window) => ['x', 'y', 'width', 'height']\
         .map((property) => window?.style.getPropertyValue('--antilia-window-' + property)).join(' ')))"
    );
    let tiled: String = tab.eval(&places).await;

    tab.reload().await;
    tab.wait_for(&format!("{places} === {tiled:?}")).await;
    started(&tab).await;

    choose_in(&tab, "bails-options:taskbar", "On the left").await;
    tab.wait_for(&format!(
        "byPath('desktop')?.classList.contains('antilia-desktop-taskbar-left') && {}",
        desktop_knows("taskbar on the left")
    ))
    .await;

    tab.click(&by_path("options:open_keyboard")).await;
    tab.wait_for(&format!(
        "!{keyboard}.hidden && {keyboard}.hasAttribute('data-active') && !{}",
        desktop_knows("minimized")
    ))
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_focus_follows_the_desktops_windows_and_the_arrows_open_its_menus() {
    let (_server, browser, tab) = page("/desktop").await;
    let json = desktop_window("json");
    let bean = desktop_window("bean");
    let active = |window: &str| format!("{window}.hasAttribute('data-active')");
    let focused = |target: &str| format!("document.activeElement === {target}");
    tab.wait_for(&format!("!{bean}.hidden && {}", active(&bean))).await;

    // The focus come into the window behind brings it to the front.
    let maximize = format!("{json}.querySelector('[data-action=maximize]')");
    let minimize = format!("{json}.querySelector('[data-action=minimize]')");
    tab.run(&format!("{minimize}.focus()")).await;
    tab.wait_for(&active(&json)).await;
    tab.press("Tab").await;
    tab.wait_for(&focused(&maximize)).await;

    // Ctrl+Tab goes round the windows, and each gets its focus back.
    tab.run(&format!(
        "{maximize}.dispatchEvent(new KeyboardEvent('keydown', \
         {{ key: 'Tab', ctrlKey: true, bubbles: true, cancelable: true }}))"
    ))
    .await;
    tab.wait_for(&format!(
        "!{} && !{json}.contains(document.activeElement)",
        active(&json)
    ))
    .await;
    tab.click(".antilia-desktop-task[data-window=json]").await;
    tab.wait_for(&format!("{} && {}", active(&json), focused(&maximize)))
        .await;

    // The arrows open the menus, and Escape gives the focus back.
    for button in [
        in_window("json", "[data-action=pane]"),
        "[data-action=menu]".to_owned(),
        "[data-action=launcher]".to_owned(),
    ] {
        let opener = format!("document.querySelector({button:?})");
        for key in ["ArrowDown", "ArrowUp"] {
            tab.run(&format!("{opener}.focus()")).await;
            tab.press(key).await;
            tab.wait_for(&format!(
                "{opener}.getAttribute('aria-expanded') === 'true' && \
                 document.activeElement.getAttribute('role') === 'menuitem'"
            ))
            .await;
            tab.press("Escape").await;
            tab.wait_for(&format!(
                "{opener}.getAttribute('aria-expanded') === 'false' && {}",
                focused(&opener)
            ))
            .await;
        }
    }

    // A window minimized, moved to another pane or closed leaves the focus to the one in front.
    tab.run(&format!("{minimize}.focus()")).await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{json}.hidden && {bean}.contains(document.activeElement)"))
        .await;
    tab.click(".antilia-desktop-task[data-window=json]").await;
    tab.wait_for(&focused(&minimize)).await;
    tab.run(&format!("{json}.querySelector('[data-action=pane]').focus()"))
        .await;
    tab.press("ArrowDown").await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{json}.hidden && {json}.getAttribute('data-pane') === '1' && {bean}.contains(document.activeElement)"
    ))
    .await;
    tab.click(".antilia-desktop-pane[data-pane='1']").await;
    tab.click("[data-action=launcher]").await;
    tab.click("[data-launcher] [data-kind=notes]").await;
    let notes = desktop_window("notes-1");
    tab.wait_for(&format!("{notes} !== null && {}", active(&notes))).await;
    tab.run(&format!("{notes}.querySelector('[data-action=close]').focus()"))
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{notes} === null && document.querySelector('section[data-window][data-active]:not([hidden])')\
         ?.contains(document.activeElement)"
    ))
    .await;
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of the code editor page's editor.
const CODE_EDITOR: &str = "byPath('cases:editor_case:editor_form:editor')";

/// The JavaScript expression of whether what the server knows of the code editor's sample says `text`.
fn code_known(text: &str) -> String {
    format!("byPath('cases:editor_case:known')?.textContent.includes({text:?})")
}

/// The JavaScript expression of whether what the server heard last of the code editor is `text`.
fn code_heard(text: &str) -> String {
    format!("byPath('cases:editor_case:editor_form:heard')?.textContent === {text:?}")
}

/// The JavaScript expression of whether the code editor shows `text`, its lines one after the other.
fn code_shown(text: &str) -> String {
    format!(
        "{CODE_EDITOR}?.classList.contains('antilia-code-editor') && \
         {CODE_EDITOR}.querySelector('.cm-content')?.textContent === {text:?}"
    )
}

/// The JavaScript expression of whether `scroller` has both scroll bars of its own, the vertical one shown with its
/// thumb, and the browser's own hidden.
fn scrolls_in_bars(scroller: &str) -> String {
    format!(
        "{scroller}?.classList.contains('antilia-scrollbar-host') && \
         getComputedStyle({scroller}).scrollbarWidth === 'none' && \
         {scroller}.parentElement.querySelectorAll(':scope > .antilia-scrollbar-track').length === 2 && \
         {scroller}.parentElement.querySelector(':scope > .antilia-scrollbar-track--y:not([hidden])') !== null && \
         {scroller}.scrollTop > 0"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_editors_scroll_their_text_in_the_scroll_bars_of_the_widgets() {
    let (_server, browser, tab) = page("/code-editor").await;
    tab.wait_for(&format!(
        "{CODE_EDITOR}?.querySelector('.antilia-scrollbar > .cm-scroller') !== null"
    ))
    .await;
    tab.click(&format!(
        "{} .cm-content",
        by_path("cases:editor_case:editor_form:editor")
    ))
    .await;
    for _ in 0..30 {
        tab.press("Enter").await;
    }
    tab.wait_for(&scrolls_in_bars(&format!(
        "{CODE_EDITOR}?.querySelector('.cm-scroller')"
    )))
    .await;
    // the line of the cursor stays above the bar along the bottom
    tab.type_text(&"x".repeat(200)).await;
    tab.wait_for(&format!(
        "((track) => track && !track.hidden && \
         {CODE_EDITOR}.querySelector('.cm-activeLine').getBoundingClientRect().bottom <= \
         track.getBoundingClientRect().top + 1)\
         ({CODE_EDITOR}.querySelector('.antilia-scrollbar-track--x'))"
    ))
    .await;
    assert!(browser.take_violations().is_empty());

    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    tab.click(&format!(
        "{} .antilia-rich-text-content h2",
        by_path("cases:article_case:editor_form:editor")
    ))
    .await;
    for _ in 0..30 {
        tab.press("Enter").await;
    }
    tab.wait_for(&scrolls_in_bars(&format!(
        "{ARTICLE}?.querySelector('.antilia-rich-text-content')"
    )))
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_code_editor_highlights_its_languages_and_the_pages_own_and_the_server_keeps_what_the_user_did() {
    let (_server, browser, tab) = page("/code-editor").await;
    tab.wait_for(&format!(
        "{CODE_EDITOR}?.classList.contains('antilia-code-editor') && \
         {CODE_EDITOR}.querySelector('.cm-content .tok-keyword')?.textContent === 'package' && \
         document.getElementById('code-editor-sample-text').getAttribute('aria-hidden') === 'true'"
    ))
    .await;
    tab.click("label[for='code-editor-sample-text']").await;
    tab.wait_for(&format!(
        "document.activeElement === {CODE_EDITOR}.querySelector('.cm-content') && \
         document.activeElement.getAttribute('aria-label') === 'Order.java'"
    ))
    .await;

    tab.click(&format!(
        "{} .cm-content",
        by_path("cases:editor_case:editor_form:editor")
    ))
    .await;
    tab.wait_for(&code_heard("The server heard you entered Order.java."))
        .await;
    // Typed over a selection starting in a highlighted token: no style-src-attr violation (#552), and a bracket wraps it.
    tab.press_ctrl("a").await;
    tab.press("(").await;
    tab.wait_for(&format!(
        "{CODE_EDITOR}.querySelector('textarea').value.startsWith('(package ') && \
         {CODE_EDITOR}.querySelector('textarea').value.endsWith('}}\\n)')"
    ))
    .await;
    tab.press_ctrl("a").await;
    tab.type_text("class A {}").await;
    tab.press("Enter").await;
    tab.type_text("class B {}").await;
    tab.wait_for(&format!(
        "{} && {}",
        code_shown("class A {}class B {}"),
        code_known(
            "Order.java, 2 lines; the cursor on line 2, column 11; 0 characters selected; the size the page gives \
             it; changes not saved."
        )
    ))
    .await;
    tab.press_ctrl("s").await;
    tab.wait_for(&format!(
        "{} && {}",
        code_heard("Saved Order.java."),
        code_known("all saved.")
    ))
    .await;

    tab.drag(
        &format!(
            "{} > .antilia-resizable-handle",
            by_path("cases:editor_case:editor_form:editor")
        ),
        0.0,
        60.0,
    )
    .await;
    let sized =
        format!("byPath('cases:editor_case:known')?.textContent.includes(`auto × ${{{CODE_EDITOR}.offsetHeight}} px`)");
    tab.wait_for(&sized).await;
    let height: u32 = tab.eval(&format!("{CODE_EDITOR}.offsetHeight")).await;

    tab.run(&format!("{CODE_EDITOR}.querySelector('.cm-content').focus()"))
        .await;
    tab.run("document.activeElement.blur()").await;
    tab.wait_for(&code_heard("The server heard you left Order.java, with its text."))
        .await;

    choose(&tab, "cases:editor_case:controls:language", "Log").await;
    tab.wait_for(&format!(
        "byPath('cases:editor_case:editor_form:name')?.textContent === 'shop.log' && \
         {}",
        code_known("shop.log, 7 lines; the cursor on line 1, column 1")
    ))
    .await;
    let tokens = |kind: &str| {
        format!("[...{CODE_EDITOR}.querySelectorAll('.cm-content .tok-{kind}')].map((token) => token.textContent)")
    };
    tab.wait_for(&format!("{}.includes('ERROR')", tokens("invalid"))).await;
    assert!(
        tab.eval::<Vec<String>>(&tokens("meta"))
            .await
            .contains(&"WARN".to_owned())
    );
    assert!(
        tab.eval::<Vec<String>>(&tokens("number"))
            .await
            .contains(&"2026-10-14 08:12:03.114".to_owned())
    );
    assert!(
        tab.eval::<Vec<String>>(&tokens("typeName"))
            .await
            .contains(&"IllegalStateException".to_owned())
    );
    assert!(
        tab.eval::<Vec<String>>(&tokens("comment"))
            .await
            .contains(&"[main]".to_owned())
    );

    choose(&tab, "cases:editor_case:controls:language", "Java").await;
    tab.wait_for(&format!(
        "{} && {}",
        code_shown("class A {}class B {}"),
        code_known(&format!("Order.java, 2 lines; the cursor on line 2, column 11; 0 characters selected; auto × {height} px; all saved."))
    ))
    .await;
    assert_eq!(tab.eval::<u32>(&format!("{CODE_EDITOR}.offsetHeight")).await, height);

    tab.click(&by_path("cases:editor_case:controls:read_only")).await;
    tab.wait_for(&format!(
        "{CODE_EDITOR}?.classList.contains('antilia-code-editor-readonly') && \
         {CODE_EDITOR}.querySelector('.cm-content')?.getAttribute('aria-readonly') === 'true'"
    ))
    .await;
    tab.click(&format!(
        "{} .cm-content",
        by_path("cases:editor_case:editor_form:editor")
    ))
    .await;
    tab.type_text("x").await;
    tab.press_ctrl("s").await;
    tab.wait_for(&format!(
        "{} && {}",
        code_heard("Saved Order.java."),
        code_shown("class A {}class B {}")
    ))
    .await;
    choose(&tab, "cases:editor_case:controls:resize", "Not at all").await;
    tab.wait_for(&format!(
        "{CODE_EDITOR}?.classList.contains('antilia-code-editor') && \
         {CODE_EDITOR}.querySelector(':scope > .antilia-resizable-handle') === null"
    ))
    .await;

    tab.reload().await;
    started(&tab).await;
    tab.wait_for(&format!(
        "{} && {}",
        code_shown("class A {}class B {}"),
        code_known(&format!("auto × {height} px; all saved."))
    ))
    .await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_code_editors_search_and_the_message_over_a_mistake_take_the_colors_of_a_dark_theme() {
    let (_server, browser, tab) = page("/code-editor").await;
    choose(&tab, "theme", "Dark").await;
    tab.wait_for("document.documentElement.classList.contains('antilia-theme-dark')")
        .await;
    started(&tab).await;
    show_case(&tab, "json_case").await;
    tab.wait_for(&format!(
        "{SETTINGS}?.classList.contains('antilia-code-editor') && {SETTINGS}.offsetHeight > 0"
    ))
    .await;
    let in_editor_colors = |part: &str| {
        format!(
            "((part, editor) => part !== null && \
             getComputedStyle(part).color === getComputedStyle(editor).color && \
             getComputedStyle(part).backgroundColor === getComputedStyle(editor).backgroundColor)\
             ({SETTINGS}.querySelector('{part}'), {SETTINGS}.querySelector('.cm-editor'))"
        )
    };

    let editor = by_id("code-editor-settings");
    tab.click(&format!("{editor} .cm-line")).await;
    tab.press_ctrl("f").await;
    tab.wait_for(&in_editor_colors(".cm-search .cm-textfield")).await;
    tab.press("Escape").await;

    tab.press_ctrl("Home").await;
    tab.press("End").await;
    tab.type_text(",").await;
    tab.run("document.activeElement.blur()").await;
    tab.wait_for(&format!("{SETTINGS}.querySelector('.cm-lintRange-error') !== null"))
        .await;
    tab.hover(&format!("{editor} .cm-lintRange-error")).await;
    tab.wait_for(&in_editor_colors(".cm-tooltip")).await;
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of the article's editor.
const ARTICLE: &str = "byPath('cases:article_case:editor_form:editor')";

/// The JavaScript expression of whether what the server knows of the article says `text`.
fn article_known(text: &str) -> String {
    format!("byPath('cases:article_case:known')?.textContent.includes({text:?})")
}

/// The JavaScript expression of whether what the server heard last of the article is `text`.
fn article_heard(text: &str) -> String {
    format!("byPath('cases:article_case:editor_form:heard')?.textContent === {text:?}")
}

/// The JavaScript expression of whether the article's editor is drawn and its text holds `html`.
fn article_shown(html: &str) -> String {
    format!(
        "{ARTICLE}?.classList.contains('antilia-rich-text-editor') && \
         {ARTICLE}.querySelector('.antilia-rich-text-content')?.innerHTML.includes({html:?})"
    )
}

/// The JavaScript expression of the names of the tools of the article's toolbar.
const ARTICLE_TOOLS: &str = "[...byPath('cases:article_case:editor_form:editor').querySelectorAll(':scope > .antilia-rich-text-toolbar \
     [data-tool]')].map((tool) => tool.dataset.tool)";

/// Waits until the server answered the event the page at `path` sent as it was left: an earlier page's answered event
/// does not do.
async fn left(server: &Server, path: &str) {
    bails_browser_tests::eventually(
        &format!("the event sent as {path} was left is answered"),
        async || {
            server
                .ajax()
                .iter()
                .any(|exchange| {
                    exchange.field("bails-leaving") == Some("1")
                        && exchange.uri.starts_with(&format!("{path}?"))
                        && exchange.status.is_some()
                })
                .then_some(())
        },
        String::new,
    )
    .await;
}

/// The text typed less than the pause before a page is left is there when the user comes back (#1219).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_editors_send_the_last_typing_as_the_page_is_left() {
    let (server, browser, tab) = page("/code-editor").await;
    let code = format!("{} .cm-content", by_path("cases:editor_case:editor_form:editor"));
    tab.wait_for(&format!("{CODE_EDITOR}?.classList.contains('antilia-code-editor')"))
        .await;
    tab.click(&code).await;
    tab.wait_for(&code_heard("The server heard you entered Order.java."))
        .await;
    tab.press_ctrl("a").await;
    tab.type_text("class Back {}").await;
    tab.go(&server.url("/rich-text-editor")).await;
    left(&server, "/code-editor").await;
    tab.back().await;
    tab.wait_for(&code_shown("class Back {}")).await;

    tab.go(&server.url("/rich-text-editor")).await;
    tab.click("[data-tab=\"notes_case\"] > [role=\"tab\"]").await;
    let content = format!("{MARKDOWN_NOTES}?.querySelector('.antilia-rich-text-content')");
    tab.wait_for(&format!("{content}?.querySelector('h1') !== null")).await;
    tab.click(&format!(
        "{} .antilia-rich-text-content",
        by_path("cases:notes_case:notes_form:editor")
    ))
    .await;
    tab.wait_for(&format!("{content}.contains(document.activeElement)"))
        .await;
    tab.press_ctrl("a").await;
    tab.type_text("Low tide at six").await;
    tab.go(&server.url("/code-editor")).await;
    left(&server, "/rich-text-editor").await;
    tab.back().await;
    tab.wait_for(&format!("{content}?.textContent === 'Low tide at six'"))
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_highlights_the_code_in_the_language_its_menu_chooses() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    let code = format!("{ARTICLE}.querySelector('.antilia-rich-text-content pre')");
    tab.wait_for(&format!(
        "{code}?.dataset.antiliaLanguage === 'Java' && {code}.querySelector('.tok-keyword')?.textContent === 'record' \
         && {code}.querySelector('.tok-comment')?.textContent === '/** A bird we saw, and how many. */' \
         && byPath('cases:article_case:saved:view')?.querySelector('pre .tok-typeName')?.textContent === 'Sighting'"
    ))
    .await;
    tab.click(&format!(
        "{} .antilia-rich-text-content pre",
        by_path("cases:article_case:editor_form:editor")
    ))
    .await;
    let tool = format!(
        "{} > .antilia-rich-text-toolbar [data-tool=\"codeBlock\"]",
        by_path("cases:article_case:editor_form:editor")
    );
    tab.click(&tool).await;
    tab.wait_for(&format!(
        "{ARTICLE}.querySelector('[data-language=\"java\"]')?.getAttribute('aria-checked') === 'true'"
    ))
    .await;
    tab.click(&format!(
        "{} [data-language=\"json\"]",
        by_path("cases:article_case:editor_form:editor")
    ))
    .await;
    tab.wait_for(&format!(
        "{code}?.dataset.antiliaLanguage === 'JSON' && {code}.querySelector('.tok-keyword') === null && \
         {code}.firstElementChild?.className === 'language-json'"
    ))
    .await;
    tab.click(&tool).await;
    tab.click(&format!(
        "{} [data-language=\"\"]",
        by_path("cases:article_case:editor_form:editor")
    ))
    .await;
    tab.wait_for(&format!(
        "{code} !== null && !('antiliaLanguage' in {code}.dataset) && {code}.querySelector('[class^=\"tok-\"]') === null"
    ))
    .await;

    tab.wait_for(&article_known("changes not saved.")).await;
    tab.click(&by_path("cases:article_case:controls:highlight")).await;
    tab.wait_for(&format!(
        "!{ARTICLE}.dataset.antiliaRichTextEditor.includes('\"highlight\"') && \
         {ARTICLE}.classList.contains('antilia-rich-text-editor') && {code} !== null && \
         {code}.querySelector('[class^=\"tok-\"]') === null && \
         !{ARTICLE}.querySelector('[data-tool=\"codeBlock\"]').hasAttribute('aria-haspopup')"
    ))
    .await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_names_the_keys_of_its_tools_and_takes_them() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    let editor = by_path("cases:article_case:editor_form:editor");
    let tool = |name: &str| format!("{editor} > .antilia-rich-text-toolbar button[data-tool=\"{name}\"]");
    for (name, title) in [
        ("bold", "Bold (Ctrl+B)"),
        ("superscript", "Superscript (Ctrl+Shift+.)"),
        ("link", "Link (Ctrl+K)"),
        ("textBackground", "Background color"),
    ] {
        assert_eq!(
            tab.eval::<String>(&format!("document.querySelector({:?}).title", tool(name)))
                .await,
            title
        );
    }
    // The article has no images and no files.
    for name in ["images", "attachments"] {
        assert!(
            tab.eval::<bool>(&format!(
                "document.querySelector({:?}).getAttribute('aria-disabled') === 'true'",
                tool(name)
            ))
            .await,
            "{name}"
        );
    }
    let press = |key: &str, code: &str| {
        format!(
            "document.querySelector({:?}).dispatchEvent(new KeyboardEvent('keydown', {{ key: {key:?}, code: {code:?}, \
             ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }}))",
            format!("{editor} .antilia-rich-text-content [contenteditable]")
        )
    };
    tab.click(&format!("{editor} .antilia-rich-text-content h2")).await;
    tab.run(&press("E", "KeyE")).await;
    tab.wait_for(&article_shown(
        "<h2 class=\"antilia-text-center\">Field notes from the coast</h2>",
    ))
    .await;
    tab.run(&press("L", "KeyL")).await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    tab.run(&press(">", "Period")).await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).getAttribute('aria-pressed') === 'true'",
        tool("superscript")
    ))
    .await;
    tab.press_ctrl("k").await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).getAttribute('aria-expanded') === 'true'",
        tool("link")
    ))
    .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// The menus move with the arrows and by the letters of their items, and a palette shows its recent colors (#1226).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_moves_in_its_menus_by_keys_and_keeps_the_recent_colors() {
    let (server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    let editor = by_path("cases:article_case:editor_form:editor");
    let tool = |name: &str| {
        format!("document.querySelector({:?})", {
            format!("{editor} > .antilia-rich-text-toolbar button[data-tool=\"{name}\"]")
        })
    };
    let menu = |name: &str| format!("{}.nextElementSibling", tool(name));
    let on = |item: &str| format!("document.activeElement === {item}");
    let square = |at: usize| {
        format!(
            "{}.querySelectorAll('.antilia-rich-text-palette-color')[{at}]",
            menu("textColor")
        )
    };
    let recent = format!(
        "{}.querySelector('.antilia-rich-text-palette-recent')",
        menu("textColor")
    );
    let default = format!(
        "{}.querySelector('.antilia-rich-text-palette-default')",
        menu("textColor")
    );

    // Up opens a menu at its last item; a letter goes to the next item that starts with it.
    tab.run(&format!("{}.focus()", tool("heading"))).await;
    tab.press("ArrowUp").await;
    let levels = format!("[...{}.querySelectorAll('[data-level]')]", menu("heading"));
    tab.wait_for(&on(&format!("{levels}.at(-1)"))).await;
    tab.type_text("p").await;
    tab.wait_for(&on(&format!("{levels}[0]"))).await;
    tab.type_text("h").await;
    tab.wait_for(&on(&format!("{levels}[1]"))).await;
    tab.type_text("h").await;
    tab.wait_for(&on(&format!("{levels}[2]"))).await;
    tab.press("Escape").await;
    tab.wait_for(&on(&tool("heading"))).await;

    // Up and Down move by row in a palette, Left and Right along it.
    tab.run(&format!("{}.focus()", tool("textColor"))).await;
    tab.press("ArrowDown").await;
    tab.wait_for(&on(&default)).await;
    assert!(tab.eval::<bool>(&format!("{recent}.hidden")).await);
    tab.press("ArrowDown").await;
    tab.wait_for(&on(&square(0))).await;
    tab.press("ArrowRight").await;
    tab.wait_for(&on(&square(1))).await;
    tab.press("ArrowDown").await;
    tab.wait_for(&on(&square(7))).await;
    tab.press("ArrowUp").await;
    tab.wait_for(&on(&square(1))).await;
    let chosen = tab.eval::<String>(&format!("{}.dataset.color", square(1))).await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{}.hidden", menu("textColor"))).await;

    // The browser keeps the color, for the page opened again too.
    tab.go(&server.url("/rich-text-editor")).await;
    tab.wait_for(&format!("{ARTICLE}?.classList.contains('antilia-rich-text-editor')"))
        .await;
    tab.run(&format!("{}.focus()", tool("textColor"))).await;
    tab.press("ArrowUp").await;
    let kept = format!("{recent}.querySelector('.antilia-rich-text-palette-color')");
    tab.wait_for(&on(&kept)).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[...{recent}.querySelectorAll('[data-color]')].map((each) => each.dataset.color)"
        ))
        .await,
        [chosen]
    );
    assert!(tab.eval::<bool>(&format!("{recent}.offsetHeight > 0")).await);
    tab.press("ArrowDown").await;
    tab.wait_for(&on(&default)).await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_is_left_with_escape_and_then_tab() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    let content = format!(
        "{} .antilia-rich-text-content",
        by_path("cases:article_case:editor_form:editor")
    );
    let text = format!("{ARTICLE}.querySelector('.antilia-rich-text-text')");
    let inside = format!("document.activeElement === {text}");
    let outside = format!("!{ARTICLE}.querySelector('.antilia-rich-text-content').contains(document.activeElement)");
    let nested = format!("{text}.querySelector('li li') !== null");
    tab.click(&content).await;
    tab.press_ctrl("a").await;
    tab.press("Backspace").await;
    tab.type_text("- one").await;
    tab.press("Enter").await;
    tab.type_text("two").await;
    tab.press("Tab").await;
    tab.wait_for(&format!("{nested} && {inside}")).await;
    tab.press_shifted("Tab").await;
    tab.wait_for(&format!("!({nested}) && {inside}")).await;

    // Another key after Escape gives Tab back to the list.
    tab.press("Escape").await;
    tab.type_text("s").await;
    tab.press("Tab").await;
    tab.wait_for(&format!("{nested} && {inside}")).await;
    tab.press_shifted("Tab").await;
    tab.wait_for(&format!("!({nested}) && {inside}")).await;

    let before = tab.eval::<String>(&format!("{text}.innerHTML")).await;
    tab.press("Escape").await;
    tab.press("Tab").await;
    tab.wait_for(&outside).await;
    assert_eq!(tab.eval::<String>(&format!("{text}.innerHTML")).await, before);

    tab.run(&format!("{text}.focus()")).await;
    tab.wait_for(&inside).await;
    tab.press("Escape").await;
    tab.press_shifted("Tab").await;
    tab.wait_for(&outside).await;
    assert_eq!(tab.eval::<String>(&format!("{text}.innerHTML")).await, before);

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_takes_the_page_s_own_keys_and_tells_the_outline() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    tab.click(&by_path("cases:article_case:controls:keys")).await;
    let tool = format!(
        "{} > .antilia-rich-text-toolbar [data-tool=\"kbd\"][data-extension]",
        by_path("cases:article_case:editor_form:editor")
    );
    tab.wait_for(&format!(
        "document.querySelector({tool:?}) !== null && {}",
        article_shown("<h2>Field notes from the coast</h2>")
    ))
    .await;
    tab.click("label[for='rich-text-article-text']").await;
    tab.wait_for(&format!(
        "document.activeElement === {ARTICLE}.querySelector('.antilia-rich-text-text') && \
         document.activeElement.getAttribute('aria-label') === 'Article'"
    ))
    .await;
    let content = format!(
        "{} .antilia-rich-text-content",
        by_path("cases:article_case:editor_form:editor")
    );
    tab.click(&content).await;
    tab.press_ctrl("a").await;
    tab.press("Backspace").await;
    tab.wait_for(
        "byPath('cases:article_case:outline')?.textContent === 'The server heard the article has no headings.'",
    )
    .await;
    tab.type_text("Press ").await;
    tab.click(&tool).await;
    tab.type_text("Ctrl").await;
    tab.wait_for(&format!(
        "{} && document.querySelector({tool:?}).getAttribute('aria-pressed') === 'true'",
        article_shown("<p>Press <kbd>Ctrl</kbd></p>")
    ))
    .await;
    tab.press("Enter").await;
    tab.type_text("## Keys").await;
    tab.wait_for(&format!(
        "{} && byPath('cases:article_case:outline')?.textContent === 'The outline the server heard: Keys.'",
        article_shown("<h2>Keys</h2>")
    ))
    .await;
    tab.press_ctrl("s").await;
    tab.wait_for(
        "byPath('cases:article_case:saved:view')?.innerHTML.startsWith('<p>Press <kbd>Ctrl</kbd></p><h2>Keys</h2>')",
    )
    .await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_formats_the_article_and_the_server_keeps_cleans_and_shows_it() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&format!(
        "{} && document.getElementById('rich-text-article-text').getAttribute('aria-hidden') === 'true'",
        article_shown("<h2>Field notes from the coast</h2>")
    ))
    .await;

    let content = format!(
        "{} .antilia-rich-text-content",
        by_path("cases:article_case:editor_form:editor")
    );
    let cell = |kind: &str| format!("{ARTICLE}.querySelector('.antilia-rich-text-content {kind}')");
    tab.wait_for(&format!("{}?.textContent === 'Count'", cell("th.antilia-text-right")))
        .await;
    tab.click(&format!("{content} tr:nth-child(3) > td:first-child")).await;
    tab.wait_for(&article_heard("The server heard you entered the article."))
        .await;
    tab.click(&format!(
        "{} > .antilia-rich-text-toolbar [data-tool=\"alignCenter\"]",
        by_path("cases:article_case:editor_form:editor")
    ))
    .await;
    tab.wait_for(&format!(
        "{}?.textContent === 'Curlew' && \
         {ARTICLE}.querySelectorAll('.antilia-rich-text-content .antilia-text-center').length === 2 && {}",
        cell("td.antilia-text-center"),
        article_known("1897 characters of HTML")
    ))
    .await;
    tab.click(&content).await;
    tab.press_ctrl("a").await;
    tab.press("Backspace").await;
    tab.type_text("Hello ").await;
    tab.press_ctrl("b").await;
    tab.type_text("sea").await;
    tab.wait_for(&format!(
        "{} && {}",
        article_shown("<p>Hello <strong>sea</strong></p>"),
        article_known(
            "33 characters of HTML, 2 words; the cursor at 10; the size the page gives it; changes not saved."
        )
    ))
    .await;
    tab.wait_for("document.title === '* Rich Text Editor · Bails Widgets (BW)'")
        .await;
    tab.press_ctrl("s").await;
    tab.wait_for(&format!(
        "{} && {} && byPath('cases:article_case:saved:html')?.textContent === '<p>Hello <strong>sea</strong></p>' \
         && byPath('cases:article_case:saved:view')?.innerHTML === '<p>Hello <strong>sea</strong></p>'",
        article_heard("Saved the article."),
        article_known("all saved.")
    ))
    .await;
    tab.wait_for("document.title === 'Rich Text Editor · Bails Widgets (BW)'")
        .await;
    tab.run("document.activeElement.blur()").await;
    tab.wait_for(&article_heard(
        "The server heard you left the article, with its text changed: 1869 characters before, 33 now.",
    ))
    .await;

    tab.drag(
        &format!(
            "{} > .antilia-resizable-handle",
            by_path("cases:article_case:editor_form:editor")
        ),
        0.0,
        60.0,
    )
    .await;
    let sized =
        format!("byPath('cases:article_case:known')?.textContent.includes(`auto × ${{{ARTICLE}.offsetHeight}} px`)");
    tab.wait_for(&sized).await;
    let height: u32 = tab.eval(&format!("{ARTICLE}.offsetHeight")).await;
    tab.wait_for(&article_heard(&format!(
        "The server heard you resized the article to auto × {height} px."
    )))
    .await;

    tab.click(&content).await;
    tab.press("End").await;
    tab.type_text("!").await;
    tab.run("document.activeElement.blur()").await;
    tab.wait_for(&article_heard(
        "The server heard you left the article, with its text changed: 33 characters before, 34 now.",
    ))
    .await;

    choose(&tab, "cases:article_case:controls:toolbar", "Compact").await;
    tab.wait_for(&format!(
        "JSON.stringify({ARTICLE_TOOLS}) === JSON.stringify(['heading', 'bold', 'italic', 'link', 'bulletList', \
         'orderedList', 'undo', 'redo']) && {}",
        article_shown("<p>Hello <strong>sea!</strong></p>")
    ))
    .await;
    choose(&tab, "cases:article_case:controls:toolbar", "Chosen tool by tool").await;
    tab.wait_for("byPath('cases:article_case:controls:chooser:tools') !== null")
        .await;
    tab.click(&format!(
        "{} input[value=\"bold\"]",
        by_path("cases:article_case:controls:chooser:tools")
    ))
    .await;
    tab.wait_for(&format!(
        "!{ARTICLE_TOOLS}.includes('bold') && {ARTICLE_TOOLS}.includes('italic') && \
         byPath('cases:article_case:toolbar_rust:rust')?.textContent.includes('vec![Heading],\\n        vec![Italic],')"
    ))
    .await;

    tab.reload().await;
    started(&tab).await;
    tab.wait_for(&format!(
        "{} && {}",
        article_shown("<p>Hello <strong>sea!</strong></p>"),
        article_known(&format!("auto × {height} px; changes not saved."))
    ))
    .await;
    assert_eq!(tab.eval::<u32>(&format!("{ARTICLE}.offsetHeight")).await, height);

    tab.click("[data-tab=\"cleaning_case\"] > [role=\"tab\"]").await;
    tab.wait_for("byPath('cases:cleaning_case:cleaned:html') !== null")
        .await;
    tab.click(&by_path("cases:cleaning_case:cleaning_form:clean")).await;
    tab.wait_for(
        "byPath('cases:cleaning_case:cleaned:view')?.querySelector('h2')?.textContent === 'A heading that runs a \
         script when clicked' && !byPath('cases:cleaning_case:cleaned:view').innerHTML.includes('onclick')",
    )
    .await;
    tab.wait_for("document.querySelector('#rich-text-paste.antilia-rich-text-editor') !== null")
        .await;
    tab.click(&by_path("cases:cleaning_case:modes_form:send_unsafe")).await;
    tab.wait_for(
        "byPath('cases:cleaning_case:kept:html')?.textContent.startsWith('<h2>A heading that runs a script when \
         clicked</h2>') && [...document.querySelectorAll('.antilia-notification-body')].some((body) => \
         body.textContent.startsWith('The server removed what the editor does not allow:')) && \
         document.querySelector('#rich-text-paste .antilia-rich-text-content h2')?.textContent === 'A heading that \
         runs a script when clicked'",
    )
    .await;
    // the notification closed, which may cover the radio buttons
    tab.click(".antilia-notification .antilia-notification-close").await;
    tab.wait_for("document.querySelector('.antilia-notification') === null")
        .await;
    let reject: String = tab
        .eval(&format!(
            "document.querySelector({:?}).id",
            format!(
                "{} input[value=\"reject\"]",
                by_path("cases:cleaning_case:modes_form:cleaning")
            )
        ))
        .await;
    tab.click(&format!("label[for=\"{reject}\"]")).await;
    tab.wait_for(&format!("document.getElementById({reject:?}).checked"))
        .await;
    tab.click(&by_path("cases:cleaning_case:modes_form:send_unsafe")).await;
    tab.wait_for(
        "[...document.querySelectorAll('.antilia-notification-body')].some((body) => body.textContent.includes('The \
         text holds what the editor does not take:'))",
    )
    .await;

    tab.click("[data-tab=\"view_case\"] > [role=\"tab\"]").await;
    tab.wait_for("byPath('cases:view_case:article_view')?.innerHTML === '<p>Hello <strong>sea</strong></p>'")
        .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn html_pasted_tells_what_it_lost_and_reports_no_violation_of_the_policy() {
    const PASTED: &str = "byPath('cases:cleaning_case:modes_form:editor')";
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.click("[data-tab=\"cleaning_case\"] > [role=\"tab\"]").await;
    tab.wait_for(&format!("{PASTED}?.classList.contains('antilia-rich-text-editor')"))
        .await;
    tab.click("#rich-text-paste .antilia-rich-text-content").await;
    let paste = |html: &str| {
        format!(
            "((view) => {{ const data = new DataTransfer(); data.setData('text/html', {html:?}); \
             data.setData('text/plain', 'Pasted'); \
             view.dispatchEvent(new ClipboardEvent('paste', {{ clipboardData: data, bubbles: true, cancelable: true }})); }})\
             ({PASTED}.querySelector('[contenteditable=\"true\"]'))"
        )
    };
    tab.run(&paste(
        "<p style=\"color:red\">Pasted <b onclick=\"alert(1)\" style=\"font-size:2em\">bold</b></p>\
         <p><span onmouseover=\"alert(2)\">plain</span></p><iframe></iframe>",
    ))
    .await;
    tab.wait_for(&format!(
        "{PASTED}.querySelector('.antilia-rich-text-content').innerHTML.includes('Pasted <strong>bold</strong>') && \
         {PASTED}.querySelector('.antilia-rich-text-content').textContent.includes('plain') && \
         {PASTED}.querySelector('.antilia-rich-text-notice').textContent === 'Part of the paste was left out: scripts, \
         embedded content.'"
    ))
    .await;
    tab.wait_for(
        "[...document.querySelectorAll('.antilia-notification-body')].some((body) => body.textContent === 'The \
         editor left out of the paste: <iframe>, onclick, onmouseover.')",
    )
    .await;
    // the next change of the text takes the line away
    tab.type_text("!").await;
    tab.wait_for(&format!(
        "{PASTED}.querySelector('.antilia-rich-text-notice').textContent === ''"
    ))
    .await;
    // the styles of Google Docs come as marks, its bold wrapper goes, and neither is told as a loss
    tab.run(&paste(
        "<b style=\"font-weight:normal\" id=\"docs-internal-guid-1\"><p>\
         <span style=\"font-weight:400\">light </span><span style=\"font-weight:700\">heavy</span>\
         <span style=\"font-style:italic\">slanted</span><span style=\"text-decoration:underline\">lined</span>\
         <span style=\"text-decoration:line-through\">struck</span></p>\
         <p style=\"text-align:center\"><mark>marked</mark></p><p>end</p></b>",
    ))
    .await;
    tab.wait_for(&format!(
        "((text) => text.includes('<strong>heavy</strong><em>slanted</em><u>lined</u><s>struck</s>') && \
         text.includes('<p class=\"antilia-text-center\"><mark class=\"antilia-background-yellow\">marked</mark></p>') && \
         !/<strong>[^<]*light/.test(text))({PASTED}.querySelector('.antilia-rich-text-content').innerHTML) && \
         {PASTED}.querySelector('.antilia-rich-text-notice').textContent === ''"
    ))
    .await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// Shows the code editor page's case `key`, one of its tabs.
async fn show_case(tab: &Tab, key: &str) {
    tab.wait_for(IDLE).await;
    tab.click(&format!(
        "{} .antilia-tab[data-tab={key:?}] > [role=tab]",
        by_path("cases")
    ))
    .await;
    tab.wait_for(&format!(
        "byPath('cases:{key}')?.offsetHeight > 0 && \
         byPath('cases').querySelector('.antilia-tab[data-tab={key:?}] > [role=tab]').ariaSelected === 'true' && \
         {IDLE}"
    ))
    .await;
}

/// The JavaScript expressions of the code editor page's notes in Markdown and their preview.
const NOTES: &str = "byPath('cases:notes_case:notes_form:split:panel:first')";
const NOTES_PREVIEW: &str = "byPath('cases:notes_case:notes_form:split:panel:second')";

/// The JavaScript expression of the code editor page's tab of file `key`.
fn file_tab(key: &str) -> String {
    format!("byPath('cases:files_case:files')?.querySelector('.antilia-tab[data-tab={key:?}]')")
}

/// The JavaScript expression of the code editor page's settings in JSON.
const SETTINGS: &str = "document.getElementById('code-editor-settings')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_notes_preview_follows_the_files_mark_their_changes_and_the_settings_are_checked_as_the_user_leaves_them() {
    let (_server, browser, tab) = page("/code-editor").await;
    show_case(&tab, "notes_case").await;
    tab.wait_for(&format!(
        "{NOTES_PREVIEW}?.querySelector(':scope > h1')?.textContent === 'Release notes' && \
         {NOTES_PREVIEW}.querySelectorAll('li.antilia-markdown-preview-task > input[type=checkbox][disabled]')\
         .length === 3 && \
         [...{NOTES_PREVIEW}.querySelectorAll('li.antilia-markdown-preview-task')]\
         .map((task) => `${{task.querySelector('input').checked}} ${{task.textContent}}`).join('|') === \
         'true  A code editor, in any language|true  Markdown with a separate live preview|\
         false  Coffee, still to do' && \
         {NOTES_PREVIEW}.querySelector('td.antilia-markdown-preview-center')?.textContent === '✓' && \
         {NOTES_PREVIEW}.querySelector('pre code .tok-typeName')?.textContent === 'BigDecimal' && \
         {NOTES_PREVIEW}.querySelector('blockquote')?.textContent.includes('<b>this</b>') && \
         {NOTES_PREVIEW}.querySelector('blockquote b') === null && \
         {NOTES_PREVIEW}.querySelector('a[href=\"./\"]')?.rel === 'noopener noreferrer' && \
         {NOTES}?.classList.contains('antilia-code-editor')"
    ))
    .await;

    // Typed at the end, the notes show in the preview, which stays where it is while not in step.
    tab.click(&format!(
        "{} .cm-line",
        by_path("cases:notes_case:notes_form:split:panel:first")
    ))
    .await;
    tab.press_ctrl("End").await;
    tab.press("Enter").await;
    tab.type_text("## Added").await;
    tab.wait_for(&format!(
        "[...{NOTES_PREVIEW}.querySelectorAll('h2')].at(-1)?.textContent === 'Added' && \
         {NOTES}.getAttribute('data-modified') === 'true'"
    ))
    .await;
    assert_eq!(tab.eval::<f64>(&format!("{NOTES_PREVIEW}.scrollTop")).await, 0.0);

    // In step, the preview brings the part being written into view.
    tab.click(&by_path("cases:notes_case:notes_form:in_step")).await;
    tab.wait_for(&format!(
        "{NOTES_PREVIEW}.getAttribute('data-antilia-markdown-preview').includes('\"step\":true')"
    ))
    .await;
    tab.run(&format!("{NOTES}.querySelector('.cm-content').focus()")).await;
    tab.type_text("!").await;
    tab.wait_for(&format!(
        "(() => {{ const preview = {NOTES_PREVIEW}; const added = [...preview.querySelectorAll('h2')].at(-1); \
         const box = preview.getBoundingClientRect(); const at = added.getBoundingClientRect(); \
         return added.textContent === 'Added!' && preview.scrollTop > 0 && at.top >= box.top - 1 && \
         at.bottom <= box.bottom + 1; }})()"
    ))
    .await;
    tab.press_ctrl("s").await;
    tab.wait_for(&format!(
        "byPath('cases:notes_case:notes_status')?.textContent === 'Saved NOTES.md.' && \
         {NOTES}.getAttribute('data-modified') === 'false'"
    ))
    .await;

    // Scrolled to its end, the editor shows the end of the preview, also once the preview is narrower.
    let at_end = format!(
        "(() => {{ const preview = {NOTES_PREVIEW}; const room = preview.scrollHeight - preview.clientHeight; \
         return room > 0 && preview.scrollTop >= room - 2; }})()"
    );
    tab.press_ctrl("Home").await;
    tab.wait_for(&format!("{NOTES_PREVIEW}.scrollTop < 10")).await;
    tab.run(&format!(
        "(() => {{ const scroller = {NOTES}.querySelector('.cm-scroller'); scroller.scrollTop = scroller.scrollHeight; }})()"
    ))
    .await;
    tab.wait_for(&at_end).await;
    let before = tab.eval::<f64>(&format!("{NOTES_PREVIEW}.scrollTop")).await;
    tab.run(&format!("{NOTES_PREVIEW}.style.width = '50%'")).await;
    tab.wait_for(&format!("{at_end} && {NOTES_PREVIEW}.scrollTop > {before} + 10"))
        .await;
    tab.run(&format!("{NOTES_PREVIEW}.style.width = ''")).await;
    tab.wait_for(&at_end).await;

    // Hidden, the preview leaves the editor all the room; shown again, it is as it was.
    tab.click(&by_path("cases:notes_case:notes_form:toggle_preview")).await;
    tab.wait_for(&format!(
        "{NOTES_PREVIEW}.parentElement.offsetWidth === 0 && \
         getComputedStyle({NOTES_PREVIEW}).visibility === 'hidden' && \
         {NOTES}.getBoundingClientRect().width > \
         byPath('cases:notes_case:notes_form:split').clientWidth * 0.9"
    ))
    .await;
    tab.click(&by_path("cases:notes_case:notes_form:toggle_preview")).await;
    tab.wait_for(&format!(
        "{NOTES_PREVIEW}.parentElement.offsetWidth > 100 && \
         getComputedStyle({NOTES_PREVIEW}).visibility === 'visible' && \
         [...{NOTES_PREVIEW}.querySelectorAll('h2')].at(-1)?.textContent === 'Added!'"
    ))
    .await;

    // A file's tab is marked while its changes are not saved.
    show_case(&tab, "files_case").await;
    let files = by_path("cases:files_case:files");
    tab.click(&format!("{files} .antilia-tab[data-tab=\"json\"] > [role=tab]"))
        .await;
    let json_editor = "byPath('cases:files_case:files:json:form:editor')";
    tab.wait_for(&format!(
        "{json_editor}?.classList.contains('antilia-code-editor') && {json_editor}.offsetHeight > 0 && \
         {}.querySelector('.antilia-tab-mark').hidden && {IDLE}",
        file_tab("json")
    ))
    .await;
    tab.click(&format!(
        "{} .cm-line",
        by_path("cases:files_case:files:json:form:editor")
    ))
    .await;
    tab.press_ctrl("End").await;
    tab.press("Enter").await;
    let marked = |key: &str, shown: bool| {
        format!(
            "{tab}.querySelector('.antilia-tab-mark').hidden === {hidden} && \
             {tab}.classList.contains('antilia-tab-modified') === {shown}",
            tab = file_tab(key),
            hidden = !shown,
        )
    };
    tab.wait_for(&marked("json", true)).await;
    tab.press_ctrl("s").await;
    tab.wait_for(&format!(
        "{} && byPath('cases:files_case:files_status')?.textContent === 'Saved package.json.'",
        marked("json", false)
    ))
    .await;

    // A tab without changes closes at once; one with changes asks first.
    tab.click(&format!(
        "{files} .antilia-tab[data-tab=\"javascript\"] > .antilia-tab-close"
    ))
    .await;
    tab.wait_for(&format!(
        "byPath('cases:files_case:files_status')?.textContent === 'Closed words.js.' && \
         ({0} === null || {0}.hidden)",
        file_tab("javascript")
    ))
    .await;
    assert!(!tab.eval::<bool>(&opened("cases:files_case:closing_dialog")).await);
    tab.click(&format!(
        "{} .cm-line",
        by_path("cases:files_case:files:json:form:editor")
    ))
    .await;
    tab.type_text("x").await;
    tab.wait_for(&marked("json", true)).await;
    tab.click(&format!("{files} .antilia-tab[data-tab=\"json\"] > .antilia-tab-close"))
        .await;
    tab.wait_for(&format!(
        "{} && byPath('cases:files_case:closing_dialog')?.querySelector('.modal-dialog-title')?.textContent === 'Close package.json?'",
        opened("cases:files_case:closing_dialog")
    ))
    .await;
    tab.click(&format!(
        "{} [data-modal-close]",
        by_path("cases:files_case:closing_dialog")
    ))
    .await;
    tab.wait_for(&format!(
        "!({}) && {}",
        opened("cases:files_case:closing_dialog"),
        marked("json", true)
    ))
    .await;
    tab.click(&format!("{files} .antilia-tab[data-tab=\"json\"] > .antilia-tab-close"))
        .await;
    tab.wait_for(&opened("cases:files_case:closing_dialog")).await;
    tab.click(&by_path("cases:files_case:closing_dialog:discard")).await;
    tab.wait_for(&format!(
        "!({}) && byPath('cases:files_case:files_status')?.textContent === 'Closed package.json.' && \
         ({1} === null || {1}.hidden)",
        opened("cases:files_case:closing_dialog"),
        file_tab("json")
    ))
    .await;

    // The settings are checked as the user leaves them: the error underlined and listed, then gone once mended.
    show_case(&tab, "json_case").await;
    tab.wait_for(&format!(
        "{SETTINGS}?.classList.contains('antilia-code-editor') && {SETTINGS}.offsetHeight > 0"
    ))
    .await;
    tab.click(&format!("{} .cm-line", by_id("code-editor-settings"))).await;
    tab.press_ctrl("Home").await;
    tab.press("End").await;
    tab.type_text(",").await;
    tab.run("document.activeElement.blur()").await;
    let error = "Line 1, column 2: a name in double quotes was expected, not ','.";
    tab.wait_for(&format!(
        "{SETTINGS}.classList.contains('antilia-code-editor-invalid') && \
         {SETTINGS}.querySelector('.cm-lintRange-error')?.textContent === ',' && \
         {SETTINGS}.querySelector('.cm-content').getAttribute('aria-invalid') === 'true' && \
         [...{SETTINGS}.querySelectorAll('.antilia-code-editor-errors .antilia-code-editor-error')]\
         .map((entry) => entry.textContent).join('|') === {error:?} && \
         byPath('cases:json_case:json_form:json_status')?.textContent === \
         'settings.json is not saved: its JSON has an error.' && \
         document.body.textContent.includes('settings.json is not saved. ' + {error:?}) && \
         {SETTINGS}.getAttribute('data-modified') === 'true'"
    ))
    .await;
    tab.click(&format!("{} .antilia-code-editor-error", by_id("code-editor-settings")))
        .await;
    tab.wait_for(&format!(
        "document.activeElement === {SETTINGS}.querySelector('.cm-content') && \
         getSelection().toString() === ','"
    ))
    .await;
    // Deleted, not typed over: typing over a selection reports a style-src-attr violation in Chrome (#552).
    tab.press("Backspace").await;
    tab.run("document.activeElement.blur()").await;
    tab.wait_for(&format!(
        "!{SETTINGS}.classList.contains('antilia-code-editor-invalid') && \
         {SETTINGS}.querySelector('.cm-lintRange-error, .antilia-code-editor-errors') === null && \
         {SETTINGS}.querySelector('.cm-content').getAttribute('aria-invalid') !== 'true' && \
         byPath('cases:json_case:json_form:json_status')?.textContent === \
         'Saved settings.json: the JSON is well formed.' && \
         {SETTINGS}.getAttribute('data-modified') === 'false'"
    ))
    .await;

    tab.reload().await;
    started(&tab).await;
    show_case(&tab, "notes_case").await;
    tab.wait_for(&format!(
        "[...{NOTES_PREVIEW}?.querySelectorAll('h2') ?? []].at(-1)?.textContent === 'Added!' && \
         {NOTES}.getAttribute('data-modified') === 'false' && \
         {NOTES_PREVIEW}.getAttribute('data-antilia-markdown-preview').includes('\"step\":true')"
    ))
    .await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// The JavaScript dropping on the element `selector` names a picture drawn of `width` × `height` named `name`, or a
/// text file when `width` is 0.
fn dropped(selector: &str, name: &str, width: u32, height: u32) -> String {
    format!(
        "(async () => {{
            const canvas = document.createElement('canvas');
            canvas.width = {width} || 1;
            canvas.height = {height} || 1;
            canvas.getContext('2d').fillRect(0, 0, canvas.width, canvas.height);
            const file = {width} === 0
                ? new File(['Notes from the coast.'], {name:?}, {{ type: 'text/plain' }})
                : new File([await new Promise((done) => canvas.toBlob(done, 'image/png'))], {name:?}, {{ type: 'image/png' }});
            const files = new DataTransfer();
            files.items.add(file);
            document.querySelector({selector:?}).dispatchEvent(
                new DragEvent('drop', {{ dataTransfer: files, bubbles: true, cancelable: true }}));
        }})()"
    )
}

/// The JavaScript expression of whether the article's text shows the picture uploaded named `name`, `width` wide.
fn picture_shown(name: &str, width: u32) -> String {
    format!(
        "[...{ARTICLE}.querySelectorAll('.antilia-rich-text-content img')].some((image) => \
         image.getAttribute('src').startsWith('/rich-text-files/') && image.getAttribute('src').endsWith({name:?}) \
         && image.complete && image.naturalWidth === {width})"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_article_uploads_pictures_and_files_by_its_forms_and_its_dialog_scaling_down_those_too_large() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    let editor = by_path("cases:article_case:editor_form:editor");

    tab.click(&format!("{editor} > .antilia-rich-text-toolbar [data-tool=\"image\"]"))
        .await;
    let zone = format!("{editor} > .antilia-rich-text-toolbar [data-dropzone=\"image\"]");
    tab.wait_for(&format!("document.querySelector({zone:?})?.checkVisibility() === true"))
        .await;
    tab.run(&dropped(&zone, "dot.png", 3, 2)).await;
    tab.wait_for(&picture_shown(".png", 3)).await;

    tab.click(&format!(
        "{editor} > .antilia-rich-text-toolbar [data-tool=\"attachment\"]"
    ))
    .await;
    let zone = format!("{editor} > .antilia-rich-text-toolbar [data-dropzone=\"attachment\"]");
    tab.wait_for(&format!("document.querySelector({zone:?})?.checkVisibility() === true"))
        .await;
    tab.run(&dropped(&zone, "notes.txt", 0, 0)).await;
    tab.wait_for(&format!(
        "[...{ARTICLE}.querySelectorAll('.antilia-rich-text-content a.antilia-attachment')].some((link) => \
         link.textContent === 'notes.txt' && link.getAttribute('href').startsWith('/rich-text-files/'))"
    ))
    .await;

    tab.click(&by_path("cases:article_case:controls:upload_dialog")).await;
    let button = format!("{editor} > .antilia-rich-text-toolbar [data-action=\"dialog\"]");
    tab.wait_for(&format!("document.querySelector({button:?}) !== null"))
        .await;
    tab.click(&format!("{editor} > .antilia-rich-text-toolbar [data-tool=\"image\"]"))
        .await;
    tab.wait_for(&format!(
        "document.querySelector({button:?})?.checkVisibility() === true"
    ))
    .await;
    tab.click(&button).await;
    let dialog = format!("{editor} > [data-dialog=\"image\"]");
    tab.wait_for(&format!(
        "document.querySelector({:?})?.matches(':popover-open') === true",
        format!("{dialog} .modal-dialog-overlay")
    ))
    .await;
    tab.run(&dropped(&format!("{dialog} [data-dropzone]"), "wide.png", 3000, 30))
        .await;
    let scale = format!("{editor} > [data-dialog=\"scale\"]");
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent.includes('3000 × 30') === true",
        format!("{scale} .antilia-rich-text-scale-list")
    ))
    .await;
    tab.click(&format!("{scale} [data-action=\"upload\"]")).await;
    let insert = format!("{dialog} [data-action=\"insert\"]");
    tab.wait_for(&format!(
        "document.querySelector({:?}) !== null && document.querySelector({insert:?}).disabled === false",
        format!("{dialog} .antilia-rich-text-upload-done")
    ))
    .await;
    tab.click(&insert).await;
    tab.wait_for(&format!(
        "{} && {}",
        picture_shown(".png", 2400),
        picture_shown(".png", 3)
    ))
    .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// An upload takes the place of the picture selected, and the lists delete a picture or a file every place it is in
/// (#1230).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_article_replaces_the_picture_selected_by_an_upload_and_deletes_from_its_lists_every_place() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    let editor = by_path("cases:article_case:editor_form:editor");
    let bar = format!("{editor} > .antilia-rich-text-toolbar");
    let content = format!("{editor} .antilia-rich-text-content");
    let visible = |selector: &str| format!("document.querySelector({selector:?})?.checkVisibility() === true");
    let count = |selector: &str| {
        format!(
            "document.querySelectorAll({:?}).length",
            format!("{content} {selector}")
        )
    };
    // Where the picture stands among the blocks of the text, and how many blocks there are.
    let place = format!(
        "(() => {{ const image = document.querySelector({:?}); const blocks = [...image.closest('.ProseMirror').children]; \
         return `${{blocks.findIndex((block) => block.contains(image))}} of ${{blocks.length}}`; }})()",
        format!("{content} img")
    );
    let image_tool = format!("{bar} [data-tool=\"image\"]");
    let zone = format!("{bar} [data-dropzone=\"image\"]");
    let alt = format!("{bar} input[data-field=\"alt\"]");

    tab.click(&format!("{content} h2")).await;
    tab.click(&image_tool).await;
    tab.wait_for(&visible(&zone)).await;
    tab.run(&dropped(&zone, "dot.png", 40, 30)).await;
    tab.wait_for(&picture_shown(".png", 40)).await;
    let before = tab.eval::<String>(&place).await;

    // By the form: the new picture takes the place and the text written in the form.
    tab.click(&format!("{content} img")).await;
    tab.click(&image_tool).await;
    tab.wait_for(&visible(&zone)).await;
    tab.type_into(&alt, "The pier").await;
    tab.run(&dropped(&zone, "pier.png", 50, 30)).await;
    tab.wait_for(&picture_shown(".png", 50)).await;
    assert_eq!(tab.eval::<u32>(&count("img[alt=\"The pier\"]")).await, 1);
    assert_eq!(tab.eval::<u32>(&count("img")).await, 1);
    assert_eq!(tab.eval::<String>(&place).await, before);

    // By the dialog: the text of the picture stays.
    tab.click(&by_path("cases:article_case:controls:upload_dialog")).await;
    let button = format!("{bar} [data-action=\"dialog\"]");
    tab.wait_for(&format!(
        "document.querySelector({button:?}) !== null && {}",
        picture_shown(".png", 50)
    ))
    .await;
    tab.click(&format!("{content} img")).await;
    tab.click(&image_tool).await;
    tab.wait_for(&visible(&button)).await;
    tab.click(&button).await;
    let dialog = format!("{editor} > [data-dialog=\"image\"]");
    let dialog_zone = format!("{dialog} [data-dropzone]");
    tab.wait_for(&visible(&dialog_zone)).await;
    tab.run(&dropped(&dialog_zone, "bay.png", 60, 30)).await;
    let insert = format!("{dialog} [data-action=\"insert\"]");
    tab.wait_for(&format!("document.querySelector({insert:?}).disabled === false"))
        .await;
    tab.click(&insert).await;
    tab.wait_for(&picture_shown(".png", 60)).await;
    assert_eq!(tab.eval::<u32>(&count("img[alt=\"The pier\"]")).await, 1);
    assert_eq!(tab.eval::<u32>(&count("img")).await, 1);
    assert_eq!(tab.eval::<String>(&place).await, before);

    // The same picture and the same file twice are listed once, and deleted both at once.
    tab.click(&format!("{content} h2")).await;
    tab.wait_for(&format!("{} === 0", count("img.ProseMirror-selectednode")))
        .await;
    tab.run(&format!(
        "(() => {{ const data = new DataTransfer(); const src = document.querySelector({:?}).getAttribute('src'); \
         const file = '<p><a class=\"antilia-attachment\" href=\"/rich-text-files/notes.txt\">notes.txt</a> kept</p>'; \
         data.setData('text/html', `<p>pasted</p><img src=\"${{src}}\">${{file}}${{file}}`); \
         const text = document.querySelector({:?}); \
         text.dispatchEvent(new ClipboardEvent('paste', {{ clipboardData: data, bubbles: true, cancelable: true }})); }})()",
        format!("{content} img"),
        format!("{content} .ProseMirror")
    ))
    .await;
    for (tool, places) in [("images", "img"), ("attachments", "a.antilia-attachment")] {
        tab.wait_for(&format!("{} === 2", count(places))).await;
        tab.click(&format!("{bar} [data-tool=\"{tool}\"]")).await;
        let delete = format!("{bar} .antilia-rich-text-{tool}-delete");
        tab.wait_for(&visible(&delete)).await;
        assert_eq!(
            tab.eval::<u32>(&format!("document.querySelectorAll({delete:?}).length"))
                .await,
            1,
            "{tool}"
        );
        tab.click(&delete).await;
        tab.wait_for(&format!("{} === 0", count(places))).await;
        tab.press("Escape").await;
    }

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// A file attached to a text in Markdown, a plain link there, is a file again once the page is read again (#1229).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_file_attached_to_the_notes_in_markdown_is_a_file_again_after_a_reload() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    let editor = by_path("cases:notes_case:notes_form:editor");
    let bar = format!("{editor} > .antilia-rich-text-toolbar");
    let content = format!("{editor} .antilia-rich-text-content");
    let visible = |selector: &str| format!("document.querySelector({selector:?})?.checkVisibility() === true");
    let files = format!(
        "[...document.querySelectorAll({:?})].map((link) => `${{link.textContent}} ${{link.className}}`).join('|')",
        format!("{content} a.antilia-attachment")
    );
    let attached = "notes.txt antilia-attachment antilia-attachment-txt";
    show_case(&tab, "notes_case").await;
    tab.wait_for(&visible(&format!("{content} h1"))).await;
    tab.click(&format!("{content} h1")).await;
    tab.click(&format!("{bar} [data-tool=\"attachment\"]")).await;
    let zone = format!("{bar} [data-dropzone=\"attachment\"]");
    tab.wait_for(&visible(&zone)).await;
    tab.run(&dropped(&zone, "notes.txt", 0, 0)).await;
    tab.wait_for(&format!("{files} === {attached:?}")).await;
    tab.wait_for("byPath('cases:notes_case:kept')?.textContent.includes('[notes.txt](/rich-text-files/')")
        .await;

    tab.run("window.before = true; location.reload()").await;
    tab.wait_for("window.before === undefined && document.readyState === 'complete'")
        .await;
    started(&tab).await;
    show_case(&tab, "notes_case").await;
    tab.wait_for(&format!("{files} === {attached:?}")).await;
    tab.click(&format!("{bar} [data-tool=\"attachments\"]")).await;
    let name = format!("{bar} .antilia-rich-text-attachments-name");
    tab.wait_for(&visible(&name)).await;
    assert_eq!(
        tab.eval::<String>(&format!("document.querySelector({name:?}).textContent"))
            .await,
        "notes.txt"
    );
    // The file taken from its list leaves the Markdown.
    tab.click(&format!("{bar} .antilia-rich-text-attachments-delete")).await;
    tab.wait_for("byPath('cases:notes_case:kept')?.textContent.includes('[notes.txt]') === false")
        .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_upload_dialogs_of_the_article_and_what_the_module_writes_into_them_take_the_look() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.run("document.cookie = 'bails-look=default.bootstrap; path=/'; window.before = true; location.reload()")
        .await;
    tab.wait_for("window.before === undefined && document.readyState === 'complete'")
        .await;
    started(&tab).await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    // Bootstrap scrolls smoothly, which would move what a click aims at.
    tab.run("document.documentElement.style.scrollBehavior = 'auto'").await;
    let editor = by_path("cases:article_case:editor_form:editor");
    let visible = |selector: &str| format!("document.querySelector({selector:?})?.checkVisibility() === true");
    tab.click(&by_path("cases:article_case:controls:upload_dialog")).await;
    let button = format!("{editor} > .antilia-rich-text-toolbar [data-action=\"dialog\"].btn");
    tab.wait_for(&format!(
        "document.querySelector({button:?}) !== null && {}",
        article_shown("<h2>Field notes from the coast</h2>")
    ))
    .await;
    tab.click(&format!("{editor} > .antilia-rich-text-toolbar [data-tool=\"image\"]"))
        .await;
    tab.wait_for(&visible(&button)).await;
    tab.click(&button).await;
    let dialog = format!("{editor} > [data-dialog=\"image\"]");
    tab.wait_for(&visible(&format!(
        "{dialog} .modal-content > .modal-footer > .btn.btn-primary"
    )))
    .await;
    tab.run(&dropped(&format!("{dialog} [data-dropzone]"), "wide.png", 3000, 30))
        .await;
    let scale = format!("{editor} > [data-dialog=\"scale\"]");
    tab.wait_for(&visible(&format!(
        "{scale} .modal-body .form-check > .form-check-input"
    )))
    .await;
    tab.click(&format!("{scale} [data-action=\"upload\"]")).await;
    let remove = format!("{dialog} .antilia-rich-text-upload-done .antilia-rich-text-upload-remove.btn.btn-sm");
    tab.wait_for(&visible(&remove)).await;
    tab.click(&remove).await;
    tab.wait_for(&format!("document.querySelector({remove:?}) === null"))
        .await;
    tab.click(&format!("{dialog} .modal-header > .btn-close")).await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).matches(':popover-open') === false",
        format!("{dialog} .modal-dialog-overlay")
    ))
    .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bars_menus_and_forms_of_the_article_take_the_look() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.run("document.cookie = 'bails-look=default.bootstrap; path=/'; window.before = true; location.reload()")
        .await;
    tab.wait_for("window.before === undefined && document.readyState === 'complete'")
        .await;
    started(&tab).await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    tab.run("document.documentElement.style.scrollBehavior = 'auto'").await;
    let editor = by_path("cases:article_case:editor_form:editor");
    let bar = format!("{editor}.form-control > .antilia-rich-text-toolbar.btn-toolbar");
    let visible = |selector: &str| format!("document.querySelector({selector:?})?.checkVisibility() === true");

    tab.click(&format!("{editor} .antilia-rich-text-content h2")).await;
    tab.click(&format!("{bar} > .btn-group [data-tool=\"heading\"].btn"))
        .await;
    tab.wait_for(&visible(&format!(
        "{bar} .dropdown-menu .dropdown-item.active[data-level=\"2\"]"
    )))
    .await;
    tab.click(&format!("{bar} .dropdown-menu [data-level=\"0\"]")).await;
    tab.click(&format!("{bar} [data-tool=\"bold\"].btn")).await;
    tab.wait_for(&visible(&format!("{bar} [data-tool=\"bold\"].btn.active")))
        .await;
    tab.click(&format!("{bar} [data-tool=\"bold\"].btn")).await;
    tab.wait_for(&visible(&format!("{bar} [data-tool=\"bold\"].btn:not(.active)")))
        .await;

    tab.click(&format!("{bar} [data-tool=\"link\"].btn")).await;
    let form = format!("{bar} .antilia-rich-text-form");
    tab.wait_for(&visible(&format!("{form} .form-control"))).await;
    let error = format!("{form} .invalid-feedback");
    assert!(
        tab.eval::<bool>(&format!("!document.querySelector({error:?}).checkVisibility()"))
            .await
    );
    tab.run(&format!(
        "document.querySelector({:?}).value = 'javascript:alert(1)'",
        format!("{form} [data-field=\"href\"]")
    ))
    .await;
    tab.click(&format!("{form} [data-action=\"apply\"].btn.btn-primary"))
        .await;
    tab.wait_for(&visible(&error)).await;
    tab.click(&format!("{form} [data-action=\"cancel\"].btn")).await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// The JavaScript pasting into the article `html` beside a picture `width` pixels wide named `name`.
fn pasted_with_picture(html: &str, name: &str, width: u32) -> String {
    format!(
        "(async () => {{
            const canvas = document.createElement('canvas');
            canvas.width = {width};
            canvas.getContext('2d').fillRect(0, 0, canvas.width, canvas.height);
            const data = new DataTransfer();
            data.items.add(new File([await new Promise((done) => canvas.toBlob(done, 'image/png'))], {name:?}, {{ type: 'image/png' }}));
            data.setData('text/html', {html:?});
            {ARTICLE}.querySelector('[contenteditable=\"true\"]').dispatchEvent(
                new ClipboardEvent('paste', {{ clipboardData: data, bubbles: true, cancelable: true }}));
        }})()"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_paste_of_html_beside_a_picture_keeps_the_html_unless_it_is_only_that_picture() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    tab.run(&pasted_with_picture(
        "<p>Copied <strong>cells</strong></p>",
        "cells.png",
        7,
    ))
    .await;
    tab.wait_for(&article_shown("Copied <strong>cells</strong>")).await;
    // the picture of this one uploaded, that of the one before would be too
    tab.run(&pasted_with_picture(
        "<meta charset=\"utf-8\"><img src=\"/copied.png\">",
        "copied.png",
        9,
    ))
    .await;
    tab.wait_for(&picture_shown(".png", 9)).await;
    tab.wait_for(&format!("!({})", picture_shown(".png", 7))).await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// The JavaScript expression of the notes' editor.
const MARKDOWN_NOTES: &str = "byPath('cases:notes_case:notes_form:editor')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_rich_text_editor_writes_the_notes_in_markdown_which_the_server_keeps_and_shows() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.click("[data-tab=\"notes_case\"] > [role=\"tab\"]").await;
    let content = format!("{MARKDOWN_NOTES}?.querySelector('.antilia-rich-text-content')");
    tab.wait_for(&format!(
        "{MARKDOWN_NOTES}?.classList.contains('antilia-rich-text-editor') && \
         {content}?.querySelector('h1')?.textContent === 'Packing list' && \
         {content}.querySelectorAll('ul > li').length === 3 && \
         {content}.querySelector('ol > li')?.textContent === 'Leave at six' && \
         {content}.querySelector('a')?.getAttribute('href') === 'https://en.wikipedia.org/wiki/Tide_table' && \
         {content}.querySelector('blockquote')?.textContent === 'Check the forecast the night before.'"
    ))
    .await;
    let tools: Vec<String> = tab
        .eval(&format!(
            "[...{MARKDOWN_NOTES}.querySelectorAll(':scope > .antilia-rich-text-toolbar [data-tool]')].map((tool) => \
             tool.dataset.tool)"
        ))
        .await;
    assert!(tools.iter().any(|tool| tool == "bold"), "{tools:?}");
    for absent in ["underline", "textColor", "alignCenter"] {
        assert!(!tools.iter().any(|tool| tool == absent), "{absent} in {tools:?}");
    }

    tab.click(&format!(
        "{} .antilia-rich-text-content",
        by_path("cases:notes_case:notes_form:editor")
    ))
    .await;
    tab.press_ctrl("a").await;
    tab.press("Backspace").await;
    tab.type_text("Hello ").await;
    tab.press_ctrl("b").await;
    tab.type_text("sea").await;
    tab.wait_for(
        "byPath('cases:notes_case:kept:markdown')?.textContent === 'Hello **sea**' && \
         byPath('cases:notes_case:notes_form:count').textContent === 'Characters: 9'",
    )
    .await;
    tab.press_ctrl("s").await;
    tab.wait_for("byPath('cases:notes_case:notes_form:status')?.textContent === 'Saved the notes.'")
        .await;

    tab.click("[data-tab=\"view_case\"] > [role=\"tab\"]").await;
    tab.wait_for(
        "byPath('cases:view_case:notes_view')?.querySelector('strong')?.textContent === 'sea' && \
         byPath('cases:view_case:notes_view').textContent.includes('Hello')",
    )
    .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// The JavaScript expressions of the writing's editor, and of its text.
const WRITING: &str = "byPath('cases:writing_case:writing_form:editor')";
const WRITING_TEXT: &str = "byPath('cases:writing_case:writing_form:editor')?.querySelector('.antilia-rich-text-text')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_writing_is_proofread_and_offers_mentions_and_completions_from_the_server() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.click("[data-tab=\"writing_case\"] > [role=\"tab\"]").await;
    let issues = |kind: &str| {
        format!("[...{WRITING}.querySelectorAll('.antilia-rich-text-issue-{kind}')].map((issue) => issue.textContent)")
    };
    tab.wait_for(&format!(
        "{WRITING}?.classList.contains('antilia-rich-text-editor') && \
         {}.join() === 'Teh,recieve,seperate,definately' && {}.join() === 'said said' && \
         {}.length === 1",
        issues("spelling"),
        issues("grammar"),
        issues("style"),
    ))
    .await;

    // a click on a word underlined opens what the proofreader says of it, and a replacement takes its place
    tab.click(&format!(
        "{} .antilia-rich-text-issue-spelling",
        by_path("cases:writing_case:writing_form:editor")
    ))
    .await;
    tab.wait_for(
        "document.querySelector('.antilia-rich-text-issue-popover')?.textContent.includes('This word may be spelled \
         wrong.') && document.querySelector('.antilia-rich-text-issue-popover').matches(':popover-open')",
    )
    .await;
    tab.click(".antilia-rich-text-issue-popover .antilia-rich-text-issue-replacements button")
        .await;
    tab.wait_for(&format!(
        "{WRITING_TEXT}.querySelector('p').textContent.startsWith('The proofreader') && \
         document.querySelector('.antilia-rich-text-issue-popover') === null && \
         {}.join() === 'recieve,seperate,definately'",
        issues("spelling")
    ))
    .await;

    // Ctrl+. opens the next issue from the cursor, its first button focused; ignoring it takes it away
    tab.press_ctrl(".").await;
    tab.wait_for(
        "document.activeElement?.closest('.antilia-rich-text-issue-popover') !== null && \
         document.activeElement.textContent === 'receive'",
    )
    .await;
    tab.press("Escape").await;
    tab.wait_for(&format!(
        "document.querySelector('.antilia-rich-text-issue-popover') === null && \
         document.activeElement === {WRITING_TEXT}"
    ))
    .await;
    tab.press_ctrl(".").await;
    tab.click(".antilia-rich-text-issue-popover .ant-button--ghost").await;
    tab.wait_for(&format!("{}.join() === 'seperate,definately'", issues("spelling")))
        .await;

    // @ and the start of a name: the people the server finds, chosen by the keys into a mention
    tab.click(&format!(
        "{} .antilia-rich-text-text p:last-child",
        by_path("cases:writing_case:writing_form:editor")
    ))
    .await;
    tab.press("End").await;
    tab.type_text(" @gr").await;
    tab.wait_for(&format!(
        "{WRITING}.querySelector('.antilia-rich-text-suggestions [role=option][aria-selected=true]')?.textContent === \
         '@Grace Hoppergrace@example.org' && \
         {WRITING_TEXT}.getAttribute('aria-activedescendant') === \
         {WRITING}.querySelector('.antilia-rich-text-suggestions [role=option]').id"
    ))
    .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{WRITING_TEXT}.querySelector('.antilia-mention[data-id=\"grace\"]')?.textContent === '@Grace Hopper' && \
         {WRITING}.querySelector('.antilia-rich-text-suggestions') === null && \
         !{WRITING_TEXT}.hasAttribute('aria-activedescendant') && \
         byPath('cases:writing_case:kept:mentions')?.textContent.endsWith('@Grace Hopper (people: grace)')"
    ))
    .await;

    // Ctrl+Space: the terms completing the word before the cursor
    tab.type_text("and Ti").await;
    tab.press_ctrl(" ").await;
    tab.wait_for(&format!(
        "{WRITING}.querySelector('.antilia-rich-text-suggestions [role=option]')?.textContent === 'Tiptap'"
    ))
    .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{WRITING_TEXT}.querySelector('p:last-child').textContent.endsWith('@Grace Hopper and Tiptap ')"
    ))
    .await;
    tab.press_ctrl("s").await;
    tab.wait_for("byPath('cases:writing_case:writing_form:status')?.textContent === 'Saved.'")
        .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

/// The JavaScript expression of the cards the JSON infinite list shows.
const CARDS: &str = "[...byPath('users').querySelectorAll('article[data-key]')]";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_list_loads_cards_as_it_scrolls_moves_between_them_and_repaints_one_alone() {
    let (_server, browser, tab) = page("/json-infinite-list").await;
    tab.wait_for(&format!("{CARDS}.length === 24")).await;
    assert!(
        tab.eval::<bool>(
            "(() => { const list = byPath('users'); \
             return Math.abs(list.getBoundingClientRect().height - innerHeight * 0.7) < 2 \
             && list.scrollHeight > list.clientHeight; })()"
        )
        .await,
        "70% of the window high, scrolling"
    );

    // Scrolled to its end, the list brings the next 24 cards, beside those it shows, whose progress the server pushes.
    tab.run(&format!(
        "window.first = {CARDS}[0]; window.added = []; \
         window.Bails.onNodeAdded((element) => element.matches('article[data-key]') || \
         window.added.push(element.id + ' ' + element.querySelectorAll('article[data-key]').length))"
    ))
    .await;
    tab.run("byPath('users').scrollTop = byPath('users').scrollHeight")
        .await;
    tab.wait_for(&format!(
        "{CARDS}.length === 48 && byPath('users').getAttribute('aria-busy') === 'false'"
    ))
    .await;

    assert!(
        tab.eval::<bool>(&format!(
            "{CARDS}[0] === window.first \
             && {CARDS}.every((card, at) => card.getAttribute('aria-posinset') === String(at + 1) \
             && card.parentElement === byPath('users')) \
             && document.getElementById('bails-users:entries') === null \
             && byPath('users').lastElementChild.matches('a.json-infinite-list-more')"
        ))
        .await,
        "the cards are added in their place"
    );
    // The progress pushed meanwhile repaints cards one by one, each an element that holds no card.
    assert_eq!(
        tab.eval::<Vec<String>>("window.added.filter((added) => !added.endsWith(' 0'))")
            .await,
        ["bails-users:entries 24"],
        "the new cards alone"
    );

    // Page Down and Page Up move between the cards, Enter shows one's details.
    tab.run(&format!("{CARDS}[0].focus()")).await;
    tab.press("PageDown").await;
    tab.wait_for(&format!("document.activeElement === {CARDS}[1]")).await;
    tab.press("PageUp").await;
    tab.wait_for(&format!("document.activeElement === {CARDS}[0]")).await;
    let name: String = tab
        .eval(&format!("{CARDS}[0].querySelector('.user-card__name').textContent"))
        .await;
    let first = name.split(' ').next().unwrap_or_default().to_owned();
    // The veil of a call still on its way takes the Enter (#736), so the key waits for the page to be idle.
    tab.wait_for(IDLE).await;
    tab.wait_for(&format!("document.activeElement === {CARDS}[0]")).await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "byPath('details').textContent.includes('Selected user') && byPath('details').textContent.includes({first:?})"
    ))
    .await;

    // A new user, found by the filter typed.
    tab.wait_for(IDLE).await;
    tab.click(&by_path("options:add")).await;
    tab.wait_for(&opened("edit_dialog")).await;
    tab.type_into(&by_path("edit_dialog:edit_form:first_name"), "Wanda")
        .await;
    tab.type_into(&by_path("edit_dialog:edit_form:last_name"), "Browserlist")
        .await;
    // The country by its filter, as the keyboard chooses it.
    tab.click(&by_id("bails-edit_dialog:edit_form:country-control-toggle"))
        .await;
    tab.type_text("Norw").await;
    tab.press("Enter").await;
    tab.wait_for(
        "document.getElementById('bails-edit_dialog:edit_form:country-control-toggle').textContent.includes('Norway')",
    )
    .await;
    tab.type_into(&by_path("edit_dialog:edit_form:city"), "Bergen").await;
    tab.type_into(&by_path("edit_dialog:edit_form:address"), "2 Harbour Road")
        .await;
    tab.click(&by_path("edit_dialog:edit_form:save")).await;
    tab.wait_for(&format!("!({})", opened("edit_dialog"))).await;
    tab.wait_for("document.body.innerText.includes('Added Wanda Browserlist.')")
        .await;
    // A call for more cards on its way veils the page, and the veil would take the click (#1340).
    tab.wait_for(&format!(
        "{IDLE} && byPath('users').getAttribute('aria-busy') !== 'true'"
    ))
    .await;
    tab.type_into(&by_path("options:filter"), "browserlist").await;
    tab.wait_for(&format!("{CARDS}.length === 1")).await;
    tab.wait_for("byPath('users').textContent.includes('All 1 shown')")
        .await;

    // Its edit repaints its card alone, in place.
    tab.run(&format!("window.card = {CARDS}[0]")).await;
    tab.wait_for(IDLE).await;
    tab.click("article[data-key] [data-dt-action='edit']").await;
    tab.wait_for(&opened("edit_dialog")).await;
    tab.run(&format!(
        "document.querySelector({:?}).value = ''",
        by_path("edit_dialog:edit_form:city")
    ))
    .await;
    tab.type_into(&by_path("edit_dialog:edit_form:city"), "Oslo").await;
    tab.click(&by_path("edit_dialog:edit_form:save")).await;
    tab.wait_for(&format!("!({})", opened("edit_dialog"))).await;
    tab.wait_for("window.card.textContent.includes('2 Harbour Road, Oslo, Norway')")
        .await;
    assert!(tab.eval::<bool>("window.card.isConnected").await, "repainted in place");

    // Its deletion, asked first.
    tab.wait_for(IDLE).await;
    tab.click("article[data-key] [data-dt-action='delete']").await;
    tab.wait_for(&opened("delete_dialog")).await;
    tab.click(&by_path("delete_dialog:confirm")).await;
    tab.wait_for("document.body.innerText.includes('Deleted Wanda Browserlist.')")
        .await;
    tab.wait_for(&format!(
        "{CARDS}.length === 0 && byPath('users').textContent.includes('Nothing to show')"
    ))
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_list_repaints_alone_the_cards_the_server_pushes() {
    let (_server, browser, tab) = page("/json-infinite-list").await;
    tab.wait_for("document.documentElement.hasAttribute('data-bails-connected')")
        .await;
    tab.wait_for(&format!("{CARDS}.length === 24")).await;
    tab.run(&format!(
        "window.cards = {CARDS}; \
         window.progress = window.cards.map((card) => card.querySelector('progress').value).join()"
    ))
    .await;
    // Users shown make progress, which comes within a few seconds, and their cards are the same elements.
    tab.wait_for(&format!(
        "{CARDS}.map((card) => card.querySelector('progress').value).join() !== window.progress"
    ))
    .await;
    assert!(
        tab.eval::<bool>("window.cards.every((card) => card.isConnected)").await,
        "repainted in place"
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_json_list_is_pictured_light_and_dark() {
    let (_server, browser, tab) = page("/json-infinite-list").await;
    let pictures = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("json-infinite-list");
    std::fs::create_dir_all(&pictures).expect("a folder for the pictures");
    let mut looks = Vec::new();
    for (theme, choice, class) in [("light", "Default", "default"), ("dark", "Dark", "dark")] {
        choose(&tab, "theme", choice).await;
        tab.wait_for(&format!(
            "document.documentElement.classList.contains('antilia-theme-{class}')"
        ))
        .await;
        started(&tab).await;
        tab.wait_for(&format!("{CARDS}.length === 24")).await;
        tab.page()
            .execute(SetDeviceMetricsOverrideParams::new(1280, 900, 2.0, false))
            .await
            .expect("the page 1280 px wide");
        tab.wait_for(IDLE).await;
        tab.click("article[data-key]:nth-of-type(3) .user-card__line").await;
        tab.wait_for("byPath('details').textContent.includes('Selected user')")
            .await;
        tab.run(&format!("{CARDS}[4].focus()")).await;
        tab.hover(&by_path("demo_title")).await;
        looks.push(
            tab.eval::<String>("getComputedStyle(document.querySelector('.user-card')).backgroundColor")
                .await,
        );
        let picture = tab
            .page()
            .screenshot(ScreenshotParams::builder().build())
            .await
            .expect("a picture of the page");
        std::fs::write(pictures.join(format!("json-infinite-list-{theme}.png")), picture).expect("the picture saved");
        tab.page()
            .execute(ClearDeviceMetricsOverrideParams::default())
            .await
            .expect("the page as the window is");
    }
    assert_ne!(looks[0], looks[1], "the cards follow the theme");
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_breadcrumbs_show_their_hidden_crumbs_go_back_by_ajax_and_lead_to_the_site_pages() {
    let (_server, _browser, tab) = page("/breadcrumbs?case=folders_case").await;
    let trail = "byPath('cases:folders_case:folder_view:folder_trail')";
    let shown = format!(
        "Array.from({trail}.querySelectorAll('.antilia-breadcrumb-item')).filter((item) => !item.hidden && \
         item.getClientRects().length > 0).map((item) => item.textContent.trim())"
    );
    assert_eq!(
        tab.eval::<Vec<String>>(&shown).await,
        ["My drive", "…", "Projects", "widgets", "src"]
    );
    tab.click(".breadcrumbs-demo__view .antilia-breadcrumb-more-button")
        .await;
    tab.wait_for(&format!(
        "document.activeElement === {trail}.querySelectorAll('.antilia-breadcrumb-link')[1]"
    ))
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>(&shown).await,
        ["My drive", "Documents", "Projects", "widgets", "src"]
    );

    tab.click(&by_path("cases:folders_case:folder_view:folder_trail:1"))
        .await;
    tab.wait_for("byPath('cases:folders_case:folder_view:folder_heading').textContent === 'Documents'")
        .await;
    tab.click(&by_path("cases:folders_case:folder_view:subfolders:invoices:open"))
        .await;
    tab.wait_for("byPath('cases:folders_case:folder_view:folder_heading').textContent === 'Invoices'")
        .await;

    tab.click("[bails\\:path='cases'] .antilia-tab[data-tab='settings_case'] > [role=tab]")
        .await;
    choose_in(&tab, "bails-cases:settings_case:form:separator", "Arrow →").await;
    tab.wait_for("byPath('cases:settings_case:preview:settings_trail').classList.contains('antilia-breadcrumb-arrow')")
        .await;
    assert!(
        tab.eval::<String>(
            "getComputedStyle(document.querySelector('.antilia-breadcrumb-arrow .antilia-breadcrumb-item + \
             .antilia-breadcrumb-item'), '::before').content"
        )
        .await
        .starts_with("\"→\"")
    );

    tab.click("[bails\\:path='cases'] .antilia-tab[data-tab='site_case'] > [role=tab]")
        .await;
    tab.click(".breadcrumbs-demo__places a[href='/breadcrumbs?path=products']")
        .await;
    tab.wait_for(
        "location.search === '?path=products' && byPath('cases:site_case:site_heading')?.textContent === 'Products'",
    )
    .await;
    started(&tab).await;
    tab.click("[bails\\:path='cases:site_case:site_trail'] a[href='/breadcrumbs']")
        .await;
    tab.wait_for("location.search === '' && byPath('cases:site_case:site_heading')?.textContent === 'Home'")
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_split_panels_are_dragged_keyed_collapsed_reset_stacked_and_kept_by_the_server() {
    let (_server, _browser, tab) = page("/split-panel").await;
    let divider = |path: &str| format!("{} > .antilia-split-divider", by_path(path));
    let files = "Math.round(document.getElementById('bails-files_split-first').getBoundingClientRect().width)";
    let editor = "(() => { const panel = byPath('files_split:second'); \
                  const first = panel.querySelector(':scope > .antilia-split-first'); const divider = panel.querySelector(':scope > .antilia-split-divider'); \
                  return Math.round(first.offsetHeight / (panel.clientHeight - divider.offsetHeight) * 100); })()";
    let known = |sizes: &str| format!("byPath('sizes').textContent === 'The files take {sizes}.'");
    tab.wait_for(&format!("{files} === 220")).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "(() => {{ const divider = document.querySelector({:?}); return [divider.getAttribute('role'), \
             divider.getAttribute('aria-orientation'), divider.getAttribute('aria-label'), String(divider.tabIndex), \
             divider.querySelector('.antilia-split-collapse-first').title]; }})()",
            divider("files_split")
        ))
        .await,
        [
            "separator",
            "vertical",
            "Drag, or use the arrow keys, to resize the panes",
            "0",
            "Hide the left pane"
        ]
    );

    tab.drag(&divider("files_split"), 80.0, 0.0).await;
    tab.wait_for(&format!(
        "{files} === 300 && {}",
        known("300 px of the width, the editor 65 % of the height")
    ))
    .await;

    tab.run(&format!(
        "document.querySelector({:?}).focus()",
        divider("files_split:second")
    ))
    .await;
    tab.press("ArrowDown").await;
    tab.wait_for(&format!(
        "{editor} === 70 && {}",
        known("300 px of the width, the editor 70 % of the height")
    ))
    .await;
    tab.press("Home").await;
    tab.wait_for(&format!(
        "document.querySelector({:?}).getAttribute('aria-valuenow') === '20' && {}",
        divider("files_split:second"),
        known("300 px of the width, the editor 20 % of the height")
    ))
    .await;

    tab.click(&format!("{} > .antilia-split-collapse-first", divider("files_split")))
        .await;
    tab.wait_for(&format!(
        "{files} === 0 && {}",
        known("none of the width, the editor 20 % of the height")
    ))
    .await;
    assert_eq!(
        tab.eval::<String>(&format!(
            "document.querySelector({:?}).title",
            format!("{} > .antilia-split-collapse-second", divider("files_split"))
        ))
        .await,
        "Show both panes"
    );
    let pointer = |moves: &str| {
        format!(
            "(() => {{ const divider = document.querySelector({:?}); const box = divider.getBoundingClientRect(); \
             const at = (type, x) => divider.dispatchEvent(new PointerEvent(type, {{ bubbles: true, cancelable: true, \
             pointerId: 1, button: 0, clientX: box.left + 1 + x, clientY: box.top + 5 }})); \
             at('pointerdown', 0); {moves} }})()",
            divider("files_split")
        )
    };
    tab.run(&pointer("at('pointermove', 0); at('pointerup', 0);")).await;
    assert_eq!(tab.eval::<i32>(files).await, 0, "a press alone restores nothing");
    tab.press("ArrowRight").await;
    tab.wait_for(&format!(
        "{files} === 140 && {}",
        known("140 px of the width, the editor 20 % of the height")
    ))
    .await;
    tab.run(&pointer("at('pointermove', 160); at('pointerup', 160);")).await;
    tab.wait_for(&format!(
        "{files} === 300 && {}",
        known("300 px of the width, the editor 20 % of the height")
    ))
    .await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{files} === 0 && {IDLE}")).await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{files} === 300 && {IDLE}")).await;
    tab.click(&format!("{} > .antilia-split-collapse-first", divider("files_split")))
        .await;
    tab.wait_for(&format!("{files} === 0 && {IDLE}")).await;
    tab.click(&format!("{} > .antilia-split-collapse-second", divider("files_split")))
        .await;
    tab.wait_for(&format!(
        "{files} === 300 && {}",
        known("300 px of the width, the editor 20 % of the height")
    ))
    .await;

    tab.double_click(&divider("files_split")).await;
    tab.wait_for(&format!(
        "{files} === 220 && {}",
        known("220 px of the width, the editor 20 % of the height")
    ))
    .await;
    tab.drag(&divider("files_split"), 40.0, 0.0).await;
    tab.wait_for(&known("260 px of the width, the editor 20 % of the height"))
        .await;

    tab.go("/split-panel").await;
    started(&tab).await;
    tab.wait_for(&format!("{files} === 260 && {editor} === 65")).await;

    // The page's own panel does not stack: this one is told to, and an Ajax call has the module look at it again.
    tab.run("byPath('files_split').setAttribute('data-antilia-stack-below', '600')")
        .await;
    tab.click(&by_path("form:collapsible")).await;
    tab.wait_for(&format!(
        "!byPath('settings').querySelector('.antilia-split-collapse') && {IDLE}"
    ))
    .await;
    tab.page()
        .execute(SetDeviceMetricsOverrideParams::new(520, 800, 1.0, false))
        .await
        .expect("the page 520 px wide");
    tab.wait_for("byPath('files_split').classList.contains('antilia-split-stacked') && byPath('files_split').classList.contains('antilia-split-vertical')")
        .await;
    tab.page()
        .execute(ClearDeviceMetricsOverrideParams::default())
        .await
        .expect("the page as wide as it was");
    tab.wait_for("!byPath('files_split').classList.contains('antilia-split-stacked') && byPath('files_split').classList.contains('antilia-split-horizontal')")
        .await;

    tab.click(&by_path("form:vertical")).await;
    tab.wait_for(
        "byPath('settings').classList.contains('antilia-split-vertical') && \
                  byPath('settings').style.getPropertyValue('--antilia-split-first') === '50'",
    )
    .await;
}

/// The JavaScript expression of whether the server heard the article's outline, which the editor tells as it starts.
const OUTLINE_HEARD: &str = "byPath('cases:article_case:outline')?.textContent.includes('Field notes from the coast')";

/// Holds the page's calls of `event` until `window.release()`, counting them in `window.held`; those that tell the
/// article's outline, which each new editor does, go at once.
fn holding(event: &str) -> String {
    format!(
        "window.held = 0; window.waiting = []; window.release = () => window.waiting.splice(0).forEach((go) => go()); \
         const fetching = window.fetch; window.fetch = (url, init) => {{ \
         const body = init?.body instanceof URLSearchParams ? init.body.toString() \
         : init?.body instanceof FormData ? [...init.body.values()].join('&') : String(init?.body ?? ''); \
         if (/(^|[=&])outline(&|$)/.test(body) || !(String(url) + body).includes({event:?})) return fetching(url, init); \
         window.held++; window.heldAt = performance.now(); return new Promise((go) => window.waiting.push(go)).then(() => fetching(url, init)); }}"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_control_of_the_article_changed_while_the_editor_s_change_is_on_its_way_changes_the_editor() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    tab.wait_for(OUTLINE_HEARD).await;
    let editor = by_path("cases:article_case:editor_form:editor");
    tab.run(&holding("rich-text-change")).await;

    tab.click(&format!("{editor} .antilia-rich-text-content")).await;
    tab.type_text("Tide").await;
    tab.wait_for("window.held === 1 && performance.now() - window.heldAt > 600")
        .await;
    // The page's veil, which would take the click, waits for no call of the editor's own.
    assert!(!tab.eval::<bool>("document.querySelector('.bails-veil') !== null").await);
    tab.click(&by_path("cases:article_case:controls:upload_dialog")).await;
    tab.run("window.release()").await;

    let button = format!("{editor} > .antilia-rich-text-toolbar [data-action=\"dialog\"]");
    tab.wait_for(&format!(
        "document.querySelector({button:?}) !== null && \
         byPath('cases:article_case:known')?.textContent.includes(\
         `${{[...document.getElementById('rich-text-article-text').value].length}} characters`)"
    ))
    .await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_slow_change_of_the_code_editor_leaves_the_page_unveiled() {
    let (_server, browser, tab) = page("/code-editor").await;
    tab.wait_for(&format!("{CODE_EDITOR}?.querySelector('.cm-content') !== null"))
        .await;
    tab.run(&holding("code-change")).await;

    tab.click(&format!(
        "{} .cm-content",
        by_path("cases:editor_case:editor_form:editor")
    ))
    .await;
    tab.type_text("x").await;
    tab.wait_for("window.held === 1 && performance.now() - window.heldAt > 600")
        .await;
    assert!(!tab.eval::<bool>("document.querySelector('.bails-veil') !== null").await);
    tab.run("window.release()").await;
    tab.wait_for(IDLE).await;

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_click_the_veil_catches_between_the_press_and_the_release_goes_to_the_control_once_it_is_down() {
    let (_server, browser, tab) = page("/rich-text-editor").await;
    tab.wait_for(&article_shown("<h2>Field notes from the coast</h2>"))
        .await;
    tab.wait_for(OUTLINE_HEARD).await;
    let upload_dialog = by_path("cases:article_case:controls:upload_dialog");
    tab.run(&holding("")).await;

    // The mouse goes down on a control, a call of another one goes, and its veil comes up before the mouse goes up.
    tab.mouse_down(&upload_dialog).await;
    tab.run(&format!(
        "window.Bails.configure({{ veilDelay: 0 }}); {}.click()",
        "byPath('cases:article_case:controls:count')"
    ))
    .await;
    tab.wait_for("window.held === 1 && document.querySelector('.bails-veil') !== null")
        .await;
    tab.mouse_up(&upload_dialog).await;
    assert!(
        !tab.eval::<bool>(&format!(
            "{}.checked",
            "byPath('cases:article_case:controls:upload_dialog')"
        ))
        .await
    );

    // The call of the other control done, the veil goes down and the control gets its click, whose call goes.
    tab.run("window.release()").await;
    tab.wait_for("window.held === 2 && byPath('cases:article_case:controls:upload_dialog').checked === true")
        .await;
    tab.run("window.release()").await;
    let editor = by_path("cases:article_case:editor_form:editor");
    let button = format!("{editor} > .antilia-rich-text-toolbar [data-action=\"dialog\"]");
    tab.wait_for(&format!("document.querySelector({button:?}) !== null"))
        .await;
    assert_eq!(tab.eval::<u32>("window.held").await, 2);

    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bean_grids_column_dragged_wider_keeps_its_width_while_a_repaint_sent_before_comes_late() {
    // A proxy that refuses WebSockets, so the events go by Ajax, which the test server holds as a slow network would.
    let refused = Router::new()
        .route(SOCKET_PATH, get(|| async { StatusCode::FORBIDDEN }))
        .bails(showcase::app(Mode::Development));
    let server = Server::start(refused).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/bean-dynamic-data-table")).await;
    started(&tab).await;
    let header = "document.getElementById('bails-users:table').querySelector(\"th[data-dt-column-id='address']\")";
    let width = format!("{header}.getBoundingClientRect().width");
    tab.wait_for(&format!(
        "{header}?.querySelector(':scope > .antilia-col-resizer') != null"
    ))
    .await;
    let before: f64 = tab.eval(&width).await;

    // A setting renders the grid again; its call is on its way when the column is dropped, and its answer, rendered
    // before the server heard of the new width, comes after the drop.
    tab.click(&by_id("grid-option-count-control-toggle")).await;
    let hidden: String = tab
        .eval("[...document.querySelectorAll('[id^=\"grid-option-count-control-option-\"]')].find((option) => option.textContent.trim() === 'hidden').id")
        .await;
    let sent = server.ajax().len();
    server.hold();
    tab.click(&by_id(&hidden)).await;
    server.wait_for_ajax(sent + 1).await;
    tab.drag(
        "[id='bails-users:table'] th[data-dt-column-id='address'] > .antilia-col-resizer",
        60.0,
        0.0,
    )
    .await;
    tab.wait_for(&format!("Math.abs({width} - {before} - 60) < 3")).await;
    tab.run(&format!(
        "window.widths = []; window.sampling = setInterval(() => window.widths.push({width}), 20)"
    ))
    .await;
    server.release(1);
    server.wait_for_answers(sent + 1).await;
    tab.wait_for("window.widths.length >= 50").await;
    server.open();
    server.wait_for_answers(sent + 2).await;
    tab.wait_for(&format!("{IDLE} && window.widths.length >= 100")).await;
    tab.run("clearInterval(window.sampling)").await;
    let widths: Vec<f64> = tab.eval("window.widths").await;
    assert!(
        widths.iter().all(|shown| (shown - before - 60.0).abs() < 3.0),
        "wider all along, never back at {before}: {widths:?}"
    );
    let resize = server
        .ajax()
        .into_iter()
        .find(|exchange| exchange.field("action") == Some("_antilia-resize-columns"));
    assert!(resize.is_some(), "the new widths went to the server");
    assert!(browser.take_violations().is_empty());
}

/// Saves the page, 1024 px wide and as high as it is, at twice the pixels, as `<name>-light.png` and `<name>-dark.png`
/// in the folder `name` of the test's target folder, after a click on `click`, if any, and once `ready` holds, in each
/// theme.
async fn pictures_in_both_themes(tab: &Tab, name: &str, click: Option<&str>, ready: &str) {
    let pictures = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&pictures).expect("a folder for the pictures");
    for (theme, choice, class) in [("light", "Default", "default"), ("dark", "Dark", "dark")] {
        choose(tab, "theme", choice).await;
        tab.wait_for(&format!(
            "document.documentElement.classList.contains('antilia-theme-{class}')"
        ))
        .await;
        started(tab).await;
        if let Some(selector) = click {
            tab.click(selector).await;
        }
        tab.wait_for(ready).await;
        let metrics = |height: i64, scale: f64| SetDeviceMetricsOverrideParams::new(1024, height, scale, false);
        tab.page()
            .execute(metrics(768, 1.0))
            .await
            .expect("the page 1024 px wide");
        let height: i64 = tab.eval("document.documentElement.scrollHeight").await;
        tab.page()
            .execute(metrics(height, 2.0))
            .await
            .expect("the page as high as it is");
        tab.wait_for(ready).await;
        let picture = tab
            .page()
            .screenshot(ScreenshotParams::builder().build())
            .await
            .expect("a picture of the page");
        std::fs::write(pictures.join(format!("{name}-{theme}.png")), picture).expect("the picture saved");
        tab.page()
            .execute(ClearDeviceMetricsOverrideParams::default())
            .await
            .expect("the page as the window is");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_button_clicked_is_told_and_a_disabled_one_tells_nothing() {
    let (_server, browser, tab) = page("/buttons").await;
    tab.click(&by_path("matrix:variants:danger:cells:large:icon")).await;
    tab.wait_for("byPath('clicked').textContent === 'Clicked: Danger · Large · Delete'")
        .await;
    tab.click(&by_path("matrix:variants:ghost:cells:small:text")).await;
    tab.wait_for("byPath('clicked').textContent === 'Clicked: Ghost · Small · Settings'")
        .await;
    assert!(
        tab.eval::<bool>("byPath('disabled:each:primary:button').disabled")
            .await,
        "the disabled button is disabled"
    );

    pictures_in_both_themes(
        &tab,
        "buttons",
        None,
        "byPath('clicked').textContent.startsWith('Clicked')",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_progress_bar_advances_by_its_timer_pauses_and_resets() {
    let (_server, browser, tab) = page("/progress-bar").await;
    let value = "byPath('bar').querySelector('progress').value";
    assert_eq!(tab.eval::<f64>(value).await, 0.0);
    tab.click(&by_path("toggle")).await;
    tab.wait_for(&format!("{value} >= 15 && byPath('toggle').textContent === 'Pause'"))
        .await;
    tab.click(&by_path("toggle")).await;
    tab.wait_for(&format!("byPath('toggle').textContent === 'Start' && {IDLE}"))
        .await;
    let paused: f64 = tab.eval(value).await;
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    assert_eq!(tab.eval::<f64>(value).await, paused, "a paused bar stays");
    assert_eq!(
        tab.eval::<f64>("byPath('still').querySelector('progress').value").await,
        paused,
        "the still bar follows"
    );
    assert!(
        !tab.eval::<bool>("byPath('unknown').querySelector('progress').hasAttribute('value')")
            .await,
        "the bar of unknown progress has no value"
    );

    pictures_in_both_themes(
        &tab,
        "progress-bar",
        None,
        &format!("byPath('bar').querySelector('progress').value === {paused}"),
    )
    .await;

    tab.click(&by_path("reset")).await;
    tab.wait_for(&format!("{value} === 0")).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_popover_opens_where_asked_closes_by_escape_and_renames_the_project() {
    let (_server, browser, tab) = page("/popovers").await;
    let open = |path: &str| {
        format!(
            "(() => {{ const bubble = byPath({path:?})?.querySelector(':scope > .antilia-popover'); \
             return bubble != null && bubble.matches(':popover-open') && bubble.hasAttribute('data-side') && \
             bubble.getAnimations().length === 0; }})()"
        )
    };
    tab.click(&by_path("cases:placements_case:placements:right-bottom:button"))
        .await;
    tab.wait_for(&open("popover")).await;
    tab.wait_for("byPath('popover').textContent.includes('Opened Right bottom')")
        .await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!{}", open("popover"))).await;

    tab.click("[bails\\:path='cases'] .antilia-tab[data-tab='rich_case'] > [role=tab]")
        .await;
    tab.click(&by_path("cases:rich_case:ask")).await;
    tab.wait_for(&open("status")).await;
    tab.press("Escape").await;
    tab.wait_for(&format!("!{}", open("status"))).await;

    tab.click(&by_path("cases:rich_case:rename_open")).await;
    tab.wait_for(&open("rename")).await;
    tab.run("byPath('rename:rename_form:name').value = 'Gemini'").await;
    tab.click(&by_path("rename:rename_form:save")).await;
    tab.wait_for(&format!(
        "byPath('cases:rich_case:project').textContent === 'Gemini' && !{}",
        open("rename")
    ))
    .await;

    tab.click("[bails\\:path='cases'] .antilia-tab[data-tab='placements_case'] > [role=tab]")
        .await;
    let bottom = by_path("cases:placements_case:placements:bottom-center:button");
    pictures_in_both_themes(&tab, "popovers", Some(&bottom), &open("popover")).await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_lazy_panels_load_after_the_page_one_fails_and_one_in_a_tab_loads_when_chosen() {
    let (_server, browser, tab) = page("/lazy-panel").await;
    let busy = |path: &str| {
        format!(
            "(() => {{ const panel = byPath('{path}'); const veil = panel?.querySelector('.bails-lazy-veil'); \
             return panel?.getAttribute('aria-busy') === 'true' && veil != null && veil.offsetWidth > 0 \
             && getComputedStyle(veil).position === 'absolute' \
             && panel.querySelector('[role=status]') !== null; }})()"
        )
    };

    // The page shows at once, the report and the archive behind their veils.
    assert!(
        tab.eval::<bool>(&busy("report")).await,
        "the report loads behind its veil"
    );
    assert_eq!(
        tab.eval::<u32>("byPath('archive').querySelectorAll('.bails-lazy-spinner > span').length")
            .await,
        3,
        "the archive's dots"
    );
    let local: bool = tab
        .eval(
            "['report', 'archive'].every((path) => { const panel = byPath(path); \
             const veil = panel.querySelector('.bails-lazy-veil'); \
             return veil.offsetWidth === panel.clientWidth && veil.offsetHeight === panel.clientHeight; }) \
             && document.querySelectorAll('.bails-lazy-veil').length === 2",
        )
        .await;
    assert!(local, "each panel is blocked by a veil of its own, over it alone");
    // The two load together: the archive fails after three seconds while the report, four, still loads, and the
    // report is in well before the seven seconds of one load after the other.
    tab.wait_for("byPath('archive').querySelector('[role=alert]')?.textContent === 'The archive could not be loaded.'")
        .await;
    assert!(tab.eval::<bool>(&busy("report")).await, "the report still loads");
    tab.wait_for("byPath('report').textContent.includes('orders this month, loaded at')")
        .await;
    let report_end: f64 = tab
        .eval(
            "performance.getEntriesByType('resource').find((entry) => entry.name.includes('report.bails-lazy')) \
             .responseEnd",
        )
        .await;
    assert!(
        report_end < 6000.0,
        "the report and the archive load in parallel: {report_end} ms"
    );

    // The archive fails again when tried again; the report loads again when asked.
    tab.click(&format!("{} .bails-lazy-retry", by_path("archive"))).await;
    tab.wait_for(&busy("archive")).await;
    tab.wait_for("byPath('archive').querySelector('[role=alert]')?.textContent === 'The archive could not be loaded.'")
        .await;
    tab.click(&by_path("again")).await;
    tab.wait_for(&busy("report")).await;
    tab.wait_for("byPath('report').textContent.includes('orders this month, loaded at')")
        .await;

    // The history loads when its tab is chosen, behind a bar.
    tab.click("[data-tab=\"history\"] > [role=\"tab\"]").await;
    tab.wait_for("byPath('tabs:history:loaded')?.textContent.startsWith('The history, loaded at') === true")
        .await;
    tab.wait_for("location.search.includes('tab=history')").await;

    // In a light theme and in the dark one, the report loading and the archive failed; each saved as a picture.
    let pictures = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("lazy-panel");
    std::fs::create_dir_all(&pictures).expect("a folder for the pictures");
    for (theme, choice, class) in [("light", "Default", "default"), ("dark", "Dark", "dark")] {
        choose(&tab, "theme", choice).await;
        tab.wait_for(&format!(
            "document.documentElement.classList.contains('antilia-theme-{class}')"
        ))
        .await;
        started(&tab).await;
        tab.wait_for("byPath('archive').querySelector('[role=alert]') !== null")
            .await;
        tab.wait_for(&format!("{IDLE} && !{}", busy("tabs:history:loaded")))
            .await;
        let metrics = |height: i64, scale: f64| SetDeviceMetricsOverrideParams::new(1024, height, scale, false);
        tab.page()
            .execute(metrics(768, 1.0))
            .await
            .expect("the page 1024 px wide");
        let height: i64 = tab.eval("document.documentElement.scrollHeight").await;
        tab.page()
            .execute(metrics(height, 2.0))
            .await
            .expect("the page as high as it is");
        // Rendered again while its load is on its way, the placeholder would wait unstyled (#801).
        tab.wait_for("byPath('report').textContent.includes('orders this month, loaded at')")
            .await;
        tab.click(&by_path("again")).await;
        tab.wait_for(&format!(
            "{} && byPath('report').dataset.bailsLazyStyled === '1'",
            busy("report")
        ))
        .await;
        let picture = tab
            .page()
            .screenshot(ScreenshotParams::builder().build())
            .await
            .expect("a picture of the page");
        std::fs::write(pictures.join(format!("lazy-panel-{theme}.png")), picture).expect("the picture saved");
        assert!(
            tab.eval::<bool>(&busy("report")).await,
            "the picture shows the report loading"
        );
        tab.page()
            .execute(ClearDeviceMetricsOverrideParams::default())
            .await
            .expect("the page as the window is");
        tab.wait_for("byPath('report').textContent.includes('orders this month, loaded at')")
            .await;
    }
    assert!(browser.take_violations().is_empty());
}

/// The JavaScript expression of the node `key` of the showcase's tree at `path`.
fn taxon(path: &str, key: &str) -> String {
    format!("byPath({path:?}).querySelector('li[data-key=\"{key}\"]')")
}

/// The JavaScript expression of whether the user sees the node `key` of the showcase's tree at `path`.
fn taxon_seen(path: &str, key: &str) -> String {
    format!("(({}?.getClientRects().length ?? 0) > 0)", taxon(path, key))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_trees_open_their_branches_by_click_and_by_keys_and_show_the_card_of_the_node_chosen() {
    let (_server, browser, tab) = page("/tree").await;
    assert!(tab.eval::<bool>("byPath('details:none') !== null").await);

    for tree in ["server", "json"] {
        let node = |key: &str| format!("{} li[data-key=\"{key}\"] > .antilia-tree-row", by_path(tree));
        assert!(!tab.eval::<bool>(&taxon_seen(tree, "tyrannosaurus")).await, "{tree}");
        tab.click(&format!("{} > .antilia-tree-toggle", node("theropods")))
            .await;
        tab.wait_for(&taxon_seen(tree, "tyrannosaurus")).await;
        tab.wait_for(IDLE).await;
        tab.click(&format!("{} > .antilia-tree-content", node("tyrannosaurus")))
            .await;
        tab.wait_for("byPath('details:species:name')?.textContent === 'Tyrannosaurus rex'")
            .await;
        assert_eq!(
            tab.eval::<String>("byPath('details:group:name').textContent").await,
            "Theropods"
        );
        assert!(tab.eval::<bool>("byPath('details:none') === null").await);
        tab.wait_for(&format!(
            "{}.getAttribute('aria-selected') === 'true'",
            taxon(tree, "tyrannosaurus")
        ))
        .await;
        tab.wait_for(IDLE).await;

        assert!(!tab.eval::<bool>(&taxon_seen(tree, "pteranodon")).await, "{tree}");
        tab.run(&format!("{}.focus()", taxon(tree, "pterosaurs"))).await;
        tab.press("ArrowRight").await;
        tab.wait_for(&taxon_seen(tree, "pteranodon")).await;
        tab.wait_for(IDLE).await;
        tab.wait_for(&format!("document.activeElement === {}", taxon(tree, "pterosaurs")))
            .await;
        tab.press("ArrowRight").await;
        tab.wait_for(&format!("document.activeElement === {}", taxon(tree, "pteranodon")))
            .await;
        tab.press("Enter").await;
        tab.wait_for("byPath('details:species:name')?.textContent === 'Pteranodon'")
            .await;
        assert_eq!(
            tab.eval::<String>("byPath('details:group:name').textContent").await,
            "Pterosaurs"
        );
        tab.wait_for(IDLE).await;
    }
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_message_typed_with_tags_shows_as_text_and_the_messages_are_counted() {
    let (_server, browser, tab) = page("/labels").await;

    tab.run("byPath('echo:typed').value = ''").await;
    tab.type_into(&by_path("echo:typed"), "<i>hi</i> & <img src=x>").await;
    tab.click(&by_path("echo:show")).await;
    tab.wait_for("byPath('echoed').textContent.trim() === '<i>hi</i> & <img src=x>'")
        .await;
    assert!(
        tab.eval::<bool>("byPath('echoed').querySelector('i, img') === null")
            .await,
        "the tags typed make no element"
    );
    tab.wait_for(IDLE).await;

    assert_eq!(
        tab.eval::<String>("byPath('messages').textContent").await,
        "One new message"
    );
    for (link, told) in [
        ("more", "2 new messages"),
        ("fewer", "One new message"),
        ("fewer", "No new messages"),
    ] {
        tab.click(&by_path(link)).await;
        tab.wait_for(&format!("byPath('messages').textContent === {told:?}"))
            .await;
        tab.wait_for(IDLE).await;
    }
    assert_eq!(
        tab.eval::<String>("byPath('fewer').getAttribute('aria-disabled')")
            .await,
        "true"
    );
    tab.click(&by_path("more")).await;
    tab.wait_for(
        "byPath('messages').textContent === 'One new message' && !byPath('fewer').hasAttribute('aria-disabled')",
    )
    .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_profile_keeps_an_input_refused_is_sent_with_its_file_and_is_reset() {
    let (_server, browser, tab) = page("/forms").await;

    tab.run("byPath('form:name').value = ''; byPath('form:budget').value = ''")
        .await;
    tab.type_into(&by_path("form:name"), "Grace Hopper").await;
    tab.type_into(&by_path("form:budget"), "abc").await;
    tab.click(&by_path("form:save")).await;
    tab.wait_for("byPath('form:budget').getAttribute('aria-invalid') === 'true'")
        .await;
    assert_eq!(
        tab.eval::<String>("[byPath('form:name').value, byPath('form:budget').value].join()")
            .await,
        "Grace Hopper,abc"
    );
    assert!(tab.eval::<bool>("byPath('saved:values') === null").await);
    tab.wait_for(IDLE).await;

    tab.run("byPath('form:budget').value = ''").await;
    tab.type_into(&by_path("form:budget"), "2,500.75").await;
    chosen(
        &tab,
        &by_path("form:attachment"),
        &[("note.txt", "text/plain", b"hello\n".to_vec())],
    )
    .await;
    tab.click(&by_path("form:save")).await;
    tab.wait_for("byPath('saved:values:saved_attachment')?.textContent === 'note.txt, 6 bytes'")
        .await;
    assert_eq!(
        tab.eval::<String>(
            "['name', 'budget', 'plan'].map((field) => byPath(`saved:values:saved_${field}`).textContent).join('|')"
        )
        .await,
        "Grace Hopper|€2,500.75|Pro"
    );
    assert!(
        tab.eval::<bool>("!byPath('form:budget').matches('[aria-invalid=true]')")
            .await
    );
    tab.wait_for(IDLE).await;

    tab.run("byPath('form:budget').value = ''").await;
    tab.type_into(&by_path("form:budget"), "abc").await;
    tab.click(&by_path("form:reset")).await;
    tab.wait_for("byPath('saved:nothing') !== null && byPath('saved:values') === null")
        .await;
    assert_eq!(
        tab.eval::<String>("[byPath('form:name').value, byPath('form:budget').value].join()")
            .await,
        "Ada Lovelace,1250.50"
    );
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_card_is_updated_without_the_other_and_the_note_is_edited() {
    let (_server, browser, tab) = page("/panels").await;

    // What the page wrote into the other card stays only if no answer renders that card.
    tab.run("byPath('grace:calls').textContent = 'left alone'").await;
    tab.click(&by_path("ada:call")).await;
    tab.wait_for("byPath('ada:calls').textContent !== 'No calls yet'").await;
    tab.wait_for(IDLE).await;
    tab.click(&by_path("ada:favourite")).await;
    tab.wait_for("byPath('ada:favourite').getAttribute('aria-pressed') === 'true'")
        .await;
    tab.wait_for(IDLE).await;
    assert_eq!(
        tab.eval::<String>(
            "[byPath('grace:calls').textContent, byPath('grace:favourite').getAttribute('aria-pressed')].join()"
        )
        .await,
        "left alone,false"
    );

    tab.click(&by_path("notes:note:edit")).await;
    tab.wait_for("byPath('notes:note:edit_form:text')?.value === 'Buy milk.\\nCall Grace about the compiler.'")
        .await;
    tab.wait_for(IDLE).await;
    tab.run("byPath('notes:note:edit_form:text').value = ''").await;
    tab.type_into(&by_path("notes:note:edit_form:text"), "Order <b>tea</b>.")
        .await;
    tab.click(&by_path("notes:note:edit_form:done")).await;
    tab.wait_for("byPath('notes:note:shown')?.textContent === 'Order <b>tea</b>.'")
        .await;
    assert!(
        tab.eval::<bool>("byPath('notes:note:edit_form') === null && byPath('notes:note:shown').children.length === 0")
            .await
    );
    assert!(browser.take_violations().is_empty());
}
