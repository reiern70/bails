//! The data table of Advanced Widgets (#62), server side: its columns, headers and navigation from its HTML and its
//! code; the rows of a thousand people as JSON at the table's resource, paged, sorted, filtered and loaded further for
//! an infinite table; row actions that get the row their key names; the navigation's and the headers' actions; and
//! the selection kept in the page's state, the core's `TableState` or the widgets', which Bails' own table shows as
//! well (#135). Driven with the tester (#8), as the widget drives the table in a browser:
//! it fetches the `dataUrl` of the table's options with the page's state token, and sends a row's action and key to
//! the table's `data-bails-on-action`.

use std::sync::Arc;

use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::table::{DataTable, PropertyColumn, TableRows, TableTextsExt};
use bails::{
    App, Component, DataPage, Error, ErrorKind, InState, Keyed, Label, Link, Loaded, Mode, Page, PageContext, Result,
    Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use bails_widgets::table::{
    ACTION_EVENT, AntiliaTable, Column, DataTableConfig, DataTableData, Footer, Navigation, RowActions, Selection,
    TableState,
};
use bails_widgets::{WidgetTextsExt, fields};
use serde::{Deserialize, Serialize};
use serde_json::json;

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

/// How many people the filter keeps, for the footer.
struct Counted;

impl Footer<String> for Counted {
    async fn footer(&self, _filter: &String, count: u64, _cx: &PageContext<'_>) -> Result<serde_json::Value> {
        Ok(json!({ "count": count }))
    }
}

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
        .columns(people_view::People {
            name: Column::new(fields!(Person: name)).sortable("name"),
            id: Column::new(fields!(Person: id)).header("number"),
            greet: Column::new(fields!(Person: name)),
        })
        .footer(Counted)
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
        nobody: Link::new(|shown: &mut Shown, _| shown.people.set_filter("nobody".into())),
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

const TEXTS: &str = "
busy = Busy now
name = Name
number = Number
greet = Greet
";

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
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

/// The token of the page's state, as the page has it now: its `bails-state` meta element.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

/// The URL of the rows, as the browser side loads them: the table's `dataUrl`, and the token of the page's state.
fn rows_url(tester: &Tester) -> String {
    let url = options(tester).data_url.expect("the options have the URL of the rows");
    format!("{url}&s={}", state(tester))
}

/// The rows the table's `dataUrl` gives, with the state's token and `query` after it.
async fn rows(tester: &mut Tester, query: &str) -> DataTableData<Person> {
    let url = rows_url(tester);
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

    tester
        .assert_attribute("people", "data-antilia", "data-table")
        .assert_attribute("people", "class", "ant-data-table");
    let options = options(&tester);
    assert_eq!(options.id, "bails-people");
    assert_eq!(options.selection, Selection::Many);
    assert!(!options.infinite);
    assert_eq!(
        options.data_url.as_deref(),
        Some("/people?r=people.rows"),
        "without the state's token, which the browser adds"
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

    let json: serde_json::Value = tester.fetch_url(rows_url(&tester)).await.json();
    assert_eq!(
        json["rows"][0],
        json!({ "key": "1", "number": 1, "selected": false, "data": { "id": 1, "name": "Person 037" } })
    );
    assert_eq!(json["footer"], json!({ "count": 900 }));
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

    let url = rows_url(&tester);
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
    let url = rows_url(&tester).replace("people.rows", "people.export");

    assert_eq!(tester.fetch_url(url).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_table_writes_its_columns_from_its_html_and_its_headers_and_navigation_in_the_pages_language() {
    let mut tester = tester();

    tester.start::<PagedPage>(()).await;

    let columns = options(&tester).columns;
    let templates: Vec<&str> = columns.iter().map(|column| column.template.as_str()).collect();
    assert_eq!(
        templates,
        [
            "<input type=\"checkbox\" class=\"ant-data-table-select\" data-dt-action=\"_antilia-select\" \
             data-dt-action-unchecked=\"_antilia-deselect\" aria-label=\"Select row\">",
            "{{name}}",
            "{{id}}",
            "<button type=\"button\" data-dt-action=\"greet\">Greet {{name}}</button>",
        ]
    );
    let classes: Vec<Option<&str>> = columns.iter().map(|column| column.css_class.as_deref()).collect();
    assert_eq!(
        classes,
        [Some("ant-data-table-selection"), Some("name"), Some("number"), None]
    );
    let footers: Vec<Option<&str>> = columns.iter().map(|column| column.footer_template.as_deref()).collect();
    assert_eq!(footers, [None, None, Some("{{count}}"), None]);

    tester
        .assert_contains(
            "<th class=\"name wicket_orderNone\" aria-sort=\"none\"><div class=\"ant-data-table-header\">\
             <a class=\"ant-data-table-sort\" href=\"#\" data-dt-action=\"_bails-sort:name\">\
             <span class=\"ant-data-table-sort-title\">Name</span></a>",
        )
        .assert_contains(
            "<th class=\"number\"><div class=\"ant-data-table-header\"><span class=\"ant-data-table-sort-title\">\
             Number</span></div></th>",
        )
        .assert_contains(
            "<th class=\"ant-data-table-selection\"><input type=\"checkbox\" class=\"ant-data-table-select-page\" \
             data-dt-action=\"_antilia-select-page\" data-dt-action-unchecked=\"_antilia-deselect-page\" \
             aria-label=\"Select all rows on this page\"></th>",
        )
        .assert_contains("<tr class=\"navigation\"><td colspan=\"4\">")
        .assert_contains("<a class=\"next\" data-dt-action=\"_bails-next\" title=\"Go to next page\" aria-disabled=\"true\">&gt;</a>")
        .assert_contains("<tbody></tbody><tfoot><tr class=\"ant-data-table-footer\"><td class=\"ant-data-table-selection\"></td><td class=\"name\"></td><td class=\"number\"></td><td></td></tr></tfoot>")
        .assert_not_contains("bails:id=\"greet\"");
    assert!(
        tester.head().iter().any(|item| item.url.contains("data-table")),
        "the page loads the table's script"
    );
}

#[tokio::test]
async fn the_rows_tell_the_navigation_which_rows_and_page_it_shows() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    let navigation = |label: &str, page, pages| Navigation {
        label: label.into(),
        page,
        pages,
    };
    assert_eq!(
        rows(&mut tester, "").await.navigation,
        Some(navigation("Showing 1 to 20 of 900", 0, 45))
    );

    tester.click("last").await;
    assert_eq!(
        rows(&mut tester, "").await.navigation,
        Some(navigation("Showing 881 to 900 of 900", 44, 45))
    );

    tester.click("nobody").await;
    let data = rows(&mut tester, "").await;
    assert!(data.rows.is_empty());
    assert_eq!(data.navigation, Some(navigation("No Records Found", 0, 0)));
    assert_eq!(data.footer, Some(json!({ "count": 0 })));
}

#[tokio::test]
async fn the_navigation_shows_another_page_and_has_the_browser_load_its_rows() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    act(&mut tester, "_bails-next", "").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.updates.is_empty(), "the table stays as it is");
    let calls: Vec<(&str, &[serde_json::Value])> = answer
        .calls
        .iter()
        .map(|call| (call.name.as_str(), call.args.as_slice()))
        .collect();
    assert_eq!(
        calls,
        [(
            "antilia.data-table.reload",
            [json!("bails-people"), json!({ "top": true })].as_slice()
        )]
    );
    assert_eq!(rows(&mut tester, "").await.current_page, Some(1));

    for (action, page) in [
        ("_bails-last", 44),
        ("_bails-next", 44),
        ("_bails-previous", 43),
        ("_bails-first", 0),
        ("_bails-previous", 0),
    ] {
        act(&mut tester, action, "").await;
        assert_eq!(rows(&mut tester, "").await.current_page, Some(page), "{action}");
    }
}

#[tokio::test]
async fn a_header_sorts_the_rows_up_then_down_and_renders_the_table_again() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;
    tester.click("next").await;
    let version = tester
        .element("people")
        .unwrap()
        .attribute("data-bails-widget")
        .unwrap()
        .to_owned();
    tester.reload().await;
    assert_eq!(
        tester.element("people").unwrap().attribute("data-bails-widget"),
        Some(version.as_str()),
        "the same table, though the state's token changed"
    );

    act(&mut tester, "_bails-sort:name", "").await;

    tester
        .assert_updated("people")
        .assert_contains("<th class=\"name wicket_orderUp\" aria-sort=\"ascending\">");
    assert_ne!(
        tester.element("people").unwrap().attribute("data-bails-widget"),
        Some(version.as_str()),
        "another table, which the browser starts anew"
    );
    let data = rows(&mut tester, "").await;
    assert_eq!(data.current_page, Some(0), "a new sort starts over");
    assert_eq!(keys(&data)[..3], [973, 946, 919], "Person 001, 002 and 003");

    act(&mut tester, "_bails-sort:name", "").await;
    tester.assert_contains("<th class=\"name wicket_orderDown\" aria-sort=\"descending\">");
    assert_eq!(keys(&rows(&mut tester, "").await)[..2], [27, 54], "Person 999 and 998");

    act(&mut tester, "_bails-sort:nonsense", "").await;
    tester.assert_contains("<th class=\"name wicket_orderNone\" aria-sort=\"none\">");
    assert_eq!(
        keys(&rows(&mut tester, "").await)[..3],
        [1, 2, 3],
        "a key the provider does not know leaves the rows in its order"
    );
}

