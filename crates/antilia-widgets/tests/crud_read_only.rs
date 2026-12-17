//! A CRUD panel over records without an id (#908): it lists, searches and pages them, with no «New», no actions on
//! its rows and no dialog, and refuses the events that would edit or delete one.

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION, NEW_ACTION, ReadOnly};
use antilia_widgets::table::{ACTION_EVENT, Column, TableData};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::data::{DataProvider, Query};
use bails::table::TableTextsExt;
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Person {
    number: u32,
    name: String,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.number
    }
}

/// Thirty people, `Person <number>`, those whose name holds the filter.
#[derive(Clone)]
struct People;

fn people(filter: &str) -> Vec<Person> {
    (1..=30)
        .map(|number| Person {
            number,
            name: format!("Person {number:02}"),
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

    async fn row(&self, number: &u32, _cx: &PageContext<'_>) -> Result<Option<Person>> {
        Ok(people("").into_iter().find(|person| person.number == *number))
    }
}

const PER_PAGE: u64 = 10;

#[template("templates/crud_read_only.html")]
struct PeopleView;

#[derive(Default, Serialize, Deserialize)]
struct Listing {
    people: CrudState<Person>,
}

struct Shown {
    people: TableData<Person>,
}

type View = Loaded<Listing, Shown>;

/// The panel, its search and paging in the table's navigation when `grid`.
fn panel(grid: bool) -> Box<dyn Component<View>> {
    let people = Crud::new(ReadOnly(People), InState(lens!(Listing => people)), |page: &View| {
        &page.data().people
    })
    .rows_per_page(PER_PAGE)
    .with_children(people_view::People {
        columns: Columns::new(people_view::people::Columns {
            name: Column::new(fields!(Person: name)).sortable("name"),
        }),
    });
    Box::new(PeopleView {
        people: if grid { people.in_navigation() } else { people },
    })
}

struct PeoplePage;

impl DataPage for PeoplePage {
    type Params = ();
    type State = Listing;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Listing> {
        Ok(Listing::default())
    }

    async fn load(listing: &Listing, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: listing.people.rows(&ReadOnly(People), PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        panel(false)
    }
}

struct GridPage;

impl DataPage for GridPage {
    type Params = ();
    type State = Listing;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Listing> {
        Ok(Listing::default())
    }

    async fn load(listing: &Listing, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: listing.people.rows(&ReadOnly(People), PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        panel(true)
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "name = Name\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<PeoplePage>("/people")
        .mount::<GridPage>("/grid")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

/// The names of the rows the table shows.
fn names(tester: &Tester) -> Vec<String> {
    let html = tester.html();
    html.match_indices("<td>Person ")
        .map(|(at, cell)| html[at + 4..at + cell.len() + 2].to_owned())
        .collect()
}

#[tokio::test]
async fn the_panel_lists_without_new_actions_or_dialogs() {
    let mut tester = Tester::new(app());
    tester.start::<PeoplePage>(()).await;
    tester.assert_status(StatusCode::OK);

    tester
        .assert_visible("people:toolbar:search")
        .assert_not_contains("antilia-crud-actions")
        .assert_not_contains(EDIT_ACTION)
        .assert_not_contains(DELETE_ACTION)
        .assert_not_contains("antilia-crud-new");
    assert!(tester.element("people:toolbar:new").is_none(), "no «New»");
    assert!(tester.element("people:edit").is_none(), "no dialog that edits");
    assert!(tester.element("people:delete").is_none(), "no question");
    assert_eq!(names(&tester).len(), 10);
    assert_eq!(names(&tester)[0], "Person 01");
}

#[tokio::test]
async fn the_search_keeps_the_rows_that_hold_its_text() {
    let mut tester = Tester::new(app());
    tester.start::<PeoplePage>(()).await;
    tester
        .form("people:toolbar:search")
        .fill("text", "2")
        .submit_with("find")
        .await;
    assert_eq!(
        names(&tester),
        [
            "Person 02",
            "Person 12",
            "Person 20",
            "Person 21",
            "Person 22",
            "Person 23",
            "Person 24",
            "Person 25",
            "Person 26",
            "Person 27"
        ]
    );
}

#[tokio::test]
async fn in_the_navigation_there_is_no_new() {
    let mut tester = Tester::new(app());
    tester.start::<GridPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
        .assert_not_contains(NEW_ACTION)
        .assert_not_contains("antilia-crud-actions");
    assert!(tester.element("people:toolbar").is_none());
}

#[tokio::test]
async fn an_edit_or_a_delete_sent_anyway_is_refused() {
    for action in [EDIT_ACTION, DELETE_ACTION] {
        let mut tester = Tester::new(app());
        tester.start::<PeoplePage>(()).await;
        tester
            .fire_with("people:table", ACTION_EVENT, &[("action", action), ("key", "1")])
            .await;
        assert_eq!(tester.status(), StatusCode::BAD_REQUEST, "{action}");
    }
}
