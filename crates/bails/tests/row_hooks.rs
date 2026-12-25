//! Presence hooks of the rows of a server-side grid (#782): each row, keyed by its id, is initialized when the page
//! first shows it, removed when an event takes it out, even when its data is gone, and readded when it comes back.

mod common;

use std::sync::Mutex;

use bails::hooks::{HookContext, KeptRow, RowHooks};
use bails::table::{DataTable, LinkColumn, PropertyColumn, TableRows, TableState, TableTextsExt};
use bails::{
    App, Component, ComponentExt, DataPage, Handle, InState, Keyed, Link, Loaded, Mode, PageContext, RepeatingView,
    Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const PEOPLE_TABLE: Handle = Handle::new();

#[template("templates/hooks/rows.html")]
struct RowsView;

#[derive(Clone)]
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

#[derive(Default, Serialize, Deserialize)]
struct Grid {
    /// Whether the table is taken out of the page.
    dropped: bool,
    table: TableState,
}

type View = Loaded<Grid, TableRows<Person>>;

/// Each test's people, and what its hooks heard, a page per test so tests running at once hear apart.
static PEOPLE: [Mutex<Vec<(u32, &str)>>; 4] = [const { Mutex::new(Vec::new()) }; 4];
static HEARD: [Mutex<Vec<String>>; 4] = [const { Mutex::new(Vec::new()) }; 4];

fn take<const T: usize>() -> Vec<String> {
    std::mem::take(&mut *HEARD[T].lock().unwrap())
}

fn people<const T: usize>() -> Vec<Person> {
    PEOPLE[T]
        .lock()
        .unwrap()
        .iter()
        .map(|(id, name)| Person {
            id: *id,
            name: (*name).to_owned(),
        })
        .collect()
}

fn told<const T: usize>(what: &'static str) -> impl Fn(&View, &KeptRow, &mut HookContext<'_>) + Send + Sync {
    move |page: &View, row: &KeptRow, cx: &mut HookContext<'_>| {
        HEARD[T].lock().unwrap().push(format!(
            "{what} {} key={} name={} dropped={}",
            cx.path(),
            row.key(),
            row.field("name").unwrap_or("-"),
            page.dropped
        ));
    }
}

struct GridPage<const T: usize>;

impl<const T: usize> DataPage for GridPage<T> {
    type Params = ();
    type State = Grid;
    type Data = TableRows<Person>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Grid> {
        Ok(Grid::default())
    }

    async fn load(_grid: &Grid, _cx: &PageContext<'_>) -> Result<TableRows<Person>> {
        let people = people::<T>();
        let count = people.len() as u64;
        Ok(TableRows::new(people, count, 0, 20))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let hooks = RowHooks::default()
            .keep(|person: &Person| vec![("name".to_owned(), person.name.clone())])
            .on_initialize(told::<T>("initialized"))
            .on_readded(told::<T>("readded"))
            .on_remove(told::<T>("removed"))
            .on_remove(|_: &View, row: &KeptRow, cx: &mut HookContext<'_>| {
                if cx.is_ajax() {
                    cx.call("row.destroy", vec![row.key().into()]);
                }
            });
        let people = DataTable::new(InState(lens!(Grid => table)), |page: &View| page.data())
            .column(PropertyColumn::new("name", |person: &Person| person.name.clone()))
            .column(
                LinkColumn::new("delete", |_: &mut View, person: &Person, cx| {
                    PEOPLE[T].lock().unwrap().retain(|(id, _)| *id != person.id);
                    cx.add(&PEOPLE_TABLE);
                })
                .text("delete"),
            )
            .row_hooks(hooks)
            .handle(PEOPLE_TABLE);
        let slot = if page.dropped {
            RepeatingView::new()
        } else {
            RepeatingView::new().child("people", people)
        };
        Box::new(RowsView {
            slot,
            restore: Link::new(|_: &mut View, cx| {
                let mut people = PEOPLE[T].lock().unwrap();
                if !people.iter().any(|(id, _)| *id == 2) {
                    people.push((2, "Two"));
                    people.sort_unstable();
                }
                cx.add(&PEOPLE_TABLE);
            }),
            drop: Link::new(|page: &mut View, _| page.dropped = !page.dropped),
        })
    }
}

async fn grid<const T: usize>() -> Tester {
    *PEOPLE[T].lock().unwrap() = vec![(1, "One"), (2, "Two"), (3, "Three")];
    let app = App::builder()
        .mount::<GridPage<T>>("/grid")
        .texts(
            Texts::builder()
                .add("en", "name = Name\ndelete = Delete\n")
                .table_texts(&["en"])
                .default_language("en")
                .build()
                .unwrap(),
        )
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<GridPage<T>>(()).await;
    tester
}

#[tokio::test]
async fn a_page_made_initializes_each_row_it_shows() {
    let _tester = grid::<0>().await;

    let heard = take::<0>();
    assert_eq!(
        heard,
        [
            "initialized slot:people:rows:1 key=1 name=One dropped=false",
            "initialized slot:people:rows:2 key=2 name=Two dropped=false",
            "initialized slot:people:rows:3 key=3 name=Three dropped=false",
        ]
    );
}

#[tokio::test]
async fn a_row_deleted_is_removed_with_what_was_kept_of_it_and_readded_when_it_comes_back() {
    let mut tester = grid::<1>().await;
    take::<1>();

    tester.click("slot:people:rows:2:delete:link").await;
    assert_eq!(take::<1>(), ["removed slot:people:rows:2 key=2 name=Two dropped=false"]);
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, "row.destroy");
    assert_eq!(calls[0].args, vec![serde_json::json!("2")]);
    // The render reads the data loaded after the event: the row is gone.
    tester.assert_invisible("slot:people:rows:2");

    tester.click("restore").await;
    assert_eq!(take::<1>(), ["readded slot:people:rows:2 key=2 name=Two dropped=false"]);
}

#[tokio::test]
async fn an_event_that_changes_no_row_runs_no_row_hook() {
    let mut tester = grid::<2>().await;
    take::<2>();

    tester.click("restore").await;
    assert!(take::<2>().is_empty());
}

#[tokio::test]
async fn the_rows_of_a_table_taken_out_are_removed_on_the_table_before_the_event() {
    let mut tester = grid::<3>().await;
    take::<3>();

    tester.click("drop").await;
    let heard = take::<3>();
    assert_eq!(heard.len(), 3, "{heard:?}");
    assert!(
        heard.contains(&"removed slot:people:rows:3 key=3 name=Three dropped=false".to_owned()),
        "{heard:?}"
    );

    tester.click("drop").await;
    let heard = take::<3>();
    assert_eq!(heard.len(), 3, "{heard:?}");
    assert!(heard.iter().all(|what| what.starts_with("readded")), "{heard:?}");
}
