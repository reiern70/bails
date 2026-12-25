//! Fenced feedback panels (#949): a panel leaves out the messages another visible panel inside its scope shows, and
//! shows the others, in the whole page and in an Ajax answer, which finds the rows of many messages in one pass over
//! their list (#1113).

use std::cell::Cell;

use bails::form::{FeedbackPanel, Level};
use bails::{
    App, Button, Component, ComponentExt, ComponentPath, Constant, Container, Form, Label, Link, ListView, Mode, Page,
    PageContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/fenced_feedback.html")]
struct FencedView;

#[derive(Default, Serialize, Deserialize)]
struct Entry {
    name: String,
    street: String,
    /// Whether the address's own panel is hidden.
    hidden: bool,
    /// The components the link's messages are about.
    about: Vec<String>,
    /// The components the Ajax answers render.
    updates: Vec<String>,
    people: u32,
}

thread_local! {
    /// How many times a list of more than two people gave its keys since the link's handler ran. Each test has its own:
    /// `#[tokio::test]` runs a test, its requests included, on the test's thread. One counter for all of them was set
    /// back to zero by the link of another test (#1498).
    static READ: Cell<usize> = const { Cell::new(0) };
}

struct FencedPage;

impl Page for FencedPage {
    type Params = Asked;
    type State = Entry;

    async fn init(asked: Asked, _cx: &PageContext<'_>) -> Result<Entry> {
        let list = |text: String| text.split_whitespace().map(str::to_owned).collect();
        Ok(Entry {
            hidden: asked.hidden,
            about: list(asked.about),
            updates: list(asked.updates),
            people: asked.people.max(2),
            ..Entry::default()
        })
    }

    fn build(_entry: &Entry) -> Box<dyn Component<Entry>> {
        use fenced_view::{Form as FormView, People, form::Address};

        Box::new(FencedView {
            feedback: FeedbackPanel::new().fenced(),
            form: Form::new(FormView {
                feedback: FeedbackPanel::within_parent().fenced(),
                name: TextField::new(lens!(Entry => name)).required(),
                address: Container::new(Address {
                    feedback: FeedbackPanel::within_parent().visible_when(|entry: &Entry| !entry.hidden),
                    street: TextField::new(lens!(Entry => street)).required(),
                    street_feedback: FeedbackPanel::of("street"),
                })
                .with_markup_id(),
                save: Button::new(|_: &mut Entry, _| {}),
            })
            .on_error(|entry: &mut Entry, cx| entry.updates.iter().for_each(|path| cx.add_path(path))),
            rows_feedback: FeedbackPanel::within("people").fenced(),
            people: ListView::new(
                |entry: &Entry| {
                    if entry.people > 2 {
                        READ.set(READ.get() + 1);
                    }
                    (1..=entry.people).collect()
                },
                |key: u32| People {
                    name: Label::new(Constant(key)),
                    feedback: FeedbackPanel::within_parent().visible_when(Constant(key == 1)),
                },
            ),
            say: Link::new(|entry: &mut Entry, cx| {
                for path in &entry.about {
                    cx.message_for(ComponentPath::parse(path).unwrap(), Level::Info, path);
                }
                entry.updates.iter().for_each(|path| cx.add_path(path));
                READ.set(0);
            }),
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Asked {
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    about: String,
    #[serde(default)]
    updates: String,
    #[serde(default)]
    people: u32,
}

async fn started(hidden: bool, about: &str, updates: &str, javascript: bool) -> Tester {
    started_with(hidden, about, updates, javascript, 2).await
}

async fn started_with(hidden: bool, about: &str, updates: &str, javascript: bool, people: u32) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<FencedPage>("/fenced")
        .build();
    let mut tester = Tester::new(app);
    tester
        .start::<FencedPage>(Asked {
            hidden,
            about: about.to_owned(),
            updates: updates.to_owned(),
            people,
        })
        .await;
    tester.set_javascript(javascript);
    tester
}

const NAME: &str = "name is required.";
const STREET: &str = "street is required.";

#[tokio::test]
async fn a_fenced_panel_leaves_out_what_a_panel_inside_its_scope_shows() {
    let mut tester = started(false, "", "", false).await;
    tester.form("form").submit_with("save").await;

    tester
        .assert_feedback("feedback", &[])
        .assert_feedback("form:feedback", &[NAME])
        .assert_feedback("form:address:feedback", &[STREET])
        .assert_feedback("form:address:street-feedback", &[STREET]);

    tester.reload().await;
    tester
        .assert_feedback("feedback", &[])
        .assert_feedback("form:feedback", &[NAME]);
}

#[tokio::test]
async fn messages_no_panel_inside_shows_reach_the_outer_one() {
    let mut tester = started(
        true,
        "say form form:address form:address:street people:1:name people:2:name",
        "",
        false,
    )
    .await;
    tester.click("say").await;

    // The address's own panel is hidden, and the second person's.
    tester
        .assert_feedback("feedback", &["say"])
        .assert_feedback("form:feedback", &["form", "form:address"])
        .assert_feedback("form:address:street-feedback", &["form:address:street"])
        .assert_feedback("rows-feedback", &["people:2:name"])
        .assert_feedback("people:1:feedback", &["people:1:name"]);
}

#[tokio::test]
async fn an_ajax_answer_counts_only_the_panels_it_renders() {
    let mut outer = started(false, "", "form:feedback", true).await;
    outer.form("form").submit_with("save").await;
    outer
        .assert_updated("form:feedback")
        .assert_feedback("form:feedback", &[NAME, STREET])
        .assert_feedback("form:address:feedback", &[]);

    let mut both = started(false, "", "form:feedback form:address:feedback", true).await;
    both.form("form").submit_with("save").await;
    both.assert_feedback("form:feedback", &[NAME])
        .assert_feedback("form:address:feedback", &[STREET]);

    let mut around = started(false, "", "feedback form:address", true).await;
    around.form("form").submit_with("save").await;
    around
        .assert_feedback("feedback", &[NAME])
        .assert_feedback("form:address:feedback", &[STREET]);
}

#[tokio::test]
async fn an_ajax_answer_finds_the_rows_of_many_messages_in_one_pass() {
    const PEOPLE: u32 = 50;
    let about = |people: &[u32]| {
        people
            .iter()
            .map(|key| format!("people:{key}:name"))
            .collect::<Vec<_>>()
    };

    let mut one = started_with(false, "people:7:name", "rows-feedback", true, PEOPLE).await;
    one.click("say").await;
    one.assert_feedback("rows-feedback", &["people:7:name"]);
    let read_for_one = READ.get();
    assert!(read_for_one > 0, "the answer reads the list on the test's thread");

    let all: Vec<u32> = (1..=PEOPLE).collect();
    let mut many = started_with(false, &about(&all).join(" "), "rows-feedback", true, PEOPLE).await;
    many.click("say").await;
    // The first person's own panel is not in the answer, so it does not count.
    let shown = about(&all);
    many.assert_updated("rows-feedback")
        .assert_feedback("rows-feedback", &shown.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(READ.get(), read_for_one);
}
