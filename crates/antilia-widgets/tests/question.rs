//! The question before an action (#1858): the texts of the state and of the page's language in the attribute the module
//! reads, and nothing on a component that takes no click.

use antilia_widgets::{ConfirmExt, Question, WidgetTextsExt, WidgetsExt};
use bails::{App, Component, Label, Link, Mode, Page, PageContext, Result, Text, Texts, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[template("templates/question.html")]
struct QuestionView;

#[derive(Serialize, Deserialize)]
struct Board {
    shapes: u32,
}

struct BoardPage;

fn clear() -> impl Component<Board> {
    Link::new(|board: &mut Board, _| board.shapes = 0)
}

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board { shapes: 3 })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(QuestionView {
            shapes: Label::new(|board: &Board| board.shapes),
            clear: clear().confirm(
                Question::new(|board: &Board| Text::new("clear-question").with("count", board.shapes))
                    .title(|board: &Board| format!("<b>{}</b>", board.shapes))
                    .buttons(|_: &Board| "Clear it", |_: &Board| Text::new("keep"))
                    .danger(),
            ),
            plain: clear().confirm(Question::new(|_: &Board| "Sure?")),
            off: clear()
                .confirm(Question::new(|_: &Board| "Sure?"))
                .enabled_when(|_: &Board| false),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "clear-question = Clear { $count } shapes?\nkeep = Keep them")
        .add("es", "clear-question = ¿Borrar { $count } formas?\nkeep = Dejarlas")
        .widget_texts(&["en", "es"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

fn attribute(tester: &Tester, path: &str) -> Option<String> {
    let element = tester.element(path).expect("the element");
    element.attribute("data-antilia-question").map(str::to_owned)
}

/// The question of the component at `path`, without its classes.
fn question(tester: &Tester, path: &str) -> Value {
    let mut question: Value = serde_json::from_str(&attribute(tester, path).expect("a question")).expect("JSON");
    question.as_object_mut().expect("an object").remove("classes");
    question
}

#[tokio::test]
async fn a_question_has_the_texts_of_the_state_and_of_the_language() {
    let mut tester = tester();
    tester.start::<BoardPage>(()).await;
    tester
        .assert_contains("/modules/question-")
        .assert_contains("/question-");
    assert_eq!(
        question(&tester, "clear"),
        json!({"title": "<b>3</b>", "message": "Clear 3 shapes?", "confirm": "Clear it", "cancel": "Keep them"})
    );
    assert_eq!(
        question(&tester, "plain"),
        json!({"title": "", "message": "Sure?", "confirm": "Confirm", "cancel": "Cancel"})
    );
    let classes = |path: &str| attribute(&tester, path).unwrap();
    assert!(classes("clear").contains("ant-button--danger"));
    assert!(!classes("plain").contains("ant-button--danger"));

    tester.set_header(http::header::ACCEPT_LANGUAGE, "es");
    tester.start::<BoardPage>(()).await;
    assert_eq!(
        question(&tester, "clear"),
        json!({"title": "<b>3</b>", "message": "¿Borrar 3 formas?", "confirm": "Clear it", "cancel": "Dejarlas"})
    );
    assert_eq!(question(&tester, "plain")["confirm"], "Confirmar");
}

#[tokio::test]
async fn a_disabled_link_asks_nothing_and_a_click_in_a_test_is_one_confirmed() {
    let mut tester = tester();
    tester.start::<BoardPage>(()).await;
    assert_eq!(attribute(&tester, "off"), None);
    tester.click("clear").await;
    tester.assert_text("shapes", "0");
}
