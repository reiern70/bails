//! The size of a form's input in a browser (#379): a text field's `maxlength` stops the user typing more than it
//! takes, and input longer than it takes that a script put there anyway is refused with the field's message, by Ajax,
//! with the form and what the other fields hold, not with the error page.

use axum::Router;
use bails::form::FeedbackPanel;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, TextField, lens,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

const FORM: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();
const SAVED: Handle = Handle::new();

#[template("input_size.html")]
struct InputSizeView;

#[derive(Default, Serialize, Deserialize)]
struct Person {
    name: String,
    age: Option<u32>,
    code: String,
    saves: u32,
}

struct InputSizePage;

impl Page for InputSizePage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person::default())
    }

    fn build(_person: &Person) -> Box<dyn Component<Person>> {
        Box::new(InputSizeView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            form: Form::new(input_size_view::Form {
                name: TextField::new(lens!(Person => name)).required(),
                age: TextField::new(lens!(Person => age)),
                code: TextField::new(lens!(Person => code)).max_length(6),
                save: Button::new(|person: &mut Person, cx| {
                    person.saves += 1;
                    cx.success("Saved.");
                    cx.add(&MESSAGES);
                    cx.add(&SAVED);
                })
                .with_markup_id(),
            })
            .on_error(|_: &mut Person, cx| {
                cx.add(&FORM);
                cx.add(&MESSAGES);
            })
            .handle(FORM),
            saved: Label::new(|person: &Person| format!("Saved {} times.", person.saves)).handle(SAVED),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<InputSizePage>("/person")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/person")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_fields_maxlength_stops_the_user_and_longer_input_a_script_puts_there_is_refused_with_its_message() {
    let (server, browser, tab) = open().await;
    let (name, age, code) = (
        by_id("bails-form:name"),
        by_id("bails-form:age"),
        by_id("bails-form:code"),
    );

    // The browser takes no more than the field's maxlength.
    assert_eq!(
        tab.eval::<u32>("document.getElementById('bails-form:age').maxLength")
            .await,
        4096
    );
    tab.type_into(&code, "12345678").await;
    assert_eq!(tab.value(&code).await, "123456");

    // A script is not stopped: the server refuses what is longer than the field takes, and keeps none of it.
    tab.type_into(&name, "Ana").await;
    tab.run("document.getElementById('bails-form:age').value = '1'.repeat(100000)")
        .await;
    tab.click(&by_id("bails-form:save")).await;
    tab.wait_for("document.getElementById('bails-messages').textContent.includes('at most 4096 characters')")
        .await;

    let ajax = server.ajax();
    let submit = ajax.last().expect("the submit went by Ajax");
    assert_eq!(submit.event().as_deref(), Some("form.submit"));
    assert_eq!(submit.field("age").map(str::len), Some(100_000));
    assert_eq!(submit.status.map(|status| status.as_u16()), Some(200));
    assert_eq!(
        tab.text(&by_id("bails-messages")).await.trim(),
        "age must be at most 4096 characters long."
    );
    assert_eq!(tab.value(&age).await, "");
    assert!(
        tab.eval::<bool>("document.getElementById('bails-form:age').getAttribute('aria-invalid') === 'true'")
            .await
    );
    assert_eq!(tab.value(&name).await, "Ana");
    assert_eq!(tab.value(&code).await, "123456");
    assert_eq!(tab.text(&by_id("bails-saved")).await, "Saved 0 times.");

    // Corrected, the form takes it.
    tab.type_into(&age, "30").await;
    tab.click(&by_id("bails-form:save")).await;
    tab.wait_for("document.getElementById('bails-saved').textContent === 'Saved 1 times.'")
        .await;
    browser.close().await;
}
