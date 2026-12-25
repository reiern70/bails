//! The look of the widgets' parts the server writes, from the component around them (#301), in a browser: the
//! notifications inside a component whose look changes by Ajax, which renders it again (#104), come in the new look,
//! and Bails' module, started again on the new stack, still closes them.

use antilia_widgets::{Look, LookExt, Notifications, Part, WidgetsExt};
use axum::Router;
use bails::{App, Component, ComponentExt, Container, Handle, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

const PAGE: Handle = Handle::new();

#[template("look_around.html")]
struct AroundView;

#[derive(Default, Serialize, Deserialize)]
struct Around {
    look: Look,
}

struct AroundPage;

/// A link that puts the page in `look`, says so, and renders the component in the look again.
fn choose(look: Look, name: &'static str) -> impl Component<Around> {
    Link::new(move |around: &mut Around, cx| {
        around.look = look;
        cx.info(name);
        cx.add(&PAGE);
    })
}

impl Page for AroundPage {
    type Params = ();
    type State = Around;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Around> {
        Ok(Around::default())
    }

    fn build(_around: &Around) -> Box<dyn Component<Around>> {
        Box::new(AroundView {
            page: Container::new(around_view::Page {
                bootstrap: choose(Look::BOOTSTRAP, "Bootstrap."),
                daisyui: choose(Look::DAISYUI, "daisyUI."),
                notifications: Notifications::new().feedback(),
            })
            .look(|around: &Around| around.look)
            .handle(PAGE),
            own: Notifications::new().look(|_: &Around| Look::DAISYUI),
        })
    }
}

fn around() -> Router {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<AroundPage>("/around")
        .widgets()
        .build();
    Router::new().bails(app)
}

/// The JavaScript expression of the live notification that says `text`.
fn notification(text: &str) -> String {
    format!(
        "[...document.querySelectorAll('[data-antilia-notifications-live] > .antilia-notification')]\
         .find((shown) => shown.querySelector('.antilia-notification-body')?.textContent === '{text}')"
    )
}

/// Waits until the live notification that says `text` has the classes `look` gives an info notification and its
/// close button.
async fn shown_in(tab: &Tab, text: &str, look: Look) {
    let shown = notification(text);
    let has = |classes: String| {
        let classes = serde_json::to_string(&classes.split_whitespace().collect::<Vec<_>>()).unwrap();
        format!("{classes}.every((name) => target?.classList.contains(name))")
    };
    tab.wait_for(&format!(
        "(() => {{ let target = {shown}; if (!target || !({})) return false; \
         target = target.querySelector('.antilia-notification-close'); return {}; }})()",
        has(look.classes(&[Part::NOTIFICATION, Part::NOTIFICATION_INFO])),
        has(look.classes(&[Part::NOTIFICATION_CLOSE])),
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn notifications_inside_a_component_whose_look_changes_by_ajax_come_in_the_new_look() {
    let server = Server::start(around()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/around")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;

    tab.click(&by_path("page:bootstrap")).await;
    tab.wait_for(&format!(
        "{}.getAttribute('data-antilia-look') === 'bootstrap'",
        "byPath('page')"
    ))
    .await;
    shown_in(&tab, "Bootstrap.", Look::BOOTSTRAP).await;

    tab.click(&by_path("page:daisyui")).await;
    shown_in(&tab, "daisyUI.", Look::DAISYUI).await;
    assert!(
        !tab.eval::<bool>(&format!(
            "{}.classList.contains('alert-info') && {0}.querySelector('.btn-close') !== null",
            notification("daisyUI.")
        ))
        .await,
        "nothing of Bootstrap's look is left on the new one"
    );

    // The module started on the new stack closes it.
    tab.run(&format!(
        "{}.querySelector('.antilia-notification-close').click()",
        notification("daisyUI.")
    ))
    .await;
    tab.wait_for(&format!("{} === undefined", notification("daisyUI.")))
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_widgets_own_look_draws_its_parts_by_the_looks_style_sheet_whatever_is_around_it() {
    let server = Server::start(around()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/around")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;

    // daisyUI's sheet, under the class of its look, gives a notification its text size, .875rem.
    let size = |path: &str| {
        format!(
            "(() => {{ const host = {}; \
             const shown = host.querySelector('template').content.firstElementChild.cloneNode(true); \
             host.querySelector('[data-antilia-notifications-live]').append(shown); \
             const size = getComputedStyle(shown).fontSize; shown.remove(); return size; }})()",
            format_args!("byPath('{path}')")
        )
    };
    assert_ne!(tab.eval::<String>(&size("page:notifications")).await, "14px");
    assert_eq!(tab.eval::<String>(&size("own")).await, "14px");
    browser.close().await;
}
