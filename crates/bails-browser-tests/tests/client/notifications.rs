//! The notifications of antilia-widgets, rendered on the server (#229), in a browser: the module of `@antilia/rendered`
//! moves those of each render into the stack the user sees, and shows those the handlers send from the templates of the
//! page; a notification closes after its time, unless the pointer is over it, and an error stays; its button and Escape
//! close it, and the focus moves on to the next; a stack shows as many as its maximum and closes the oldest; an Ajax
//! update, even of the whole body, keeps those shown; without JavaScript the page shows them, and their button loads
//! its next version without them; and the page the module leaves is that of the states of the contract (#400). A kind
//! of the page's own shows from its template, a notification of markup comes written in the Ajax answer, and closing
//! them all closes those shown before the answer's own (#405).

use std::time::Duration;

use antilia_widgets::{Dialog, DialogState, Kind, Notification, Notifications, NotifyExt, Position, WidgetsExt};
use axum::Router;
use axum::extract::Request;
use axum::http::HeaderValue;
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use bails::form::Level;
use bails::html::TrustedHtml;
use bails::{App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use chromiumoxide::layout::Point;
use serde::{Deserialize, Serialize};

use crate::markup_contract;
use crate::no_client::take_refused_scripts;

const COUNT: Handle = Handle::new();
const NOTIFICATIONS: Handle = Handle::new();
const PAGE: Handle = Handle::new();
const PAGE_COUNT: Handle = Handle::new();
const PAGE_NOTIFICATIONS: Handle = Handle::new();

#[template("notices.html")]
struct NoticesView;

/// How the page is set up, from its URL.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct Setup {
    /// The notifications that close by themselves do so soon.
    #[serde(default)]
    quick: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Notices {
    setup: Setup,
    count: u32,
    #[serde(default)]
    dialog: DialogState,
}

struct NoticesPage;

impl Page for NoticesPage {
    type Params = Setup;
    type State = Notices;

    async fn init(setup: Setup, _cx: &PageContext<'_>) -> Result<Notices> {
        Ok(Notices {
            setup,
            ..Notices::default()
        })
    }

    fn build(notices: &Notices) -> Box<dyn Component<Notices>> {
        let timeout = if notices.setup.quick {
            Duration::from_millis(1500)
        } else {
            Duration::from_secs(60)
        };
        Box::new(NoticesView {
            page: Container::new(notices_view::Page {
                notifications: Notifications::new()
                    .feedback()
                    .timeout(timeout)
                    .kind(Kind::new("note", "Note").icon("M9 21h6v-2H9v2z"))
                    .handle(PAGE_NOTIFICATIONS),
                count: Label::new(|notices: &Notices| notices.count).handle(PAGE_COUNT),
                feedback: Link::new(|notices: &mut Notices, cx| {
                    notices.count += 1;
                    cx.info(format!("Feedback {}.", notices.count));
                    cx.add(&PAGE_NOTIFICATIONS);
                }),
                notify: Link::new(|notices: &mut Notices, cx| {
                    notices.count += 1;
                    cx.notify(Level::Success, format!("Notice {}.", notices.count));
                    // By Ajax: an event that updates nothing loads the page's next version.
                    cx.add(&PAGE_COUNT);
                }),
                fail: Link::new(|_: &mut Notices, cx| {
                    cx.error("Broken.");
                    cx.add(&PAGE_NOTIFICATIONS);
                }),
                many: Link::new(|_: &mut Notices, cx| {
                    for at in 1..=7 {
                        cx.notify(Level::Info, format!("Many {at}."));
                    }
                    cx.add(&PAGE_COUNT);
                }),
                noted: Link::new(|notices: &mut Notices, cx| {
                    notices.count += 1;
                    cx.notify_with(Notification::new(Level::Info, format!("Noted {}.", notices.count)).kind("note"));
                    cx.add(&PAGE_COUNT);
                }),
                tip: Link::new(|notices: &mut Notices, cx| {
                    notices.count += 1;
                    let html = TrustedHtml::trust(format!("Tip <kbd>{}</kbd>.", notices.count));
                    cx.notify_with(Notification::markup(Level::Info, html).kind("note"));
                    cx.add(&PAGE_COUNT);
                }),
                close_all: Link::new(|_: &mut Notices, cx| {
                    cx.notify(Level::Info, "After.");
                    cx.close_notifications();
                }),
                whole: Link::new(|notices: &mut Notices, cx| {
                    notices.count += 1;
                    cx.info(format!("Whole {}.", notices.count));
                    cx.add(&PAGE);
                }),
                open: Link::new(|notices: &mut Notices, cx| notices.dialog.open(cx, "page:dialog")),
                dialog: Dialog::new(bails::lens!(Notices => dialog)).with_children(notices_view::page::Dialog {
                    inside: Link::new(|notices: &mut Notices, cx| {
                        notices.count += 1;
                        cx.notify(Level::Success, format!("Notice {}.", notices.count));
                        cx.add(&PAGE_COUNT);
                    }),
                }),
            })
            .handle(PAGE),
        })
    }
}

#[template("notices_contract.html")]
struct ContractView;

/// A page whose notifications say what those of the contract's fixtures say.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Notices;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notices> {
        Ok(Notices::default())
    }

    fn build(_notices: &Notices) -> Box<dyn Component<Notices>> {
        Box::new(ContractView {
            notifications: Notifications::new().feedback().handle(NOTIFICATIONS),
            count: Label::new(|notices: &Notices| notices.count).handle(COUNT),
            greet: Link::new(|_: &mut Notices, cx| {
                cx.info("Hello <b>you</b>.");
                cx.add(&NOTIFICATIONS);
            }),
            save: Link::new(|notices: &mut Notices, cx| {
                notices.count += 1;
                cx.notify_with(Notification::new(Level::Success, "The order <b>A-1</b> was saved.").title("Saved"));
                cx.add(&COUNT);
            }),
            placed: Link::new(|_: &mut Notices, cx| {
                cx.info("Hello <b>you</b>.");
                let html = TrustedHtml::trust("Mind the stairs.");
                cx.notify_with(Notification::markup(Level::Warning, html).position(Position::MiddleLeft));
            }),
        })
    }
}

