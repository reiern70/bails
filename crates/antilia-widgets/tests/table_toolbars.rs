//! Toolbars of the page's own in the data table (#597): full-width rows above the headers and below the rows, written
//! with the table and in its updates, whose components take their events.

use antilia_widgets::table::{AntiliaTable, Column, Reading, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query};
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, DataPage, Handle, InState, Keyed, Label, Link, Loaded, Mode, PageContext, Result,
    Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const PEOPLE: Handle = Handle::new();

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Person {
    id: u32,
    name: String,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// Thirty people, `Person <id>`, those whose name holds the filter.
struct People;

fn people(filter: &str) -> Vec<Person> {
    (1..=30)
        .map(|id| Person {
            id,
            name: format!("Person {id}"),
        })
        .filter(|person| person.name.contains(filter))
        .collect()
}

impl DataProvider for People {
    type Row = Person;
    type Filter = String;

    async fn count(&self, filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(people(filter).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Person>> {
        Ok(query.slice(&people(query.filter)).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Person>> {
        Ok(people("").into_iter().find(|person| person.id == *id))
    }
}

#[template("templates/toolbar_people.html")]
struct ToolbarPeopleView;

#[template("templates/toolbar_count.html")]
struct CountBar;

#[template("templates/toolbar_mark.html")]
struct MarkBar;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
    marks: u32,
}

struct Data {
    people: TableData<Person>,
}

type View = Loaded<Shown, Data>;

struct ToolbarPage;

impl DataPage for ToolbarPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            people: Reading::new().per_page(10).load(&People, &shown.people, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(ToolbarPeopleView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
                .columns(toolbar_people_view::People {
                    name: Column::new(fields!(Person: name)).header("name"),
                })
                .bottom_toolbar(MarkBar {
                    mark: Link::new(|page: &mut View, cx| {
                        page.marks += 1;
                        cx.add(&PEOPLE);
                    }),
                    marks: Label::new(|page: &View| page.marks),
                })
                .top_toolbar(CountBar {
                    count: Label::new(|page: &View| page.data().people.count()),
                })
                .handle(PEOPLE),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ToolbarPage>("/people")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

#[tokio::test]
async fn the_toolbars_are_full_rows_above_the_headers_and_below_the_rows() {
    let mut tester = tester();
    tester.start::<ToolbarPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let page = tester.html();
    let at = |part: &str| page.find(part).unwrap_or_else(|| panic!("no `{part}` in {page}"));
    let row = "<tr class=\"ant-data-table-page-toolbar\"><td colspan=\"";
    assert!(at("class=\"navigation\"") < at(row));
    assert!(at(row) < at("People: "));
    assert!(at("People: ") < at("</th>"));
    assert!(at("<tfoot>") < at(">Mark</a>"));
    assert_eq!(page.matches(row).count(), 2);
}

#[tokio::test]
async fn a_toolbar_takes_its_events_and_is_written_in_the_updates_of_the_table() {
    let mut tester = tester();
    tester.start::<ToolbarPage>(()).await;
    tester.click("people:toolbar0:mark").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("people")
        .assert_contains("people:toolbar0:marks\">1</span>")
        .assert_contains("People: ");

    tester
        .fire_with("people", "action", &[("action", "_bails-next"), ("key", "")])
        .await;
    tester
        .assert_updated("people")
        .assert_contains("Showing 11 to 20 of 30")
        .assert_contains(">Mark</a>")
        .assert_contains("People: ");
}

#[tokio::test]
async fn the_table_and_its_rows_are_veiled_by_themselves() {
    let mut tester = tester();
    tester.start::<ToolbarPage>(()).await;
    let page = tester.html();
    assert!(page.contains("data-antilia-table=\"\" data-bails-veil=\"\""), "{page}");
    assert!(page.contains("-rows\" data-bails-veil=\"\">"), "{page}");
}
