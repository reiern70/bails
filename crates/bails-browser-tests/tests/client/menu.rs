//! The menu of Advanced Widgets (#113) in a browser, on the notes example: the menu bar and the menu down the side
//! start with the page, the notebook shown open in place; a click opens a drop-down and its submenu, and an item's
//! click sends its event by Ajax without loading the page, which closes the drop-downs; the keys open a drop-down and
//! choose an item; the menu the answer brings with other items enabled or shown starts again; a disabled item does
//! nothing; and the look chosen in the menu paints the page.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};

/// Waits until the menu whose element has the `id` is started: its bar is a menu bar.
async fn started(tab: &Tab, id: &str) {
    tab.wait_for(&format!(
        "document.querySelector('#{id} > .antilia-menu-list')?.getAttribute('role') === 'menubar'"
    ))
    .await;
}

/// The JavaScript expression of whether the submenu of item `key` of the menu `menu` is open.
fn open(menu: &str, key: &str) -> String {
    format!("document.getElementById('{menu}-submenu-{key}')?.hidden === false")
}

/// Waits until the note's last command says `last`.
async fn says(tab: &Tab, last: &str) {
    tab.wait_for(&format!(
        "document.getElementById('bails-page:last').textContent === {}",
        serde_json::to_string(last).unwrap()
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_menu_opens_its_drop_downs_and_sends_its_items_events_by_ajax() {
    let server = Server::start(Router::new().bails(notes::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;

    // Both menus start with the page; the notebooks, which hold the one shown, open in place.
    started(&tab, "menu").await;
    started(&tab, "notebooks").await;
    assert_eq!(
        tab.eval::<String>("document.querySelector('#menu > .antilia-menu-list').getAttribute('aria-label')")
            .await,
        "Notes"
    );
    tab.wait_for(&open("notebooks", "notebooks")).await;
    assert!(!tab.eval::<bool>(&open("menu", "file")).await);
    tab.run("window.marker = 'kept'").await;

    // A click opens the drop-down, another its submenu, and the item's click sends its event by Ajax.
    tab.click(&by_id("menu-item-file")).await;
    tab.wait_for(&open("menu", "file")).await;
    tab.click(&by_id("menu-item-export")).await;
    tab.wait_for(&open("menu", "export")).await;
    tab.click(&by_id("menu-item-pdf")).await;
    says(&tab, "«Groceries» exported as PDF.").await;
    assert!(!tab.eval::<bool>(&open("menu", "file")).await, "the drop-downs close");
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");

    // The keys: down into the drop-down, at its first item, which Enter chooses. The answer brings the menu with «Save»
    // enabled, which starts again.
    tab.run("document.getElementById('menu-item-file').focus()").await;
    tab.press("ArrowDown").await;
    tab.wait_for(&format!(
        "{} && document.activeElement?.id === 'menu-item-new'",
        open("menu", "file")
    ))
    .await;
    tab.press("Enter").await;
    says(&tab, "A new note.").await;
    assert_eq!(tab.text(&by_id("bails-page:title")).await, "Untitled");
    tab.wait_for("!document.getElementById('menu-item-save').hasAttribute('aria-disabled')")
        .await;
    started(&tab, "menu").await;
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");

    // «Save» saves, and the menu it brings has it disabled: a click on it then does nothing.
    tab.click(&by_id("menu-item-file")).await;
    tab.wait_for(&open("menu", "file")).await;
    tab.click(&by_id("menu-item-save")).await;
    says(&tab, "Saved.").await;
    tab.wait_for("document.getElementById('menu-item-save').getAttribute('aria-disabled') === 'true'")
        .await;
    started(&tab, "menu").await;
    tab.click(&by_id("menu-item-file")).await;
    tab.wait_for(&open("menu", "file")).await;
    tab.click(&by_id("menu-item-save")).await;
    assert!(
        tab.eval::<bool>(&open("menu", "file")).await,
        "a disabled item leaves the drop-down open"
    );
    tab.press("Escape").await;
    tab.wait_for(&format!("!{}", open("menu", "file"))).await;

    // Signed in, the administration's drop-down takes the place of the item that signs in.
    tab.click(&by_id("menu-item-sign-in")).await;
    says(&tab, "Signed in as an administrator.").await;
    tab.wait_for(
        "document.getElementById('menu-item-admin') !== null && !document.getElementById('menu-item-sign-in')",
    )
    .await;
    started(&tab, "menu").await;
    tab.click(&by_id("menu-item-admin")).await;
    tab.wait_for(&open("menu", "admin")).await;
    tab.click(&by_id("menu-item-audit")).await;
    says(&tab, "The audit log has no entries.").await;

    // A notebook chosen down the side shows its note, and is the current one.
    tab.click(&by_id("notebooks-item-ideas")).await;
    says(&tab, "Another notebook.").await;
    assert_eq!(tab.text(&by_id("bails-page:title")).await, "A garden");
    tab.wait_for("document.getElementById('notebooks-item-ideas').getAttribute('aria-current') === 'page'")
        .await;
    started(&tab, "notebooks").await;
    tab.wait_for(&open("notebooks", "notebooks")).await;

    // The look chosen in the menu paints the page, and the menus go on in it.
    tab.click(&by_id("menu-item-view")).await;
    tab.wait_for(&open("menu", "view")).await;
    tab.click(&by_id("menu-item-dark")).await;
    tab.wait_for("document.body.classList.contains('antilia-theme-dark')")
        .await;
    started(&tab, "menu").await;
    started(&tab, "notebooks").await;
    tab.wait_for("document.getElementById('menu-item-dark').getAttribute('aria-current') === 'page'")
        .await;
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");
    browser.close().await;
}
