//! What an event sends of a field stays in the tester's page (#1891), as in a browser, where the user filled it in.

use bails::{
    App, CheckBox, CheckBoxMultipleChoice, Component, ComponentExt, DropDownChoice, Form, Handle, Label, Mode, Page,
    PageContext, RadioChoice, Result, TextArea, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const HEARD: Handle = Handle::new();
const NAME: Handle = Handle::new();

#[template("tests/templates/kept_input.html")]
struct LineView;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Line {
    sip: bool,
    name: String,
    note: String,
    country: String,
    size: String,
    extras: Vec<String>,
    heard: u32,
}

fn some(_: &Line) -> Vec<String> {
    ["", "A", "B", "C"].map(str::to_owned).to_vec()
}

struct LinePage;

impl Page for LinePage {
    type Params = ();
    type State = Line;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Line> {
        Ok(Line {
            extras: vec!["A".to_owned()],
            ..Line::default()
        })
    }

    fn build(_line: &Line) -> Box<dyn Component<Line>> {
        fn hear(line: &mut Line, cx: &mut bails::EventContext<'_>) {
            line.heard += 1;
            cx.add(&HEARD);
        }
        Box::new(LineView {
            form: Form::new(line_view::Form {
                sip: CheckBox::new(lens!(Line => sip)).on_update("change", hear),
                name: TextField::new(lens!(Line => name))
                    .on_update("change", |line: &mut Line, cx| {
                        line.name = line.name.to_uppercase();
                        cx.add(&NAME);
                    })
                    .handle(NAME),
                note: TextArea::new(lens!(Line => note)).on_update("change", hear),
                country: DropDownChoice::new(lens!(Line => country), some).on_update("change", hear),
                size: RadioChoice::new(lens!(Line => size), some).on_update("change", hear),
                extras: CheckBoxMultipleChoice::new(lens!(Line => extras), some).on_update("change", hear),
                heard: Label::new(|line: &Line| line.heard).handle(HEARD),
            }),
        })
    }
}

async fn started() -> Tester {
    let app = App::builder().mount::<LinePage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.start::<LinePage>(()).await;
    tester
}

#[tokio::test]
async fn the_form_sends_what_each_field_was_changed_to() {
    let mut tester = started().await;
    for (field, value) in [
        ("sip", "on"),
        ("note", "a <b>\nc"),
        ("country", "B"),
        ("size", "C"),
        ("extras", "B"),
    ] {
        tester
            .fire_with(&format!("form:{field}"), "change", &[(field, value)])
            .await;
    }
    let changed = tester.state::<LinePage>();
    assert_eq!(changed.heard, 5);
    tester
        .assert_attribute("form:sip", "checked", "")
        .assert_value("form:note", "a <b>\nc")
        .assert_value("form:country", "B");

    tester.form("form").submit().await;
    let sent = tester.state::<LinePage>();
    assert_eq!(sent, changed);
    assert!(sent.sip);
    assert_eq!(
        (sent.note.replace("\r\n", "\n").as_str(), sent.country.as_str()),
        ("a <b>\nc", "B")
    );
    assert_eq!((sent.size.as_str(), sent.extras), ("C", vec!["B".to_owned()]));
}

#[tokio::test]
async fn a_box_whose_change_sends_nothing_is_unchecked() {
    let mut tester = started().await;
    tester.fire_with("form:sip", "change", &[("sip", "on")]).await;
    tester.fire("form:sip", "change").await;
    tester.fire("form:extras", "change").await;
    tester.assert_no_attribute("form:sip", "checked");
    tester.form("form").submit().await;
    let sent = tester.state::<LinePage>();
    assert!(!sent.sip);
    assert_eq!(sent.extras, Vec::<String>::new());
}

#[tokio::test]
async fn an_answer_that_renders_the_field_says_what_it_holds() {
    let mut tester = started().await;
    tester
        .fire_with("form:name", "change", &[("name", "ana")])
        .await
        .assert_updated("form:name")
        .assert_value("form:name", "ANA");
}
