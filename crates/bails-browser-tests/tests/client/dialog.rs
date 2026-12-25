//! The dialog and the notifications of Advanced Widgets (#63), the dialog rendered on the server (#229) with the module
//! of `@antilia/rendered` (#400), in a browser. On the contacts example: a dialog opened by Ajax, its form refused in
//! it without loading the page and saved, a notification on the page; Escape closes it at once and the server follows;
//! a second dialog over the first, each closed by itself; a dialog open when the page loads again; and its cross, a link
//! the module takes, which closes it without JavaScript too (#327). On a page of its
//! own: the focus a dialog takes, keeps and gives back as it closes, by the user or by the server; Escape after a
//! menu's in it, on the dialog on top; the backdrop; a close the server refuses, or the dialog's check (#328), which shows
//! the dialog again; one of a
//! page whose state expired, which loads it again; and the header that moves the dialog inside the window and folds it,
//! which an update keeps, its width and one the module refuses. The page the module leaves keeps the states of the
//! contract of `@antilia/rendered`.

use antilia_widgets::{Dialog, DialogSize, DialogState, Menu, MenuItem, WidgetTextsExt, WidgetsExt};
use axum::Router;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use bails::{
    App, Component, ComponentExt, ExpiredPages, Handle, Label, Link, Mode, Page, PageContext, Result, Texts, lens,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use chromiumoxide::layout::Point;
use http::{HeaderValue, StatusCode};
use serde::{Deserialize, Serialize};

use crate::board::Forgetful;
use crate::markup_contract;
use crate::no_client::{next_version, take_refused_scripts};

const FIRST: Handle = Handle::new();
const SAID: Handle = Handle::new();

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
    tab.click(&by_path("page:add")).await;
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
    tab.click(&by_path("page:edit:form:save")).await;
    tab.wait_for("document.getElementById('contact-name').getAttribute('aria-invalid') === 'true'")
        .await;
    let errors = tab.text(&by_path("page:edit:form:messages")).await;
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
        tab.eval::<bool>("byPath('page:edit').contains(document.activeElement)")
            .await,
        "the focus stays in the dialog, not on {focus:?}"
    );

    // Saved, the dialog goes, the list has the contact, and a notification says so.
    tab.type_into("#contact-name", "Grace Hopper").await;
    tab.run("document.getElementById('contact-email').value = 'grace@example.com'")
        .await;
    tab.click(&by_path("page:edit:form:save")).await;
    notified(&tab, "Grace Hopper was added.").await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    assert_eq!(tab.text(&by_path("page:people:rows:1:name")).await, "Grace Hopper");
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
    tab.click(&by_path("page:add")).await;
    tab.wait_for("document.activeElement?.id === 'contact-name'").await;
    tab.type_text("Ada Lovelace").await;
    tab.click(&by_path("page:edit:form:save")).await;
    tab.wait_for(&format!("{SHOWN} === 2")).await;
    tab.wait_for("byPath('page:edit:twice').contains(document.activeElement)")
        .await;

    // Escape closes the one on top alone, at once; the server's answer writes it closed.
    server.hold();
    tab.press("Escape").await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1, "gone before the server answers");
    server.release(1);
    tab.wait_for("document.querySelector('#bails-page\\\\:edit\\\\:twice > .modal-dialog-overlay') === null")
        .await;
    server.open();
    tab.wait_for("byPath('page:edit').contains(document.activeElement)")
        .await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 1, "the first stays open");

    // Escape again closes the first, whose handler sends a notification.
    tab.press("Escape").await;
    notified(&tab, "Nobody was added.").await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 0);
    tab.wait_for("document.activeElement === byPath('page:add')").await;

    // Loaded again, the page shows both closed: the server's state followed.
    tab.reload().await;
    let tab = contacts(&browser, &server).await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 0);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_cross_closes_the_dialog_at_once_by_ajax_and_without_javascript_as_a_link() {
    let server = Server::start(Router::new().bails(contacts::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = contacts(&browser, &server).await;
    tab.run("window.marker = 'kept'").await;
    tab.click(&by_path("page:add")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert_eq!(
        tab.eval::<String>("byPath('page:edit:close').getAttribute('aria-label')")
            .await,
        "Close"
    );
    tab.click(&by_path("page:edit:close")).await;
    notified(&tab, "Nobody was added.").await;
    assert_eq!(tab.eval::<usize>(SHOWN).await, 0);
    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the module took the link's click"
    );
    browser.close().await;

    // A policy that lets no script run, as a browser without JavaScript: the browser follows the cross.
    let router = Router::new().bails(contacts::app(Mode::Development)).layer(from_fn(
        |request: Request, next: Next| async move {
            let mut response: Response = next.run(request).await;
            response
                .headers_mut()
                .insert("content-security-policy", HeaderValue::from_static("script-src 'none'"));
            response
        },
    ));
    let server = Server::start(router).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    assert!(tab.eval::<bool>("window.Bails === undefined").await);
    let first = tab.eval::<String>("location.href").await;
    tab.click(&by_path("page:add")).await;
    let shown = next_version(&tab, &first).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    assert!(
        tab.eval::<bool>("document.querySelector('.modal-dialog').checkVisibility()")
            .await,
        "the dialog shows without the module that raises it to the top layer"
    );
    tab.click(&by_path("page:edit:close")).await;
    next_version(&tab, &shown).await;
    tab.wait_for(&format!("{SHOWN} === 0")).await;
    assert!(server.ajax().is_empty());
    take_refused_scripts(&browser);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_dialog_open_shows_again_when_the_page_loads_and_a_contact_removed_is_notified() {
    let server = Server::start(Router::new().bails(contacts::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = contacts(&browser, &server).await;

    tab.click(&by_path("page:people:rows:0:remove")).await;
    notified(&tab, "Ada Lovelace was removed.").await;
    tab.wait_for("byPath('page:people:empty')?.textContent === 'No contacts yet.'")
        .await;

    tab.click(&by_path("page:add")).await;
    tab.wait_for(&format!("{SHOWN} === 1")).await;
    tab.reload().await;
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

    tab.click(&by_path("page:people:rows:0:show")).await;
    tab.wait_for(&format!("{ENCLOSURE}.localName === 'p'")).await;
    let shown = tab.text(&by_id("bails-page:chosen~enclosure")).await;
    assert!(shown.starts_with("The email of Ada Lovelace:"), "{shown}");
    assert!(shown.contains("ada@example.com"), "{shown}");

    tab.click(&by_path("page:hide")).await;
    tab.wait_for(&format!("{ENCLOSURE}.localName === 'template'")).await;
    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    browser.close().await;
}

#[template("dialog_page.html")]
struct DialogsView;

#[derive(Default, Serialize, Deserialize)]
struct Dialogs {
    first: DialogState,
    second: DialogState,
    hostile: DialogState,
    asking: DialogState,
    /// Whether the first dialog is disabled: the server refuses its close, though the page still sends it.
    locked: bool,
    /// Whether the first dialog's check refuses its close (#328).
    guarded: bool,
    /// What happened last.
    said: String,
}

struct DialogsPage;

impl Page for DialogsPage {
    type Params = ();
    type State = Dialogs;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Dialogs> {
        Ok(Dialogs::default())
    }

    fn build(_dialogs: &Dialogs) -> Box<dyn Component<Dialogs>> {
        Box::new(DialogsView {
            open: Link::new(|dialogs: &mut Dialogs, cx| dialogs.first.open(cx, "first")),
            wide: Link::new(|dialogs: &mut Dialogs, cx| dialogs.hostile.open(cx, "hostile")),
            said: Label::new(|dialogs: &Dialogs| dialogs.said.clone()).handle(SAID),
            first: Dialog::new(bails::lens!(Dialogs => first))
                .close_on_click(true)
                .width("30em")
                .can_close(|dialogs: &mut Dialogs, cx| {
                    if dialogs.guarded {
                        dialogs.said = "kept".to_owned();
                        cx.add(&SAID);
                    }
                    !dialogs.guarded
                })
                .on_close(|dialogs: &mut Dialogs, cx| {
                    dialogs.said = "closed".to_owned();
                    cx.add(&SAID);
                })
                .with_children(dialogs_view::First {
                    menu: Menu::new().item(MenuItem::submenu(
                        "file",
                        [MenuItem::event("new", |dialogs: &mut Dialogs, cx| {
                            dialogs.said = "new".to_owned();
                            cx.add(&SAID);
                        })],
                    )),
                    again: Link::new(|dialogs: &mut Dialogs, cx| {
                        dialogs.said = "again".to_owned();
                        cx.add(&FIRST);
                        cx.add(&SAID);
                    }),
                    lock: Link::new(|dialogs: &mut Dialogs, cx| {
                        dialogs.locked = true;
                        cx.keep_page();
                    }),
                    guard: Link::new(|dialogs: &mut Dialogs, cx| {
                        dialogs.guarded = true;
                        cx.keep_page();
                    }),
                    deeper: Link::new(|dialogs: &mut Dialogs, cx| dialogs.second.open(cx, "first:second")),
                    second: Dialog::new(bails::lens!(Dialogs => second)),
                    shut: Link::new(|dialogs: &mut Dialogs, cx| {
                        dialogs.said = "shut".to_owned();
                        dialogs.first.close(cx, "first");
                        cx.add(&SAID);
                    }),
                })
                .enabled_when(|dialogs: &Dialogs| !dialogs.locked)
                .handle(FIRST),
            ask: Link::new(|dialogs: &mut Dialogs, cx| dialogs.asking.open(cx, "asking")),
            asking: Dialog::new(bails::lens!(Dialogs => asking)).confirm_discard().on_close(
                |dialogs: &mut Dialogs, cx| {
                    dialogs.said = "closed".to_owned();
                    cx.add(&SAID);
                },
            ),
            hostile: Dialog::new(bails::lens!(Dialogs => hostile))
                .close_on_escape(false)
                .width("1px;background:red"),
        })
    }
}

/// Serves the page of the dialogs, with a store that forgets when told.
async fn dialogs(store: &Forgetful) -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "file = File\nnew = New\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<DialogsPage>("/dialog")
        .widgets()
        .texts(texts)
        .store(store.clone())
        // A page whose state expired starts again, at its address with the state the dialog's opening gave it.
        .expired_pages(ExpiredPages::Recreate { notice: false })
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/dialog")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    (server, browser, tab)
}

/// The JavaScript expression of whether the dialog whose element has the `id` is shown.
fn shown(id: &str) -> String {
    format!("document.querySelector('#{id} > .modal-dialog-overlay')?.hidden === false")
}

/// The JavaScript expression of the dialog, `.modal-dialog`, of the element with the `id`.
fn dialog(id: &str) -> String {
    format!("document.querySelector('#{id} > .modal-dialog-overlay > .modal-dialog')")
}

/// Opens the first dialog by its link, and waits until it has the focus on its field.
async fn open_first(tab: &Tab) {
    tab.click(&by_path("open")).await;
    tab.wait_for(&shown("first")).await;
    tab.wait_for("document.activeElement?.id === 'name'").await;
}

/// The box of the first dialog, as the window places it: left, top, right and bottom.
async fn placed(tab: &Tab) -> [f64; 4] {
    tab.eval(&format!(
        "(() => {{ const box = {}.getBoundingClientRect(); return [box.left, box.top, box.right, box.bottom]; }})()",
        dialog("first")
    ))
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_dialog_takes_the_focus_keeps_it_and_gives_it_back_as_it_closes() {
    let (_server, browser, tab) = dialogs(&Forgetful::default()).await;
    open_first(&tab).await;

    // Named by its title, its cross titled, the one on top keeping the focus.
    assert_eq!(
        tab.eval::<String>(&format!(
            "document.getElementById({}.getAttribute('aria-labelledby')).textContent",
            dialog("first")
        ))
        .await,
        "First"
    );
    assert_eq!(
        tab.eval::<[String; 2]>(
            "(() => { const cross = document.querySelector('#first .modal-dialog-close'); \
             return [cross.title, cross.getAttribute('aria-label')]; })()"
        )
        .await,
        ["Close", "Close"]
    );
    assert!(
        tab.eval::<bool>(&format!("{}.classList.contains('modal-dialog-trap')", dialog("first")))
            .await
    );

    // Tab and Shift+Tab go round its elements: from the last to the cross, and back.
    tab.run("byPath('first:shut').focus()").await;
    tab.press("Tab").await;
    tab.wait_for("document.activeElement?.classList.contains('modal-dialog-close') === true")
        .await;
    tab.press_shifted("Tab").await;
    tab.wait_for("document.activeElement === byPath('first:shut')").await;

    // The focus that leaves it comes back, where it was.
    tab.run("document.getElementById('outside').focus()").await;
    tab.wait_for("document.activeElement === byPath('first:shut')").await;

    // Closed by its cross, the focus goes back to the link that opened it, and its handler runs.
    tab.click("#first .modal-dialog-close").await;
    tab.wait_for("document.querySelector('#first > .modal-dialog-overlay') === null")
        .await;
    tab.wait_for("byPath('said').textContent === 'closed'").await;
    assert!(tab.eval::<bool>("document.activeElement === byPath('open')").await);

    // Closed by the server, too.
    open_first(&tab).await;
    tab.click(&by_path("first:shut")).await;
    tab.wait_for("byPath('said').textContent === 'shut'").await;
    tab.wait_for("document.querySelector('#first > .modal-dialog-overlay') === null")
        .await;
    tab.wait_for("document.activeElement === byPath('open')").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn escape_closes_the_dialog_on_top_after_a_menu_in_it_and_the_backdrop_when_it_says_so() {
    let (_server, browser, tab) = dialogs(&Forgetful::default()).await;
    open_first(&tab).await;

    // Escape in a menu of the dialog closes the menu's submenu first, then the dialog.
    tab.run("document.getElementById('menu-item-file').focus()").await;
    tab.press("ArrowDown").await;
    tab.wait_for("document.activeElement?.id === 'menu-item-new'").await;
    tab.press("Escape").await;
    tab.wait_for("document.activeElement?.id === 'menu-item-file'").await;
    assert!(
        tab.eval::<bool>("document.getElementById('menu-submenu-file').hidden")
            .await
    );
    assert!(tab.eval::<bool>(&shown("first")).await, "the dialog stays open");

    // A dialog over it: the one on top keeps the focus, and Escape closes it alone.
    tab.click(&by_path("first:deeper")).await;
    tab.wait_for(&shown("second")).await;
    tab.wait_for("document.activeElement?.id === 'inner'").await;
    assert!(
        tab.eval::<bool>(&format!(
            "{}.classList.contains('modal-dialog-trap') && !{}.classList.contains('modal-dialog-trap')",
            dialog("second"),
            dialog("first")
        ))
        .await
    );
    // Its backdrop does not close it, as it does not say so.
    tab.page().click(Point { x: 5.0, y: 5.0 }).await.unwrap();
    assert!(tab.eval::<bool>(&shown("second")).await);
    tab.press("Escape").await;
    tab.wait_for("document.querySelector('#second > .modal-dialog-overlay') === null")
        .await;
    tab.wait_for("document.activeElement === byPath('first:deeper')").await;
    assert!(tab.eval::<bool>(&shown("first")).await);

    // The first's backdrop closes it, as it says so.
    tab.page().click(Point { x: 5.0, y: 5.0 }).await.unwrap();
    tab.wait_for("document.querySelector('#first > .modal-dialog-overlay') === null")
        .await;
    tab.wait_for("document.activeElement === byPath('open')").await;

    // A dialog that does not say so leaves Escape alone.
    tab.click(&by_path("wide")).await;
    tab.wait_for(&shown("hostile")).await;
    tab.wait_for("document.activeElement?.id === 'plain'").await;
    tab.press("Escape").await;
    assert!(tab.eval::<bool>(&shown("hostile")).await);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_close_the_server_refuses_shows_the_dialog_again_with_the_focus_in_it() {
    let (server, browser, tab) = dialogs(&Forgetful::default()).await;
    open_first(&tab).await;

    // The server disables the dialog, which the page still shows: its close is refused, as the event of any disabled
    // component is, and it shows again as the server rendered it, with the focus where it was.
    tab.click(&by_path("first:lock")).await;
    server.wait_for_answers(2).await;
    tab.run(
        "window.hid = false; new MutationObserver(() => { window.hid ||= \
         document.querySelector('#first > .modal-dialog-overlay').hidden; }).observe(\
         document.querySelector('#first > .modal-dialog-overlay'), { attributes: true })",
    )
    .await;
    tab.run("byPath('first:lock').focus()").await;
    tab.press("Escape").await;
    let ajax = server.wait_for_answers(3).await;
    assert_eq!(ajax[2].status, Some(StatusCode::FORBIDDEN));
    tab.wait_for(&shown("first")).await;
    tab.wait_for("document.activeElement === byPath('first:lock')").await;
    assert!(
        tab.eval::<bool>("window.hid").await,
        "it hid at once, before the answer"
    );
    assert_eq!(tab.text(&by_path("said")).await, "");

    // It still keeps the focus.
    tab.run("document.getElementById('outside').focus()").await;
    tab.wait_for("document.activeElement === byPath('first:lock')").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_close_its_check_refuses_shows_the_dialog_again_with_the_focus_where_it_was() {
    let (server, browser, tab) = dialogs(&Forgetful::default()).await;
    open_first(&tab).await;
    tab.click(&by_path("first:guard")).await;
    server.wait_for_answers(2).await;

    tab.run("byPath('first:guard').focus()").await;
    tab.press("Escape").await;
    let ajax = server.wait_for_answers(3).await;
    assert_eq!(ajax[2].status, Some(StatusCode::OK));
    tab.wait_for("byPath('said').textContent === 'kept'").await;
    tab.wait_for(&shown("first")).await;
    tab.wait_for("document.activeElement === byPath('first:guard')").await;

    // Its cross too.
    tab.run("byPath('said').textContent = ''").await;
    tab.click("#first .modal-dialog-close").await;
    server.wait_for_answers(4).await;
    tab.wait_for("byPath('said').textContent === 'kept'").await;
    tab.wait_for(&shown("first")).await;
    browser.close().await;
}

/// The JavaScript expression of whether the confirm of the dialog whose element has the `id` is shown, in the top
/// layer, over the dialog.
fn confirming(id: &str) -> String {
    format!(
        "(() => {{ const overlay = document.querySelector('#{id} > [data-antilia-dialog] > .modal-dialog-overlay'); \
         const box = overlay?.firstElementChild?.getBoundingClientRect(); \
         return overlay?.hidden === false && overlay.matches(':popover-open') && \
         overlay.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)); }})()"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_dialog_that_confirms_asks_over_changes_in_the_top_layer_and_closes_once_discarded() {
    let (server, browser, tab) = dialogs(&Forgetful::default()).await;
    tab.click(&by_path("ask")).await;
    tab.wait_for(&shown("asking")).await;
    tab.wait_for("document.querySelector('#asking > .modal-dialog-overlay').matches(':popover-open')")
        .await;
    tab.wait_for("document.activeElement?.id === 'note'").await;

    // Without changes, Escape closes it at once.
    tab.press("Escape").await;
    server.wait_for_answers(2).await;
    tab.wait_for("byPath('said').textContent === 'closed'").await;
    tab.wait_for("document.querySelector('#asking > .modal-dialog-overlay') === null")
        .await;

    // Over changes, it asks in its confirm, over it; Keep leaves it open.
    tab.run("byPath('said').textContent = ''").await;
    tab.click(&by_path("ask")).await;
    tab.wait_for("document.activeElement?.id === 'note'").await;
    tab.type_text("Milk").await;
    tab.press("Escape").await;
    tab.wait_for(&confirming("asking")).await;
    assert!(tab.eval::<bool>(&shown("asking")).await, "the dialog waits");
    tab.click("#asking [data-confirm=\"keep\"]").await;
    tab.wait_for("document.querySelector('#asking > [data-antilia-dialog] > .modal-dialog-overlay') === null")
        .await;
    assert!(tab.eval::<bool>(&shown("asking")).await);
    assert_eq!(tab.value("#note").await, "Milk");
    assert_eq!(tab.text(&by_path("said")).await, "");

    // Its cross asks again; Discard closes both.
    tab.click("#asking > .modal-dialog-overlay .modal-dialog-close").await;
    tab.wait_for(&confirming("asking")).await;
    tab.click("#asking [data-confirm=\"discard\"]").await;
    tab.wait_for("byPath('said').textContent === 'closed'").await;
    tab.wait_for("document.querySelector('#asking > .modal-dialog-overlay') === null")
        .await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_dialog_in_a_panel_is_neither_clipped_by_it_nor_covered_by_its_neighbour() {
    let (_server, browser, tab) = dialogs(&Forgetful::default()).await;
    tab.run(
        "const style = (id, rules) => Object.assign(document.getElementById(id).style, rules); \
         style('panel', { position: 'relative', zIndex: '0', width: '40px', height: '40px', overflow: 'hidden', \
             transform: 'translate(0)' }); \
         style('neighbour', { position: 'fixed', inset: '40% 0 0 0', zIndex: '1', background: 'white' })",
    )
    .await;
    open_first(&tab).await;

    // Over the whole window: each of its corners is the backdrop's, and the dialog's
    // field is the one at its own place.
    assert!(
        tab.eval::<bool>(
            "(() => { const overlay = document.querySelector('#first > .modal-dialog-overlay'); \
             const [right, bottom] = [document.documentElement.clientWidth - 2, innerHeight - 2]; \
             return [[1, 1], [right, 1], [1, bottom], [right, bottom]].every(([x, y]) => \
                 document.elementFromPoint(x, y) === overlay); })()"
        )
        .await,
        "the backdrop covers the window"
    );
    assert!(
        tab.eval::<bool>(
            "(() => { const field = document.getElementById('name'); const box = field.getBoundingClientRect(); \
             return document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2) === field; })()"
        )
        .await,
        "the dialog's field is reached"
    );
    tab.press("Escape").await;
    tab.wait_for("byPath('said').textContent === 'closed'").await;
    tab.wait_for("document.querySelector('#first > .modal-dialog-overlay') === null")
        .await;
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_close_of_a_page_whose_state_expired_loads_it_again() {
    let store = Forgetful::default();
    let (server, browser, tab) = dialogs(&store).await;
    open_first(&tab).await;
    tab.run("window.marker = 'kept'").await;

    store.forget();
    tab.press("Escape").await;
    // The answer loads the page's address again, which starts it again: a fresh page, its dialog closed.
    tab.wait_for("window.marker === undefined && window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let ajax = server.ajax();
    assert_eq!(
        ajax.last().and_then(|last| last.answer.clone()),
        Some(serde_json::json!({ "v": 1, "reload": true }))
    );
    assert!(
        tab.eval::<bool>("document.querySelector('.modal-dialog-overlay') === null")
            .await,
        "a fresh page, its dialog closed"
    );
    open_first(&tab).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_header_moves_the_dialog_inside_the_window_and_folds_it_which_an_update_keeps() {
    let (_server, browser, tab) = dialogs(&Forgetful::default()).await;
    open_first(&tab).await;
    let [width, height] = tab.eval::<[f64; 2]>("[window.innerWidth, window.innerHeight]").await;
    let centred = placed(&tab).await;

    // Its width, set through the CSSOM.
    assert_eq!(
        tab.eval::<String>(&format!("{}.style.width", dialog("first"))).await,
        "30em"
    );

    // Dragged far up and left, it stops at the window's corner; far down and right, its header stays in.
    tab.drag("#first .modal-dialog-title", -3000.0, -3000.0).await;
    let corner = placed(&tab).await;
    assert!(corner[0].abs() < 1.0 && corner[1].abs() < 1.0, "{corner:?}");
    tab.drag("#first .modal-dialog-title", 5000.0, 5000.0).await;
    let [_, top, right, _] = placed(&tab).await;
    assert!((right - width).abs() < 1.0, "{right} against {width}");
    assert!(top < height && top > 0.0, "{top} against {height}");

    // Moved to a place, and folded to its header.
    tab.drag("#first .modal-dialog-title", -300.0, -300.0).await;
    let moved = placed(&tab).await;
    tab.double_click("#first .modal-dialog-title").await;
    tab.wait_for(&format!(
        "{}.classList.contains('modal-dialog-folded')",
        dialog("first")
    ))
    .await;
    assert!(
        tab.eval::<bool>("document.getElementById('name').getClientRects().length === 0")
            .await,
        "folded, its body is hidden"
    );
    assert_eq!(
        tab.eval::<String>("document.querySelector('#first .modal-dialog-header').getAttribute('aria-expanded')")
            .await,
        "false"
    );

    // An update of the dialog keeps it where it is, folded. Its answer is waited for in the page, not at the server: it
    // replaces the title the module named, which the old dialog, folded and placed too, still holds until then (#432).
    tab.run("byPath('first:again').click()").await;
    tab.wait_for(&format!(
        "byPath('said').textContent === 'again' && {}.classList.contains('modal-dialog-folded') && {}.style.left !== ''",
        dialog("first"),
        dialog("first")
    ))
    .await;
    assert_eq!(placed(&tab).await[..2], moved[..2]);

    // Opened anew, it starts anew: in the middle, unfolded.
    tab.double_click("#first .modal-dialog-title").await;
    tab.wait_for(&format!(
        "!{}.classList.contains('modal-dialog-folded')",
        dialog("first")
    ))
    .await;
    tab.click("#first .modal-dialog-close").await;
    tab.wait_for("document.querySelector('#first > .modal-dialog-overlay') === null")
        .await;
    open_first(&tab).await;
    assert_eq!(placed(&tab).await, centred);
    assert!(
        !tab.eval::<bool>(&format!(
            "{}.classList.contains('modal-dialog-folded')",
            dialog("first")
        ))
        .await
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_width_that_is_not_a_length_is_left_out() {
    let (_server, browser, tab) = dialogs(&Forgetful::default()).await;
    tab.click(&by_path("wide")).await;
    tab.wait_for(&shown("hostile")).await;
    assert_eq!(
        tab.eval::<String>("document.getElementById('hostile').dataset.width")
            .await,
        "1px;background:red"
    );
    assert_eq!(
        tab.eval::<Option<String>>(&format!("{}.getAttribute('style')", dialog("hostile")))
            .await,
        None
    );
    assert_ne!(
        tab.eval::<String>(&format!("getComputedStyle({}).backgroundColor", dialog("hostile")))
            .await,
        "rgb(255, 0, 0)"
    );
    browser.close().await;
}

// The contract of `@antilia/rendered`: the dialogs of the crate's own test, whose markup is that of its fixtures.

#[template("dialog_contract.html")]
struct ContractView;

#[derive(Default, Serialize, Deserialize)]
struct Contract {
    edit: DialogState,
    plain: DialogState,
}

struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Contract;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Contract> {
        Ok(Contract::default())
    }

    fn build(_contract: &Contract) -> Box<dyn Component<Contract>> {
        Box::new(ContractView {
            open: Link::new(|contract: &mut Contract, cx| contract.edit.open(cx, "edit")),
            other: Link::new(|contract: &mut Contract, cx| contract.plain.open(cx, "plain")),
            edit: Dialog::new(lens!(Contract => edit))
                .size(DialogSize::Medium)
                .top_layer(false),
            plain: Dialog::new(lens!(Contract => plain))
                .top_layer(false)
                .close_on_escape(false)
                .close_on_click(true)
                .trap_focus(false)
                .draggable(false)
                .foldable(false)
                .width("40em")
                .labelled_by("plain-title"),
        })
    }
}

/// The JavaScript expression of the page as the contract checks it: its markup, without the style attributes the module
/// sets through the CSSOM, which a strict Content Security Policy lets it set.
const MARKUP: &str = "(() => { const copy = document.documentElement.cloneNode(true); \
                      copy.querySelectorAll('[style]').forEach((element) => element.removeAttribute('style')); \
                      return copy.outerHTML; })()";

/// What in the page `html` breaks the contract's `state`, whose fixture `fixture` the dialog `id` should be.
fn broken(html: &str, state: &str, fixture: &str, id: &str) -> Vec<String> {
    markup_contract::check(
        &markup_contract::contract("dialog"),
        state,
        fixture,
        html,
        &format!("#{id}"),
    )
}

/// Keeps the page's markup in `window.caught` once `selector` finds an element, as the module changes the page.
async fn catch(tab: &Tab, selector: &str) {
    tab.run(&format!(
        "window.caught = null; \
         new MutationObserver((_, observer) => {{ \
             if (document.querySelector({})) {{ window.caught = {MARKUP}; observer.disconnect(); }} }}) \
             .observe(document.body, {{ subtree: true, attributes: true, attributeFilter: ['class', 'hidden'] }})",
        serde_json::to_string(selector).unwrap()
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_the_module_leaves_keeps_the_states_of_the_contract_of_advanced_widgets() {
    let app = App::builder()
        .mount::<ContractPage>("/dialogs")
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/dialogs")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;

    // Shown: opened, the dialog takes the focus and keeps it, its cross titled and the dialog named by its title.
    tab.click(&by_path("open")).await;
    tab.wait_for(&shown("bails-edit")).await;
    tab.wait_for("document.activeElement?.name === 'name'").await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "shown", "shown.html", "bails-edit"),
        Vec::<String>::new(),
        "{html}"
    );

    // Dragging: its header pressed and moved.
    catch(&tab, ".modal-dialog-dragging").await;
    tab.drag("#bails-edit .modal-dialog-title", -40.0, -30.0).await;
    tab.wait_for("window.caught !== null").await;
    let html: String = tab.eval("window.caught").await;
    assert_eq!(
        broken(&html, "dragging", "dragging.html", "bails-edit"),
        Vec::<String>::new(),
        "{html}"
    );

    // Closing: its cross hides it at once, until the answer of its close writes it closed.
    catch(&tab, "#bails-edit > .modal-dialog-overlay[hidden]").await;
    tab.click("#bails-edit .modal-dialog-close").await;
    tab.wait_for("window.caught !== null").await;
    let html: String = tab.eval("window.caught").await;
    assert_eq!(
        broken(&html, "closing", "closing.html", "bails-edit"),
        Vec::<String>::new(),
        "{html}"
    );
    tab.wait_for("document.querySelector('#bails-edit > .modal-dialog-overlay') === null")
        .await;

    // Folded: on the page loaded anew, the dialog opened and a double click on its header.
    let tab = browser.open(&server.url("/dialogs")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.click(&by_path("open")).await;
    tab.wait_for(&shown("bails-edit")).await;
    tab.double_click("#bails-edit .modal-dialog-title").await;
    tab.wait_for(&format!(
        "{}.classList.contains('modal-dialog-folded')",
        dialog("bails-edit")
    ))
    .await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "folded", "folded.html", "bails-edit"),
        Vec::<String>::new(),
        "{html}"
    );
    tab.click("#bails-edit .modal-dialog-close").await;
    tab.wait_for("document.querySelector('#bails-edit > .modal-dialog-overlay') === null")
        .await;

    // Shown, with each option the other way: it keeps no focus, and is named by the title the server gave.
    tab.click(&by_path("other")).await;
    tab.wait_for(&shown("bails-plain")).await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "shown", "shown-options.html", "bails-plain"),
        Vec::<String>::new(),
        "{html}"
    );
    browser.close().await;
}
