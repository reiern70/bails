//! The data table's rows updated by a push, and its columns of progress bars (#413).

use std::sync::LazyLock;

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::fields;
use antilia_widgets::table::{
    ACTION_EVENT, AntiliaTable, Column, NEXT_PAGE_ACTION, Reading, RowsPush, TableData, TableState,
};
use bails::data::MemoryCrud;
use bails::push::{PUSH_EVENT, TopicOf};
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const PEOPLE_ROWS: TopicOf<RowsPush> = TopicOf::new("people");

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Person {
    id: u64,
    name: String,
    progress: Option<f64>,
    score: f64,
}

impl Keyed for Person {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

static PEOPLE: LazyLock<MemoryCrud<Person>> = LazyLock::new(|| {
    let person = |name: &str, progress: Option<f64>, score: f64| Person {
        name: name.into(),
        progress,
        score,
        ..Person::default()
    };
    MemoryCrud::builder(|person: &mut Person, id| person.id = id)
        .record(person("Ana", Some(40.4), 7.5))
        .record(person("Ben", None, 104.0))
        .record(person("Cid", Some(100.0), 3.0))
        .build()
});

#[template("templates/pushed.html")]
struct PushedView;

#[derive(Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
}

struct Data {
    people: TableData<Person>,
}

type View = Loaded<Shown, Data>;

/// Two people a page, of the topic `people`, with their progress as bars and their score as still bars.
struct PushedPage;

impl DataPage for PushedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: TableState::default(),
        })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            people: Reading::new().per_page(2).load(&*PEOPLE, &shown.people, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
            .columns(pushed_view::People {
                name: Column::new(fields!(Person: name)).header("name"),
                progress: Column::new(fields!(Person: progress)).header("progress").progress_bar(),
                score: Column::new(fields!(Person: score)).header("score").still_progress_bar(),
            })
            .rows_topic(PEOPLE_ROWS);
        Box::new(PushedView { people: table })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "name = Name\nprogress = Progress\nscore = Score\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<PushedPage>("/people")
        .texts(texts)
        .mode(Mode::Development)
        .build()
}

async fn started() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<PushedPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The keys of the rows shown, in their order.
fn keys(tester: &Tester) -> Vec<String> {
    let html = tester.html();
    html.match_indices(" data-key=\"")
        .map(|(at, found)| {
            let rest = &html[at + found.len()..];
            rest[..rest.find('"').expect("the key ends")].to_owned()
        })
        .collect()
}

/// Sends the table the event of a push that fired `topic` with `data`, as the browser does.
async fn pushed(tester: &mut Tester, topic: &str, data: Option<&str>) {
    let mut fields = vec![("topic", topic)];
    fields.extend(data.map(|data| ("data", data)));
    tester.fire_with("people", PUSH_EVENT, &fields).await;
}

/// Whether the last answer rendered the table again.
fn rendered(tester: &Tester) -> bool {
    tester
        .ajax_answer()
        .is_some_and(|answer| answer.updates.iter().any(|update| update.id == "bails-people"))
}

#[tokio::test]
async fn the_cells_of_a_column_of_progress_are_bars_in_the_look_without_their_template() {
    let tester = started().await;
    let html = tester.html();
    assert!(
        html.contains(
            "<td class=\"progress\"><div class=\"antilia-progress-bar\"><progress class=\"antilia-progress-bar-value\" \
             max=\"100\" value=\"40\">40%</progress><span class=\"antilia-progress-bar-label\" aria-hidden=\"true\">40%\
             </span></div></td>"
        ),
        "{html}"
    );
    assert!(
        html.contains(
            "<td class=\"progress\"><div class=\"antilia-progress-bar\"><progress class=\"antilia-progress-bar-value\" \
             max=\"100\"></progress></div></td>"
        ),
        "a bar of unknown progress without a number: {html}"
    );
    assert!(
        html.contains("<div class=\"antilia-progress-bar antilia-progress-bar-still\"><progress class=\"antilia-progress-bar-value\" max=\"100\" value=\"100\">100%</progress>"),
        "a still bar, kept within 100: {html}"
    );
    assert!(!html.contains("left out"), "{html}");
    let head = &html[..html.find("<body").expect("a body")];
    assert!(head.contains("progress-bar"), "the bars' style sheet: {head}");
}

