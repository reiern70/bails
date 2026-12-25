//! A label edited in place (#1133).

use bails::{
    App, Component, ComponentExt, DropDownChoice, EditableLabel, FeedbackPanel, Handle, Label, Mode, Page, PageContext,
    Result, TextArea, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const FEEDBACK: Handle = Handle::new();
const SAID: Handle = Handle::new();

#[template("templates/editable.html")]
struct PersonView;

#[derive(Serialize, Deserialize)]
struct Person {
    name: String,
    notes: String,
    size: u8,
    locked: bool,
    editing_name: bool,
    editing_notes: bool,
    editing_size: bool,
    said: String,
}

struct PersonPage;

impl Page for PersonPage {
    type Params = ();
    type State = Person;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person {
            name: "Ana <b>".into(),
            notes: String::new(),
            size: 1,
            locked: false,
            editing_name: false,
            editing_notes: false,
            editing_size: false,
            said: String::new(),
        })
    }

    fn build(_person: &Person) -> Box<dyn Component<Person>> {
        Box::new(PersonView {
            feedback: FeedbackPanel::new().handle(FEEDBACK),
            name: EditableLabel::new(
                lens!(Person => editing_name),
                |person: &Person| person.name.clone(),
                TextField::new(lens!(Person => name)).required(),
            )
            .on_save(|person: &mut Person, cx| {
                person.said = format!("saved {}", person.name);
                person.locked = person.name == "lock";
                cx.add(&SAID);
                cx.add(&FEEDBACK);
            })
            .on_error(|_, cx| cx.add(&FEEDBACK))
            .enabled_when(|person: &Person| !person.locked),
            notes: EditableLabel::new(
                lens!(Person => editing_notes),
                |person: &Person| person.notes.clone(),
                TextArea::new(lens!(Person => notes)).required_when(|person: &Person| person.size == 3),
            )
            .empty_text(|_: &Person| "Add notes")
            .on_save_async(|person: &mut Person, cx| {
                Box::pin(async move {
                    tokio::task::yield_now().await;
                    person.said = format!("noted {}", person.notes);
                    cx.add(&SAID);
                })
            })
            .on_error_async(|_, cx| {
                Box::pin(async move {
                    tokio::task::yield_now().await;
                    cx.add(&FEEDBACK);
                })
            }),
            size: EditableLabel::new(
                lens!(Person => editing_size),
                |person: &Person| format!("size {}", person.size),
                DropDownChoice::new(lens!(Person => size), |_: &Person| vec![1, 2, 3]),
            ),
            said: Label::new(|person: &Person| person.said.clone()).handle(SAID),
        })
    }
}

async fn started() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<PersonPage>("/person")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PersonPage>(()).await;
    tester
}

fn tag(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the component is shown").name().to_owned()
}

#[tokio::test]
async fn a_closed_label_is_a_button_with_its_text() {
    let tester = started().await;
    assert_eq!(tag(&tester, "name"), "button");
    tester
        .assert_text("name", "Ana <b>")
        .assert_attribute("name", "type", "button")
        .assert_attribute("name", "class", "wide bails-editable-label")
        .assert_attribute("name", "aria-label", "Name & co: Ana <b>")
        .assert_no_attribute("name", "placeholder")
        .assert_no_attribute("name", "name")
        .assert_contains("Ana &lt;b&gt;</button>")
        .assert_text("notes", "Add notes")
        .assert_no_attribute("notes", "rows")
        .assert_attribute("notes", "class", "bails-editable-label bails-editable-label-empty");
}

#[tokio::test]
async fn a_click_opens_it_and_a_save_closes_it_with_the_new_value() {
    let mut tester = started().await;
    tester.click("name").await;
    tester
        .assert_updated("name")
        .assert_focus("name")
        .assert_value("name", "Ana <b>");
    assert_eq!(tag(&tester, "name"), "input");
    tester
        .assert_attribute("name", "data-bails-editor", "")
        .assert_attribute("name", "aria-label", "Name & co")
        .assert_not_updated("notes");
    tester.reload().await;
    assert_eq!(tag(&tester, "name"), "input", "the page's state holds it open");

    tester.fire_with("name", "save", &[("name", " Eva ")]).await;
    assert_eq!(tag(&tester, "name"), "button");
    tester.assert_text("name", "Eva").assert_text("said", "saved Eva");
}

#[tokio::test]
async fn a_refused_value_stays_in_the_editor_with_its_message_until_it_is_given_up() {
    let mut tester = started().await;
    tester.click("name").await;
    tester.fire_with("name", "save", &[("name", "  ")]).await;
    assert_eq!(tag(&tester, "name"), "input");
    tester
        .assert_attribute("name", "aria-invalid", "true")
        .assert_attribute("name", "value", "  ")
        .assert_feedback("feedback", &["name is required."])
        .assert_text("said", "");

    tester.fire("name", "cancel").await;
    assert_eq!(tag(&tester, "name"), "button");
    tester.assert_text("name", "Ana <b>");
}

#[tokio::test]
async fn a_text_area_and_a_drop_down_edit_too() {
    let mut tester = started().await;
    tester.click("notes").await;
    assert_eq!(tag(&tester, "notes"), "textarea");
    tester.fire_with("notes", "save", &[("notes", "one\r\ntwo")]).await;
    assert_eq!(tag(&tester, "notes"), "button");
    tester.assert_contains("two</button>").assert_updated("said");
    tester.assert_contains("noted one");

    tester.click("size").await;
    assert_eq!(tag(&tester, "size"), "select");
    tester.fire_with("size", "save", &[("size", "9")]).await;
    assert_eq!(tag(&tester, "size"), "select", "no choice is refused");
    tester.fire_with("size", "save", &[("size", "3")]).await;
    tester.assert_text("size", "size 3");

    tester.click("notes").await;
    tester.assert_attribute("notes", "aria-required", "true");
    tester.fire_with("notes", "save", &[("notes", "")]).await;
    assert_eq!(tag(&tester, "notes"), "textarea", "a rule of the state requires it");
    tester
        .assert_feedback("feedback", &["notes is required."])
        .assert_updated("feedback");
}

#[tokio::test]
async fn disabled_it_is_text_alone_though_it_was_open() {
    let mut tester = started().await;
    tester.click("name").await;
    tester.fire_with("name", "save", &[("name", "lock")]).await;
    assert_eq!(tag(&tester, "name"), "span");
    tester
        .assert_text("name", "lock")
        .assert_no_attribute("name", "type")
        .assert_no_attribute("name", "data-bails-on-click");
}
