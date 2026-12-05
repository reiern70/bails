//! The data table of Advanced Widgets (#62), server side: the rows of a thousand people as JSON at the table's
//! resource, paged, sorted, filtered and loaded further for an infinite table; row actions that get the row their key
//! names; and the selection kept in the page's state. Driven with the tester (#8), as `@antilia/core` drives the
//! table in a browser: it fetches the `dataUrl` of the table's options, and sends a row's action and key to the table's
//! `data-bails-on-action`.

use std::sync::Arc;

use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::{
    App, Component, Error, ErrorKind, Keyed, Label, Link, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use bails_widgets::table::{
    ACTION_EVENT, AntiliaTable, DataTableConfig, DataTableData, RowActions, Selection, TableState,
};
use serde::{Deserialize, Serialize};

// The database: a thousand people, every tenth of them hidden from the users.

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Person {
    id: u32,
    name: String,
    #[serde(skip)]
    hidden: bool,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// The people, which the application puts into the requests' extensions, as it would a database pool.
#[derive(Clone)]
struct Db(Arc<Vec<Person>>);

impl Db {
    /// Person `id` is called `Person <id * 37 % 1000>`, so the names are all different, and sorting by them is not
    /// sorting by id: `Person 001` is person 973. The people whose id ends in 0 are hidden.
    fn new() -> Self {
        let people = (1..=1000)
            .map(|id| Person {
                id,
                name: name(id),
                hidden: id % 10 == 0,
            })
            .collect();
        Self(Arc::new(people))
    }
}

fn name(id: u32) -> String {
    format!("Person {:03}", id * 37 % 1000)
}

/// The people the users may see, whose names hold the filter's text, sorted by name or else by id.
struct People;

impl People {
    fn kept(cx: &PageContext<'_>, filter: &str) -> Result<Vec<Person>> {
        let db = cx
            .extension::<Db>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the application adds the database"))?;
        Ok(db
            .0
            .iter()
            .filter(|person| !person.hidden && person.name.contains(filter))
            .cloned()
            .collect())
    }
}

impl DataProvider for People {
    type Row = Person;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        Ok(u64::try_from(Self::kept(cx, filter)?.len()).expect("a thousand fits"))
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Person>> {
        let mut rows = Self::kept(cx, query.filter)?;
        if let Some(Sort { key, order }) = query.sort
            && key == "name"
        {
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            if *order == SortOrder::Descending {
                rows.reverse();
            }
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<Person>> {
        Ok(Self::kept(cx, "")?.into_iter().find(|person| person.id == *id))
    }
}

// The pages: a table a page at a time whose rows may be selected many at once, the same whose rows may be selected
// one at a time, and an infinite one.

#[template("templates/people.html")]
struct PeopleView;

#[derive(Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
    greeted: Option<String>,
}

fn shown() -> Shown {
    Shown {
        people: TableState::default(),
        greeted: None,
    }
}

fn view(table: AntiliaTable<Shown, People>) -> Box<dyn Component<Shown>> {
    let table = table
        .action("greet", |shown: &mut Shown, person: &Person, cx| {
            shown.greeted = Some(person.name.clone());
            cx.add("greeted");
        })
        .row_actions(|person: &Person| match person.id {
            991.. => RowActions::new().hide("greet"),
            id if id % 7 == 0 => RowActions::new().disable("greet", "busy"),
            id if id % 11 == 0 => RowActions::new().disable("greet", ""),
            _ => RowActions::new(),
        });
    Box::new(PeopleView {
        people: table,
        next: Link::new(|shown: &mut Shown, _| shown.people.set_page(shown.people.page() + 1)),
        last: Link::new(|shown: &mut Shown, _| shown.people.set_page(999)),
        sort: Link::new(|shown: &mut Shown, _| shown.people.sort_by("name")),
        search: Link::new(|shown: &mut Shown, _| shown.people.set_filter("7".into())),
        greeted: Label::new(lens!(Shown => greeted?)),
        selected: Label::new(|shown: &Shown| shown.people.selected().len()),
    })
}

struct PagedPage;

impl Page for PagedPage {
    type Params = ();
    type State = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    fn build(_shown: &Shown) -> Box<dyn Component<Shown>> {
        view(AntiliaTable::new(People, lens!(Shown => people)).selection(Selection::Many))
    }
}

struct OnePage;

impl Page for OnePage {
    type Params = ();
    type State = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    fn build(_shown: &Shown) -> Box<dyn Component<Shown>> {
        view(AntiliaTable::new(People, lens!(Shown => people)).selection(Selection::One))
    }
}

struct InfinitePage;

impl Page for InfinitePage {
    type Params = ();
    type State = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    fn build(_shown: &Shown) -> Box<dyn Component<Shown>> {
        view(
            AntiliaTable::new(People, lens!(Shown => people))
                .rows_per_page(25)
                .infinite()
                .selection(Selection::Many),
        )
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "busy = Busy now")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PagedPage>("/people")
        .mount::<OnePage>("/person")
        .mount::<InfinitePage>("/scroll")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Db::new())
}

/// The table's options on the current page.
fn options(tester: &Tester) -> DataTableConfig {
    let options = tester
        .element("people")
        .and_then(|table| table.attribute("data-antilia-options").map(str::to_owned))
        .expect("the table has its options");
    serde_json::from_str(&options).expect("the options are JSON")
}

/// The rows the table's `dataUrl` gives, with `query` after it.
async fn rows(tester: &mut Tester, query: &str) -> DataTableData<Person> {
    let url = options(tester).data_url.expect("the options have the URL of the rows");
    let fetched = tester.fetch_url(format!("{url}{query}")).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    assert_eq!(fetched.content_type(), Some("application/json"));
    fetched.json()
}

fn keys(data: &DataTableData<Person>) -> Vec<u32> {
    data.rows.iter().map(|row| row.data.id).collect()
}

/// Sends the table the action `action` of the row with `key`, as a click on an element of the row does.
async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("people", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

// The tests.

#[tokio::test]
async fn the_table_writes_its_options_and_the_url_of_its_actions() {
    let mut tester = tester();

    tester.start::<PagedPage>(()).await;

    tester.assert_attribute("people", "data-antilia", "data-table");
    let options = options(&tester);
    assert_eq!(options.id, "bails-people");
    assert_eq!(options.selection, Selection::Many);
    assert!(!options.infinite);
    let url = options.data_url.unwrap();
    assert!(
        url.starts_with("/people?s=") && url.ends_with("&r=people.rows"),
        "{url}"
    );
    let action = tester
        .element("people")
        .unwrap()
        .attribute("data-bails-on-action")
        .map(str::to_owned);
    assert_eq!(action.as_deref(), Some("/people?e=people.action"));
}

#[tokio::test]
async fn the_rows_of_the_page_come_as_json_with_their_keys_numbers_and_data() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    let data = rows(&mut tester, "").await;

    assert_eq!(data.item_count, Some(900));
    assert_eq!(data.current_page, Some(0));
    assert_eq!(data.rows.len(), 20);
    assert_eq!(
        keys(&data)[..12],
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13],
        "person 10 is hidden"
    );
    let first = &data.rows[0];
    assert_eq!((first.key.as_str(), first.number, first.selected), ("1", 1, false));
    assert_eq!(first.data.name, "Person 037");
    assert_eq!(data.rows[19].number, 20);

    let json: serde_json::Value = tester.fetch_url(options(&tester).data_url.unwrap()).await.json();
    assert_eq!(
        json["rows"][0],
        serde_json::json!({ "key": "1", "number": 1, "selected": false, "data": { "id": 1, "name": "Person 037" } })
    );
}

#[tokio::test]
async fn the_rows_are_paged_sorted_and_filtered_as_the_state_asks() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    tester.click("next").await;
    let data = rows(&mut tester, "").await;
    assert_eq!(data.current_page, Some(1));
    assert_eq!(data.rows[0].number, 21);
    assert_eq!(data.rows[0].data.id, 23);

    tester.click("last").await;
    let data = rows(&mut tester, "").await;
    assert_eq!(
        data.current_page,
        Some(44),
        "page 999 is past the last, so the last shows"
    );
    assert_eq!((data.rows.len(), data.rows[19].number), (20, 900));

    tester.click("sort").await;
    let data = rows(&mut tester, "").await;
    assert_eq!(data.current_page, Some(0), "a new sort starts over");
    assert_eq!(keys(&data)[..3], [973, 946, 919], "Person 001, 002 and 003");

    tester.click("sort").await;
    assert_eq!(keys(&rows(&mut tester, "").await)[..2], [27, 54], "Person 999 and 998");

    tester.click("search").await;
    let data = rows(&mut tester, "").await;
    // Of the numbers 000 to 999, 271 hold a 7; 19 of them end in 0, the hidden people's.
    assert_eq!(data.item_count, Some(252));
    assert_eq!(data.rows[0].data.name, "Person 997", "sorted down still");
    assert!(data.rows.iter().all(|row| row.data.name.contains('7')));
}

