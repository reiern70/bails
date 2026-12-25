//! The buttons (#404) in a browser: one busy while calling shows it, ignores clicks until its call ends, and keeps the
//! contract of `@antilia/rendered` while busy and after.

use std::time::Duration;

use antilia_widgets::{Button, ButtonOptions, WidgetsExt};
use axum::Router;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

use crate::markup_contract;

const SAVED: Handle = Handle::new();

#[template("button_page.html")]
struct SaveView;

#[derive(Default, Serialize, Deserialize)]
struct Saves {
    count: u32,
}

struct SavePage;

impl Page for SavePage {
    type Params = ();
    type State = Saves;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Saves> {
        Ok(Saves::default())
    }

    fn build(_saves: &Saves) -> Box<dyn Component<Saves>> {
        Box::new(SaveView {
            save: Button::new(|_: &Saves| ButtonOptions::new("Save <&>").busy_while_calling())
                .with_markup_id()
                .on("click", |saves: &mut Saves, cx| {
                    // A slow call, which the button waits for.
                    std::thread::sleep(Duration::from_millis(800));
                    saves.count += 1;
                    cx.add(&SAVED);
                }),
            saved: Label::new(|saves: &Saves| saves.count.to_string()).handle(SAVED),
        })
    }
}

async fn serve() -> Server {
    let app = App::builder()
        .mount::<SavePage>("/save")
        .widgets()
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// What breaks the contract's `state` in the button of the page's markup.
fn problems(html: &str, state: &str) -> Vec<String> {
    markup_contract::check(
        &markup_contract::contract("button"),
        state,
        &format!("{state}.html"),
        html,
        "#bails-save",
    )
}

/// The button.
const SAVE: &str = "document.getElementById('bails-save')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_button_busy_while_calling_ignores_clicks_until_its_call_ends() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/save")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(problems(&html, "calling"), Vec::<String>::new(), "{html}");

    tab.click("#bails-save").await;
    tab.wait_for(&format!("{SAVE}.classList.contains('ant-button--busy')"))
        .await;
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(problems(&html, "busy"), Vec::<String>::new(), "{html}");
    assert_eq!(
        tab.eval::<String>(&format!("getComputedStyle({SAVE}).cursor")).await,
        "progress"
    );
    // A click while busy is ignored.
    tab.eval::<bool>(&format!("({SAVE}.click(), true)")).await;

    tab.wait_for(&format!(
        "!{SAVE}.classList.contains('ant-button--busy') && document.getElementById('bails-saved').textContent === '1'"
    ))
    .await;
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(problems(&html, "calling"), Vec::<String>::new(), "{html}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(server.ajax().len(), 1, "one call");
}
