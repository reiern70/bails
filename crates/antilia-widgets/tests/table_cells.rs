//! The data table's cells that are components (#541): rendered on the server from their rows, among the cells of the
//! templates, each at `<table>:rows:<key>:<column>`, where an event finds its row among those the page loaded and
//! never another; a column of them still hides and sorts as its `Column` says.

use std::sync::{Arc, Mutex};

use antilia_widgets::table::{ACTION_EVENT, AntiliaTable, Column, JsonRows, Reading, Selection, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query};
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, DataPage, Handle, InState, Keyed, Label, Link, Loaded, Mode, PageContext, Result,
    Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const EDITED: Handle = Handle::new();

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

/// The ids of the people gone, which the application puts into the requests' extensions.
#[derive(Clone, Default)]
struct Gone(Arc<Mutex<Vec<u32>>>);

/// Thirty people, `Person <id>`, but those gone.
struct People;

fn people(cx: &PageContext<'_>) -> Vec<Person> {
    let gone = cx
        .extension::<Gone>()
        .map(|gone| gone.0.lock().unwrap().clone())
        .unwrap_or_default();
    (1..=30)
        .filter(|id| !gone.contains(id))
        .map(|id| Person {
            id,
            name: format!("Person {id}"),
        })
        .collect()
}

impl DataProvider for People {
    type Row = Person;
    type Filter = String;