fn notices() -> Router {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<NoticesPage>("/notices")
        .mount::<ContractPage>("/contract")
        .widgets()
        .build();
    Router::new().bails(app)
}

/// The JavaScript expression of the notifications the user sees, from the top: their elements in the live stack, but
/// those leaving.
const SHOWN: &str = "[...document.querySelectorAll('[data-antilia-notifications-live] > \
                     .antilia-notification:not(.antilia-notification-leaving)')]";

/// The JavaScript expression of the texts of the notifications the user sees, from the top.
fn texts() -> String {
    format!("{SHOWN}.map((shown) => shown.querySelector('.antilia-notification-body')?.textContent ?? '')")
}

/// Waits until the notifications the user sees, from the top, say `expected`, and only them are on the page.
async fn showing(tab: &Tab, expected: &[&str]) {
    let expected = serde_json::to_string(expected).unwrap();
    tab.wait_for(&format!(
        "JSON.stringify({}) === '{expected}' \
         && document.querySelectorAll('.antilia-notification').length === {SHOWN}.length",
        texts()
    ))
    .await;
}

/// The selector of the notification with the id `id`'s close button.
fn close_of(id: &str) -> String {
    format!("{} .antilia-notification-close", by_id(id))
}

/// Waits until the tab shows a version of its page, `s=` in its address, other than `before`, and gives it.
async fn next_version(tab: &Tab, before: &str) -> String {
    tab.wait_for(&format!(
        "document.readyState === 'complete' && new URLSearchParams(location.search).has('s') \
         && location.href !== '{before}'"
    ))
    .await;
    tab.eval("location.href").await
}

