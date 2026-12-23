//! The desktop's windows closed by a handler (#1526): the form in a window the launcher opened closes it once saved,
//! without asking, and one of the page's own is hidden, to be opened again from the menu of the taskbar.

use antilia_widgets::desktop::DesktopAt;
use antilia_widgets::{Desktop, DesktopState, DesktopWindow, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, Container, Form, Label, Link, ListView, Mode, Page, PageContext, Result, TextField,
    Texts, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

#[template("desktop.html")]
struct OfficeView;

#[derive(Default, Serialize, Deserialize)]
struct Office {
    desktop: DesktopState,
    text: String,
    saved: Vec<String>,
    heard: u32,
}

struct OfficePage;

impl Page for OfficePage {
    type Params = ();
    type State = Office;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Office> {
        Ok(Office::default())
    }

    fn build(_office: &Office) -> Box<dyn Component<Office>> {
        Box::new(OfficeView {
            close_users: Link::new(|office: &mut Office, cx| {
                office.desktop.close("users");
                DesktopAt::new("desktop").close(cx, "users");
            }),
            told: Label::new(|office: &Office| format!("{} heard {}", office.saved.join(","), office.heard))
                .with_markup_id(),
            desktop: Desktop::new(lens!(Office => desktop))
                .window(DesktopWindow::new("users").at(10, 10).size(300, 200))
                .kind(DesktopWindow::new("note").at(60, 60).size(300, 200))
                .launched("opened")
                .on_change(|office: &mut Office, cx| {
                    office.heard += 1;
                    cx.add("told");
                })
                .with_children(office_view::Desktop {
                    users: Container::empty(),
                    opened: ListView::new(
                        |office: &Office| {
                            let launched = office.desktop.launched.iter();
                            launched.map(|window| window.key.clone()).collect::<Vec<_>>()
                        },
                        |key: String| office_view::desktop::Opened {
                            form: Form::new(office_view::desktop::opened::Form {
                                text: TextField::new(lens!(Office => text)),
                                save: Button::new(move |office: &mut Office, cx| {
                                    let text = std::mem::take(&mut office.text);
                                    office.saved.push(text);
                                    office.desktop.close(&key);
                                    DesktopAt::new("desktop").close(cx, &key);
                                    cx.add("told");
                                }),
                            }),
                        },
                    ),
                }),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_handler_closes_windows_and_the_one_behind_comes_to_the_front() {
    let texts = Texts::builder()
        .add("en", "users = Users\nnote = Note\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<OfficePage>("/office")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/office")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.run(
        "window.of = (key) => document.querySelector(`section[data-window=\"${key}\"]`); \
         window.task = (key) => document.querySelector(`.antilia-desktop-task[data-window=\"${key}\"]`); \
         window.left = []; window.Bails.onNodeRemoving((element) => left.push(element.dataset.window))",
    )
    .await;
    for key in ["note-1", "note-2"] {
        tab.click("[data-action=launcher]").await;
        tab.click("[data-launcher] [data-kind=note]").await;
        tab.wait_for(&format!("of('{key}')?.hasAttribute('data-active') && task('{key}')"))
            .await;
    }

    // Saved, it closes with its field changed and asks nothing; the focus goes with the front.
    tab.click(&by_path("desktop:note-2:form:text")).await;
    tab.type_text("Milk").await;
    tab.press("Enter").await;
    tab.wait_for("of('note-2') === null && task('note-2') === null").await;
    tab.wait_for("of('note-1').hasAttribute('data-active') && of('note-1').contains(document.activeElement)")
        .await;
    tab.wait_for("byPath('told').textContent.startsWith('Milk heard')")
        .await;
    assert!(
        tab.eval::<bool>(
            "document.querySelector('[data-desktop-dialog=confirm]').hidden && left.includes('note-2') && \
             task('note-1').getAttribute('aria-pressed') === 'true'"
        )
        .await
    );

    // One of the page's own, which the user cannot close, is hidden, and opens again from the menu.
    tab.click(&by_path("close_users")).await;
    tab.wait_for("of('users').hidden && of('users').hasAttribute('data-closed') && task('users').hidden")
        .await;
    tab.reload().await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let users = "document.querySelector('section[data-window=users]')";
    tab.wait_for(&format!("{users}.hidden && {users}.hasAttribute('data-closed')"))
        .await;
    assert!(!tab.has("section[data-window=note-2]").await);
    tab.click("[data-action=menu]").await;
    tab.click("[role=menu] [data-group=closed] [data-window=users]").await;
    tab.wait_for(&format!("!{users}.hidden && {users}.hasAttribute('data-active')"))
        .await;
    assert!(browser.take_violations().is_empty());
}
