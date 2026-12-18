//! A form's default button (#947), which Enter presses wherever the markup has it, as Wicket's `Form#setDefaultButton`.

use bails::form::DEFAULT_BUTTON_CLASS;
use bails::{
    App, Button, Component, ComponentExt, Container, Form, Label, Mode, Page, PageContext, Result, TextField, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/default_button.html")]
struct PersonView;

/// The names of the default buttons, and the button hidden and the one disabled, with what the buttons said.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Person {
    default: String,
    inner: String,
    hidden: String,
    disabled: String,
    name: String,
    city: String,
    said: String,
}

struct PersonPage;

impl Page for PersonPage {
    type Params = Person;
    type State = Person;

    async fn init(person: Person, _cx: &PageContext<'_>) -> Result<Person> {
        Ok(person)
    }

    fn build(person: &Person) -> Box<dyn Component<Person>> {
        let mut address = Form::new(person_view::person::Address {
            clear: Button::new(|person: &mut Person, _| person.said += "clear ").skip_validation(),
            city: TextField::new(lens!(Person => city)),
            find: Button::new(|person: &mut Person, _| person.said += "find "),
        })
        .on_submit(|person: &mut Person, _| person.said += "address ");
        if !person.inner.is_empty() {
            address = address.default_button(person.inner.as_str());
        }
        Box::new(PersonView {
            said: Label::new(|person: &Person| format!("{}{} {}", person.said, person.name, person.city)),
            person: Form::new(person_view::Person {
                cancel: Button::new(|person: &mut Person, _| person.said += "cancel ").skip_validation(),
                actions: Container::new(person_view::person::Actions {
                    save: Button::new(|person: &mut Person, _| person.said += "save ")
                        .posts_page()
                        .visible_when(|person: &Person| person.hidden != "save")
                        .enabled_when(|person: &Person| person.disabled != "save"),
                }),
                name: TextField::new(lens!(Person => name)).required(),
                address,
            })
            .default_button(person.default.as_str())
            .on_submit(|person: &mut Person, _| person.said += "person "),
        })
    }
}

async fn started(person: Person) -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<PersonPage>("/person")
            .build(),
    );
    tester.start::<PersonPage>(person).await;
    tester
}

fn person(default: &str, inner: &str) -> Person {
    Person {
        default: default.to_owned(),
        inner: inner.to_owned(),
        ..Person::default()
    }
}

#[tokio::test]
async fn the_form_writes_a_hidden_button_with_the_submit_of_the_named_one_before_its_controls() {
    let tester = started(person("actions:save", "find")).await;

    tester
        .assert_contains(&format!(
            "<button type=\"submit\" class=\"{DEFAULT_BUTTON_CLASS}\" tabindex=\"-1\" aria-hidden=\"true\" \
             value=\"&quot;1&quot;\" formnovalidate name=\"actions:save\" data-bails-page-submit=\"\"></button>"
        ))
        .assert_contains("/_bails/form-");
    let html = tester.html();
    let hidden: Vec<usize> = html.match_indices(DEFAULT_BUTTON_CLASS).map(|(at, _)| at).collect();
    assert_eq!(hidden.len(), 2);
    assert!(hidden[0] < html.find("Cancel").unwrap());
    let inner = &html[hidden[1]..];
    assert!(hidden[1] < html.find("Clear").unwrap());
    let inner = &inner[..inner.find('>').unwrap()];
    for attribute in [" value=\"Find\"", " name=\"address:find\"", " formaction=\""] {
        assert!(inner.contains(attribute), "{inner}");
    }
}

#[tokio::test]
async fn enter_is_a_press_of_the_named_button_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = started(person("actions:save", "find")).await;
        tester.set_javascript(javascript);
        tester.form("person").fill("name", "Ana").submit().await;
        tester.assert_text("said", "save address person Ana");

        tester.form("person:address").fill("city", "Lima").submit().await;
        tester.assert_text("said", "save address person find address Ana Lima");
    }

    // One that skips validation skips it: the required name is missing.
    let mut tester = started(person("cancel", "")).await;
    tester.form("person").submit().await;
    tester.assert_text("said", "cancel");
}

#[tokio::test]
async fn a_default_button_the_user_cannot_press_is_an_error() {
    let hidden = Person {
        hidden: "save".to_owned(),
        ..person("actions:save", "")
    };
    let disabled = Person {
        disabled: "save".to_owned(),
        ..person("actions:save", "")
    };
    for (person, button) in [
        (hidden, "person:actions:save"),
        (disabled, "person:actions:save"),
        (person("save", ""), "person:save"),
        (person("name", ""), "person:name"),
        (person("address:find", "find"), "person:address:find"),
        (person("cancel", "cancel"), "person:address:cancel"),
    ] {
        let params = serde_urlencoded::to_string(&person).unwrap();
        let mut tester = started(self::person("cancel", "")).await;
        tester.get(&format!("/person?{params}")).await;
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains(&format!("the default button `{button}` of the form at "));
    }
}