    async fn count(&self, _filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        Ok(people(cx).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Person>> {
        Ok(query.slice(&people(cx)).to_vec())
    }

    async fn row(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<Person>> {
        Ok(people(cx).into_iter().find(|person| person.id == *id))
    }
}

#[template("templates/cell_people.html")]
struct CellPeopleView;

#[template("templates/cell_name.html")]
struct CellName;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
    edited: Option<String>,
}

struct Data {
    people: TableData<Person>,
}

type View = Loaded<Shown, Data>;

/// The cell of a person's name: a link that edits them, and their name.
fn name_cell(person: &Person) -> impl Component<View> + use<> {
    let (id, name) = (person.id, person.name.clone());
    CellName {
        edit: Link::new(move |page: &mut View, cx| {
            page.edited = Some(format!("{id}"));
            cx.add(&EDITED);
        }),
        name: Label::new(move |_: &View| name.clone()),
    }
}

/// The page; with `SHOWN`, its ids written by the column, not as they are; with `JSON`, its rows JSON, without the
/// components; with `INFINITE`, its rows in one list that grows.
struct CellPage<const SHOWN: bool = false, const JSON: bool = false, const INFINITE: bool = false>;

impl<const SHOWN: bool, const JSON: bool, const INFINITE: bool> DataPage for CellPage<SHOWN, JSON, INFINITE> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        let reading = Reading::new().per_page(10);
        let reading = if INFINITE { reading.infinite() } else { reading };
        Ok(Data {
            people: reading.load(&People, &shown.people, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let id = Column::new(fields!(Person: id)).header("number");
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
            .columns(cell_people_view::People {
                id: if SHOWN {
                    id.shown(|person: &Person| format!("<No. {}>", person.id))
                } else {
                    id
                },
                name: Column::new(fields!(Person: name)).header("name").hideable(),
            })
            .selection(Selection::Many)
            .column_chooser();
        Box::new(CellPeopleView {
            people: if JSON {
                table.json_rows(JsonRows::new(Reading::new().per_page(10), People))
            } else {
                table.component_cells("name", name_cell)
            },
            edited: Label::new(InState(lens!(Shown => edited?))).handle(EDITED),
        })
    }
}

fn tester() -> Tester {
    tester_with(&Gone::default())
}

/// The tester, whose application leaves out the people `gone`.
fn tester_with(gone: &Gone) -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\nnumber = Number\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<CellPage>("/people")
        .mount::<CellPage<true>>("/shown")
        .mount::<CellPage<true, true>>("/json")
        .mount::<CellPage<false, false, true>>("/infinite")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(gone.clone())
}

/// The `<tr>` of the row `key`, as the server wrote it.
fn row(tester: &Tester, key: u32) -> String {
    let html = tester.html();
    let at = html
        .find(&format!("<tr id=\"bails-people-row-{key}\""))
        .unwrap_or_else(|| panic!("no row {key} in {html}"));
    html[at..at + html[at..].find("</tr>").expect("the row ends")].to_owned()
}

#[tokio::test]
async fn the_cells_of_a_column_are_the_components_built_from_their_rows() {
    let mut tester = tester();
    tester.start::<CellPage>(()).await;
    tester.assert_status(StatusCode::OK);

    let third = row(&tester, 3);
    assert!(third.contains("<td class=\"id\">3</td>"), "{third}");
    assert!(third.contains("<td class=\"name\"><span"), "{third}");
    assert!(third.contains("bails:path=\"people:rows:3:name:edit\""), "{third}");
    assert!(third.contains(">Person 3</b></span></td>"), "{third}");
    assert!(tester.html().contains("bails-people-row-10"));
    assert!(!tester.html().contains("bails-people-row-11"));
}

#[tokio::test]
async fn a_column_shows_the_text_it_gives_of_a_row_escaped() {
    let mut tester = tester();
    tester.start::<CellPage<true>>(()).await;
    tester.assert_status(StatusCode::OK);

    let third = row(&tester, 3);
    assert!(third.contains("<td class=\"id\">&lt;No. 3&gt;</td>"), "{third}");
}

#[tokio::test]
async fn json_rows_fill_a_cell_with_the_text_its_column_gives_of_a_row() {
    let mut tester = tester();
    tester.start::<CellPage<true, true>>(()).await;
    tester.assert_status(StatusCode::OK);

    let third = row(&tester, 3);
    assert!(
        third.contains("data-dt-field=\"$shown.id\">&lt;No. 3&gt;</td>"),
        "{third}"
    );
}

#[tokio::test]
async fn a_cells_component_takes_its_events_with_its_own_row() {
    let mut tester = tester();
    tester.start::<CellPage>(()).await;

    tester.click("people:rows:3:name:edit").await;
    tester.assert_status(StatusCode::OK).assert_text("edited", "3");
    tester.click("people:rows:10:name:edit").await;
    tester.assert_text("edited", "10");
}

#[tokio::test]
async fn the_cells_of_rows_added_to_an_infinite_table_are_components_at_the_same_paths() {
    let mut tester = tester();
    tester.start::<CellPage<false, false, true>>(()).await;
    let more = [("action", "_antilia-more"), ("shown", "10"), ("last", "10")];
    tester.fire_with("people", ACTION_EVENT, &more).await;
    tester.assert_status(StatusCode::OK);
    let updates = &tester.ajax_answer().expect("an answer").updates;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].id, "bails-people:rows");
    let added = row(&tester, 12);
    assert!(added.contains("bails:path=\"people:rows:12:name:edit\""), "{added}");
    tester.click("people:rows:12:name:edit").await;
    tester.assert_status(StatusCode::OK).assert_text("edited", "12");
}

#[tokio::test]
async fn an_event_of_a_cell_finds_its_row_among_those_the_page_loads_never_by_its_key_alone() {
    let gone = Gone::default();
    let mut tester = tester_with(&gone);
    tester.start::<CellPage>(()).await;

    gone.0.lock().unwrap().push(3);
    tester.click("people:rows:3:name:edit").await;
    tester.assert_status(StatusCode::NOT_FOUND);

    tester.start::<CellPage>(()).await;
    tester.click("people:rows:4:name:edit").await;
    tester.assert_status(StatusCode::OK).assert_text("edited", "4");
}

#[tokio::test]
async fn a_hidden_column_of_components_renders_none_of_them() {
    let mut tester = tester();
    tester.start::<CellPage>(()).await;

    tester
        .fire_with(
            "people",
            ACTION_EVENT,
            &[("action", "_antilia-show-columns"), ("value", "id")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    let third = row(&tester, 3);
    assert!(!third.contains("Person 3"), "{third}");
}
