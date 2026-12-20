//! A button outside the form it submits (#1153).

use bails::form::FeedbackPanel;
use bails::{
    App, Button, Component, ComponentExt, Container, EventContext, Form, Label, Mode, Page, PageContext, Result,
    TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/outside_buttons.html")]
struct PersonView;

#[derive(Default, Serialize, Deserialize)]
struct Person {
    name: String,
    city: String,
    term: String,
    log: Vec<String>,
}

fn log(entry: &'static str) -> impl Fn(&mut Person, &mut EventContext<'_>) + Send + Sync {
    move |person, cx| {
        person.log.push(format!("{entry}@{}", cx.path()));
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
            toolbar: Container::new(person_view::Toolbar {
                save: Button::new(log("save"))
                    .on_error(|_: &mut Person, cx| cx.warning("Nothing was saved."))
                    .submits("person"),
                cancel: Button::new(log("cancel")).skip_validation().submits("person"),
                locked: Button::new(log("locked"))
                    .submits("person")
                    .enabled_when(|_: &Person| false),
                hidden: Button::new(log("hidden"))
                    .submits("person")
                    .visible_when(|_: &Person| false),
                other: Button::new(log("other")).submits("search"),
            }),
            messages: FeedbackPanel::new(),
            log: Label::new(|person: &Person| format!("{}/{} {}", person.name, person.city, person.log.join(" "))),
            person: Form::new(person_view::Person {
                name: TextField::new(lens!(Person => name)).required(),
                address: Form::new(person_view::person::Address {
                    city: TextField::new(lens!(Person => city)),
                })
                .on_submit(log("address")),
            })
            .on_submit(log("person")),
            search: Form::new(person_view::Search {
                term: TextField::new(lens!(Person => term)),
                elsewhere: Button::new(log("elsewhere")).submits("person"),
            })
            .on_submit(log("search")),
            inner: Button::new(log("inner")).submits("person:address"),
        })
    }
}

async fn tester(javascript: bool) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<PersonPage>("/person")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PersonPage>(()).await;
    tester.set_javascript(javascript);
    tester
}

#[tokio::test]
async fn a_button_submits_the_form_it_names_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester.assert_attribute("toolbar:save", "form", "the-form");

        tester.form("person").submit_from("toolbar:save").await;
        tester
            .assert_feedback("messages", &["name is required.", "Nothing was saved."])
            .assert_text("log", "/");

        tester
            .form("person")
            .fill("name", "Ana")
            .fill("address:city", "Lima")
            .submit_from("toolbar:save")
            .await;
        tester
            .assert_feedback("messages", &[])
            .assert_text("log", "Ana/Lima save@toolbar:save address@person:address person@person");
    }
}

#[tokio::test]
async fn a_button_that_skips_the_checks_does_so_from_outside() {
    let mut tester = tester(true).await;

    tester.form("person").submit_from("toolbar:cancel").await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("log", "/ cancel@toolbar:cancel");
}

#[tokio::test]
async fn a_button_inside_another_form_submits_the_one_it_names() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("person")
            .fill("name", "Ana")
            .submit_from("search:elsewhere")
            .await;
        tester.assert_text(
            "log",
            "Ana/ elsewhere@search:elsewhere address@person:address person@person",
        );
    }

    // Its own form never runs it.
    let mut tester = tester(true).await;
    tester
        .fire_with("search", "submit", &[("term", "x"), ("elsewhere", "")])
        .await;
    tester.assert_text("log", "/ search@search");
}

#[tokio::test]
async fn a_form_inside_another_has_a_button_outside_both() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester.assert_attribute("inner", "form", "the-form");
        tester
            .form("person:address")
            .fill("city", "Lima")
            .submit_from("inner")
            .await;
        tester.assert_text("log", "/Lima inner@inner address@person:address");
    }
}

#[tokio::test]
async fn a_button_that_is_hidden_or_disabled_or_names_another_form_is_refused() {
    for button in [
        "toolbar:locked",
        "toolbar:hidden",
        "toolbar:other",
        "toolbar",
        "person:name",
        "gone",
        "..",
    ] {
        let mut tester = tester(true).await;
        let name = format!("~{button}");
        tester
            .fire_with("person", "submit", &[("name", "Ana"), (&name, "")])
            .await;
        assert_eq!(tester.status(), StatusCode::FORBIDDEN, "{button}");
    }
}
