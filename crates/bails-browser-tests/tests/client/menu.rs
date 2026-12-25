//! The menu of Advanced Widgets (#113), rendered on the server (#229) with the module of `@antilia/rendered` (#400), in
//! a browser. On the notes example: the menu bar and the menu down the side come with the page, the notebook shown open
//! in place; a click opens a drop-down and its submenu, and an item's click sends its event by Ajax without loading the
//! page, which closes the drop-downs; the keys open a drop-down and choose an item; the menu the answer brings with
//! other items enabled or shown works on; a disabled item does nothing; and the look chosen in the menu paints the
//! page. On a page of its own: the keys of the menu bar and of a menu walked as a tree, the pointer, the drop-downs
//! placed inside the window as it scrolls, an update of the menu that keeps what the user opened, an item the server
//! refuses, which leaves the menu as the server rendered it, and one of a page whose state expired, which loads it
//! again. The page the module leaves keeps the states of the contract of `@antilia/rendered`.

use antilia_widgets::menu::{Design, Orientation};
use antilia_widgets::{Menu, MenuIcon, MenuItem, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, Texts, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::board::Forgetful;
use crate::markup_contract;

const BAR: Handle = Handle::new();
const COUNT: Handle = Handle::new();
const LAST: Handle = Handle::new();
const SIDE: Handle = Handle::new();

/// Waits until the menu whose element has the `id` is in the page: its bar is a menu bar.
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
        "byPath('page:last').textContent === {}",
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

    // The keys: down into the drop-down, at its first item, which Enter chooses. The answer brings the menu with
    // «Save» enabled, which starts again.
    tab.run("document.getElementById('menu-item-file').focus()").await;
    tab.press("ArrowDown").await;
    tab.wait_for(&format!(
        "{} && document.activeElement?.id === 'menu-item-new'",
        open("menu", "file")
    ))
    .await;
    tab.press("Enter").await;
    says(&tab, "A new note.").await;
    assert_eq!(tab.text(&by_path("page:title")).await, "Untitled");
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
    assert_eq!(tab.text(&by_path("page:title")).await, "A garden");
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

#[template("menu_page.html")]
struct MenusView;

#[derive(Default, Serialize, Deserialize)]
struct Menus {
    /// Whether «Purge» is hidden: the server no longer shows it, though the page still does.
    hidden: bool,
    /// How many times the menus were updated: «Paste» is enabled once they were.
    again: u32,
    /// The item chosen last.
    last: String,
}

struct MenusPage;

/// An item whose event says it was chosen.
fn said(key: &'static str) -> MenuItem<Menus> {
    MenuItem::event(key, move |menus: &mut Menus, cx| {
        menus.last = key.to_owned();
        cx.add(&LAST);
    })
}

impl Page for MenusPage {
    type Params = ();
    type State = Menus;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Menus> {
        Ok(Menus::default())
    }

    fn build(_menus: &Menus) -> Box<dyn Component<Menus>> {
        Box::new(MenusView {
            hide: Link::new(|menus: &mut Menus, cx| {
                menus.hidden = true;
                cx.keep_page();
            })
            .with_markup_id(),
            again: Link::new(|menus: &mut Menus, cx| {
                menus.again += 1;
                cx.add(&BAR);
                cx.add(&SIDE);
                cx.add(&COUNT);
            })
            .with_markup_id(),
            last: Label::new(|menus: &Menus| menus.last.clone()).handle(LAST),
            count: Label::new(|menus: &Menus| menus.again).handle(COUNT),
            bar: Menu::new()
                .open_on_hover()
                .item(MenuItem::submenu(
                    "file",
                    [
                        said("new"),
                        said("open"),
                        MenuItem::separator(),
                        MenuItem::submenu("export", [said("pdf"), said("html")]),
                        said("purge").visible_when(|menus: &Menus| !menus.hidden),
                        said("close"),
                    ],
                ))
                .item(MenuItem::submenu(
                    "edit",
                    [
                        said("cut"),
                        said("copy"),
                        said("paste").enabled_when(|menus: &Menus| menus.again > 0),
                    ],
                ))
                .item(said("about"))
                .handle(BAR),
            side: Menu::new()
                .orientation(Orientation::Vertical)
                .design(Design::Sidebar)
                .inline()
                .item(MenuItem::submenu(
                    "docs",
                    [
                        said("guide").current_when(|_: &Menus| true),
                        MenuItem::submenu("api", [said("types"), said("traits")]),
                    ],
                ))
                .item(said("news"))
                .handle(SIDE),
        })
    }
}

/// Serves the page of the menus, with a store that forgets when told.
async fn menus(store: &Forgetful) -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add(
            "en",
            "file = File\nnew = New\nopen = Open\nexport = Export\npdf = PDF\nhtml = HTML\npurge = Purge\n\
             close = Close\nedit = Edit\ncut = Cut\ncopy = Copy\npaste = Paste\nabout = About\ndocs = Docs\n\
             guide = Guide\napi = API\ntypes = Types\ntraits = Traits\nnews = News\n",
        )
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<MenusPage>("/menu")
        .widgets()
        .texts(texts)
        .store(store.clone())
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/menu")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    (server, browser, tab)
}

