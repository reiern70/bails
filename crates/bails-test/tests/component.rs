//! A component tested alone, in a page of the tester's own (#1140).

use bails::form::{Form, TextField};
use bails::{App, Args, Component, ComponentExt, FeedbackPanel, Handle, Label, Link, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const COMPONENT_COUNT: Handle = Handle::new();

#[template("tests/templates/tally.html")]
struct Tally;

#[template("tests/templates/guest_panel.html")]
struct GuestPanel;

#[derive(Default, Serialize, Deserialize)]
struct Guest {
    name: String,
    saved: bool,
}

fn guest_panel() -> impl Component<Guest> {
    GuestPanel {
        messages: FeedbackPanel::new(),
        guest: Form::new(guest_panel::Guest {
            name: TextField::new(lens!(Guest => name)).required(),
        })
        .on_submit(|guest: &mut Guest, _cx| guest.saved = true),
        saved: Label::new(|guest: &Guest| guest.saved),
    }
}

#[tokio::test]
async fn a_component_is_clicked_and_reloaded_as_on_any_page() {
    let first = 4;
    let mut tester = Tester::start_component(first, move || Tally {
        count: Label::new(move |count: &u32| format!("{count} from {first}")).handle(COMPONENT_COUNT),
        more: Link::new(|count: &mut u32, cx| {
            *count += 1;
            cx.add(&COMPONENT_COUNT);
        }),
    })
    .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("component:count", "4 from 4");
    tester
        .click("component:more")
        .await
        .assert_updated("component:count")
        .assert_text("component:count", "5 from 4");
    tester.reload().await.assert_text("component:count", "5 from 4");
    tester
        .get("/component")
        .await
        .assert_text("component:count", "4 from 4");
}

#[tokio::test]
async fn its_form_is_filled_and_submitted() {
    let mut tester = Tester::start_component(Guest::default(), guest_panel).await;
    tester.form("component:guest").submit().await;
    tester.assert_text("component:saved", "false");
    tester
        .form("component:guest")
        .fill("name", "Ana")
        .submit()
        .await
        .assert_text("component:saved", "true");
}

#[tokio::test]
async fn it_runs_in_the_application_given() {
    let texts = Texts::builder().add("en", "greeting = Hello").build().unwrap();
    let app = App::builder().texts(texts);
    let tester = Tester::start_component_in(app, (), || Tally {
        count: Label::text("greeting", |_: &()| Args::new()),
        more: Link::new(|_: &mut (), _cx| {}),
    })
    .await;
    tester.assert_text("component:count", "Hello");
}