#[tokio::test]
async fn the_table_subscribes_the_page_to_its_topic_and_sends_the_pushes_that_fire_it() {
    let tester = started().await;
    let html = tester.html();
    let start = html.find("<table").expect("the table");
    let tag = &html[start..start + html[start..].find('>').expect("its start tag ends")];
    assert!(tag.contains(" data-bails-push=\"people~"), "{tag}");
    assert!(tag.contains(" data-bails-on-push=\""), "{tag}");
}

#[tokio::test]
async fn a_push_of_rows_it_shows_renders_the_table_again_and_one_of_others_nothing() {
    let mut tester = started().await;
    assert_eq!(keys(&tester), ["1", "2"]);

    pushed(&mut tester, "people", Some(r#"{"changed":["9","2"]}"#)).await;
    tester.assert_status(StatusCode::OK);
    assert!(rendered(&tester), "a row shown changed");

    pushed(&mut tester, "people", Some(r#"{"changed":["3"]}"#)).await;
    tester.assert_status(StatusCode::OK);
    assert!(!rendered(&tester), "the row 3 is on the next page");

    pushed(&mut tester, "people", Some(r#""refresh""#)).await;
    assert!(rendered(&tester));
    pushed(&mut tester, "people", None).await;
    assert!(rendered(&tester), "a push without data renders the table again");
}

#[tokio::test]
async fn a_push_of_an_order_shows_the_rows_in_it_until_the_table_acts() {
    let mut tester = started().await;
    pushed(&mut tester, "people", Some(r#"{"order":["2","1"]}"#)).await;
    assert!(rendered(&tester));
    assert_eq!(keys(&tester), ["2", "1"]);
    assert!(
        tester.html().contains("data-key=\"2\" data-number=\"1\""),
        "numbered as shown"
    );

    pushed(&mut tester, "people", Some(r#"{"changed":["1"]}"#)).await;
    assert_eq!(keys(&tester), ["2", "1"], "the order kept in the page's state");

    for order in [r#"{"order":["2","3"]}"#, r#"{"order":["2"]}"#, r#"{"order":["1","1"]}"#] {
        pushed(&mut tester, "people", Some(order)).await;
        tester.assert_status(StatusCode::OK);
        assert!(!rendered(&tester), "{order} does not name the rows shown");
    }
    assert_eq!(keys(&tester), ["2", "1"]);

    tester
        .fire_with("people", ACTION_EVENT, &[("action", NEXT_PAGE_ACTION)])
        .await;
    tester
        .fire_with("people", ACTION_EVENT, &[("action", "_bails-previous")])
        .await;
    assert_eq!(
        keys(&tester),
        ["1", "2"],
        "the page turned shows the rows in their order"
    );
}

#[tokio::test]
async fn a_push_the_browser_changed_is_refused() {
    let many: Vec<String> = (0..1001).map(|key| key.to_string()).collect();
    let many = serde_json::to_string(&RowsPush::changed(many)).expect("JSON");
    let long = serde_json::to_string(&RowsPush::changed(["k".repeat(201)])).expect("JSON");
    for data in [r#"{"rows":[{"name":"<b>"}]}"#, "{", many.as_str(), long.as_str()] {
        let mut tester = started().await;
        pushed(&mut tester, "people", Some(data)).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
    let mut tester = started().await;
    pushed(&mut tester, "orders", Some(r#""refresh""#)).await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_rows_a_server_pushes_come_to_the_page_over_its_connection() {
    let app = app();
    let pusher = app.pusher();
    let mut tester = Tester::new(app);
    tester.start::<PushedPage>(()).await;
    tester.connect().await;

    pusher.send(PEOPLE_ROWS, RowsPush::changed([1]).fire_of(PEOPLE_ROWS));
    tester.receive().await;
    assert!(rendered(&tester), "the push's event rendered the table again");

    pusher.send(PEOPLE_ROWS, RowsPush::order([2, 1]).fire_of(PEOPLE_ROWS));
    tester.receive().await;
    assert_eq!(keys(&tester), ["2", "1"]);
}