#[tokio::test]
async fn an_infinite_table_loads_the_rows_after_those_it_shows() {
    let mut tester = tester();
    tester.start::<InfinitePage>(()).await;
    assert!(options(&tester).infinite);

    let data = rows(&mut tester, "").await;
    assert_eq!((data.rows.len(), data.rows[24].number), (25, 25));

    let more = rows(&mut tester, "&more=true&first=25").await;
    assert_eq!(more.item_count, Some(900));
    assert_eq!(more.rows.len(), 25);
    assert_eq!((more.rows[0].number, more.rows[0].data.id), (26, 28));
    assert_eq!(
        keys(&rows(&mut tester, "&more=true").await),
        keys(&more),
        "after the state's page"
    );

    let end = rows(&mut tester, "&more=true&first=890").await;
    assert_eq!((end.rows.len(), end.rows[9].number), (10, 900), "the last ten");
    assert!(rows(&mut tester, "&more=true&first=900").await.rows.is_empty());

    let url = options(&tester).data_url.unwrap();
    let wrong = tester.fetch_url(format!("{url}&more=true&first=many")).await;
    assert_eq!(wrong.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_row_action_gets_the_row_its_key_names_and_keeps_the_page() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    act(&mut tester, "greet", "919").await;

    tester.assert_updated("greeted").assert_text("greeted", "Person 003");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.redirect.is_none(), "the page stays");
}

