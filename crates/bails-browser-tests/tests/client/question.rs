//! The questions before an action (#1858) in a browser: a click on a link, a button or a submit goes once the user
//! confirmed it, and never reaches the server otherwise.

use antilia_widgets::{ConfirmExt, Question, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Link, Mode, Page, PageContext, Result, Texts, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

const SHOWN: Handle = Handle::new();

#[template("question_page.html")]
struct QuestionView;

#[derive(Serialize, Deserialize)]
struct Board {
    shapes: u32,
    saved: u32,
}

struct QuestionPage;

impl Page for QuestionPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board { shapes: 3, saved: 0 })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(QuestionView {
            shown: Label::new(|board: &Board| format!("{} shapes, saved {}", board.shapes, board.saved)).handle(SHOWN),
            remove: Link::new(|board: &mut Board, cx| {
                board.shapes -= 1;
                cx.add(&SHOWN);
            })
            .confirm(
                Question::new(|board: &Board| format!("Remove <b>one</b> of {}?", board.shapes))
                    .title(|_: &Board| "Remove")
                    .buttons(|_: &Board| "Yes, remove", |_: &Board| "Keep"),
            ),
            form: Form::new(question_view::Form {
                save: Button::new(|_: &mut Board, _| {}).confirm(Question::new(|_: &Board| "Save it?")),
            })
            .on_submit(|board: &mut Board, _| board.saved += 1),
        })
    }
}

async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<QuestionPage>("/question")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/question")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    (server, browser, tab)
}

const SHOWN_TEXT: &str = "byPath('shown').textContent";
const OPEN: &str = "document.querySelector('dialog.antilia-question[open]') !== null";
const CLOSED: &str = "document.querySelector('dialog.antilia-question') === null";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_click_goes_once_the_user_confirmed_it() {
    let (_server, _browser, tab) = page().await;

    tab.click(&by_path("remove")).await;
    tab.wait_for(OPEN).await;
    // The message is text, whatever it holds.
    assert_eq!(
        tab.eval::<Vec<String>>(
            "['.modal-dialog-title', '.modal-dialog-body', 'button:first-of-type', 'button:last-of-type'] \
             .map((part) => document.querySelector(`dialog.antilia-question ${part}`).textContent)"
        )
        .await,
        ["Remove", "Remove <b>one</b> of 3?", "Keep", "Yes, remove"]
    );
    // The focus is on the button that does nothing.
    assert_eq!(tab.eval::<String>("document.activeElement.textContent").await, "Keep");
    tab.click("dialog.antilia-question button:first-of-type").await;
    tab.wait_for(CLOSED).await;
    assert_eq!(tab.eval::<String>(SHOWN_TEXT).await, "3 shapes, saved 0");

    // Asked again, and confirmed; the link stays one that asks.
    for left in [2, 1] {
        tab.click(&by_path("remove")).await;
        tab.wait_for(OPEN).await;
        tab.click("dialog.antilia-question button:last-of-type").await;
        tab.wait_for(&format!("{SHOWN_TEXT} === '{left} shapes, saved 0'"))
            .await;
        tab.wait_for(CLOSED).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_submit_waits_for_its_question_too() {
    let (_server, _browser, tab) = page().await;

    // As Enter in a field submits, by the form's button.
    tab.run("byPath('form').requestSubmit(byPath('form:save'))").await;
    tab.wait_for(OPEN).await;
    assert_eq!(
        tab.eval::<Vec<String>>(
            "[...document.querySelectorAll('dialog.antilia-question button')].map((button) => button.textContent)"
        )
        .await,
        ["Cancel", "Confirm"]
    );
    tab.click("dialog.antilia-question button:last-of-type").await;
    tab.wait_for(&format!(
        "document.readyState === 'complete' && {SHOWN_TEXT} === '3 shapes, saved 1'"
    ))
    .await;
}
