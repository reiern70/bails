//! Handlers that give a future (#1150).

use bails::form::FeedbackPanel;
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, Error, ErrorKind, EventContext, Form, Handle, Label, Link, Mode,
    Page, PageContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const LOG: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();

#[template("templates/async_handlers.html")]
struct PersonView;

#[derive(Default, Serialize, Deserialize)]
struct Person {
    name: String,
    city: String,
    log: Vec<String>,
}

/// A handler that borrows the state and the context across an `.await`.
fn log(
    entry: &'static str,
) -> impl for<'a> Fn(&'a mut Person, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync {
    move |person, cx| {
        Box::pin(async move {
            person.log.push(format!("{entry}("));
            tokio::task::yield_now().await;
            person.log.push(format!("{})", cx.path()));
            cx.add(&LOG);
            cx.add(&MESSAGES);
        })
    }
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
            log: Label::new(|person: &Person| person.log.concat()).handle(LOG),
            messages: FeedbackPanel::new().handle(MESSAGES),
            load: Link::new_async(log("load")),
            broken: Link::new_async(|person: &mut Person, cx: &mut EventContext<'_>| {
                Box::pin(async move {
                    person.log.push("lost".to_owned());
                    tokio::task::yield_now().await;
                    cx.fail(Error::new(ErrorKind::NotFound, "no such person"));
                })
            }),
            form: Form::new(person_view::Form {
                name: TextField::new(lens!(Person => name)).required(),
                address: Form::new(person_view::form::Address {
                    city: TextField::new(lens!(Person => city)).on_update_async("change", log("city")),
                })
                .on_submit_async(log("address")),
                save: Button::new_async(log("save")).on_error_async(|_: &mut Person, cx: &mut EventContext<'_>| {
                    Box::pin(async move {
                        tokio::task::yield_now().await;
                        cx.warning("Nothing was saved.");
                        cx.add(&MESSAGES);
                    })
                }),
            })
            .on_error_async(|_, cx| {
                Box::pin(async move {
                    tokio::task::yield_now().await;
                    cx.warning("Try again.");
                })
            })
            .on_submit_async(log("form")),
            tick: Label::new(|_: &Person| "")
                .on_async("click", log("tick"))
                .submit_form_on_async("form", "keyup", log("keyup")),
        })
    }
}

async fn tester() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<PersonPage>("/person")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PersonPage>(()).await;
    tester
}

#[tokio::test]
async fn a_link_and_a_behavior_await_their_handlers() {
    let mut tester = tester().await;
    tester.click("load").await;
    tester.assert_text("log", "load(load)");
    tester.fire("tick", "click").await;
    tester.assert_text("log", "load(load)tick(tick)");
    tester
        .fire_with("form:address:city", "change", &[("address:city", "Lima")])
        .await;
    tester.assert_text("log", "load(load)tick(tick)city(form:address:city)");
}

#[tokio::test]
async fn a_submit_awaits_the_button_then_the_forms_the_innermost_first() {
    for javascript in [true, false] {
        let mut tester = tester().await;
        tester.set_javascript(javascript);
        tester.form("form").fill("name", "Ana").submit_with("save").await;
        tester
            .assert_feedback("messages", &[])
            .assert_text("log", "save(form:save)address(form:address)form(form)");
    }
}

#[tokio::test]
async fn an_event_that_submits_a_form_awaits_its_handler_first() {
    let mut tester = tester().await;
    tester.form("form").fill("name", "Ana").submit_by("tick", "keyup").await;
    tester.assert_text("log", "keyup(tick)address(form:address)form(form)");
}

#[tokio::test]
async fn a_refusal_awaits_the_button_then_the_form() {
    let mut tester = tester().await;
    tester.form("form").submit_with("save").await;
    tester
        .assert_feedback("messages", &["name is required.", "Nothing was saved.", "Try again."])
        .assert_text("log", "");
}

#[tokio::test]
async fn a_failure_after_an_await_keeps_nothing() {
    let mut tester = tester().await;
    tester.click("broken").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    tester.start::<PersonPage>(()).await;
    tester.assert_text("log", "");
}