/// The `id` of the element with the focus.
async fn focused(tab: &Tab) -> String {
    tab.eval("document.activeElement?.id ?? ''").await
}

/// Presses `key` and waits until the focus is on the item `id`.
async fn press_to(tab: &Tab, key: &str, id: &str) {
    tab.press(key).await;
    tab.wait_for(&format!("document.activeElement?.id === '{id}'")).await;
}

/// The ids of the items of the menu `menu` that Tab reaches.
async fn tab_stops(tab: &Tab, menu: &str) -> Vec<String> {
    tab.eval(&format!(
        "[...document.querySelectorAll('#{menu} [role=menuitem]')]\
             .filter((item) => item.tabIndex >= 0).map((item) => item.id)"
    ))
    .await
}

/// The JavaScript expression of whether no submenu of the menu `menu` pops up.
fn closed(menu: &str) -> String {
    format!(
        "[...document.querySelectorAll('#{menu} [role=\"menu\"]')].every((submenu) => submenu.hidden) && \
         [...document.querySelectorAll('#{menu} [aria-expanded]')]\
             .every((item) => item.getAttribute('aria-expanded') === 'false')"
    )
}

/// The box of the element `id`, as the window places it: left, top, right and bottom.
async fn bounds(tab: &Tab, id: &str) -> [f64; 4] {
    tab.eval(&format!(
        "(() => {{ const box = document.getElementById('{id}').getBoundingClientRect(); \
         return [box.left, box.top, box.right, box.bottom]; }})()"
    ))
    .await
}