#[tokio::test]
async fn an_infinite_table_has_no_navigation() {
    let mut tester = tester();
    tester.start::<InfinitePage>(()).await;

    tester.assert_not_contains("class=\"navigation\"");
    assert_eq!(rows(&mut tester, "").await.navigation, None);

    act(&mut tester, "_bails-next", "").await;
    tester.assert_status(StatusCode::OK);
    assert!(tester.ajax_answer().unwrap().calls.is_empty());
}

#[tokio::test]
async fn one_row_at_a_time_has_no_checkbox_for_the_page() {
    let mut tester = tester();

    tester.start::<OnePage>(()).await;

    tester
        .assert_contains("<th class=\"ant-data-table-selection\"></th>")
        .assert_not_contains("ant-data-table-select-page");
}

// One state for both tables (#135): a page keeps the core's `TableState`, or the widgets', and shows either table.

/// The core's state, which keeps no selection.
type CoreState = bails::table::TableState<String>;

/// A page's state, `T` the core's `TableState` or the widgets'.
#[derive(Serialize, Deserialize)]
struct Kept<T> {
    people: T,
}

type CoreKept = Kept<CoreState>;
type WidgetsKept = Kept<TableState<String>>;

/// The people whose names hold a 7, sorted by name down, on their third page.
fn kept<T: From<CoreState>>() -> Kept<T> {
    let mut people = CoreState::new("7".to_owned());
    people.sort_by("name");
    people.sort_by("name");
    people.set_page(2);
    Kept { people: people.into() }
}