/// Opens the notices of `server` at `path`, once the client and the widgets' module have started.
async fn open(browser: &Browser, server: &Server, path: &str) -> Tab {
    let tab = browser.open(&server.url(path)).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_notification_closes_after_its_time_unless_the_pointer_is_over_it_and_an_error_stays() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/notices?quick=true").await;

    // The feedback message of the event comes in the stack of the render, and goes into the one the user sees.
    tab.click(&by_path("page:feedback")).await;
    showing(&tab, &["Feedback 1."]).await;
    assert_eq!(
        tab.eval::<usize>("document.querySelector('[data-antilia-notifications-incoming]').children.length")
            .await,
        0
    );
    let timed = format!("{SHOWN}[0]");
    assert!(
        tab.eval::<bool>(&format!("{timed}.classList.contains('antilia-notification-timed')"))
            .await
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "{timed}.style.getPropertyValue('--antilia-notification-timeout')"
        ))
        .await,
        "1500ms"
    );
    assert!(
        !tab.eval::<bool>(&format!(
            "{timed}.querySelector('.antilia-notification-countdown').hidden"
        ))
        .await
    );
    assert_eq!(
        tab.eval::<String>(&format!("{timed}.querySelector('.antilia-notification-close').type"))
            .await,
        "button",
        "in the live stack its button closes it here"
    );
    showing(&tab, &[]).await;

    // An error stays; while the pointer is over a notification, it waits, and goes once the pointer leaves.
    tab.click(&by_path("page:fail")).await;
    showing(&tab, &["Broken."]).await;
    tab.click(&by_path("page:feedback")).await;
    showing(&tab, &["Feedback 2.", "Broken."]).await;
    tab.page()
        .find_element("[data-antilia-notifications-live] > .antilia-notification-info")
        .await
        .unwrap()
        .hover()
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&texts()).await,
        ["Feedback 2.", "Broken."],
        "the pointer is over it"
    );
    assert!(
        tab.eval::<bool>(&format!("{SHOWN}[0].classList.contains('antilia-notification-paused')"))
            .await
    );
    tab.page().move_mouse(Point { x: 1.0, y: 1.0 }).await.unwrap();
    showing(&tab, &["Broken."]).await;

    let asked = server
        .exchanges()
        .into_iter()
        .map(|exchange| exchange.uri.split('?').next().unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    assert!(
        asked
            .iter()
            .any(|path| path.starts_with("/_bails/widgets/modules/notifications-")),
        "{asked:?}"
    );
    assert!(
        !asked
            .iter()
            .any(|path| path.starts_with("/_bails/widgets/notifications-") && path.ends_with(".js")),
        "Advanced Widgets' script draws them no more: {asked:?}"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_close_button_and_escape_close_a_notification_and_the_focus_moves_on() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/notices").await;
    tab.run(
        "window.escapes = 0; \
         document.addEventListener('keydown', (event) => { if (event.key === 'Escape') window.escapes += 1; })",
    )
    .await;

    // The handlers' notifications, from the page's templates, the newest first at the top.
    for count in 1..=3 {
        tab.click(&by_path("page:notify")).await;
        tab.wait_for(&format!("{}.includes('Notice {count}.')", texts())).await;
    }
    showing(&tab, &["Notice 3.", "Notice 2.", "Notice 1."]).await;
    let first = tab
        .eval::<Vec<String>>(&format!("{SHOWN}.map((shown) => shown.id)"))
        .await;
    // The server writes them (#278), each with an id of its own.
    assert_eq!(first.len(), 3, "{first:?}");
    assert!(
        first.iter().all(|id| id.starts_with("bails-page:notifications~")),
        "{first:?}"
    );
    assert!(
        first[0] != first[1] && first[1] != first[2] && first[0] != first[2],
        "{first:?}"
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "document.getElementById({SHOWN}[0].getAttribute('aria-labelledby')).textContent"
        ))
        .await,
        "Success",
        "titled by its level"
    );

    // Its button closes one.
    tab.click(&close_of(&first[1])).await;
    showing(&tab, &["Notice 3.", "Notice 1."]).await;

    // Escape closes the one the focus is in, and the focus goes to the next; then out of the last.
    tab.run(&format!("document.querySelector({:?}).focus()", close_of(&first[0])))
        .await;
    tab.press("Escape").await;
    showing(&tab, &["Notice 1."]).await;
    assert_eq!(
        tab.eval::<String>("document.activeElement.closest('.antilia-notification')?.id ?? ''")
            .await,
        first[2]
    );
    tab.press("Escape").await;
    showing(&tab, &[]).await;
    assert!(tab.eval::<bool>("document.activeElement === document.body").await);
    assert_eq!(
        tab.eval::<u32>("window.escapes").await,
        0,
        "Escape closes the notification and nothing around it"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_stack_shows_as_many_as_its_maximum_and_closes_the_oldest() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/notices").await;

    tab.click(&by_path("page:many")).await;
    showing(&tab, &["Many 7.", "Many 6.", "Many 5.", "Many 4.", "Many 3."]).await;

    tab.click(&by_path("page:notify")).await;
    showing(&tab, &["Notice 1.", "Many 7.", "Many 6.", "Many 5.", "Many 4."]).await;

    tab.click(&by_path("page:feedback")).await;
    showing(&tab, &["Feedback 2.", "Notice 1.", "Many 7.", "Many 6.", "Many 5."]).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn notifications_show_over_an_open_dialog_and_their_button_closes_them() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/notices").await;
    let reached = format!(
        "{SHOWN}.length > 0 && {SHOWN}.every((shown) => {{ \
             const button = shown.querySelector('.antilia-notification-close'); \
             const box = button.getBoundingClientRect(); \
             return document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2) === button; }})"
    );
    let dialog = "document.querySelector('#dialog > .modal-dialog-overlay')?.matches(':popover-open') === true";

    tab.click(&by_path("page:notify")).await;
    showing(&tab, &["Notice 1."]).await;
    let side = "(() => { const box = document.querySelector('[data-antilia-notifications-live=\"top-right\"]')\
                .getBoundingClientRect(); return box.left > 100 && box.right < innerWidth && box.right > innerWidth - 50; })()";
    assert!(
        tab.eval::<bool>(side).await,
        "the stack keeps its place in the top layer"
    );

    // Shown before the dialog opened, and sent while it is open.
    tab.click(&by_path("page:open")).await;
    tab.wait_for(dialog).await;
    tab.wait_for(&reached).await;
    tab.click(&by_path("page:dialog:inside")).await;
    showing(&tab, &["Notice 2.", "Notice 1."]).await;
    tab.wait_for(&reached).await;

    tab.click("[data-antilia-notifications-live] > .antilia-notification .antilia-notification-close")
        .await;
    showing(&tab, &["Notice 1."]).await;
    assert!(tab.eval::<bool>(dialog).await, "the dialog stays open");
    assert!(browser.take_violations().is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_kind_of_the_page_s_own_and_markup_show_and_closing_them_all_leaves_the_answer_s_own() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/notices").await;

    // A call of the kind shows from its template: its class, its icon and its title.
    tab.click(&by_path("page:noted")).await;
    showing(&tab, &["Noted 1."]).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[{SHOWN}[0].dataset.type, String({SHOWN}[0].classList.contains('antilia-notification-note')), \
             {SHOWN}[0].querySelector('.antilia-notification-title').textContent, \
             {SHOWN}[0].querySelector('path').getAttribute('d')]"
        ))
        .await,
        ["note", "true", "Note", "M9 21h6v-2H9v2z"]
    );

    // A notification of markup comes in the stack of the Ajax answer's render, its markup as the server wrote it.
    tab.click(&by_path("page:tip")).await;
    showing(&tab, &["Tip 2.", "Noted 1."]).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[{SHOWN}[0].dataset.type, {SHOWN}[0].querySelector('.antilia-notification-body kbd')?.textContent]"
        ))
        .await,
        ["note", "2"]
    );

    // Closing them all closes those shown, and the answer's own shows.
    tab.click(&by_path("page:close_all")).await;
    showing(&tab, &["After."]).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_ajax_update_even_of_the_whole_body_keeps_the_notifications_shown() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/notices").await;

    tab.click(&by_path("page:notify")).await;
    showing(&tab, &["Notice 1."]).await;
    tab.click(&by_path("page:feedback")).await;
    showing(&tab, &["Feedback 2.", "Notice 1."]).await;
    tab.run(&format!(
        "window.live = document.querySelector('[data-antilia-notifications-live]'); window.first = {SHOWN}[1]"
    ))
    .await;

    // The whole body is updated: what it shows changes, the notifications stay, and the new one comes on top.
    tab.click(&by_path("page:whole")).await;
    tab.wait_for("byPath('page:count')?.textContent === '3'").await;
    showing(&tab, &["Whole 3.", "Feedback 2.", "Notice 1."]).await;
    assert!(
        tab.eval::<bool>(
            "window.live === document.querySelector('[data-antilia-notifications-live]') \
             && window.first.isConnected && window.live.contains(window.first)"
        )
        .await,
        "the same elements, left alone"
    );

    // The stack goes on: a notification of a call, and one of the feedback.
    tab.click(&by_path("page:notify")).await;
    showing(&tab, &["Notice 4.", "Whole 3.", "Feedback 2.", "Notice 1."]).await;
    let oldest = tab.eval::<String>(&format!("{SHOWN}[3].id")).await;
    tab.click(&close_of(&oldest)).await;
    showing(&tab, &["Notice 4.", "Whole 3.", "Feedback 2."]).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_javascript_the_page_shows_the_notifications_and_their_button_loads_its_next_version_without_them() {
    // A policy that lets no script run, as a browser without JavaScript: neither the client nor the module.
    let router = notices().layer(from_fn(|request: Request, next: Next| async move {
        let mut response: Response = next.run(request).await;
        response
            .headers_mut()
            .insert("content-security-policy", HeaderValue::from_static("script-src 'none'"));
        response
    }));
    let server = Server::start(router).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/notices")).await;
    assert!(tab.eval::<bool>("window.Bails === undefined").await);
    let first = tab.eval::<String>("location.href").await;

    tab.click(&by_path("page:feedback")).await;
    let shown = next_version(&tab, &first).await;
    let incoming = "[...document.querySelectorAll('[data-antilia-notifications-incoming] > .antilia-notification')]";
    tab.wait_for(&format!(
        "{incoming}.length === 1 && {incoming}[0].querySelector('.antilia-notification-body').textContent \
         === 'Feedback 1.'"
    ))
    .await;
    assert_ne!(
        tab.eval::<String>(&format!("getComputedStyle({incoming}[0]).display"))
            .await,
        "none"
    );
    assert!(
        tab.eval::<bool>(&format!(
            "{incoming}[0].querySelector('.antilia-notification-countdown').hidden"
        ))
        .await
    );

    tab.click("[data-antilia-notifications-incoming] .antilia-notification-close")
        .await;
    next_version(&tab, &shown).await;
    tab.wait_for(&format!("{incoming}.length === 0")).await;
    assert_eq!(
        tab.eval::<String>("byPath('page:count').textContent").await,
        "1",
        "the button changed nothing but the notifications"
    );
    take_refused_scripts(&browser);
    browser.close().await;
}

