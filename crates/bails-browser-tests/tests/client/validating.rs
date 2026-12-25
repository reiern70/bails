//! Checking input as the user types, and groups of choices, in a browser (#186, #211): a validating form shows what it
//! refuses once the user stopped typing, while the field keeps the focus and what was typed; a check box of a group
//! sends every box of the group that is checked, a radio button its own, and a list of several every option chosen
//! (#945).

use std::time::Duration;

use axum::Router;
use bails::form::{FeedbackPanel, Length};
use bails::{
    App, Button, CheckBoxMultipleChoice, Component, ComponentExt, Form, Handle, Label, ListMultipleChoice, Mode, Page,
    PageContext, RadioChoice, Result, TextField, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

const CHOSEN: Handle = Handle::new();
const SIGNUP_FEEDBACK: Handle = Handle::new();
const SIGNUP_NAME: Handle = Handle::new();
const SIGNUP_SAUCES: Handle = Handle::new();

#[template("validating.html")]
struct ValidatingView;

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    name: String,
    toppings: Vec<String>,
    size: String,
    sauces: Vec<String>,
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

struct ValidatingPage;

impl Page for ValidatingPage {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup::default())
    }

    fn build(_signup: &Signup) -> Box<dyn Component<Signup>> {
        Box::new(ValidatingView {
            signup: Form::new(validating_view::Signup {
                feedback: FeedbackPanel::new().handle(SIGNUP_FEEDBACK),
                name: TextField::new(lens!(Signup => name))
                    .required()
                    .validator(Length::min(3))
                    .handle(SIGNUP_NAME),
                toppings: CheckBoxMultipleChoice::new(lens!(Signup => toppings), |_: &Signup| {
                    strings(&["Cheese", "Olives", "Basil"])
                })
                .on_change(|_: &mut Signup, cx| cx.add(&CHOSEN)),
                size: RadioChoice::new(lens!(Signup => size), |_: &Signup| strings(&["S", "M", "L"]))
                    .on_change(|_: &mut Signup, cx| cx.add(&CHOSEN)),
                sauces: ListMultipleChoice::new(lens!(Signup => sauces), |_: &Signup| {
                    strings(&["Pesto", "Salt", "Chili"])
                })
                .on_change(|_: &mut Signup, cx| {
                    cx.add(&CHOSEN);
                    cx.add(&SIGNUP_SAUCES);
                })
                .handle(SIGNUP_SAUCES),
                save: Button::new(|_: &mut Signup, _| {}),
            })
            .validating(|_: &mut Signup, cx| {
                cx.add(&SIGNUP_FEEDBACK);
                cx.add(&SIGNUP_NAME);
            }),
            chosen: Label::new(|signup: &Signup| {
                format!(
                    "{} {} {}",
                    signup.toppings.join(","),
                    signup.size,
                    signup.sauces.join(",")
                )
            })
            .handle(CHOSEN),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder()
        .mount::<ValidatingPage>("/signup")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/signup")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_validating_form_shows_what_it_refuses_once_the_user_stopped_typing() {
    let (server, browser, tab) = open().await;
    let name = by_id("bails-signup:name");

    tab.type_into(&name, "Ab").await;
    tab.wait_for("document.getElementById('bails-signup:feedback').textContent.includes('at least 3 characters')")
        .await;

    let checks = server.ajax();
    assert_eq!(checks.len(), 1, "one check for what was typed together: {checks:#?}");
    assert_eq!(checks[0].event().as_deref(), Some("signup.validate"));
    assert_eq!(checks[0].field("name"), Some("Ab"));
    assert_eq!(tab.value(&name).await, "Ab");
    assert!(
        tab.eval::<bool>("document.activeElement.id === 'bails-signup:name'")
            .await,
        "the field keeps the focus"
    );
    assert!(
        tab.eval::<bool>("document.getElementById('bails-signup:name').getAttribute('aria-invalid') === 'true'")
            .await
    );

    tab.type_text("c").await;
    tab.wait_for("document.getElementById('bails-signup:feedback').textContent.trim() === ''")
        .await;
    assert_eq!(tab.value(&name).await, "Abc");
    assert!(
        tab.eval::<bool>("!document.getElementById('bails-signup:name').hasAttribute('aria-invalid')")
            .await
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_box_of_a_group_sends_every_box_of_the_group_that_is_checked() {
    let (server, browser, tab) = open().await;
    let chosen = by_id("bails-chosen");

    tab.click(&by_id("bails-signup:toppings.0")).await;
    tab.wait_for(&format!("{} === 'Cheese'", text(&chosen))).await;
    tab.click(&by_id("bails-signup:toppings.2")).await;
    tab.wait_for(&format!("{} === 'Cheese,Basil'", text(&chosen))).await;
    // The label of a box checks it too.
    tab.click("label[for='bails-signup:toppings.0']").await;
    tab.wait_for(&format!("{} === 'Basil'", text(&chosen))).await;
    tab.click(&by_id("bails-signup:size.1")).await;
    tab.wait_for(&format!("{} === 'Basil M'", text(&chosen))).await;

    tokio::time::sleep(Duration::from_millis(400)).await;
    let sent = server.ajax();
    assert!(
        sent.iter()
            .all(|exchange| exchange.event().as_deref() != Some("signup.validate")),
        "a group's own behavior answers its boxes, not the form's check: {sent:#?}"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_list_of_several_sends_every_option_chosen_and_keeps_them_when_updated() {
    let (_server, browser, tab) = open().await;
    let chosen = by_id("bails-chosen");
    let options = "[...document.getElementById('bails-signup:sauces').selectedOptions].map((o) => o.value).join()";

    tab.run("document.getElementById('bails-signup:sauces').focus()").await;
    tab.press("Home").await;
    tab.wait_for(&format!("{} === 'Pesto'", text(&chosen))).await;
    tab.press_shifted("End").await;
    tab.wait_for(&format!("{} === 'Pesto,Salt,Chili'", text(&chosen))).await;
    assert_eq!(tab.eval::<String>(options).await, "Pesto,Salt,Chili");
    tab.press("End").await;
    tab.wait_for(&format!("{} === 'Chili'", text(&chosen))).await;
    assert_eq!(tab.eval::<String>(options).await, "Chili");
    browser.close().await;
}

/// The trimmed text of the element `selector` names, as JavaScript.
fn text(selector: &str) -> String {
    format!("document.querySelector({selector:?}).textContent.trim()")
}
