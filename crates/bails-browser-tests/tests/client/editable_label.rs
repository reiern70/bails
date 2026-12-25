//! A label edited in place (#1133) in a form: Enter saves it and gives it the focus back without sending the form,
//! Escape gives the change up, and leaving the field saves it, each with one call.

use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, EditableLabel, Form, Handle, Label, Mode, Page, PageContext, Result,
    TextField, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::text_of;

const SAID: Handle = Handle::new();

#[template("editable_label.html")]
struct PersonView;

#[derive(Default, Serialize, Deserialize)]
struct Person {
    name: String,
    editing: bool,
    said: String,
}

struct PersonPage;

impl Page for PersonPage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person::default())
    }

    fn build(_person: &Person) -> Box<dyn Component<Person>> {
        Box::new(PersonView {
            form: Form::new(person_view::Form {
                name: EditableLabel::new(
                    lens!(Person => editing),
                    |person: &Person| person.name.clone(),
                    TextField::new(lens!(Person => name)),
                )
                .on_save(|person: &mut Person, cx| {
                    person.said.push_str(&format!("[{}]", person.name));
                    cx.add(&SAID);
                }),
                send: Button::new(|person: &mut Person, cx| {
                    person.said.push_str("sent");
                    cx.add(&SAID);
                }),
            }),
            said: Label::new(|person: &Person| person.said.clone()).handle(SAID),
        })
    }
}

fn router() -> Router {
    Router::new().bails(
        App::builder()
            .mount::<PersonPage>("/person")
            .mode(Mode::Development)
            .build(),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn it_is_edited_with_the_keyboard_and_saved_when_it_is_left() {
    let server = Server::start(router()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/person")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let name = by_path("form:name");
    let element = format!("document.querySelector({name:?})");
    let focused = |tag: &str| format!("document.activeElement.matches('{tag}[id=\"bails-form:name\"]')");
    let said = |text: &str| format!("{} === '{text}'", text_of("said"));

    tab.eval::<bool>(&format!("({element}.focus(), true)")).await;
    tab.press("Enter").await;
    tab.wait_for(&focused("input")).await;
    tab.type_into(&name, "Ana").await;
    tab.press("Enter").await;
    tab.wait_for(&focused("button")).await;
    tab.wait_for(&said("[Ana]")).await;

    tab.press("Enter").await;
    tab.wait_for(&focused("input")).await;
    tab.type_into(&name, "Eva").await;
    tab.press("Escape").await;
    tab.wait_for(&focused("button")).await;

    tab.press("Enter").await;
    tab.wait_for(&focused("input")).await;
    tab.eval::<bool>("(document.activeElement.value = 'Leo', document.activeElement.blur(), true)")
        .await;
    tab.wait_for(&said("[Ana][Leo]")).await;
    tab.wait_for(&format!("{element}.localName === 'button'")).await;
    assert_eq!(server.ajax().len(), 6, "each key or leave sends one call");
    browser.close().await;
}