/// Whether the box `inner` is inside the window, of `width` and `height`.
fn inside(inner: [f64; 4], width: f64, height: f64) -> bool {
    inner[0] >= 0.0 && inner[1] >= 0.0 && inner[2] <= width && inner[3] <= height
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_keys_move_along_the_bar_and_through_its_drop_downs() {
    let (_server, browser, tab) = menus(&Forgetful::default()).await;

    // One item of the bar takes the focus with Tab: the first, as none is current.
    assert_eq!(tab_stops(&tab, "bar").await, ["bar-item-file"]);
    assert_eq!(tab_stops(&tab, "side").await, ["side-item-docs"]);
    tab.press("Tab").await;
    tab.press("Tab").await;
    tab.press("Tab").await;
    tab.wait_for("document.activeElement?.id === 'bar-item-file'").await;

    // Along the bar, round its ends, Home and End, and a letter to the next item starting with it.
    press_to(&tab, "ArrowRight", "bar-item-edit").await;
    assert_eq!(
        tab.eval::<Vec<String>>(
            "[...document.querySelectorAll('#bar > ul > li > [role=menuitem]')].map((item) => item.tabIndex + '')"
        )
        .await,
        ["-1", "0", "-1"],
        "the item the focus is on takes it with Tab"
    );
    press_to(&tab, "ArrowRight", "bar-item-about").await;
    press_to(&tab, "ArrowRight", "bar-item-file").await;
    press_to(&tab, "ArrowLeft", "bar-item-about").await;
    press_to(&tab, "Home", "bar-item-file").await;
    press_to(&tab, "End", "bar-item-about").await;
    press_to(&tab, "e", "bar-item-edit").await;
    press_to(&tab, "f", "bar-item-file").await;
    tab.wait_for(&closed("bar")).await;

    // Down into a drop-down at its first item, up round to its last, Home and End, and a letter.
    press_to(&tab, "ArrowDown", "bar-item-new").await;
    tab.wait_for(&open("bar", "file")).await;
    press_to(&tab, "ArrowUp", "bar-item-close").await;
    press_to(&tab, "ArrowDown", "bar-item-new").await;
    press_to(&tab, "End", "bar-item-close").await;
    press_to(&tab, "Home", "bar-item-new").await;
    press_to(&tab, "e", "bar-item-export").await;

    // Into a submenu beside its item, and out of it again; Escape closes the drop-down, back on its item.
    press_to(&tab, "ArrowRight", "bar-item-pdf").await;
    tab.wait_for(&open("bar", "export")).await;
    press_to(&tab, "ArrowLeft", "bar-item-export").await;
    tab.wait_for(&format!("!{}", open("bar", "export"))).await;
    press_to(&tab, "Escape", "bar-item-file").await;
    tab.wait_for(&closed("bar")).await;

    // Across from an item of a drop-down: the next item of the bar, its drop-down open at its first item, and back.
    press_to(&tab, "Enter", "bar-item-new").await;
    press_to(&tab, "ArrowRight", "bar-item-cut").await;
    tab.wait_for(&format!("{} && !{}", open("bar", "edit"), open("bar", "file")))
        .await;
    press_to(&tab, "ArrowLeft", "bar-item-new").await;
    tab.wait_for(&format!("{} && !{}", open("bar", "file"), open("bar", "edit")))
        .await;

    // Up on the bar opens a drop-down at its last item; a disabled item is passed over by no key.
    press_to(&tab, "Escape", "bar-item-file").await;
    press_to(&tab, "ArrowRight", "bar-item-edit").await;
    press_to(&tab, "ArrowUp", "bar-item-paste").await;
    assert_eq!(
        tab.eval::<String>("document.activeElement.getAttribute('aria-disabled')")
            .await,
        "true"
    );
    tab.press("Enter").await;
    assert!(
        tab.eval::<bool>(&open("bar", "edit")).await,
        "a disabled item does nothing"
    );

    // Space chooses an item, which sends its event and closes the drop-down, the focus back on its item of the bar.
    press_to(&tab, "ArrowUp", "bar-item-copy").await;
    tab.press(" ").await;
    tab.wait_for("document.getElementById('bails-last').textContent === 'copy'")
        .await;
    tab.wait_for(&closed("bar")).await;
    assert_eq!(focused(&tab).await, "bar-item-edit");

    // Enter on an item of the bar without a drop-down sends its event.
    press_to(&tab, "ArrowRight", "bar-item-about").await;
    tab.press("Enter").await;
    tab.wait_for("document.getElementById('bails-last').textContent === 'about'")
        .await;

    // Tab leaves the menu, and closes its drop-downs.
    press_to(&tab, "Home", "bar-item-file").await;
    press_to(&tab, "ArrowDown", "bar-item-new").await;
    tab.press("Tab").await;
    tab.wait_for(&format!(
        "{} && !document.getElementById('bar').contains(document.activeElement)",
        closed("bar")
    ))
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_pointer_opens_the_drop_downs_which_stay_in_the_window() {
    let (_server, browser, tab) = menus(&Forgetful::default()).await;
    let width: f64 = tab.eval("document.documentElement.clientWidth").await;
    let height: f64 = tab.eval("window.innerHeight").await;

    // A click opens a drop-down below its item, its start under the item's, and leaves the focus where it was.
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&open("bar", "file")).await;
    let item = bounds(&tab, "bar-item-file").await;
    let file = bounds(&tab, "bar-submenu-file").await;
    assert!(
        (file[0] - item[0]).abs() < 1.0 && (file[1] - item[3]).abs() < 1.0,
        "{file:?} below {item:?}"
    );
    assert!(inside(file, width, height), "{file:?}");

    // A submenu opens beside its item, as the pointer rests on it.
    tab.hover(&by_id("bar-item-export")).await;
    tab.wait_for(&open("bar", "export")).await;
    let item = bounds(&tab, "bar-item-export").await;
    let export = bounds(&tab, "bar-submenu-export").await;
    assert!((export[0] - item[2]).abs() < 1.0, "{export:?} beside {item:?}");

    // Another click on the item closes its drop-down; a click outside the menu closes it too.
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&closed("bar")).await;
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&open("bar", "file")).await;
    tab.click("#heading").await;
    tab.wait_for(&closed("bar")).await;

    // This bar opens its drop-downs as the pointer rests on their items, and closes them once it went away.
    tab.hover(&by_id("bar-item-edit")).await;
    tab.wait_for(&open("bar", "edit")).await;
    tab.hover(&by_id("bar-item-file")).await;
    tab.wait_for(&format!("{} && !{}", open("bar", "file"), open("bar", "edit")))
        .await;
    tab.hover("#heading").await;
    tab.wait_for(&closed("bar")).await;

    // At the end of the window: the drop-down's end under its item's end, and the submenu before its item.
    tab.run(
        "const bar = document.getElementById('bar'); bar.style.width = 'max-content'; \
         bar.style.marginInlineStart = (document.documentElement.clientWidth - \
             document.getElementById('bar-item-file').getBoundingClientRect().width - 20) + 'px';",
    )
    .await;
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&open("bar", "file")).await;
    let item = bounds(&tab, "bar-item-file").await;
    let file = bounds(&tab, "bar-submenu-file").await;
    assert!(inside(file, width, height), "{file:?}");
    assert!((file[2] - item[2]).abs() < 1.0, "{file:?} ends under {item:?}");
    tab.hover(&by_id("bar-item-export")).await;
    tab.wait_for(&open("bar", "export")).await;
    let item = bounds(&tab, "bar-item-export").await;
    let export = bounds(&tab, "bar-submenu-export").await;
    assert!(inside(export, width, height), "{export:?}");
    assert!((export[2] - item[0]).abs() < 1.0, "{export:?} before {item:?}");

    // The page scrolls: the drop-down stays by its item.
    tab.run("document.body.style.minHeight = '3000px'; window.scrollBy(0, 40);")
        .await;
    tab.wait_for(
        "Math.abs(document.getElementById('bar-submenu-file').getBoundingClientRect().top - \
         document.getElementById('bar-item-file').getBoundingClientRect().bottom) < 1",
    )
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_submenus_show_under_their_items_and_send_their_events() {
    let (server, browser, scripted) = menus(&Forgetful::default()).await;
    assert_eq!(
        bounds(&scripted, "bar-submenu-file").await,
        [0.0; 4],
        "with scripts it is closed"
    );
    let tab = browser.open_without_scripts(&server.url("/menu")).await;

    // Each submenu is in the flow: under its item, and what follows it under it.
    for (above, below) in [
        ("bar-item-file", "bar-submenu-file"),
        ("bar-item-export", "bar-submenu-export"),
        ("bar-submenu-export", "bar-item-purge"),
        ("bar-item-edit", "bar-submenu-edit"),
        ("bar-submenu-file", "side"),
        ("side-item-docs", "side-submenu-docs"),
        ("side-item-api", "side-submenu-api"),
        ("side-submenu-api", "side-item-news"),
    ] {
        let (upper, lower) = (bounds(&tab, above).await, bounds(&tab, below).await);
        assert!(lower[3] - lower[1] > 10.0, "`{below}` shows: {lower:?}");
        assert!(
            lower[1] >= upper[3],
            "`{below}` is under `{above}`: {lower:?}, {upper:?}"
        );
    }
    let (file, edit) = (bounds(&tab, "bar-item-file").await, bounds(&tab, "bar-item-edit").await);
    assert!((file[1] - edit[1]).abs() < 1.0, "the bar's items stay in line");

    // Tab goes through every item that can be followed, those of the submenus too (#1094).
    tab.run("document.getElementById('bar-item-file').focus()").await;
    for item in [
        "bar-item-new",
        "bar-item-open",
        "bar-item-pdf",
        "bar-item-html",
        "bar-item-purge",
        "bar-item-close",
        "bar-item-cut",
        "bar-item-copy",
        "bar-item-about",
        "side-item-docs",
        "side-item-guide",
        "side-item-types",
        "side-item-traits",
        "side-item-news",
    ] {
        press_to(&tab, "Tab", item).await;
    }

    // An item of a submenu in a submenu is followed as a link.
    tab.run("document.getElementById('bar-item-pdf').focus()").await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent === 'pdf'",
        by_path("last")
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_menu_that_opens_its_submenus_in_place_is_walked_as_a_tree() {
    let (_server, browser, tab) = menus(&Forgetful::default()).await;

    // The submenu holding the current item is open, and its item takes the focus with Tab.
    tab.wait_for(&open("side", "docs")).await;
    assert!(!tab.eval::<bool>(&open("side", "api")).await);
    tab.run("document.querySelector('#side [tabindex=\"0\"]').focus()")
        .await;
    assert_eq!(focused(&tab).await, "side-item-docs");

    // Down through the items shown, across into a submenu and out, and up to the top.
    press_to(&tab, "ArrowDown", "side-item-guide").await;
    press_to(&tab, "ArrowDown", "side-item-api").await;
    tab.press("ArrowRight").await;
    tab.wait_for(&open("side", "api")).await;
    assert_eq!(
        focused(&tab).await,
        "side-item-api",
        "the focus stays on the item it opened"
    );
    press_to(&tab, "ArrowRight", "side-item-types").await;
    press_to(&tab, "ArrowDown", "side-item-traits").await;
    press_to(&tab, "ArrowDown", "side-item-news").await;
    press_to(&tab, "ArrowDown", "side-item-news").await;
    press_to(&tab, "ArrowLeft", "side-item-news").await;
    press_to(&tab, "Home", "side-item-docs").await;
    press_to(&tab, "End", "side-item-news").await;
    press_to(&tab, "ArrowUp", "side-item-traits").await;
    press_to(&tab, "ArrowLeft", "side-item-api").await;
    tab.press("ArrowLeft").await;
    tab.wait_for(&format!("!{}", open("side", "api"))).await;
    press_to(&tab, "ArrowLeft", "side-item-docs").await;
    tab.press("ArrowLeft").await;
    tab.wait_for(&format!("!{}", open("side", "docs"))).await;
    press_to(&tab, "n", "side-item-news").await;

    // A click opens a submenu in place, another closes it; choosing an item leaves the submenus as they are.
    tab.click(&by_id("side-item-docs")).await;
    tab.wait_for(&open("side", "docs")).await;
    tab.click(&by_id("side-item-api")).await;
    tab.wait_for(&open("side", "api")).await;
    tab.click(&by_id("side-item-types")).await;
    tab.wait_for("document.getElementById('bails-last').textContent === 'types'")
        .await;
    assert!(tab.eval::<bool>(&open("side", "api")).await);

    // An update writes the menu as the server renders it: the submenus the user opened stay open, those the user
    // closed closed, and the item that took the focus with Tab takes it still.
    tab.click(&by_id("bails-again")).await;
    tab.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;
    assert!(
        tab.eval::<bool>(&format!("{} && {}", open("side", "docs"), open("side", "api")))
            .await,
        "the submenus the user opened"
    );
    assert_eq!(
        tab.eval::<String>("document.querySelector('#side [tabindex=\"0\"]').id")
            .await,
        "side-item-docs"
    );
    assert_eq!(tab_stops(&tab, "side").await, ["side-item-docs"]);
    assert_eq!(tab_stops(&tab, "bar").await, ["bar-item-file"]);
    tab.click(&by_id("side-item-docs")).await;
    tab.wait_for(&format!("!{} && !{}", open("side", "docs"), open("side", "api")))
        .await;
    tab.click(&by_id("bails-again")).await;
    tab.wait_for("document.getElementById('bails-count').textContent === '2'")
        .await;
    assert!(
        !tab.eval::<bool>(&open("side", "docs")).await,
        "the submenu the user closed, which the server writes open as it holds the current item"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_update_of_the_menu_keeps_what_the_user_opened() {
    let (_server, browser, tab) = menus(&Forgetful::default()).await;

    // A drop-down and its submenu open, the focus in it: the server updates the menu, with «Paste» enabled now.
    tab.click(&by_id("bar-item-file")).await;
    tab.hover(&by_id("bar-item-export")).await;
    tab.wait_for(&open("bar", "export")).await;
    tab.run("document.getElementById('bar-item-html').focus()").await;
    tab.run("document.getElementById('bails-again').click()").await;
    tab.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;
    assert_eq!(
        tab.eval::<Option<String>>("document.getElementById('bar-item-paste').getAttribute('aria-disabled')")
            .await,
        None,
        "the update brought what the server changed"
    );

    // They are open still, in their places, the focus where it was, and the bar's item that takes Tab is theirs.
    assert!(
        tab.eval::<bool>(&format!("{} && {}", open("bar", "file"), open("bar", "export")))
            .await
    );
    let item = bounds(&tab, "bar-item-export").await;
    let export = bounds(&tab, "bar-submenu-export").await;
    assert!((export[0] - item[2]).abs() < 1.0, "{export:?} beside {item:?}");
    assert_eq!(focused(&tab).await, "bar-item-html");
    assert_eq!(
        tab.eval::<String>("document.querySelector('#bar [tabindex=\"0\"]').id")
            .await,
        "bar-item-file"
    );
    tab.press("Escape").await;
    tab.wait_for(&format!("{} && !{}", open("bar", "file"), open("bar", "export")))
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_item_the_server_refuses_leaves_the_menu_as_it_rendered_it() {
    let (server, browser, tab) = menus(&Forgetful::default()).await;
    tab.run("window.marker = 'kept'").await;

    // The server hides «Purge», which the page still shows: choosing it is refused, as the event of any hidden
    // component is, and nothing changes but the drop-down closing, as choosing any item does.
    tab.click(&by_id("bails-hide")).await;
    server.wait_for_answers(1).await;
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&open("bar", "file")).await;
    tab.click(&by_id("bar-item-purge")).await;
    let ajax = server.wait_for_answers(2).await;
    assert_eq!(ajax[1].status, Some(StatusCode::FORBIDDEN));
    tab.wait_for(&closed("bar")).await;
    assert_eq!(tab.text(&by_id("bails-last")).await, "");
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");
    assert!(
        tab.has(&by_id("bar-item-purge")).await,
        "the menu is as the server rendered it"
    );

    // The menu works on.
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&open("bar", "file")).await;
    tab.click(&by_id("bar-item-new")).await;
    tab.wait_for("document.getElementById('bails-last').textContent === 'new'")
        .await;

    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_item_of_a_page_whose_state_expired_loads_it_again() {
    let store = Forgetful::default();
    let (server, browser, tab) = menus(&store).await;
    tab.run("window.marker = 'kept'").await;

    store.forget();
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&open("bar", "file")).await;
    tab.click(&by_id("bar-item-new")).await;

    // The answer loads the page's address again: a fresh page, with its menu as the server renders it.
    tab.wait_for("window.marker === undefined && window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let ajax = server.ajax();
    assert_eq!(
        ajax.last().and_then(|last| last.answer.clone()),
        Some(serde_json::json!({ "v": 1, "reload": true }))
    );
    started(&tab, "bar").await;
    tab.wait_for(&closed("bar")).await;
    assert_eq!(tab.text(&by_id("bails-last")).await, "");
    tab.click(&by_id("bar-item-file")).await;
    tab.wait_for(&open("bar", "file")).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn right_to_left_the_arrows_and_the_drop_downs_turn_round() {
    let (_server, browser, tab) = menus(&Forgetful::default()).await;
    tab.run("document.documentElement.dir = 'rtl'").await;

    // Along the bar, the arrow to the left goes to the next item.
    tab.run("document.getElementById('bar-item-file').focus()").await;
    press_to(&tab, "ArrowLeft", "bar-item-edit").await;
    press_to(&tab, "ArrowRight", "bar-item-file").await;

    // The drop-down's end is under its item's, and its submenu opens on its left, the arrow to the left going into it.
    press_to(&tab, "ArrowDown", "bar-item-new").await;
    let item = bounds(&tab, "bar-item-file").await;
    let file = bounds(&tab, "bar-submenu-file").await;
    assert!((file[2] - item[2]).abs() < 1.0, "{file:?} ends under {item:?}");
    press_to(&tab, "e", "bar-item-export").await;
    press_to(&tab, "ArrowLeft", "bar-item-pdf").await;
    let item = bounds(&tab, "bar-item-export").await;
    let export = bounds(&tab, "bar-submenu-export").await;
    assert!((export[2] - item[0]).abs() < 1.0, "{export:?} on the left of {item:?}");
    press_to(&tab, "ArrowRight", "bar-item-export").await;
    tab.wait_for(&format!("!{}", open("bar", "export"))).await;
    browser.close().await;
}

// The contract of `@antilia/rendered`: the menus of the crate's own test, whose markup is that of its fixtures.

#[template("menu_contract.html")]
struct ContractView;

#[derive(Default, Serialize, Deserialize)]
struct Contract;

struct ContractPage;

/// An item whose event does nothing.
fn idle(key: &'static str) -> MenuItem<Contract> {
    MenuItem::event(key, |_: &mut Contract, _| {})
}

impl Page for ContractPage {
    type Params = ();
    type State = Contract;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Contract> {
        Ok(Contract)
    }

    fn build(_contract: &Contract) -> Box<dyn Component<Contract>> {
        Box::new(ContractView {
            menu: Menu::new()
                .item(MenuItem::link("home", "/notes").icon(MenuIcon::class("icon-home")))
                .item(MenuItem::submenu(
                    "file",
                    [
                        idle("new"),
                        idle("save"),
                        MenuItem::separator(),
                        MenuItem::submenu("export", [idle("pdf"), idle("html")]),
                        MenuItem::separator(),
                    ],
                ))
                .item(idle("promote"))
                .item(
                    MenuItem::link("help", "https://example.com/help").icon(MenuIcon::svg_trusted(
                        r#"<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="7"/></svg>"#,
                    )),
                ),
            sections: Menu::new()
                .orientation(Orientation::Vertical)
                .design(Design::Pills)
                .inline()
                .open_on_hover()
                .item(MenuItem::submenu(
                    "guide",
                    [
                        MenuItem::submenu(
                            "basics",
                            [
                                MenuItem::link("intro", "/guide/intro").current_when(|_: &Contract| true),
                                MenuItem::link("setup", "/guide/setup"),
                            ],
                        ),
                        MenuItem::separator(),
                        MenuItem::link("faq", "/guide/faq"),
                    ],
                ))
                .item(MenuItem::link("about", "/about")),
        })
    }
}

/// The application of the notes' menus.
fn contract_app() -> Router {
    let texts = Texts::builder()
        .add(
            "en",
            "home = Home\nfile = File\nnew = New\nsave = Save\nexport = Export\npdf = PDF\nhtml = HTML\n\
             promote = Administer\nhelp = Help\nguide = Guide\nbasics = Basics\nintro = Introduction\n\
             setup = Setup\nfaq = Questions\nabout = About\n",
        )
        .add_template("menu_contract", "en", "menu-antilia-menu-label = Notes\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    Router::new().bails(
        App::builder()
            .mount::<ContractPage>("/notes")
            .widgets()
            .texts(texts)
            .mode(Mode::Development)
            .build(),
    )
}

/// The JavaScript expression of the page as the contract checks it: its markup, without the style attributes the module
/// sets through the CSSOM, which a strict Content Security Policy lets it set.
const MARKUP: &str = "(() => { const copy = document.documentElement.cloneNode(true); \
                      copy.querySelectorAll('[style]').forEach((element) => element.removeAttribute('style')); \
                      return copy.outerHTML; })()";

/// What in the page `html` breaks the contract's `state`, whose fixture `fixture` the menu `selector` finds should be.
fn broken(html: &str, state: &str, fixture: &str, selector: &str) -> Vec<String> {
    markup_contract::check(&markup_contract::contract("menu"), state, fixture, html, selector)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_the_module_leaves_keeps_the_states_of_the_contract_of_advanced_widgets() {
    let server = Server::start(contract_app()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/notes")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    started(&tab, "bails-menu").await;

    // Open: a click opens a drop-down of the bar, whose item takes the bar's Tab.
    tab.click(&by_id("bails-menu-item-file")).await;
    tab.wait_for(&open("bails-menu", "file")).await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "open", "open.html", "#bails-menu"),
        Vec::<String>::new(),
        "{html}"
    );

    // Nested: the pointer opens the submenu of an item of the drop-down.
    tab.hover(&by_id("bails-menu-item-export")).await;
    tab.wait_for(&open("bails-menu", "export")).await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "open", "nested.html", "#bails-menu"),
        Vec::<String>::new(),
        "{html}"
    );

    // Inline, closed: a click closes a submenu that opens in place, which held the current item.
    tab.press("Escape").await;
    tab.press("Escape").await;
    tab.click(&by_id("bails-sections-item-basics")).await;
    tab.wait_for("document.getElementById('bails-sections-submenu-basics').hidden")
        .await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "inline-closed", "inline-closed.html", "#bails-sections"),
        Vec::<String>::new(),
        "{html}"
    );
    browser.close().await;
}
