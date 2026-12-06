//! The dialog and the notifications of Advanced Widgets (#63) in a browser, on the contacts example: a dialog opened
//! by Ajax, its form refused in it without loading the page and saved, a notification on the page; Escape closes it at
//! once and the server follows; a second dialog over the first, each closed by itself; and a dialog open when the page
//! loads again.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};

/// The JavaScript expression of the number of dialogs shown: their overlays in the page, not hidden.
const SHOWN: &str =
    "[...document.querySelectorAll('.modal-dialog-overlay')].filter((overlay) => !overlay.hidden).length";

/// The JavaScript expression of the texts of the notifications shown, the newest first.
const NOTIFIED: &str = "[...document.querySelectorAll('.antilia-notification-body')].map((body) => body.textContent)";

/// Opens the contacts, once the client and the widgets started.
async fn contacts(browser: &Browser, server: &Server) -> Tab {
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined && document.querySelector('.antilia-notifications') !== null")
        .await;
    tab
}

/// Waits until the notifications show `text`.
async fn notified(tab: &Tab, text: &str) {
    tab.wait_for(&format!("({NOTIFIED}).includes({text:?})")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_dialog_opened_by_ajax_shows_its_form_refused_in_it_and_once_saved_a_notification_on_the_page() {
    let server = Server::start(Router::new().bails(contacts::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = contacts(&browser, &server).await;
    tab.run("window.marker = 'kept'").await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 0);

    // Opened, it is named by its title, its close button has a title, and it has the focus.
    tab.click(&by_id("bails-page:add")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    tab.wait_for("document.activeElement?.id === 'contact-name'").await;
    let title = tab
        .eval::<String>(
            "document.getElementById(document.querySelector('.modal-dialog').getAttribute('aria-labelledby'))\
             .textContent",
        )
        .await;
    assert_eq!(title, "New contact");
    assert_eq!(
        tab.eval::<String>("document.querySelector('.modal-dialog-close').title")
            .await,
        "Close"
    );

    // Refused, the form shows its errors in the dialog, which stays open, and the page is not loaded again.
    tab.type_into("#contact-email", "grace").await;
    tab.click(&by_id("bails-page:edit:form:save")).await;
    tab.wait_for("document.getElementById('contact-name').getAttribute('aria-invalid') === 'true'")
        .await;
    let errors = tab.text(&by_id("bails-page:edit:form:messages")).await;
    assert!(errors.contains("Please write a name."), "{errors}");
    assert!(errors.contains("That is not an email address."), "{errors}");
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1);
    assert_eq!(
        tab.value("#contact-email").await,
        "grace",
        "what the user typed is still there"
    );
    let focus = tab.eval::<String>("document.activeElement?.id ?? ''").await;
    assert!(
        tab.eval::<bool>("document.getElementById('bails-page:edit').contains(document.activeElement)")
            .await,
        "the focus stays in the dialog, not on {focus:?}"
    );

    // Saved, the dialog goes, the list has the contact, and a notification says so.
    tab.type_into("#contact-name", "Grace Hopper").await;
    tab.run("document.getElementById('contact-email').value = 'grace@example.com'")
        .await;
    tab.click(&by_id("bails-page:edit:form:save")).await;
    notified(&tab, "Grace Hopper was added.").await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    assert_eq!(tab.text(&by_id("bails-page:people:rows:1:name")).await, "Grace Hopper");
    assert_eq!(
        tab.eval::<String>("document.querySelector('.antilia-notification-title').textContent")
            .await,
        "Success"
    );
    assert_eq!(tab.eval::<String>("window.marker").await, "kept", "all by Ajax");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn escape_closes_the_dialog_on_top_at_once_and_the_server_follows() {
    let server = Server::start(Router::new().bails(contacts::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = contacts(&browser, &server).await;

    // A name the book has opens a second dialog over the first.
    tab.click(&by_id("bails-page:add")).await;
    tab.wait_for("document.activeElement?.id === 'contact-name'").await;
    tab.type_text("Ada Lovelace").await;
    tab.click(&by_id("bails-page:edit:form:save")).await;
    tab.wait_for(&format!("{SHOWN} === 2")).await;
    tab.wait_for("document.getElementById('bails-page:edit:twice').contains(document.activeElement)")
        .await;

    // Escape closes the one on top alone, at once; the server's answer writes it closed.
    server.hold();
    tab.press("Escape").await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1, "gone before the server answers");
    server.release(1);
    tab.wait_for("document.querySelector('#bails-page\\\\:edit\\\\:twice > .modal-dialog-overlay') === null")
        .await;
    server.open();
    tab.wait_for("document.getElementById('bails-page:edit').contains(document.activeElement)")
        .await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1, "the first stays open");

    // Escape again closes the first, whose handler sends a notification.
    tab.press("Escape").await;
    notified(&tab, "Nobody was added.").await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 0);
    tab.wait_for("document.activeElement?.id === 'bails-page:add'").await;

    // Loaded again, the page shows both closed: the server's state followed.
    tab.run("location.reload()").await;
    let tab = contacts(&browser, &server).await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 0);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_dialog_open_shows_again_when_the_page_loads_and_a_contact_removed_is_notified() {
    let server = Server::start(Router::new().bails(contacts::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = contacts(&browser, &server).await;

    tab.click(&by_id("bails-page:people:rows:0:remove")).await;
    notified(&tab, "Ada Lovelace was removed.").await;
    tab.wait_for("document.getElementById('bails-page:people:empty')?.textContent === 'No contacts yet.'")
        .await;

    tab.click(&by_id("bails-page:add")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    tab.run("location.reload()").await;
    tab.wait_for("window.marker === undefined && document.readyState === 'complete'")
        .await;
    tab.wait_for("document.querySelector('.modal-dialog')?.hasAttribute('aria-labelledby') === true")
        .await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1, "the page's state has it open");
    assert_eq!(
        tab.eval::<Vec<String>>(NOTIFIED).await,
        Vec::<String>::new(),
        "the notification was shown once"
    );
    tab.press("Escape").await;
    notified(&tab, "Nobody was added.").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_contact_s_email_and_its_caption_come_and_go_together_by_ajax() {
    let server = Server::start(Router::new().bails(contacts::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = contacts(&browser, &server).await;
    tab.run("window.marker = 'kept'").await;
    // An id with `:` and `~`, which the client finds as it is (#158).
    const ENCLOSURE: &str = "document.getElementById('bails-page:chosen~enclosure')";
    assert_eq!(tab.eval::<String>(&format!("{ENCLOSURE}.localName")).await, "template");

    tab.click(&by_id("bails-page:people:rows:0:show")).await;
    tab.wait_for(&format!("{ENCLOSURE}.localName === 'p'")).await;
    let shown = tab.text(&by_id("bails-page:chosen~enclosure")).await;
    assert!(shown.starts_with("The email of Ada Lovelace:"), "{shown}");
    assert!(shown.contains("ada@example.com"), "{shown}");

    tab.click(&by_id("bails-page:hide")).await;
    tab.wait_for(&format!("{ENCLOSURE}.localName === 'template'")).await;
    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    browser.close().await;
}
