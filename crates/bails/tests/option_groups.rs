//! The choices of a drop-down and of the list boxes in groups (#1156).

use bails::form::{ChoiceGroup, FeedbackPanel};
use bails::{
    App, Button, Component, DropDownChoice, Form, Label, ListChoice, ListMultipleChoice, Mode, Page, PageContext,
    Result, Text, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/option_groups.html")]
struct TripView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    to: String,
    from: String,
    over: Vec<String>,
}

fn cities(_: &Trip) -> Vec<String> {
    ["", "Lima", "Quito", "Oslo", "Bonn", "Cusco"]
        .map(str::to_owned)
        .to_vec()
}

fn continent(city: &str) -> Option<ChoiceGroup> {
    match city {
        "" => None,
        "Oslo" | "Bonn" => Some(ChoiceGroup::new(Text::new("europe").with("count", 2)).disabled()),
        _ => Some(ChoiceGroup::new("A & B")),
    }
}

struct TripPage;

impl Page for TripPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip {
            from: "Oslo".to_owned(),
            over: vec!["Bonn".to_owned()],
            ..Trip::default()
        })
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            messages: FeedbackPanel::new(),
            trip: Label::new(|trip: &Trip| format!("{} {} {}", trip.to, trip.from, trip.over.join(","))),
            form: Form::new(trip_view::Form {
                to: DropDownChoice::new(lens!(Trip => to), cities).groups(|city: &String| continent(city)),
                from: ListChoice::new(lens!(Trip => from), cities)
                    .groups(|city: &String| continent(city))
                    .required(),
                over: ListMultipleChoice::new(lens!(Trip => over), cities)
                    .groups(|city: &String| continent(city))
                    .disabled_when(|_: &Trip, city: &String| city == "Quito"),
                save: Button::new(|_: &mut Trip, _| {}),
            }),
        })
    }
}

async fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "europe = Europe ({ $count })")
        .default_language("en")
        .build()
        .unwrap();
    let app = App::builder()
        .mode(Mode::Development)
        .texts(texts)
        .mount::<TripPage>("/trip")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TripPage>(()).await;
    tester
}

#[tokio::test]
async fn choices_next_to_each_other_in_the_same_group_share_an_optgroup() {
    let tester = tester().await;

    let html = tester.element("form:to").unwrap().html().to_owned();
    let groups = concat!(
        r#"<option value="" selected=""></option>"#,
        r#"<optgroup label="A &amp; B"><option value="Lima">Lima</option><option value="Quito">Quito</option></optgroup>"#,
        r#"<optgroup label="Europe (2)" disabled=""><option value="Oslo" disabled="">Oslo</option>"#,
        r#"<option value="Bonn" disabled="">Bonn</option></optgroup>"#,
        r#"<optgroup label="A &amp; B"><option value="Cusco">Cusco</option></optgroup>"#,
    );
    assert!(html.contains(groups), "{html}");
    for list in ["form:from", "form:over"] {
        let html = tester.element(list).unwrap().html().to_owned();
        assert_eq!(html.matches("<optgroup").count(), 3, "{html}");
        assert_eq!(html.matches("</optgroup>").count(), 3, "{html}");
    }
}

#[tokio::test]
async fn a_choice_of_a_disabled_group_is_refused_unless_the_state_holds_it() {
    let mut tester = tester().await;
    // The browser sends no disabled option: the list boxes keep those they hold.
    tester
        .form("form")
        .select("to", "Cusco")
        .select_many("over", &["Lima"])
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &[])
        .assert_text("trip", "Cusco Oslo Lima,Bonn");

    for (field, value) in [("to", "Oslo"), ("from", "Bonn"), ("over", "Oslo"), ("over", "Quito")] {
        tester
            .fire_with("form", "submit", &[(field, value), ("save", "")])
            .await;
        tester.assert_feedback("messages", &[&format!("{field} must be one of the choices.")]);
    }
}