/// The JavaScript expression of the page as the contract checks it: its markup, without the style attributes the module
/// sets through the CSSOM, which a strict Content Security Policy lets it set, and which the test checks apart.
const MARKUP: &str = "(() => { const copy = document.documentElement.cloneNode(true); \
                      copy.querySelectorAll('[style]').forEach((element) => element.removeAttribute('style')); \
                      return copy.outerHTML; })()";

/// What in the page `html` breaks the contract's `state`, whose fixture `fixture` its notifications should be.
fn broken(html: &str, state: &str, fixture: &str) -> Vec<String> {
    markup_contract::check(
        &markup_contract::contract("notifications"),
        state,
        fixture,
        html,
        "#bails-notifications",
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_the_module_leaves_keeps_the_states_of_the_contract_of_advanced_widgets() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/contract").await;

    // Shown: the feedback message of the event, moved into the stack the user sees, with its time.
    tab.click(&by_path("greet")).await;
    showing(&tab, &["Hello <b>you</b>."]).await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(broken(&html, "shown", "shown.html"), Vec::<String>::new(), "{html}");
    assert_eq!(
        tab.eval::<String>(&format!(
            "{SHOWN}[0].style.getPropertyValue('--antilia-notification-timeout')"
        ))
        .await,
        "5000ms"
    );

    // Paused: the pointer is over it.
    tab.hover("[data-antilia-notifications-live] > .antilia-notification")
        .await;
    tab.wait_for(&format!("{SHOWN}[0].classList.contains('antilia-notification-paused')"))
        .await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(broken(&html, "paused", "paused.html"), Vec::<String>::new(), "{html}");

    // Leaving: the page as its button closes it, the pointer away, before it is taken out.
    tab.page().move_mouse(Point { x: 1.0, y: 1.0 }).await.unwrap();
    tab.wait_for(&format!(
        "!{SHOWN}[0].classList.contains('antilia-notification-paused')"
    ))
    .await;
    tab.run(&format!(
        "window.leaving = null; \
         new MutationObserver((_, observer) => {{ \
             if (document.querySelector('.antilia-notification-leaving')) {{ \
                 window.leaving = {MARKUP}; observer.disconnect(); }} }}) \
             .observe(document.body, {{ subtree: true, attributes: true, attributeFilter: ['class'] }}); \
         document.querySelector('[data-antilia-notifications-live] .antilia-notification-close').click()"
    ))
    .await;
    tab.wait_for("window.leaving !== null").await;
    let html: String = tab.eval("window.leaving").await;
    assert_eq!(broken(&html, "leaving", "leaving.html"), Vec::<String>::new(), "{html}");
    showing(&tab, &[]).await;

    // Called: a handler's notification, from the page's template, with its title.
    tab.click(&by_path("save")).await;
    showing(&tab, &["The order <b>A-1</b> was saved."]).await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(broken(&html, "called", "called.html"), Vec::<String>::new(), "{html}");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_notification_of_a_place_of_its_own_goes_to_its_stack_the_contract_s_placed_state() {
    let server = Server::start(notices()).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/contract").await;

    tab.click(&by_path("placed")).await;
    showing(&tab, &["Hello <b>you</b>.", "Mind the stairs."]).await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(broken(&html, "placed", "placed.html"), Vec::<String>::new(), "{html}");
    assert_eq!(
        tab.eval::<String>(
            "document.querySelector('[data-antilia-notifications-live=\\'middle-left\\'] .antilia-notification-body')\
             .textContent"
        )
        .await,
        "Mind the stairs."
    );
    browser.close().await;
}
