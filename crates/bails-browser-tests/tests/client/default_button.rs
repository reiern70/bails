//! Enter in a field presses the form's default button (#947), though Cancel comes first: by Ajax, and without the
//! client; the hidden button that stands for it takes no room and no focus.

use axum::Router;
use bails::form::DEFAULT_BUTTON_CLASS;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, TextField, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Server, by_path};
use serde::{Deserialize, Serialize};

use crate::no_client::{open, text_of, without_client};

const SAID: Handle = Handle::new();

#[template("default_button.html")]
struct PersonView;

#[derive(Default, Serialize, Deserialize)]
struct Person {
    name: String,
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
                cancel: Button::new(|person: &mut Person, _| person.said = "cancelled".into()).skip_validation(),
                name: TextField::new(bails::lens!(Person => name)),
                save: Button::new(|person: &mut Person, cx| {
                    person.said = format!("saved {}", person.name);
                    cx.add(&SAID);
                }),
            })
            .default_button("save"),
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
async fn enter_presses_the_default_button_without_the_client_too() {
    let saved = format!("{} === 'saved Ana'", text_of("said"));

    let server = Server::start(without_client(router())).await;
    let (browser, tab) = open(&server, "/person").await;
    let small = format!(
        "(() => {{ const own = document.querySelector('.{DEFAULT_BUTTON_CLASS}'); \
         return own.offsetWidth <= 1 && own.offsetHeight <= 1 && own.tabIndex === -1; }})()"
    );
    assert!(tab.eval::<bool>(&small).await, "the hidden button takes no room");
    tab.type_into(&by_path("form:name"), "Ana").await;
    tab.press("Enter").await;
    tab.wait_for(&saved).await;
    browser.close().await;

    let server = Server::start(router()).await;
    let browser = bails_browser_tests::Browser::launch().await;
    let tab = browser.open(&server.url("/person")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.type_into(&by_path("form:name"), "Ana").await;
    tab.press("Enter").await;
    tab.wait_for(&saved).await;
    assert_eq!(server.ajax().len(), 1);
    browser.close().await;
}
