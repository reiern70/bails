//! Fields named by a model of the state (#1382).

use bails::form::{Equal, FeedbackPanel, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, Form, Keyed, ListView, Mode, Page, PageContext, Result, Text, TextField,
    Texts, keys, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/field_labels.html")]
struct SurveyView;

#[derive(Serialize, Deserialize)]
struct Survey {
    first: String,
    second: String,
    code: String,
    plain: String,
    questions: Vec<Question>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Question {
    id: u32,
    text: String,
    answer: String,
}

impl Keyed for Question {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

impl Survey {
    fn question(&self, id: u32) -> &str {
        let question = self.questions.iter().find(|question| question.id == id);
        question.map_or("", |question| &question.text)
    }
}

struct SurveyPage;

impl Page for SurveyPage {
    type Params = ();
    type State = Survey;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Survey> {
        let question = |id, text: &str| Question {
            id,
            text: text.to_owned(),
            answer: String::new(),
        };
        Ok(Survey {
            first: String::new(),
            second: String::new(),
            code: String::new(),
            plain: String::new(),
            questions: vec![question(7, "How old are you?"), question(8, "Cats & <dogs>?")],
        })
    }

    fn build(_survey: &Survey) -> Box<dyn Component<Survey>> {
        Box::new(SurveyView {
            messages: FeedbackPanel::new(),
            form: Form::new(survey_view::Form {
                first: TextField::new(lens!(Survey => first)).label(|_: &Survey| "The first"),
                second: TextField::new(lens!(Survey => second)),
                code: TextField::new(lens!(Survey => code))
                    .required()
                    .label(|survey: &Survey| Text::new("nth").with("n", survey.questions.len()))
                    .on_update("change", |_: &mut Survey, _| {}),
                plain: TextField::new(lens!(Survey => plain)).required(),
                questions: ListView::new(keys(lens!(Survey => questions)), |key: u32| {
                    survey_view::form::Questions {
                        answer: TextField::new(lens!(Survey => questions[key].answer))
                            .required()
                            .label(move |survey: &Survey| survey.question(key).to_owned()),
                    }
                }),
                save: Button::new(|_: &mut Survey, _| {}),
            })
            .validator(Equal::new(lens!(Survey => first), lens!(Survey => second), "second").other("first"))
            .validator(|survey: &Survey| match survey.first.as_str() {
                "named" => Err(ValidationError::new("clash").with_label("other", "code")),
                _ => Ok(()),
            }),
        })
    }
}

async fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "nth = Code { $n }\nclash = Not with { $other }.\n")
        .add_template("field_labels", "en", "form-plain-label = By path")
        .build()
        .expect("the texts are right");
    let app = App::builder()
        .mode(Mode::Development)
        .texts(texts)
        .mount::<SurveyPage>("/survey")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SurveyPage>(()).await;
    tester
}

#[tokio::test]
async fn a_message_names_its_field_and_another_one_by_their_labels() {
    let mut tester = tester().await;
    tester.form("form").submit_with("save").await;
    tester.assert_feedback(
        "messages",
        &[
            "Code 2 is required.",
            "By path is required.",
            "How old are you? is required.",
            "Cats & <dogs>? is required.",
        ],
    );

    tester
        .form("form")
        .fill("first", "named")
        .fill("second", "other")
        .fill("code", "1")
        .fill("plain", "1")
        .fill("questions:7:answer", "1")
        .fill("questions:8:answer", "1")
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "messages",
        &["second must be the same as The first.", "Not with Code 2."],
    );
}

#[tokio::test]
async fn a_field_s_ajax_behavior_names_it_by_its_label() {
    let mut tester = tester().await;
    tester.fire_with("form:code", "change", &[("code", "")]).await;
    tester.assert_feedback("messages", &["Code 2 is required."]);
}

#[tokio::test]
async fn an_empty_label_for_a_field_writes_what_names_it() {
    let tester = tester().await;
    for label in [
        r#"<label for="bails-form:first">The first</label>"#,
        r#"<label for="bails-form:second">Written</label>"#,
        r#"for="bails-form:code">Code 2</label>"#,
        r#"for="bails-form:plain">By path</label>"#,
        r#"for="bails-form:questions:7:answer">How old are you?</label>"#,
        r#"for="bails-form:questions:8:answer">Cats &amp; &lt;dogs&gt;?</label>"#,
    ] {
        tester.assert_contains(label);
    }
}