#[tokio::test]
async fn a_row_action_is_refused_for_a_row_the_user_may_not_see_or_that_leaves_it_out() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    act(&mut tester, "greet", "10").await;
    tester.assert_status(StatusCode::NOT_FOUND);

    for (action, key, status) in [
        ("greet", "4711", StatusCode::NOT_FOUND),
        ("greet", "nobody", StatusCode::BAD_REQUEST),
        ("greet", "", StatusCode::BAD_REQUEST),
        ("wave", "1", StatusCode::NOT_FOUND),
        ("greet", "995", StatusCode::FORBIDDEN),
        ("greet", "7", StatusCode::FORBIDDEN),
        ("greet", "11", StatusCode::FORBIDDEN),
    ] {
        tester.start::<PagedPage>(()).await;
        act(&mut tester, action, key).await;
        assert_eq!(tester.status(), status, "{action} {key}");
    }
}

#[tokio::test]
async fn the_rows_tell_the_actions_left_out_of_them_and_disabled_on_them() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    let data = rows(&mut tester, "").await;
    let row = |id: u32| data.rows.iter().find(|row| row.data.id == id).unwrap();
    assert!(row(1).hidden_actions.is_empty() && row(1).disabled_actions.is_empty());
    assert_eq!(
        row(7).disabled_actions.get("greet").map(String::as_str),
        Some("Busy now")
    );
    assert_eq!(row(11).disabled_actions.get("greet").map(String::as_str), Some(""));

    tester.click("last").await;
    let data = rows(&mut tester, "").await;
    let last = data.rows.last().unwrap();
    assert_eq!(
        (last.data.id, last.hidden_actions.as_slice()),
        (999, ["greet".to_owned()].as_slice())
    );
}

#[tokio::test]
async fn many_rows_are_selected_by_key_or_a_page_at_a_time_and_kept_in_the_state() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    act(&mut tester, "_antilia-select", "1").await;
    act(&mut tester, "_antilia-select", "2").await;
    act(&mut tester, "_antilia-select", "10").await;
    act(&mut tester, "_antilia-select", "3").await;
    act(&mut tester, "_antilia-deselect", "1").await;
    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    tester.assert_text("selected", "2");
    let data = rows(&mut tester, "").await;
    let selected: Vec<u32> = data
        .rows
        .iter()
        .filter(|row| row.selected)
        .map(|row| row.data.id)
        .collect();
    assert_eq!(selected, [2, 3], "person 10 is hidden, so not selected");

    tester.click("next").await;
    act(&mut tester, "_antilia-select-page", "").await;
    tester.reload().await;
    tester.assert_text("selected", "22");
    assert!(rows(&mut tester, "").await.rows.iter().all(|row| row.selected));

    act(&mut tester, "_antilia-deselect-page", "").await;
    tester.reload().await;
    tester.assert_text("selected", "2");
}

#[tokio::test]
async fn one_row_is_selected_at_a_time_and_never_a_page() {
    let mut tester = tester();
    tester.start::<OnePage>(()).await;

    act(&mut tester, "_antilia-select", "1").await;
    act(&mut tester, "_antilia-select", "2").await;
    act(&mut tester, "_antilia-select-page", "").await;
    tester.reload().await;
    tester.assert_text("selected", "1");
    let data = rows(&mut tester, "").await;
    let selected: Vec<u32> = data
        .rows
        .iter()
        .filter(|row| row.selected)
        .map(|row| row.data.id)
        .collect();
    assert_eq!(selected, [2]);
}

#[tokio::test]
async fn an_infinite_table_selects_the_rows_the_browser_shows() {
    let mut tester = tester();
    tester.start::<InfinitePage>(()).await;

    tester
        .fire_with(
            "people",
            ACTION_EVENT,
            &[("action", "_antilia-select-page"), ("shown", "60")],
        )
        .await;
    tester.reload().await;
    tester.assert_text("selected", "60");
    let more = rows(&mut tester, "&more=true&first=50").await;
    let selected: Vec<bool> = more.rows.iter().map(|row| row.selected).collect();
    assert_eq!(
        selected[..11],
        [true; 10].into_iter().chain([false]).collect::<Vec<_>>()[..]
    );

    act(&mut tester, "_antilia-deselect-page", "").await;
    tester.reload().await;
    // Without `shown`, a page of rows: the first 25 of the 60.
    tester.assert_text("selected", "35");
}

#[tokio::test]
async fn the_table_has_no_other_resources() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;
    let url = options(&tester)
        .data_url
        .unwrap()
        .replace("people.rows", "people.export");

    assert_eq!(tester.fetch_url(url).await.status(), StatusCode::NOT_FOUND);
}
