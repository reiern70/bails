//! The validators of the choice fields and the check box (#1148), as any `FormComponent` of Wicket takes them.

use bails::form::{Count, FeedbackPanel, ValidationError, Validator};
use bails::{
    App, Button, Check, CheckBox, CheckBoxMultipleChoice, CheckGroup, Component, ComponentExt, DropDownChoice, Form,
    Handle, Label, ListChoice, ListMultipleChoice, Mode, Page, PageContext, Radio, RadioChoice, RadioGroup, Result,
    lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const MESSAGES: Handle = Handle::new();
const SUMMARY: Handle = Handle::new();

#[template("templates/choice_validators.html")]
struct TalkView;

#[derive(Default, Serialize, Deserialize)]
struct Talk {
    online: bool,
    track: String,
    room: String,
    length: String,
    level: String,
    topics: Vec<String>,
    days: Vec<String>,
    tools: Vec<String>,
    saved: u32,
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

/// Refuses one value.
fn not(refused: &'static str) -> impl Fn(&String) -> std::result::Result<(), ValidationError> + Send + Sync {
    move |value| {
        if value == refused {
            Err(ValidationError::text(format!("Not {refused}.")))
        } else {
            Ok(())
        }
    }
}

/// Refuses `b` with the request's context alone, as a field asks it.
struct InContext;

impl Validator<String> for InContext {
    fn validate(&self, _value: &String) -> std::result::Result<(), ValidationError> {
        Ok(())
    }

    fn validate_in(&self, value: &String, cx: &PageContext<'_>) -> std::result::Result<(), ValidationError> {
        if value == "b" {
            let path = cx.field_path().map(ToString::to_string).unwrap_or_default();
            Err(ValidationError::text(format!("Closed at {path}.")))
        } else {
            Ok(())
        }
    }
}

struct TalkPage;

impl Page for TalkPage {
    type Params = ();
    type State = Talk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Talk> {
        Ok(Talk::default())
    }

    fn build(_talk: &Talk) -> Box<dyn Component<Talk>> {
        let choices = |_: &Talk| strings(&["", "a", "b", "c"]);
        let several = |_: &Talk| strings(&["a", "b", "c"]);
        Box::new(TalkView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            summary: Label::new(|talk: &Talk| {
                format!(
                    "{} {:?} {:?} {:?} {}",
                    talk.online, talk.track, talk.topics, talk.tools, talk.saved
                )
            })
            .handle(SUMMARY),
            talk: Form::new(talk_view::Talk {
                online: CheckBox::new(lens!(Talk => online)).validator(|online: &bool| {
                    if *online {
                        Err(ValidationError::text("On site only."))
                    } else {
                        Ok(())
                    }
                }),
                // The second is asked only when the first takes the choice.
                track: DropDownChoice::new(lens!(Talk => track), choices)
                    .validator(not("b"))
                    .validator(|track: &String| {
                        assert_ne!(track, "b");
                        assert_ne!(track, "");
                        not("c")(track)
                    })
                    .on_update("change", |_: &mut Talk, cx| cx.add(&SUMMARY))
                    .on_update_error(|_: &mut Talk, cx| cx.add(&MESSAGES)),
                room: ListChoice::new(lens!(Talk => room), choices).validator(InContext),
                length: RadioChoice::new(lens!(Talk => length), choices).validator(not("b")),
                level: RadioGroup::new(
                    lens!(Talk => level),
                    talk_view::talk::Level {
                        easy: Radio::new("easy".to_owned()),
                        hard: Radio::new("hard".to_owned()),
                    },
                )
                .validator(not("hard")),
                topics: CheckBoxMultipleChoice::new(lens!(Talk => topics), several).validator(Count::between(2, 2)),
                days: ListMultipleChoice::new(lens!(Talk => days), several).validator(Count::max(1)),
                tools: CheckGroup::new(
                    lens!(Talk => tools),
                    talk_view::talk::Tools {
                        pen: Check::new("pen".to_owned()),
                        mic: Check::new("mic".to_owned()),
                    },
                )
                .validator(Count::min(2)),
                save: Button::new(|talk: &mut Talk, _| talk.saved += 1),
            }),
        })
    }
}

async fn started() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<TalkPage>("/talk")
            .build(),
    );
    tester.start::<TalkPage>(()).await;
    tester
}

#[tokio::test]
async fn each_choice_field_refuses_what_its_validators_refuse() {
    let mut tester = started().await;
    tester
        .fire_with(
            "talk",
            "submit",
            &[
                ("online", "on"),
                ("track", "b"),
                ("room", "b"),
                ("length", "b"),
                ("level", "hard"),
                ("topics", "a"),
                ("days", "a"),
                ("days", "b"),
                ("tools", "pen"),
                ("save", ""),
            ],
        )
        .await;

    tester
        .assert_feedback(
            "messages",
            &[
                "On site only.",
                "Not b.",
                "Closed at talk:room.",
                "Not b.",
                "Not hard.",
                "topics takes between 2 and 2 choices.",
                "days takes at most 1 choice.",
                "tools takes at least 2 choices.",
            ],
        )
        .assert_attribute("talk:topics", "aria-invalid", "true")
        .assert_text("summary", "false \"\" [] [] 0");
}

#[tokio::test]
async fn what_they_take_is_written_and_no_choice_is_not_checked() {
    let mut tester = started().await;
    tester.fire_with("talk", "submit", &[("track", ""), ("save", "")]).await;
    tester.assert_text("summary", "false \"\" [] [] 1");

    tester
        .fire_with(
            "talk",
            "submit",
            &[
                ("track", "a"),
                ("topics", "a"),
                ("topics", "c"),
                ("tools", "pen"),
                ("tools", "mic"),
                ("save", ""),
            ],
        )
        .await;
    tester.assert_text("summary", "false \"a\" [\"a\", \"c\"] [\"pen\", \"mic\"] 2");
}

#[tokio::test]
async fn an_ajax_behavior_of_the_field_asks_them_too() {
    let mut tester = started().await;
    tester.fire_with("talk:track", "change", &[("track", "c")]).await;
    tester.assert_feedback("messages", &["Not c."]);

    tester.fire_with("talk:track", "change", &[("track", "a")]).await;
    tester
        .assert_updated("summary")
        .assert_text("summary", "false \"a\" [] [] 0");
}