#[template("templates/kept.html")]
struct KeptView;

/// The browser's table, over the core's state.
struct BrowserOverCore;

impl Page for BrowserOverCore {
    type Params = ();
    type State = CoreKept;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<CoreKept> {
        Ok(kept())
    }

    fn build(_kept: &CoreKept) -> Box<dyn Component<CoreKept>> {
        Box::new(KeptView {
            people: AntiliaTable::new(People, lens!(CoreKept => people)).columns(kept_view::People {
                name: Column::new(fields!(Person: name)).sortable("name"),
            }),
        })
    }
}

/// The same, whose rows may be selected: the core's state cannot keep them.
struct SelectingOverCore;

impl Page for SelectingOverCore {
    type Params = ();
    type State = CoreKept;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<CoreKept> {
        Ok(kept())
    }

    fn build(_kept: &CoreKept) -> Box<dyn Component<CoreKept>> {
        Box::new(KeptView {
            people: AntiliaTable::new(People, lens!(CoreKept => people))
                .columns(kept_view::People {
                    name: Column::new(fields!(Person: name)),
                })
                .selection(Selection::Many),
        })
    }
}

/// The browser's table, over the widgets' state.
struct BrowserOverWidgets;

impl Page for BrowserOverWidgets {
    type Params = ();
    type State = WidgetsKept;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<WidgetsKept> {
        Ok(kept())
    }

    fn build(_kept: &WidgetsKept) -> Box<dyn Component<WidgetsKept>> {
        Box::new(KeptView {
            people: AntiliaTable::new(People, lens!(WidgetsKept => people))
                .columns(kept_view::People {
                    name: Column::new(fields!(Person: name)).sortable("name"),
                })
                .selection(Selection::Many),
        })
    }
}

#[template("templates/kept_server.html")]
struct KeptServerView;

/// Bails' own table, rendered on the server, over the widgets' state: through its core's part, `people.table`.
struct ServerOverWidgets;

impl DataPage for ServerOverWidgets {
    type Params = ();
    type State = WidgetsKept;
    type Data = TableRows<Person>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<WidgetsKept> {
        Ok(kept())
    }

    async fn load(kept: &WidgetsKept, cx: &PageContext<'_>) -> Result<TableRows<Person>> {
        TableRows::load(&People, &kept.people, 20, cx).await
    }

    fn build(
        _page: &Loaded<WidgetsKept, TableRows<Person>>,
    ) -> Box<dyn Component<Loaded<WidgetsKept, TableRows<Person>>>> {
        let table = DataTable::new(
            InState(lens!(WidgetsKept => people.table)),
            |page: &Loaded<WidgetsKept, TableRows<Person>>| page.data(),
        )
        .column(PropertyColumn::new("name", lens!(Person => name)).sortable("name"));
        Box::new(KeptServerView { people: table })
    }
}

fn kept_tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<BrowserOverCore>("/core")
        .mount::<SelectingOverCore>("/selecting")
        .mount::<BrowserOverWidgets>("/widgets")
        .mount::<ServerOverWidgets>("/server")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Db::new())
}

/// The keys of the rows Bails' own table shows, in their order.
fn rendered(tester: &Tester) -> Vec<u32> {
    let html = tester.html();
    let marker = "bails:path=\"people:rows:";
    html.match_indices(marker)
        .filter_map(|(at, _)| {
            let rest = &html[at + marker.len()..];
            rest[..rest.find('"')?].parse().ok()
        })
        .collect()
}

#[tokio::test]
async fn both_tables_show_the_same_rows_for_the_same_state() {
    let mut tester = kept_tester();

    tester.start::<ServerOverWidgets>(()).await;
    tester.assert_status(StatusCode::OK);
    let server = rendered(&tester);
    assert_eq!(server.len(), 20);

    tester.start::<BrowserOverWidgets>(()).await;
    let widgets = rows(&mut tester, "").await;
    assert_eq!(widgets.current_page, Some(2));
    assert_eq!(keys(&widgets), server, "the widgets' state, in either table");
    tester.assert_contains("<th class=\"name wicket_orderDown\" aria-sort=\"descending\">");

    tester.start::<BrowserOverCore>(()).await;
    let core = rows(&mut tester, "").await;
    assert_eq!(keys(&core), server, "the core's state, in the browser's table");
    assert!(core.rows.iter().all(|row| !row.selected));
}

#[tokio::test]
async fn the_browsers_table_turns_and_sorts_the_cores_state() {
    let mut tester = kept_tester();
    tester.start::<BrowserOverCore>(()).await;
    let count = rows(&mut tester, "")
        .await
        .item_count
        .expect("the rows tell their count");

    act(&mut tester, "_bails-last", "").await;
    let last = bails::table::last_page(count, 20);
    assert_eq!(rows(&mut tester, "").await.current_page, Some(last));
    act(&mut tester, "_bails-next", "").await;
    assert_eq!(
        rows(&mut tester, "").await.current_page,
        Some(last),
        "never past the last page"
    );

    act(&mut tester, "_bails-sort:name", "").await;
    let sorted = rows(&mut tester, "").await;
    assert_eq!(sorted.current_page, Some(0), "a new sort starts over");
    assert_eq!(sorted.rows[0].data.name, "Person 007", "up by name, the filter kept");

    act(&mut tester, "_antilia-select", "7").await;
    tester.assert_status(StatusCode::OK);
    assert!(
        rows(&mut tester, "").await.rows.iter().all(|row| !row.selected),
        "a table whose rows may not be selected selects none"
    );
}

#[tokio::test]
async fn the_cores_state_keeps_no_selection() {
    let mut tester = kept_tester();

    tester.start::<SelectingOverCore>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        tester.html().contains("bails_widgets::table::TableState"),
        "{}",
        tester.html()
    );
}
