//! The data table of Advanced Widgets (#62), rendered on the server (#229): its rows, columns, headers, navigation and
//! footer from its HTML, its code and the rows the page loads, paged, sorted, filtered and grown for an infinite table,
//! up to its most; row actions that get the row their key names among those shown; the navigation's and the headers'
//! actions; the selection kept in the page's state, the core's `TableState` or the widgets', which Bails' own table
//! shows as well (#135); the sort keys the browser sends, which reach no provider unless a column of the table sorts
//! by them (#151); and its links without JavaScript (#131), which a link the table did not write cannot forge.
//! Driven with the tester (#8), as the table's module drives it in a browser: it sends a row's action and key to the
//! table's `data-bails-on-action`, or follows a link. And the markup of each state the server writes is that of the
//! contract of `@antilia/rendered` (#400).

mod markup_contract;

use std::collections::BTreeSet;
use std::future::poll_fn;
use std::sync::{Arc, Mutex};
use std::task::Poll;

use antilia_widgets::table::{
    ACTION_EVENT, AntiliaTable, BodyHeight, CANCEL_ACTION, CONFIRM_ACTION, Column, Confirmation, Footer, JsonRows,
    JsonRowsResource, MountedRows, PLUS, Place, RECOUNT_ACTION, ROWS_CALL, ROWS_PER_PAGE_ACTION, Reading, RowActions,
    Selection, TableData, TableState, ToolbarAction, link_event, row_again, rows_again,
};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::push::{PUSH_EVENT, TopicOf};
use bails::table::{DataTable, PropertyColumn, TableRows, TableTextsExt};
use bails::{
    App, Args, Body, Component, ComponentExt, DataPage, Error, ErrorKind, EventContext, Handle, InState, Keyed, Label,
    Link, Loaded, Mode, PageContext, ResourceContext, Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use http::Request;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_service::Service;

const GREETED: Handle = Handle::new();

const PEOPLE_ROWS: TopicOf<antilia_widgets::table::RowsPush> = TopicOf::new("people");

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

/// The people, which the application puts into the requests' extensions, as it would a database pool; the keys it was
/// asked to sort them by; and the most rows one query asked for.
#[derive(Clone)]
struct Db {
    people: Arc<Vec<Person>>,
    sorts: Arc<Mutex<Vec<String>>>,
    most: Arc<Mutex<u64>>,
}

impl Db {
    /// Person `id` is called `Person <id * 37 % 1000>`, so the names are all different, and sorting by them is not
    /// sorting by id: `Person 001` is person 973. The people whose id ends in 0 are hidden.
    fn new() -> Self {
        Self::of(1000)
    }

    /// The first `count` people.
    fn of(count: u32) -> Self {
        let people = (1..=count)
            .map(|id| Person {
                id,
                name: name(id),
                hidden: id % 10 == 0,
            })
            .collect();
        Self {
            people: Arc::new(people),
            sorts: Arc::default(),
            most: Arc::default(),
        }
    }

    /// The keys the provider was asked to sort the people by, each once, in the order it first was.
    fn sorted_by(&self) -> Vec<String> {
        self.sorts.lock().unwrap().clone()
    }

    /// The most rows a query asked for.
    fn most(&self) -> u64 {
        *self.most.lock().unwrap()
    }
}

fn name(id: u32) -> String {
    format!("Person {:03}", id * 37 % 1000)
}

/// The people the users may see, whose names hold the filter's text, sorted by name or else by id.
struct People;

impl People {
    fn db<'r>(cx: &PageContext<'r>) -> Result<&'r Db> {
        cx.extension::<Db>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the application adds the database"))
    }

    fn kept(cx: &PageContext<'_>, filter: &str) -> Result<Vec<Person>> {
        Ok(Self::db(cx)?
            .people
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
        let db = Self::db(cx)?;
        if let Some(sort) = query.sort {
            let mut sorts = db.sorts.lock().unwrap();
            if !sorts.contains(&sort.key) {
                sorts.push(sort.key.clone());
            }
        }
        {
            let mut most = db.most.lock().unwrap();
            *most = (*most).max(query.count);
        }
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
// one at a time, an infinite one, and one whose state sorts by a key its columns lost.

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

/// The rows the page loaded.
struct Data {
    people: TableData<Person>,
}

type View = Loaded<Shown, Data>;

/// The rows of a table a page at a time, whose column `name` sorts them.
async fn paged(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
    let people = Reading::new()
        .sortable(["name"])
        .load_with_footer(&People, &shown.people, &Counted, cx)
        .await?;
    Ok(Data { people })
}

fn table() -> AntiliaTable<View, Person, String> {
    AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
        .page_links(0)
        .resizable_columns(None)
}

fn view(table: AntiliaTable<View, Person, String>) -> Box<dyn Component<View>> {
    let table = table
        .columns(people_view::People {
            name: Column::new(fields!(Person: name)).sortable("name").hideable(),
            id: Column::new(fields!(Person: id)).header("number").hideable(),
            greet: Column::new(fields!(Person: name)),
        })
        .action("greet", |page: &mut View, person: &Person, cx| {
            page.greeted = Some(person.name.clone());
            cx.add(&GREETED);
        })
        .row_actions(|person: &Person| match person.id {
            991.. => RowActions::new().hide("greet"),
            id if id % 7 == 0 => RowActions::new().disable("greet", "busy"),
            id if id % 11 == 0 => RowActions::new().disable("greet", ""),
            _ => RowActions::new(),
        });
    Box::new(PeopleView {
        people: table,
        next: Link::new(|page: &mut View, _| {
            let next = page.people.page() + 1;
            page.people.set_page(next);
        }),
        last: Link::new(|page: &mut View, _| page.people.set_page(999)),
        sort: Link::new(|page: &mut View, _| page.people.sort_by("name")),
        search: Link::new(|page: &mut View, _| page.people.set_filter("7".into())),
        nobody: Link::new(|page: &mut View, _| page.people.set_filter("nobody".into())),
        greeted: Label::new(InState(lens!(Shown => greeted?))).handle(GREETED),
        selected: Label::new(|page: &View| page.people.selected().len()),
    })
}

struct PagedPage;

impl DataPage for PagedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        paged(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(table().selection(Selection::Many))
    }
}

struct OnePage;

/// The paged table, which says which row's action could not run; `greet` asks first.
struct MissedPage;

impl DataPage for MissedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        paged(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = table()
            .confirm("greet", Confirmation::new("greet", "greet"))
            .on_not_found_action(|page: &mut View, action, key, person: Option<&Person>, cx| {
                page.greeted = Some(format!("{action} {key} {:?}", person.map(|person| person.id)));
                cx.add(&GREETED);
            });
        view(table)
    }
}

impl DataPage for OnePage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        paged(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(table().selection(Selection::One))
    }
}

/// An infinite table, 25 rows at a time, a hundred at most.
struct InfinitePage;

impl DataPage for InfinitePage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        let people = Reading::new()
            .per_page(25)
            .infinite()
            .most(100)
            .sortable(["name"])
            .load_with_footer(&People, &shown.people, &Counted, cx)
            .await?;
        Ok(Data { people })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(table().selection(Selection::Many))
    }
}

/// The paged table, whose state sorts its rows by a key that none of its columns has any longer: the state outlived
/// a change of the table's code (#151).
struct StalePage;

impl DataPage for StalePage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        let mut shown = shown();
        shown.people.sort_by("removed");
        Ok(shown)
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        paged(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(table().selection(Selection::Many))
    }
}

// Two tables of the same rows, on one page, whose actions are links.

#[template("templates/two_tables.html")]
struct TwoView;

#[derive(Default, Serialize, Deserialize)]
struct Two {
    people: TableState<String>,
    others: TableState<String>,
    greeted: Option<String>,
}

struct TwoData {
    people: TableData<Person>,
    others: TableData<Person>,
}

type TwoLoaded = Loaded<Two, TwoData>;

struct TwoPage;

impl DataPage for TwoPage {
    type Params = ();
    type State = Two;
    type Data = TwoData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Two> {
        Ok(Two::default())
    }

    async fn load(two: &Two, cx: &PageContext<'_>) -> Result<TwoData> {
        Ok(TwoData {
            people: Reading::new().load(&People, &two.people, cx).await?,
            others: Reading::new().load(&People, &two.others, cx).await?,
        })
    }

    fn build(_page: &TwoLoaded) -> Box<dyn Component<TwoLoaded>> {
        let greet = |table: &'static str| {
            move |page: &mut TwoLoaded, person: &Person, cx: &mut bails::EventContext<'_>| {
                page.greeted = Some(format!("{} in {table}", person.name));
                cx.add(&GREETED);
            }
        };
        Box::new(TwoView {
            people: AntiliaTable::new(InState(lens!(Two => people)), |page: &TwoLoaded| &page.data().people)
                .columns(two_view::People {
                    name: Column::new(fields!(Person: name)),
                    greet: Column::new(fields!(Person: name)),
                })
                .action("greet", greet("people"))
                .row_actions(|person: &Person| {
                    if person.id == 2 {
                        RowActions::new().disable("greet", "busy")
                    } else {
                        RowActions::new()
                    }
                }),
            others: AntiliaTable::new(InState(lens!(Two => others)), |page: &TwoLoaded| &page.data().others)
                .columns(two_view::Others {
                    name: Column::new(fields!(Person: name)),
                    greet: Column::new(fields!(Person: name)),
                })
                .action("greet", greet("others")),
            greeted: Label::new(InState(lens!(Two => greeted?))).handle(GREETED),
        })
    }
}

/// The paged table, whose action `greet` asks first.
struct AskingPage<const OVER_PAGE: bool>;

impl<const OVER_PAGE: bool> DataPage for AskingPage<OVER_PAGE> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        paged(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let question = Confirmation::new("greet", "greet-question")
            .args(|person: &Person| Args::new().with("name", person.name.clone()));
        let question = if OVER_PAGE { question.over_page() } else { question };
        view(table().selection(Selection::Many).confirm("greet", question))
    }
}

const TEXTS: &str = "
add = Add a person
new = New person
greet-question = Greet <{ $name }>?
busy = Busy now
name = Name
number = Number
greet = Greet
    .title = Say \"hello\" & wave
";

fn tester() -> Tester {
    tester_with(&Db::new())
}

/// The tester, whose application reads the people of `db`.
fn tester_with(db: &Db) -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PagedPage>("/people")
        .mount::<MissedPage>("/missed")
        .mount::<GridPage<false>>("/grid")
        .mount::<GridPage<true>>("/grid-clear")
        .mount::<DisabledPage>("/disabled")
        .mount::<OnePage>("/person")
        .mount::<InfinitePage>("/scroll")
        .mount::<StalePage>("/stale")
        .mount::<TwoPage>("/two")
        .mount::<AskingPage<false>>("/asking")
        .mount::<AskingPage<true>>("/asking-over-page")
        .mount::<BothPage>("/both")
        .mount::<ResizedPage<true>>("/resized")
        .mount::<ResizedPage<false>>("/not-resized")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(db.clone())
}

/// A row of a table, as the server wrote it.
#[derive(Debug, PartialEq)]
struct Row {
    key: u32,
    number: u64,
    class: String,
    checked: bool,
}

/// The rows of the table at `path` on the current page.
fn rows_of(tester: &Tester, path: &str) -> Vec<Row> {
    let html = tester.html();
    let start = format!("<tr id=\"bails-{path}-row-");
    html.match_indices(&start)
        .map(|(at, _)| {
            let tag = &html[at..at + html[at..].find('>').expect("the row's tag ends")];
            let body = &html[at..at + html[at..].find("</tr>").expect("the row ends")];
            Row {
                key: attribute(tag, "data-key").parse().expect("a key"),
                number: attribute(tag, "data-number").parse().expect("a number"),
                class: attribute(tag, "class"),
                checked: body.contains("aria-label=\"Select row\" checked>"),
            }
        })
        .collect()
}

/// The value of the attribute `name` of the start tag `tag`.
fn attribute(tag: &str, name: &str) -> String {
    let start = format!(" {name}=\"");
    let at = tag.find(&start).unwrap_or_else(|| panic!("{tag} has no {name}")) + start.len();
    tag[at..at + tag[at..].find('"').unwrap()].to_owned()
}

/// The rows of the paged table.
fn rows(tester: &Tester) -> Vec<Row> {
    rows_of(tester, "people")
}

/// The keys of the rows of the table at `path`.
fn keys_of(tester: &Tester, path: &str) -> Vec<u32> {
    rows_of(tester, path).iter().map(|row| row.key).collect()
}

fn keys(tester: &Tester) -> Vec<u32> {
    keys_of(tester, "people")
}

/// The keys of the selected rows of the paged table.
fn checked(tester: &Tester) -> Vec<u32> {
    rows(tester)
        .iter()
        .filter(|row| row.checked)
        .map(|row| row.key)
        .collect()
}

/// Sends the table the action `action` of the row with `key`, as a click on an element of the row does.
async fn act(tester: &mut Tester, action: &str, key: &str) {
    act_on(tester, "people", action, key).await;
}

/// Sends the table at `path` the action `action` of the row with `key`, as [`act`].
async fn act_on(tester: &mut Tester, path: &str, action: &str, key: &str) {
    tester
        .fire_with(path, ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

/// The URL of the link of the table at `path` that sends `action` for the row with `key`, or for none, as the browser
/// follows it.
fn link(tester: &Tester, path: &str, action: &str, key: Option<&str>) -> String {
    try_link(tester, path, action, key).unwrap_or_else(|| panic!("no link {action} {key:?} in {path}"))
}

fn try_link(tester: &Tester, path: &str, action: &str, key: Option<&str>) -> Option<String> {
    let html = tester.html();
    let target = format!("e={path}.{}~", link_event(action, key));
    html.match_indices("href=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(&target))
}

// The tests.

/// What the page writes of the label that greets, with `text`.
fn greeted(text: &str) -> String {
    format!(
        "id=\"bails-greeted\" bails:path=\"greeted\" bails:handle=\"{}\">{text}</span>",
        GREETED.name()
    )
}

#[tokio::test]
async fn the_table_writes_its_rows_headers_navigation_and_footer_as_advanced_widgets_draws_them() {
    let mut tester = tester();

    tester.start::<PagedPage>(()).await;

    tester
        .assert_attribute("people", "class", "ant-data-table")
        .assert_attribute("people", "data-antilia-table", "")
        .assert_attribute("people", "data-bails-on-action", "/people?e=people.action")
        .assert_no_attribute("people", "data-antilia")
        .assert_no_attribute("people", "data-antilia-options")
        .assert_no_attribute("people", "data-bails-widget");
    tester
        .assert_contains(
            "<tr id=\"bails-people-row-1\" data-key=\"1\" data-number=\"1\" class=\"even\">\
             <td class=\"ant-data-table-selection\"><input type=\"checkbox\" class=\"ant-data-table-select\" \
             data-dt-action=\"_antilia-select\" data-dt-action-unchecked=\"_antilia-deselect\" \
             aria-label=\"Select row\"></td><td class=\"name\">Person 037</td><td class=\"number\">1</td><td>\
             <button type=\"button\" data-dt-action=\"greet\" title=\"Say &quot;hello&quot; &amp; wave\">Greet \
             Person 037</button></td></tr>\
             <tr id=\"bails-people-row-2\" data-key=\"2\" data-number=\"2\" class=\"odd\">",
        )
        .assert_contains(
            "<th class=\"name wicket_orderNone\" aria-sort=\"none\"><div class=\"ant-data-table-header\">\
             <a class=\"ant-data-table-sort\" href=\"",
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
        .assert_contains(
            "<tr class=\"navigation\"><td colspan=\"4\"><div class=\"ant-data-table-navigation\">\
             <div class=\"ant-data-table-paging\"><div class=\"navigatorLabel\">\
             <div data-bails-navigation=\"label\" role=\"status\">Showing 1 to 20 of 900</div></div>\
             <div class=\"navigator\"><div><a class=\"first\" data-dt-action=\"_bails-first\" \
             title=\"Go to first page\" aria-disabled=\"true\">&lt;&lt;</a><a class=\"prev\" \
             data-dt-action=\"_bails-previous\" title=\"Go to previous page\" aria-disabled=\"true\">&lt;</a>\
             <a class=\"next\" data-dt-action=\"_bails-next\" title=\"Go to next page\" href=\"",
        )
        .assert_contains(
            "</tbody><tfoot><tr class=\"ant-data-table-footer\"><td class=\"ant-data-table-selection\"></td>\
             <td class=\"name\"></td><td class=\"number\">900</td><td></td></tr></tfoot>",
        )
        .assert_not_contains("bails:id=\"greet\"")
        .assert_not_contains("ant-data-table-more");
    assert_eq!(rows(&tester).len(), 20);
    assert_eq!(
        keys(&tester)[..12],
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13],
        "person 10 is hidden"
    );
    assert_eq!(rows(&tester)[19].number, 20);
    let head = tester.head();
    assert!(
        head.iter()
            .any(|item| item.url.contains("/widgets/modules/data-table-")),
        "the table's module"
    );
    assert!(head.iter().any(|item| item.url.contains("/widgets/server/data-table-")));
    assert!(
        !head.iter().any(|item| item.url.contains("/widgets/assets/data-table")),
        "no script of Advanced Widgets"
    );
}

#[tokio::test]
async fn the_rows_are_paged_sorted_and_filtered_as_the_state_asks() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    tester.click("next").await;
    let shown = rows(&tester);
    assert_eq!((shown[0].number, shown[0].key), (21, 23));
    tester.assert_contains(">Showing 21 to 40 of 900</div>");

    tester.click("last").await;
    let shown = rows(&tester);
    assert_eq!(
        (shown.len(), shown[19].number),
        (20, 900),
        "page 999 is past the last, so the last shows"
    );
    tester
        .assert_contains(">Showing 881 to 900 of 900</div>")
        .assert_contains("title=\"Go to next page\" aria-disabled=\"true\">&gt;</a>");

    tester.click("sort").await;
    assert_eq!(
        keys(&tester)[..3],
        [973, 946, 919],
        "Person 001, 002 and 003, from the first page"
    );

    tester.click("sort").await;
    assert_eq!(keys(&tester)[..2], [27, 54], "Person 999 and 998");

    tester.click("search").await;
    // Of the numbers 000 to 999, 271 hold a 7; 19 of them end in 0, the hidden people's.
    tester
        .assert_contains(">Showing 1 to 20 of 252</div>")
        .assert_contains("<td class=\"number\">252</td>")
        .assert_contains("<td class=\"name\">Person 997</td>");

    tester.click("nobody").await;
    assert!(rows(&tester).is_empty());
    tester
        .assert_contains("-rows\" data-bails-veil=\"\"></tbody>")
        .assert_contains("<td class=\"number\">0</td>");
    assert!(
        !tester.html().contains("class=\"navigation\""),
        "no page: the navigation would hold only its label"
    );
    assert!(try_link(&tester, "people", "_bails-next", None).is_none());
}

#[tokio::test]
async fn a_row_action_gets_the_row_its_key_names_and_keeps_the_page() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;
    tester.click("sort").await;

    act(&mut tester, "greet", "919").await;

    tester.assert_updated("greeted").assert_text("greeted", "Person 003");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.redirect.is_none(), "the page stays");
}

#[tokio::test]
async fn a_row_action_runs_nothing_for_a_row_not_shown_or_that_leaves_it_out() {
    let mut tester = tester();

    for (action, key, status) in [
        ("greet", "10", StatusCode::OK),
        ("greet", "23", StatusCode::OK),
        ("greet", "4711", StatusCode::OK),
        ("greet", "nobody", StatusCode::OK),
        ("greet", "", StatusCode::BAD_REQUEST),
        ("wave", "1", StatusCode::OK),
        ("wave", "", StatusCode::NOT_FOUND),
        ("_antilia-wave", "1", StatusCode::NOT_FOUND),
        ("greet", "7", StatusCode::OK),
        ("greet", "11", StatusCode::OK),
    ] {
        tester.start::<PagedPage>(()).await;
        act(&mut tester, action, key).await;
        assert_eq!(tester.status(), status, "{action} {key}");
        if status == StatusCode::OK {
            tester.assert_updated("people").assert_text("greeted", "");
        }
    }
    tester.start::<PagedPage>(()).await;
    tester.click("last").await;
    act(&mut tester, "greet", "999").await;
    tester.assert_updated("people").assert_text("greeted", "");
}

#[tokio::test]
async fn a_row_action_that_cannot_run_reaches_the_pages_handler() {
    let mut tester = tester();

    for (action, key, told) in [
        ("greet", "4711", "greet 4711 None"),
        ("greet", "7", "greet 7 Some(7)"),
        ("wave", "1", "wave 1 Some(1)"),
    ] {
        tester.start::<MissedPage>(()).await;
        act(&mut tester, action, key).await;
        tester.assert_updated("people").assert_text("greeted", told);
    }
    for (action, key) in [
        ("greet".to_owned(), "9".repeat(1025)),
        ("w".repeat(1025), "1".to_owned()),
    ] {
        tester.start::<MissedPage>(()).await;
        act(&mut tester, &action, &key).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_confirmed_action_on_a_row_gone_reaches_the_pages_handler() {
    let mut tester = tester();
    tester.start::<MissedPage>(()).await;

    act(&mut tester, "greet", "1").await;
    tester.click("last").await;
    act(&mut tester, CONFIRM_ACTION, "").await;

    tester.assert_text("greeted", "greet 1 None");
}

#[tokio::test]
async fn the_rows_leave_out_and_disable_their_actions() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    tester
        .assert_contains(
            "<td><button type=\"button\" data-dt-action=\"greet\" class=\"ant-data-table-action-disabled\" \
             aria-disabled=\"true\" title=\"Busy now\" aria-description=\"Busy now\">Greet Person 259</button></td>",
        )
        .assert_contains(
            "<td><button type=\"button\" data-dt-action=\"greet\" title=\"Say &quot;hello&quot; &amp; wave\" \
             class=\"ant-data-table-action-disabled\" aria-disabled=\"true\">Greet Person 407</button></td>",
        );

    tester.click("last").await;
    tester.assert_contains(
        "<tr id=\"bails-people-row-999\" data-key=\"999\" data-number=\"900\" class=\"odd\">\
         <td class=\"ant-data-table-selection\"><input type=\"checkbox\" class=\"ant-data-table-select\" \
         data-dt-action=\"_antilia-select\" data-dt-action-unchecked=\"_antilia-deselect\" aria-label=\"Select row\">\
         </td><td class=\"name\">Person 963</td><td class=\"number\">999</td><td></td></tr>",
    );
}

#[tokio::test]
async fn many_rows_are_selected_by_key_or_those_shown_at_once_and_kept_in_the_state() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    for (action, key) in [
        ("_antilia-select", "1"),
        ("_antilia-select", "2"),
        ("_antilia-select", "10"),
        ("_antilia-select", "23"),
        ("_antilia-select", "3"),
        ("_antilia-deselect", "1"),
    ] {
        act(&mut tester, action, key).await;
        tester.assert_status(StatusCode::OK).assert_updated("people");
    }
    assert_eq!(
        checked(&tester),
        [2, 3],
        "person 10 is hidden and 23 not shown, so not selected"
    );
    tester.reload().await;
    tester.assert_text("selected", "2");
    assert_eq!(checked(&tester), [2, 3]);
    assert_eq!(rows(&tester)[1].class, "odd selected");
    tester.assert_contains("aria-label=\"Select all rows on this page\" data-dt-indeterminate></th>");

    tester.click("next").await;
    act(&mut tester, "_antilia-select-page", "").await;
    tester.assert_updated("people");
    assert_eq!(checked(&tester).len(), 20);
    tester.assert_contains("aria-label=\"Select all rows on this page\" checked></th>");
    tester.reload().await;
    tester.assert_text("selected", "22");

    act(&mut tester, "_antilia-deselect-page", "").await;
    assert!(checked(&tester).is_empty());
    tester.reload().await;
    tester.assert_text("selected", "2");
}

#[tokio::test]
async fn one_row_is_selected_at_a_time_and_never_those_shown_at_once() {
    let mut tester = tester();
    tester.start::<OnePage>(()).await;
    tester
        .assert_contains("<th class=\"ant-data-table-selection\"></th>")
        .assert_not_contains("ant-data-table-select-page");

    act(&mut tester, "_antilia-select", "1").await;
    act(&mut tester, "_antilia-select", "2").await;
    act(&mut tester, "_antilia-select-page", "").await;

    tester.reload().await;
    tester.assert_text("selected", "1");
    assert_eq!(checked(&tester), [2]);
}

#[tokio::test]
async fn an_infinite_table_grows_by_a_page_up_to_its_most() {
    let db = Db::new();
    let mut tester = tester_with(&db);
    tester.start::<InfinitePage>(()).await;
    tester
        .assert_not_contains("class=\"navigation\"")
        .assert_contains("<tr class=\"ant-data-table-more\"><td colspan=\"4\"><a href=\"")
        .assert_contains("data-dt-action=\"_antilia-more\">Show more</a></td></tr></tbody>")
        .assert_contains("<td class=\"number\">900</td>");
    assert_eq!(rows(&tester).len(), 25);

    act(&mut tester, "_antilia-more", "").await;
    tester.assert_updated("people");
    let shown = rows(&tester);
    assert_eq!(shown.len(), 50);
    assert_eq!((shown[25].number, shown[25].key), (26, 28));
    assert!(tester.calls().is_empty(), "it stays where it is scrolled to");

    act(&mut tester, "_antilia-more", "").await;
    act(&mut tester, "_antilia-more", "").await;
    assert_eq!(rows(&tester).len(), 100);
    tester.assert_not_contains("ant-data-table-more");
    act(&mut tester, "_antilia-more", "").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(rows(&tester).len(), 100, "a hundred at most");

    // A state that asks for every row still reads a hundred.
    tester.click("last").await;
    assert_eq!(rows(&tester).len(), 100);
    assert_eq!(db.most(), 100, "no query asked for more");

    // The rows shown are selected, whatever the browser says it shows.
    tester
        .fire_with(
            "people",
            ACTION_EVENT,
            &[("action", "_antilia-select-page"), ("shown", "900")],
        )
        .await;
    tester.reload().await;
    tester.assert_text("selected", "100");

    act(&mut tester, "_bails-next", "").await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

/// Asks for the next rows as the module does from a table that shows `shown` rows up to the one of the key `last`, and
/// gives the ids of the updates and the HTML of the first.
async fn more(tester: &mut Tester, shown: usize, last: u32) -> (Vec<String>, String) {
    let (shown, last) = (shown.to_string(), last.to_string());
    let fields = [("action", "_antilia-more"), ("shown", &*shown), ("last", &*last)];
    tester.fire_with("people", ACTION_EVENT, &fields).await;
    tester.assert_status(StatusCode::OK);
    let updates = &tester.ajax_answer().expect("an answer").updates;
    (
        updates.iter().map(|update| update.id.clone()).collect(),
        updates[0].html.clone(),
    )
}

/// `html` without the URLs of its links, which hold the render that wrote them.
fn without_links(html: &str) -> String {
    let mut parts = html.split("href=\"");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str(&part[part.find('"').expect("the href ends")..]);
    }
    out
}

#[tokio::test]
async fn the_next_rows_come_alone_to_a_table_that_shows_those_before() {
    let mut tester = tester();
    tester.start::<InfinitePage>(()).await;
    act(&mut tester, "_antilia-select", "2").await;
    let mut shown = keys(&tester);
    for pages in 2..=4 {
        let (ids, added) = more(&mut tester, shown.len(), *shown.last().expect("rows")).await;
        assert_eq!(ids, ["bails-people:rows"]);
        assert_eq!(added.matches("<tr id=").count(), 25, "{added}");
        assert_eq!(added.contains("ant-data-table-more"), pages < 4);
        tester.reload().await;
        shown = keys(&tester);
        assert_eq!(shown.len(), pages * 25);
        let rows = &added[added.find("<tr").expect("rows")..added.find("</tbody>").expect("their end")];
        assert!(
            without_links(tester.html()).contains(&without_links(rows)),
            "the rows as the whole table writes them: {rows}"
        );
    }
}

#[tokio::test]
async fn a_table_whose_next_rows_change_more_than_its_rows_renders_again() {
    let mut tester = tester();
    tester.start::<InfinitePage>(()).await;
    let last = *keys(&tester).last().expect("rows");
    assert_eq!(more(&mut tester, 24, last).await.0, ["bails-people"], "fewer shown");

    tester.start::<InfinitePage>(()).await;
    assert_eq!(
        more(&mut tester, 25, last + 1).await.0,
        ["bails-people"],
        "another last"
    );

    // All the rows shown are selected, which the selection bar says no longer once there are more.
    tester.start::<InfinitePage>(()).await;
    act(&mut tester, "_antilia-select-page", "").await;
    assert_eq!(more(&mut tester, 25, last).await.0, ["bails-people"]);
}

#[tokio::test]
async fn the_navigation_shows_another_page_and_scrolls_the_table_back_into_sight() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;

    act(&mut tester, "_bails-next", "").await;

    tester.assert_updated("people");
    let calls: Vec<(String, Vec<serde_json::Value>)> =
        tester.calls().into_iter().map(|call| (call.name, call.args)).collect();
    assert_eq!(
        calls,
        [("antilia-table-top".to_owned(), vec![json!({ "id": "bails-people" })])]
    );
    assert_eq!(rows(&tester)[0].number, 21);

    for (action, first) in [
        ("_bails-last", 881),
        ("_bails-next", 881),
        ("_bails-previous", 861),
        ("_bails-first", 1),
        ("_bails-previous", 1),
    ] {
        act(&mut tester, action, "").await;
        assert_eq!(rows(&tester)[0].number, first, "{action}");
    }
}

#[tokio::test]
async fn a_header_sorts_the_rows_up_then_down_and_renders_the_table_again() {
    let mut tester = tester();
    tester.start::<PagedPage>(()).await;
    tester.click("next").await;

    act(&mut tester, "_bails-sort:name", "").await;

    tester
        .assert_updated("people")
        .assert_contains("<th class=\"name wicket_orderUp\" aria-sort=\"ascending\">");
    assert_eq!(rows(&tester)[0].number, 1, "a new sort starts over");
    assert_eq!(keys(&tester)[..3], [973, 946, 919], "Person 001, 002 and 003");

    act(&mut tester, "_bails-sort:name", "").await;
    tester.assert_contains("<th class=\"name wicket_orderDown\" aria-sort=\"descending\">");
    assert_eq!(keys(&tester)[..2], [27, 54], "Person 999 and 998");
}

// Without JavaScript (#131).

#[tokio::test]
async fn without_javascript_the_links_turn_sort_grow_and_act() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<PagedPage>(()).await;

    tester.get(&link(&tester, "people", "_bails-next", None)).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(rows(&tester)[0].number, 21);
    tester.get(&link(&tester, "people", "_bails-last", None)).await;
    assert_eq!(rows(&tester)[19].number, 900);
    tester.get(&link(&tester, "people", "_bails-sort:name", None)).await;
    assert_eq!(keys(&tester)[..3], [973, 946, 919]);

    tester.start::<InfinitePage>(()).await;
    tester.get(&link(&tester, "people", "_antilia-more", None)).await;
    assert_eq!(rows(&tester).len(), 50);

    tester.start::<TwoPage>(()).await;
    tester.get(&link(&tester, "others", "greet", Some("3"))).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("greeted", "Person 111 in others");
    tester.assert_contains(
        "<td><a role=\"button\" data-dt-action=\"greet\" class=\"ant-data-table-action-disabled\" \
         aria-disabled=\"true\" title=\"Busy now\" aria-description=\"Busy now\">Greet</a></td>",
    );
    assert!(
        try_link(&tester, "people", "greet", Some("2")).is_none(),
        "a disabled action has no link"
    );
}

#[tokio::test]
async fn without_javascript_a_link_the_table_did_not_write_is_refused() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<TwoPage>(()).await;
    let greet = link(&tester, "people", "greet", Some("1"));
    let next = link(&tester, "people", "_bails-next", None);

    let forged = [
        // Another row's key.
        greet.replace(&link_event("greet", Some("1")), &link_event("greet", Some("3"))),
        // The disabled action's row.
        greet.replace(&link_event("greet", Some("1")), &link_event("greet", Some("2"))),
        // Another action, of the table's own.
        greet.replace(
            &link_event("greet", Some("1")),
            &link_event("_antilia-select", Some("1")),
        ),
        next.replace(&link_event("_bails-next", None), &link_event("_bails-last", None)),
        // A key added to a link without one.
        next.replace(&link_event("_bails-next", None), &link_event("_bails-next", Some("1"))),
        // The same link, of the other table.
        greet.replace("e=people.", "e=others."),
    ];
    for forged in forged {
        assert_ne!(forged, greet);
        tester.get(&forged).await;
        tester.assert_status(StatusCode::FORBIDDEN);
    }

    // A link of this page, followed on another page.
    let elsewhere = greet.replacen("/two?", "/people?", 1);
    tester.get(&elsewhere).await;
    assert_ne!(tester.status(), StatusCode::OK, "{}", tester.html());

    // A key added to the link's query targets no other row: the row is the event's.
    tester.start::<TwoPage>(()).await;
    let greet = link(&tester, "people", "greet", Some("1"));
    tester.get(&format!("{greet}&key=3")).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("greeted", "Person 037 in people");
}

/// Sends the table at `path` the action `action` as a browser without the client's script (#131) is made to: a form
/// posted to the table's `data-bails-on-action` with the page's tokens, not by Ajax. The answer's status; a redirect,
/// to the page's new version, is followed. The application reads the people of `db`.
async fn post_action(tester: &mut Tester, db: &Db, path: &str, action: &str) -> StatusCode {
    let url = tester
        .element(path)
        .and_then(|table| table.attribute("data-bails-on-action").map(str::to_owned))
        .expect("the table takes actions");
    let token = {
        const META: &str = "<meta name=\"bails-token\" content=\"";
        let html = tester.html();
        let start = html.find(META).expect("the page has its request token") + META.len();
        html[start..].split('"').next().unwrap().replace("&amp;", "&")
    };
    let state = {
        const META: &str = "<meta name=\"bails-state\" content=\"";
        let html = tester.html();
        let start = html.find(META).expect("the page has its state") + META.len();
        html[start..].split('"').next().unwrap().to_owned()
    };
    let cookies = ["bails-session", "bails-session-data"]
        .iter()
        .filter_map(|name| tester.cookie(name).map(|value| format!("{name}={value}")))
        .collect::<Vec<_>>()
        .join("; ");
    let body = form_body(&[
        ("bails-state", &state),
        ("bails-token", &token),
        ("action", action),
        ("key", ""),
    ]);
    let mut request = Request::post(&url)
        .header("host", "bails.test")
        .header("origin", "http://bails.test")
        .header("cookie", cookies)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(body))
        .unwrap();
    request.extensions_mut().insert(db.clone());
    let mut app = tester.app().clone();
    poll_fn(|cx| <App as Service<Request<Body>>>::poll_ready(&mut app, cx))
        .await
        .unwrap();
    let answer = app.call(request).await.unwrap();
    let status = answer.status();
    if status == StatusCode::SEE_OTHER {
        let location = answer.headers()["location"].to_str().unwrap().to_owned();
        tester.get(&location).await;
    }
    status
}

/// `fields` as a form's body, `application/x-www-form-urlencoded`.
fn form_body(fields: &[(&str, &str)]) -> String {
    fn encoded(text: &str) -> String {
        text.bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(byte).to_string(),
                _ => format!("%{byte:02X}"),
            })
            .collect()
    }
    fields
        .iter()
        .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
        .collect::<Vec<_>>()
        .join("&")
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

type CoreView = Loaded<CoreKept, TableData<Person>>;
type WidgetsView = Loaded<WidgetsKept, TableData<Person>>;

/// The widgets' table, over the core's state.
struct WidgetsOverCore;

impl DataPage for WidgetsOverCore {
    type Params = ();
    type State = CoreKept;
    type Data = TableData<Person>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<CoreKept> {
        Ok(kept())
    }

    async fn load(kept: &CoreKept, cx: &PageContext<'_>) -> Result<TableData<Person>> {
        Reading::new().sortable(["name"]).load(&People, &kept.people, cx).await
    }

    fn build(_page: &CoreView) -> Box<dyn Component<CoreView>> {
        Box::new(KeptView {
            people: AntiliaTable::new(InState(lens!(CoreKept => people)), |page: &CoreView| page.data())
                .resizable_columns(None)
                .columns(kept_view::People {
                    name: Column::new(fields!(Person: name)).sortable("name"),
                }),
        })
    }
}

/// The same, whose rows may be selected: the core's state cannot keep them.
struct SelectingOverCore;

impl DataPage for SelectingOverCore {
    type Params = ();
    type State = CoreKept;
    type Data = TableData<Person>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<CoreKept> {
        Ok(kept())
    }

    async fn load(kept: &CoreKept, cx: &PageContext<'_>) -> Result<TableData<Person>> {
        Reading::new().load(&People, &kept.people, cx).await
    }

    fn build(_page: &CoreView) -> Box<dyn Component<CoreView>> {
        Box::new(KeptView {
            people: AntiliaTable::new(InState(lens!(CoreKept => people)), |page: &CoreView| page.data())
                .columns(kept_view::People {
                    name: Column::new(fields!(Person: name)),
                })
                .selection(Selection::Many),
        })
    }
}

/// The widgets' table, over the widgets' state.
struct WidgetsOverWidgets;

impl DataPage for WidgetsOverWidgets {
    type Params = ();
    type State = WidgetsKept;
    type Data = TableData<Person>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<WidgetsKept> {
        Ok(kept())
    }

    async fn load(kept: &WidgetsKept, cx: &PageContext<'_>) -> Result<TableData<Person>> {
        Reading::new().sortable(["name"]).load(&People, &kept.people, cx).await
    }

    fn build(_page: &WidgetsView) -> Box<dyn Component<WidgetsView>> {
        Box::new(KeptView {
            people: AntiliaTable::new(InState(lens!(WidgetsKept => people)), |page: &WidgetsView| page.data())
                .resizable_columns(None)
                .columns(kept_view::People {
                    name: Column::new(fields!(Person: name)).sortable("name"),
                })
                .selection(Selection::Many),
        })
    }
}

#[template("templates/kept_server.html")]
struct KeptServerView;

/// Bails' own table, over the widgets' state: through its core's part, `people.table`.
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
        .mount::<WidgetsOverCore>("/core")
        .mount::<SelectingOverCore>("/selecting")
        .mount::<WidgetsOverWidgets>("/widgets")
        .mount::<ServerOverWidgets>("/server")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Db::new())
}

/// The keys of the rows Bails' own table at `path` shows, in their order.
fn rendered_of(tester: &Tester, path: &str) -> Vec<u32> {
    let html = tester.html();
    let marker = format!("bails:path=\"{path}:rows:");
    html.match_indices(&marker)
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
    let server = rendered_of(&tester, "people");
    assert_eq!(server.len(), 20);

    tester.start::<WidgetsOverWidgets>(()).await;
    assert_eq!(rows(&tester)[0].number, 41, "the third page");
    assert_eq!(keys(&tester), server, "the widgets' state, in either table");
    tester.assert_contains("<th class=\"name wicket_orderDown\" aria-sort=\"descending\">");

    tester.start::<WidgetsOverCore>(()).await;
    assert_eq!(keys(&tester), server, "the core's state, in the widgets' table");
    assert!(checked(&tester).is_empty());
}

#[tokio::test]
async fn the_widgets_table_turns_and_sorts_the_cores_state() {
    let mut tester = kept_tester();
    tester.start::<WidgetsOverCore>(()).await;

    act(&mut tester, "_bails-last", "").await;
    let last = rows(&tester);
    act(&mut tester, "_bails-next", "").await;
    assert_eq!(rows(&tester), last, "never past the last page");

    act(&mut tester, "_bails-sort:name", "").await;
    let sorted = rows(&tester);
    assert_eq!(sorted[0].number, 1, "a new sort starts over");
    tester.assert_contains("<td class=\"name\">Person 007</td>");

    act(&mut tester, "_antilia-select", "7").await;
    tester.assert_status(StatusCode::OK);
    assert!(
        checked(&tester).is_empty(),
        "a table whose rows may not be selected selects none"
    );
}

#[tokio::test]
async fn the_cores_state_keeps_no_selection() {
    let mut tester = kept_tester();

    tester.start::<SelectingOverCore>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        tester.html().contains("antilia_widgets::table::TableState"),
        "{}",
        tester.html()
    );
}

// The sort keys (#151): the widgets' table takes from the browser only its own columns' keys, and reads the rows in
// its provider's order when the state it shares with Bails' own table sorts by a key that none of its columns has.

/// The rows of both tables.
struct BothData {
    browser: TableData<Person>,
    server: TableRows<Person>,
}

type Both = Loaded<WidgetsKept, BothData>;

// <table bails:id="browser"><td bails:id="name">…</td><td bails:id="id">…</td></table> <table bails:id="server">
#[template("templates/both.html")]
struct BothView;

/// Both tables over one state: the widgets', whose numbers sort the rows, by a key its provider does not know, and
/// Bails' own, whose names do.
struct BothPage;

impl DataPage for BothPage {
    type Params = ();
    type State = WidgetsKept;
    type Data = BothData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<WidgetsKept> {
        Ok(Kept {
            people: TableState::default(),
        })
    }

    async fn load(kept: &WidgetsKept, cx: &PageContext<'_>) -> Result<BothData> {
        Ok(BothData {
            browser: Reading::new()
                .sortable(["number"])
                .load(&People, &kept.people, cx)
                .await?,
            server: TableRows::load(&People, &kept.people, 20, cx).await?,
        })
    }

    fn build(_page: &Both) -> Box<dyn Component<Both>> {
        Box::new(BothView {
            browser: AntiliaTable::new(InState(lens!(WidgetsKept => people)), |page: &Both| {
                &page.data().browser
            })
            .resizable_columns(None)
            .columns(both_view::Browser {
                name: Column::new(fields!(Person: name)),
                id: Column::new(fields!(Person: id)).header("number").sortable("number"),
            }),
            server: DataTable::new(InState(lens!(WidgetsKept => people.table)), |page: &Both| {
                &page.data().server
            })
            .column(PropertyColumn::new("name", lens!(Person => name)).sortable("name"))
            .column(PropertyColumn::new("number", |person: &Person| person.id)),
        })
    }
}

/// Keys that none of the widgets' table's columns sorts by: no column's; the id of its column that sorts by `number`;
/// Bails' own table's, whose column in the widgets' table does not sort; none; and one written to break into SQL.
const UNKNOWN_KEYS: [&str; 5] = ["nonsense", "id", "name", "", "name; DROP TABLE people"];

#[tokio::test]
async fn a_key_none_of_the_tables_columns_sorts_by_is_refused_and_reaches_no_provider() {
    let db = Db::new();
    let mut tester = tester_with(&db);

    for key in UNKNOWN_KEYS {
        tester.start::<BothPage>(()).await;
        let page = tester.url().to_owned();

        act_on(&mut tester, "browser", &format!("_bails-sort:{key}"), "").await;

        assert_eq!(tester.status(), StatusCode::NOT_FOUND, "`{key}`: {}", tester.html());
        tester.get(&page).await;
        assert_eq!(
            keys_of(&tester, "browser")[..3],
            [1, 2, 3],
            "`{key}`: the provider's order"
        );
    }

    // Without the client: the same actions posted as forms, which a browser without it could be made to send.
    tester.start::<BothPage>(()).await;
    for key in UNKNOWN_KEYS {
        // Each from a render of its own: a refused event spends its page's render too (#176).
        tester.reload().await;
        let status = post_action(&mut tester, &db, "browser", &format!("_bails-sort:{key}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "`{key}`");
    }
    tester.reload().await;
    assert_eq!(rendered_of(&tester, "server")[..3], [1, 2, 3], "Bails' own table too");
    assert!(db.sorted_by().is_empty(), "no provider was asked: {:?}", db.sorted_by());

    let status = post_action(&mut tester, &db, "browser", "_bails-sort:number").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "a key of its own sorts the rows");
    tester.assert_contains("<th class=\"number wicket_orderUp\" aria-sort=\"ascending\">");
    assert_eq!(db.sorted_by(), ["number"]);
}

#[tokio::test]
async fn a_state_sorted_by_a_key_none_of_the_tables_columns_has_reads_the_rows_in_the_providers_order() {
    let db = Db::new();
    let mut tester = tester_with(&db);

    tester.start::<StalePage>(()).await;

    tester.assert_contains("<th class=\"name wicket_orderNone\" aria-sort=\"none\">");
    assert_eq!(keys(&tester)[..3], [1, 2, 3], "the provider's order");
    act(&mut tester, "_antilia-select-page", "").await;
    assert_eq!(checked(&tester).len(), 20, "the rows of the page shown");
    act(&mut tester, "_bails-next", "").await;
    assert_eq!(keys(&tester)[0], 23, "the next rows, in the provider's order");
    assert!(db.sorted_by().is_empty(), "{:?}", db.sorted_by());

    act(&mut tester, "_bails-sort:name", "").await;
    tester.assert_contains("<th class=\"name wicket_orderUp\" aria-sort=\"ascending\">");
    assert_eq!(keys(&tester)[..3], [973, 946, 919], "by name");
    assert_eq!(db.sorted_by(), ["name"]);
}

#[tokio::test]
async fn both_tables_sort_the_state_they_share_and_each_shows_the_order_of_its_own_columns() {
    let db = Db::new();
    let mut tester = tester_with(&db);
    tester.start::<BothPage>(()).await;

    // The widgets' table sorts by a key only it has, which its provider does not know.
    act_on(&mut tester, "browser", "_bails-sort:number", "").await;
    act_on(&mut tester, "browser", "_bails-sort:number", "").await;
    tester.assert_contains("<th class=\"number wicket_orderDown\" aria-sort=\"descending\">");
    assert_eq!(keys_of(&tester, "browser")[..3], [1, 2, 3], "the provider's order");

    // Bails' own table reads its rows for the same state: its provider gets the key, which it does not know.
    tester.reload().await;
    assert_eq!(rendered_of(&tester, "server")[..3], [1, 2, 3], "the provider's order");
    tester.assert_contains("<th class=\"wicket_orderNone\" aria-sort=\"none\">");
    assert_eq!(db.sorted_by(), ["number"]);

    // Bails' own table sorts by a key only it has: the widgets' reads its rows in the provider's order.
    tester.click("server:top:headers:name").await;
    assert_eq!(rendered_of(&tester, "server")[..3], [973, 946, 919], "by name");
    tester.reload().await;
    assert_eq!(keys_of(&tester, "browser")[..3], [1, 2, 3], "the provider's order");
    tester.assert_contains("<th class=\"number wicket_orderNone\" aria-sort=\"none\">");
}

// The markup of each state the server writes, against the contract of `@antilia/rendered` (#400), on tables of three
// rows a page, as its fixtures have them.

/// The states of the contract that only the module makes, which the browser tests check.
const MODULE_STATES: [&str; 1] = ["refocused"];

/// The states of the contract that only a browser reaches, as for Advanced Widgets' grids: the column chooser opened.
const BROWSER_STATES: [&str; 1] = ["chooser-open"];

/// The rows of a table three at a time, sorted by name if asked; an `infinite` one grows by three up to nine.
async fn three(shown: &Shown, cx: &PageContext<'_>, infinite: bool) -> Result<Data> {
    let reading = Reading::new().per_page(3).sortable(["name"]);
    let reading = if infinite { reading.infinite().most(9) } else { reading };
    let people = reading.load_with_footer(&People, &shown.people, &Counted, cx).await?;
    Ok(Data { people })
}

/// A table three rows a page, whose rows may be selected many at once.
struct ThreePage;

impl DataPage for ThreePage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(table().selection(Selection::Many).navigator_always())
    }
}

/// A table three rows a page, whose rows may be selected one at a time.
struct ThreeOnePage;

impl DataPage for ThreeOnePage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(table().selection(Selection::One))
    }
}

/// An infinite table, three rows at a time, nine at most.
struct ThreeInfinitePage;

impl DataPage for ThreeInfinitePage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, true).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(table().selection(Selection::Many))
    }
}

/// A table whose rows fill one page, with what stays in its navigation, and its navigator asked for when `ALWAYS`.
struct SinglePage<const ALWAYS: bool>;

impl<const ALWAYS: bool> DataPage for SinglePage<ALWAYS> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = table()
            .selection(Selection::Many)
            .page_links(10)
            .rows_per_page([3, 10])
            .selection_count()
            .column_chooser()
            .search(40)
            .toolbar_action(ToolbarAction::new("add", "add", PLUS), |_: &mut View, _| {})
            .confirm("greet", Confirmation::new("greet", "greet"));
        view(if ALWAYS { table.navigator_always() } else { table })
    }
}

// The states of the contract a server may leave out, as Advanced Widgets' grids have them, in Bails' markup: the
// contract's fixtures `<fixture>-server.html` (#445).

#[template("templates/people_grid.html")]
struct PeopleGridView;

#[template("templates/people_unfooted.html")]
struct PeopleUnfootedView;

/// A grid of three rows a page: a filter, the rows a page, three page links, an action, the selection's count and
/// bar, the column chooser and the greeting, which asks first.
fn grid() -> AntiliaTable<View, Person, String> {
    table()
        .selection(Selection::Many)
        .page_links(3)
        .rows_per_page([3, 10])
        .selection_count()
        .selection_bar(Place::Top)
        .column_chooser()
        .search(40)
        .toolbar_action(ToolbarAction::new("add", "new", PLUS), |_: &mut View, _| {})
}

/// The grid whose greeting asks over its rows, or `OVER_PAGE` over the page.
struct GridStatePage<const OVER_PAGE: bool>;

impl<const OVER_PAGE: bool> DataPage for GridStatePage<OVER_PAGE> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let greet = Confirmation::new("greet", "greet");
        let table = grid()
            .confirm("greet", if OVER_PAGE { greet.over_page() } else { greet })
            .columns(people_grid_view::People {
                name: Column::new(fields!(Person: name)).sortable("name").hideable(),
                id: Column::new(fields!(Person: id)).header("number").hideable(),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |page: &mut View, person: &Person, _| {
                page.greeted = Some(person.name.clone());
            });
        Box::new(PeopleGridView { people: table })
    }
}

/// The grid whose rows scroll in a body of a height, under the columns, which move, without a footer.
struct ScrolledPage;

impl DataPage for ScrolledPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = grid()
            .body_height(Some(BodyHeight::Pixels(320)))
            .movable_columns()
            .confirm("greet", Confirmation::new("greet", "greet"))
            .columns(people_unfooted_view::People {
                name: Column::new(fields!(Person: name)).sortable("name").hideable().movable(),
                id: Column::new(fields!(Person: id)).header("number").hideable().movable(),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |page: &mut View, person: &Person, _| {
                page.greeted = Some(person.name.clone());
            });
        Box::new(PeopleUnfootedView { people: table })
    }
}

// Tables of one page whose navigation would hold only its label, which write none, as Advanced Widgets' grids (#670).

/// A table of one page without selection, toolbar or footer, whose greeting asks first, and whose navigator is asked
/// for when `ALWAYS`.
struct UnpagedPage<const ALWAYS: bool>;

impl<const ALWAYS: bool> DataPage for UnpagedPage<ALWAYS> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = table().confirm("greet", Confirmation::new("greet", "greet"));
        let table = if ALWAYS { table.navigator_always() } else { table };
        let table = table
            .columns(people_unfooted_view::People {
                name: Column::new(fields!(Person: name)).sortable("name"),
                id: Column::new(fields!(Person: id)).header("number"),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |page: &mut View, person: &Person, _| {
                page.greeted = Some(person.name.clone());
            });
        Box::new(PeopleUnfootedView { people: table })
    }
}

/// A table of one page as wide as its parent, whose rows may be selected many at once, with a footer, and whose columns
/// share its width by their proportions.
struct ProportionedPage;

impl DataPage for ProportionedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = table()
            .selection(Selection::Many)
            .full_width(true)
            .confirm("greet", Confirmation::new("greet", "greet"))
            .columns(people_grid_view::People {
                name: Column::new(fields!(Person: name)).sortable("name").proportion(2.0),
                id: Column::new(fields!(Person: id)).header("number"),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |page: &mut View, person: &Person, _| {
                page.greeted = Some(person.name.clone());
            });
        Box::new(PeopleGridView { people: table })
    }
}

/// The tester of the tables three rows a page, on its own application.
fn three_tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ThreePage>("/people")
        .mount::<ThreeOnePage>("/person")
        .mount::<ThreeInfinitePage>("/scroll")
        .mount::<SinglePage<false>>("/one")
        .mount::<SinglePage<true>>("/always")
        .mount::<GridStatePage<false>>("/grid")
        .mount::<GridStatePage<true>>("/grid-over-page")
        .mount::<ScrolledPage>("/scrolled")
        .mount::<UnpagedPage<false>>("/unpaged")
        .mount::<UnpagedPage<true>>("/unpaged-always")
        .mount::<ProportionedPage>("/proportioned")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Db::new())
}

/// `html` with the URL of each link of the table put as the contract's fixtures have it, `/people?action=<action>`:
/// the URL holds the page's state and the event's token, which only a render knows.
fn neutral(html: &str) -> String {
    const EVENT: &str = "e=people.action-";
    let mut neutral = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("href=\"") {
        let (before, after) = rest.split_at(at + "href=\"".len());
        neutral.push_str(before);
        let end = after.find('"').expect("the href ends");
        match after[..end].split_once(EVENT) {
            Some((_, event)) => {
                let hex = event.split(['-', '~']).next().unwrap_or_default();
                let bytes: Vec<u8> = (0..hex.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("the action's digits"))
                    .collect();
                let action = String::from_utf8(bytes).expect("the action's name");
                neutral.push_str(&format!("/people?action={}", action.replace(':', "%3A")));
            }
            None => neutral.push_str(&after[..end]),
        }
        rest = &after[end..];
    }
    neutral.push_str(rest);
    neutral
}

/// What in the tester's table breaks the contract's `state`, whose fixture `name` it should be.
fn contract_check(tester: &Tester, state: &str, name: &str) -> Vec<String> {
    let contract = markup_contract::contract("data-table");
    markup_contract::check(&contract, state, name, &neutral(tester.html()), "#bails-people")
}

/// Checks the tester's table against the contract's `state`, whose fixture `name` it should be, and counts it checked.
fn keeps(checked: &mut BTreeSet<(String, String)>, tester: &Tester, state: &str, name: &str) {
    assert_eq!(
        contract_check(tester, state, name),
        Vec::<String>::new(),
        "{state}: {name}"
    );
    checked.insert((state.to_owned(), name.to_owned()));
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let mut checked = BTreeSet::new();
    let mut paged = three_tester();
    paged.start::<ThreePage>(()).await;
    keeps(&mut checked, &paged, "paged", "paged.html");
    act(&mut paged, "_antilia-select", "2").await;
    paged.reload().await;
    keeps(&mut checked, &paged, "selected-some", "selected-some.html");
    act(&mut paged, "_antilia-select-page", "").await;
    paged.reload().await;
    keeps(&mut checked, &paged, "selected-all", "selected-all.html");
    paged.click("nobody").await;
    keeps(&mut checked, &paged, "empty", "empty.html");

    let mut one = three_tester();
    one.start::<ThreeOnePage>(()).await;
    keeps(&mut checked, &one, "single", "single.html");

    let mut one_page = three_tester().with_extension(Db::of(3));
    one_page.start::<SinglePage<false>>(()).await;
    keeps(&mut checked, &one_page, "one-page", "one-page-server.html");

    let mut unpaged = three_tester().with_extension(Db::of(3));
    unpaged.start::<UnpagedPage<false>>(()).await;
    keeps(&mut checked, &unpaged, "unpaged", "unpaged-server.html");

    let mut proportioned = three_tester().with_extension(Db::of(3));
    proportioned.start::<ProportionedPage>(()).await;
    keeps(&mut checked, &proportioned, "proportioned", "proportioned-server.html");

    // Its third page has a row whose action is busy, with the reason, and its fourth one disabled without one.
    let mut disabled = three_tester();
    disabled.start::<ThreePage>(()).await;
    act(&mut disabled, "_bails-next", "").await;
    act(&mut disabled, "_bails-next", "").await;
    disabled.reload().await;
    keeps(&mut checked, &disabled, "disabled", "disabled.html");
    act(&mut disabled, "_bails-next", "").await;
    disabled.reload().await;
    keeps(&mut checked, &disabled, "disabled", "disabled-plain.html");

    // An infinite table, which without JavaScript is the same, grown to its most.
    let mut infinite = three_tester();
    infinite.start::<ThreeInfinitePage>(()).await;
    keeps(&mut checked, &infinite, "infinite", "infinite.html");
    keeps(&mut checked, &infinite, "no-script", "no-script.html");
    act(&mut infinite, "_antilia-more", "").await;
    act(&mut infinite, "_antilia-more", "").await;
    infinite.reload().await;
    keeps(&mut checked, &infinite, "infinite-all", "infinite-all.html");

    // The states a server may leave out, of a grid: two rows selected, the page's, then all of them, and asking.
    let mut navigated = three_tester();
    navigated.start::<GridStatePage<false>>(()).await;
    act(&mut navigated, "_antilia-select", "1").await;
    act(&mut navigated, "_antilia-select", "2").await;
    navigated.reload().await;
    keeps(&mut checked, &navigated, "navigated", "navigated-server.html");

    let mut selected = three_tester();
    selected.start::<GridStatePage<false>>(()).await;
    act(&mut selected, "_antilia-select-page", "").await;
    selected.reload().await;
    keeps(&mut checked, &selected, "selection-bar", "page-selected-server.html");
    act(&mut selected, "_antilia-select-all", "").await;
    selected.reload().await;
    keeps(&mut checked, &selected, "selection-bar", "all-selected-server.html");

    let mut overlaid = three_tester();
    overlaid.start::<GridStatePage<false>>(()).await;
    act(&mut overlaid, "greet", "1").await;
    overlaid.reload().await;
    keeps(&mut checked, &overlaid, "overlaid", "overlaid-server.html");

    let mut over_page = three_tester();
    over_page.start::<GridStatePage<true>>(()).await;
    act(&mut over_page, "greet", "1").await;
    over_page.reload().await;
    keeps(&mut checked, &over_page, "overlaid-page", "overlaid-page-server.html");

    let mut scrolled = three_tester();
    scrolled.start::<ScrolledPage>(()).await;
    keeps(&mut checked, &scrolled, "scrolled", "scrolled-server.html");

    let contract = markup_contract::contract("data-table");
    for (state, expected) in &contract.states {
        let state = state.as_str();
        // the tables of JSON rows check theirs below
        if MODULE_STATES.contains(&state) || BROWSER_STATES.contains(&state) || state.starts_with("json-") {
            continue;
        }
        // a state a server may leave out has fixtures of Bails' markup, `-server.html`
        let ours: Vec<&String> = expected
            .fixtures
            .iter()
            .filter(|fixture| expected.required || fixture.ends_with("-server.html"))
            .collect();
        assert!(!ours.is_empty(), "the contract's {state} has a fixture of Bails");
        for fixture in ours {
            assert!(
                checked.contains(&(state.to_owned(), fixture.clone())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

// A table of JSON rows (#455), which the data table module of `@antilia/rendered` fills from its row template, and the
// rows it fetches, against the contract's fixtures and its `rows.schema.json`.

#[template("templates/people_json.html")]
struct PeopleJsonView;

/// The table of JSON rows, which a handler names by its handle too (#1377).
const PEOPLE: Handle = Handle::new();

/// A table of JSON rows, three a page, many of them selectable, whose first row's greeting is busy and third one has
/// none; the module fetches the first rows of a `LAZY` one.
struct JsonPage<const LAZY: bool>;

impl<const LAZY: bool> DataPage for JsonPage<LAZY> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let rows = JsonRows::new(Reading::new().per_page(3).sortable(["name"]), People).footer(Counted);
        let table = table()
            .selection(Selection::Many)
            .navigator_always()
            .json_rows(if LAZY { rows.lazy() } else { rows })
            .columns(people_json_view::People {
                name: Column::new(fields!(Person: name)).sortable("name"),
                number: Column::new(fields!(Person: id)),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |page: &mut View, person: &Person, _| {
                page.greeted = Some(person.name.clone());
            })
            .row_actions(|person: &Person| match person.id {
                1 => RowActions::new().disable("greet", "busy"),
                3 => RowActions::new().hide("greet"),
                _ => RowActions::new(),
            });
        Box::new(PeopleJsonView { people: table })
    }
}

/// The tester of the tables of JSON rows, the lazy one at `/loading`.
fn json_tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<JsonPage<false>>("/people")
        .mount::<JsonPage<true>>("/loading")
        .mount::<JsonInfinitePage>("/infinite")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Db::new())
}

/// `html` as [`neutral`] has it, with the URL of the rows as the contract's fixtures have it, `/people/rows`.
fn json_neutral(html: &str) -> String {
    let html = neutral(html);
    const ROWS: &str = "data-dt-rows=\"";
    match html.find(ROWS) {
        Some(at) => {
            let start = at + ROWS.len();
            let end = start + html[start..].find('"').expect("the URL ends");
            format!("{}/people/rows{}", &html[..start], &html[end..])
        }
        None => html,
    }
}

/// What in the tester's table of JSON rows breaks the contract's `state`, whose fixture `name` it should be.
fn json_check(tester: &Tester, state: &str, name: &str) -> Vec<String> {
    let contract = markup_contract::contract("data-table");
    markup_contract::check(&contract, state, name, &json_neutral(tester.html()), "#bails-people")
}

/// What the table's resource answers the module's request `query`, as the module asks: at the URL of its template,
/// with the page's state.
async fn json_rows(tester: &mut Tester, query: &str) -> bails_test::Fetched {
    const ROWS: &str = "data-dt-rows=\"";
    let html = tester.html();
    let start = html.find(ROWS).expect("the table has its row template") + ROWS.len();
    let url = html[start..start + html[start..].find('"').expect("the URL ends")].replace("&amp;", "&");
    let state = {
        const META: &str = "<meta name=\"bails-state\" content=\"";
        let start = html.find(META).expect("the page has its state") + META.len();
        html[start..start + html[start..].find('"').expect("the meta element ends")].to_owned()
    };
    let separator = if url.contains('?') { '&' } else { '?' };
    tester.fetch_url(format!("{url}{separator}s={state}&{query}")).await
}

/// The rows of `answer`, by their keys, numbers and names.
fn answered(answer: &serde_json::Value) -> Vec<(String, u64, String)> {
    answer["rows"]
        .as_array()
        .expect("the answer has rows")
        .iter()
        .map(|row| {
            (
                row["key"].as_str().expect("a key").to_owned(),
                row["number"].as_u64().expect("a number"),
                row["data"]["name"].as_str().expect("a name").to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_table_of_json_rows_writes_its_row_template_and_its_rows_as_the_module_fills_them() {
    let mut paged = json_tester();
    paged.start::<JsonPage<false>>(()).await;
    act(&mut paged, "_antilia-select", "2").await;
    paged.reload().await;
    assert_eq!(
        json_check(&paged, "json-paged", "json-paged.html"),
        Vec::<String>::new()
    );

    let mut loading = json_tester();
    loading.start::<JsonPage<true>>(()).await;
    assert_eq!(
        json_check(&loading, "json-loading", "json-loading.html"),
        Vec::<String>::new()
    );

    let mut empty = json_tester().with_extension(Db::of(0));
    empty.start::<JsonPage<false>>(()).await;
    assert_eq!(
        json_check(&empty, "json-empty", "json-empty.html"),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn the_rows_the_module_fetches_keep_the_schema_of_the_contract_in_the_tables_sort() {
    let schema = markup_contract::schema::schema("data-table", "rows.schema.json");
    let mut tester = json_tester();
    tester.start::<JsonPage<false>>(()).await;
    act(&mut tester, "_bails-next", "").await;
    act(&mut tester, "_antilia-select", "5").await;
    act(&mut tester, "_bails-first", "").await;

    let fetched = json_rows(&mut tester, "first=0&count=3").await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.content_type(), Some("application/json"));
    let answer: serde_json::Value = fetched.json();
    assert_eq!(
        markup_contract::schema::check(&schema, "answer", &answer),
        Vec::<String>::new()
    );
    assert_eq!(
        answer,
        json!({
            "rows": [
                { "key": "1", "number": 1, "selected": false, "data": { "id": 1, "name": "Person 037" },
                    "disabledActions": { "greet": "Busy now" } },
                { "key": "2", "number": 2, "selected": false, "data": { "id": 2, "name": "Person 074" } },
                { "key": "3", "number": 3, "selected": false, "data": { "id": 3, "name": "Person 111" },
                    "hiddenActions": ["greet"] }
            ],
            "itemCount": 900,
            "currentPage": 0,
            "footer": { "count": 900 }
        })
    );

    // The next page, with its selected row; the browser's sort is no sort of the table's (#151).
    let answer: serde_json::Value = json_rows(&mut tester, "first=3&count=3&sort=id&ascending=false")
        .await
        .json();
    assert_eq!(
        answered(&answer),
        [
            ("4".into(), 4, "Person 148".into()),
            ("5".into(), 5, "Person 185".into()),
            ("6".into(), 6, "Person 222".into())
        ]
    );
    assert_eq!(answer["rows"][1]["selected"], json!(true));
    assert_eq!(answer["currentPage"], json!(1));

    // The row of a key, among those asked for.
    let answer: serde_json::Value = json_rows(&mut tester, "key=2").await.json();
    assert_eq!(answered(&answer), [("2".into(), 2, "Person 074".into())]);
    let answer: serde_json::Value = json_rows(&mut tester, "first=3&key=2").await.json();
    assert_eq!(answered(&answer), []);

    // The table's own sort.
    act(&mut tester, "_bails-sort:name", "").await;
    let answer: serde_json::Value = json_rows(&mut tester, "first=0&count=2").await.json();
    assert_eq!(
        answered(&answer),
        [
            ("973".into(), 1, "Person 001".into()),
            ("946".into(), 2, "Person 002".into())
        ]
    );

    // Past the end, none.
    let answer: serde_json::Value = json_rows(&mut tester, "first=900&count=3").await.json();
    assert_eq!(
        markup_contract::schema::check(&schema, "answer", &answer),
        Vec::<String>::new()
    );
    assert_eq!(answered(&answer), []);

    // What the schema refuses.
    for query in ["count=0", "count=1001", "first=-1", "first=x", "key=", "ascending=yes"] {
        assert_eq!(
            json_rows(&mut tester, query).await.status(),
            StatusCode::BAD_REQUEST,
            "{query}"
        );
    }
}

#[tokio::test]
async fn the_table_answers_the_requests_of_the_contracts_fixtures_and_its_answers_keep_the_schema() {
    let schema = markup_contract::schema::schema("data-table", "rows.schema.json");
    assert_eq!(markup_contract::schema::unsupported(&schema), Vec::<String>::new());
    let mut tester = json_tester();
    tester.start::<JsonPage<false>>(()).await;
    let folder = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/data-table/rows");
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .expect("the contract has rows")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert!(names.len() >= 6, "{names:?}");
    for name in names {
        let fixture = markup_contract::schema::json("data-table", &format!("rows/{name}"));
        let definition = ["request", "answer", "error"]
            .into_iter()
            .find(|definition| name.starts_with(definition))
            .unwrap_or_else(|| panic!("{name} is of no definition"));
        assert_eq!(
            markup_contract::schema::check(&schema, definition, &fixture),
            Vec::<String>::new(),
            "{name}"
        );
        if definition == "request" {
            let query: Vec<String> = fixture
                .as_object()
                .expect("a request is an object")
                .iter()
                .map(|(field, value)| match value {
                    serde_json::Value::String(text) => format!("{field}={text}"),
                    other => format!("{field}={other}"),
                })
                .collect();
            let fetched = json_rows(&mut tester, &query.join("&")).await;
            assert_eq!(fetched.status(), StatusCode::OK, "{name}");
            let answer: serde_json::Value = fetched.json();
            assert_eq!(
                markup_contract::schema::check(&schema, "answer", &answer),
                Vec::<String>::new(),
                "{name}"
            );
        }
    }
}

// The rows of a table of JSON rows mounted at an application path (#673).

/// The people of [`JsonPage`]'s table at `/api/people`, which refuses the filter `Person 9`.
struct PeopleRows;

impl MountedRows for PeopleRows {
    type Provider = People;

    fn rows() -> JsonRows<People> {
        JsonRows::new(Reading::new().per_page(3).sortable(["name"]), People).footer(Counted)
    }

    fn filter(filter: String, _cx: &ResourceContext<'_>) -> Result<String> {
        if filter == "Person 9" {
            return Err(Error::new(ErrorKind::Forbidden, "not those"));
        }
        Ok(filter)
    }

    fn row_actions(person: &Person) -> RowActions {
        match person.id {
            273 => RowActions::new().disable("greet", "busy"),
            219 => RowActions::new().hide("greet"),
            _ => RowActions::new(),
        }
    }
}

/// The same people at `/api/closed`, which nobody may read.
struct ClosedRows;

impl MountedRows for ClosedRows {
    type Provider = People;

    fn rows() -> JsonRows<People> {
        PeopleRows::rows()
    }

    fn access(_cx: &bails::access::AccessContext<'_>) -> bails::access::Access {
        bails::access::Access::Deny
    }
}

/// [`JsonPage`]'s table, whose rows come from [`PeopleRows`], filtered by `Person 1` and sorted by name.
struct MountedPage;

impl DataPage for MountedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        let mut people = TableState::new("Person 1".to_owned());
        people.sort_by("name");
        Ok(Shown { people, greeted: None })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = table()
            .selection(Selection::Many)
            .json_rows(PeopleRows::rows().mounted::<PeopleRows>())
            .columns(people_json_view::People {
                name: Column::new(fields!(Person: name)).sortable("name"),
                number: Column::new(fields!(Person: id)),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |_: &mut View, _: &Person, _| {});
        Box::new(PeopleJsonView { people: table })
    }
}

fn mounted_tester() -> Tester {
    mounted_tester_of(App::builder())
}

fn mounted_tester_of(builder: bails::AppBuilder) -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = builder
        .mount::<MountedPage>("/mounted")
        .mount_resource::<JsonRowsResource<PeopleRows>>("/api/people")
        .mount_resource::<JsonRowsResource<ClosedRows>>("/api/closed")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Db::new())
}

/// The URL of the rows of the tester's table.
fn rows_url(tester: &Tester) -> String {
    const ROWS: &str = "data-dt-rows=\"";
    let html = tester.html();
    let start = html.find(ROWS).expect("the table has its row template") + ROWS.len();
    html[start..start + html[start..].find('"').expect("the URL ends")].replace("&amp;", "&")
}

#[tokio::test]
async fn a_mounted_resource_s_sealed_url_takes_the_window_alone_in_the_clear() {
    let mut tester = mounted_tester_of(App::builder().seal_resource_urls(true));
    tester.start::<MountedPage>(()).await;
    let url = rows_url(&tester);
    assert!(url.starts_with("/api/people/~"), "{url}");
    let answer: serde_json::Value = json_rows(&mut tester, "first=3&count=1&key=192").await.json();
    assert_eq!(answered(&answer), [("192".into(), 4, "Person 104".into())]);
    let refused = json_rows(&mut tester, "first=0&filter=%22%22").await;
    assert_eq!(refused.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_mounted_resource_answers_the_rows_in_the_sort_and_the_filter_of_its_url() {
    let schema = markup_contract::schema::schema("data-table", "rows.schema.json");
    let mut tester = mounted_tester();
    tester.start::<MountedPage>(()).await;
    act(&mut tester, "_antilia-select", "246").await;
    let url = rows_url(&tester);
    assert_eq!(url, "/api/people?sort=name&ascending=true&filter=%22Person+1%22");

    // As the module asks, with the page's state, which the resource does not read.
    let fetched = json_rows(&mut tester, "first=0&count=3").await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.content_type(), Some("application/json"));
    let answer: serde_json::Value = fetched.json();
    assert_eq!(
        markup_contract::schema::check(&schema, "answer", &answer),
        Vec::<String>::new()
    );
    assert_eq!(
        answer,
        json!({
            "rows": [
                { "key": "273", "number": 1, "data": { "id": 273, "name": "Person 101" },
                    "disabledActions": { "greet": "Busy now" } },
                { "key": "246", "number": 2, "data": { "id": 246, "name": "Person 102" } },
                { "key": "219", "number": 3, "data": { "id": 219, "name": "Person 103" },
                    "hiddenActions": ["greet"] }
            ],
            "itemCount": 90,
            "currentPage": 0,
            "footer": { "count": 90 }
        })
    );
    let answer: serde_json::Value = tester.fetch_url(format!("{url}&first=3&key=192")).await.json();
    assert_eq!(answered(&answer), [("192".into(), 4, "Person 104".into())]);
    assert_eq!(answer["currentPage"], json!(1));

    // The page's sort, in the URL.
    act(&mut tester, "_bails-sort:name", "").await;
    let url = rows_url(&tester);
    assert_eq!(url, "/api/people?sort=name&ascending=false&filter=%22Person+1%22");
    let answer: serde_json::Value = tester.fetch_url(format!("{url}&count=2")).await.json();
    assert_eq!(
        answered(&answer),
        [
            ("627".into(), 1, "Person 199".into()),
            ("654".into(), 2, "Person 198".into())
        ]
    );

    // Without a filter, the provider's own; without a sort, its own order.
    let answer: serde_json::Value = tester.fetch_url("/api/people?count=2").await.json();
    assert_eq!(answer["itemCount"], json!(900));
    assert_eq!(
        answered(&answer),
        [
            ("1".into(), 1, "Person 037".into()),
            ("2".into(), 2, "Person 074".into())
        ]
    );

    // The contract's requests.
    for (query, first) in [
        ("first=6&count=3", "Person 259"),
        ("first=0&count=3&sort=name&ascending=false", "Person 999"),
    ] {
        let answer: serde_json::Value = tester.fetch_url(format!("/api/people?{query}")).await.json();
        assert_eq!(answered(&answer)[0].2, first, "{query}");
    }

    // What the schema or the table refuses, and what the resource does.
    let long = format!("%22{}%22", "a".repeat(2047));
    for (query, status) in [
        ("count=0", StatusCode::BAD_REQUEST),
        ("count=1001", StatusCode::BAD_REQUEST),
        ("first=-1", StatusCode::BAD_REQUEST),
        ("key=", StatusCode::BAD_REQUEST),
        ("sort=name&ascending=yes", StatusCode::BAD_REQUEST),
        ("sort=id", StatusCode::BAD_REQUEST),
        ("filter=Person", StatusCode::BAD_REQUEST),
        ("filter=7", StatusCode::BAD_REQUEST),
        ("first=1&first=2", StatusCode::BAD_REQUEST),
        (long.as_str(), StatusCode::BAD_REQUEST),
        ("filter=%22Person+9%22", StatusCode::FORBIDDEN),
    ] {
        let query = if query.starts_with('%') {
            format!("filter={query}")
        } else {
            query.to_owned()
        };
        assert_eq!(
            tester.fetch_url(format!("/api/people?{query}")).await.status(),
            status,
            "{query}"
        );
    }
    assert_eq!(
        tester
            .fetch_url(format!("/api/people?filter=%22{}%22", "a".repeat(2046)))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(tester.fetch_url("/api/closed").await.status(), StatusCode::FORBIDDEN);
}

#[test]
fn the_schema_checker_refuses_a_keyword_it_does_not_know_and_what_breaks_the_schema() {
    let schema = json!({
        "$defs": {
            "row": {
                "type": "object",
                "required": ["key"],
                "additionalProperties": false,
                "properties": {
                    "key": { "type": "string", "minLength": 1, "maxLength": 3 },
                    "count": { "type": "integer", "minimum": 0, "maximum": 9 },
                    "kind": { "enum": ["a", "b"] },
                    "tags": { "type": "array", "maxItems": 1, "items": { "$ref": "#/$defs/tag" } }
                }
            },
            "tag": { "type": "string" },
            "odd": { "type": "string", "pattern": "^a" }
        }
    });
    assert_eq!(markup_contract::schema::unsupported(&schema), ["#/$defs/odd/pattern"]);
    assert_eq!(
        markup_contract::schema::check(&schema, "odd", &json!("a")),
        ["$: the schema has #/pattern, which the checker does not know"]
    );
    let check = |value: serde_json::Value| markup_contract::schema::check(&schema, "row", &value);
    assert_eq!(
        check(json!({ "key": "k", "count": 9, "kind": "a", "tags": ["x"] })),
        Vec::<String>::new()
    );
    assert_eq!(check(json!({ "key": "k", "count": 3.0 })), Vec::<String>::new());
    assert_eq!(
        check(json!({ "key": "", "count": 10, "kind": "c", "tags": ["x", 1], "other": true })),
        [
            "$.count: 10 is more than 9",
            "$.key: shorter than 1",
            "$.kind: \"c\" is not one of [\"a\",\"b\"]",
            "$: other, which the schema does not name",
            "$.tags: more than 1 items",
            "$.tags[1]: 1 is no string",
        ]
    );
    assert_eq!(
        check(json!({ "count": 1.5 })),
        ["$: no key", "$.count: 1.5 is no integer"]
    );
    assert_eq!(check(json!([])), ["$: [] is no object"]);
}

#[tokio::test]
async fn a_recount_renders_the_table_again_with_what_it_reads_now() {
    let db = Db::new();
    let mut tester = json_tester().with_extension(db);
    tester.start::<JsonPage<false>>(()).await;
    act(&mut tester, "_bails-next", "").await;
    act(&mut tester, RECOUNT_ACTION, "").await;
    tester.assert_updated("people");
    tester.reload().await;
    tester.assert_contains("data-dt-first=\"3\"");
    tester.assert_contains("Showing 4 to 6 of 900");
}

/// An infinite table of JSON rows, three at a time up to nine, of the topic `people`, whose action `greet` gives the
/// module its row again, renamed, and whose toolbar's `add` gives it the first two rows inline.
struct JsonInfinitePage;

impl DataPage for JsonInfinitePage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, true).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let reading = Reading::new().per_page(3).sortable(["name"]).infinite().most(9);
        let table = table()
            .selection(Selection::Many)
            .json_rows(JsonRows::new(reading, People))
            .rows_topic(PEOPLE_ROWS)
            .columns(people_json_view::People {
                name: Column::new(fields!(Person: name)).sortable("name"),
                number: Column::new(fields!(Person: id)),
                greet: Column::new(fields!(Person: name)),
            })
            .action("greet", |_: &mut View, person: &Person, cx| {
                let renamed = Person {
                    name: "Greeted".to_owned(),
                    ..person.clone()
                };
                row_again(cx, "people", renamed).expect("the table's path");
            })
            .toolbar_action(ToolbarAction::new("add", "add", PLUS), |page: &mut View, cx| {
                let first = page.data().people.rows()[..2].to_vec();
                rows_again(cx, &PEOPLE, first, 2).expect("a handle");
            })
            .handle(PEOPLE);
        Box::new(PeopleJsonView { people: table })
    }
}

/// Sends the table the recount of its module, which shows `shown` rows, and its row that loads more when `more`.
async fn recount(tester: &mut Tester, shown: &str, more: &str) {
    tester
        .fire_with(
            "people",
            ACTION_EVENT,
            &[("action", RECOUNT_ACTION), ("shown", shown), ("more", more)],
        )
        .await;
}

/// Whether the last answer rendered the table again.
fn rendered(tester: &Tester) -> bool {
    tester
        .ajax_answer()
        .is_some_and(|answer| answer.updates.iter().any(|update| update.id == "bails-people"))
}

/// The arguments of the calls of the module's `antilia-table-rows` the last answer makes.
fn rows_calls(tester: &Tester) -> Vec<serde_json::Value> {
    tester
        .calls()
        .into_iter()
        .inspect(|call| assert_eq!(call.name, ROWS_CALL))
        .flat_map(|call| call.args)
        .collect()
}

#[tokio::test]
async fn an_infinite_table_of_json_rows_keeps_in_its_state_the_rows_its_module_loads() {
    let schema = markup_contract::schema::schema("data-table", "rows.schema.json");
    let mut tester = json_tester();
    tester.start::<JsonInfinitePage>(()).await;
    tester
        .assert_contains("data-dt-first=\"0\" data-dt-count=\"3\" data-dt-item-count=\"9\"")
        .assert_contains("<tr class=\"ant-data-table-more\"><td colspan=\"4\"><a href=\"")
        .assert_contains("data-dt-action=\"_antilia-more\">Show more</a></td></tr></tbody>");
    assert_eq!(keys(&tester), [1, 2, 3]);

    let answer: serde_json::Value = json_rows(&mut tester, "first=3&count=3").await.json();
    assert_eq!(
        markup_contract::schema::check(&schema, "answer", &answer),
        Vec::<String>::new()
    );
    assert_eq!(answered(&answer).iter().map(|row| row.1).collect::<Vec<_>>(), [4, 5, 6]);
    assert_eq!((&answer["itemCount"], &answer["currentPage"]), (&json!(9), &json!(0)));
    let answer: serde_json::Value = json_rows(&mut tester, "first=6&count=100").await.json();
    assert_eq!(answered(&answer).len(), 3, "the list ends at its most");
    let answer: serde_json::Value = json_rows(&mut tester, "first=9&count=3").await.json();
    assert_eq!((answered(&answer).len(), &answer["itemCount"]), (0, &json!(9)));

    recount(&mut tester, "6", "1").await;
    tester.assert_status(StatusCode::OK);
    assert!(!rendered(&tester), "the rows the module loaded stay");
    tester.reload().await;
    assert_eq!(keys(&tester), [1, 2, 3, 4, 5, 6]);
    tester.assert_contains("ant-data-table-more");

    recount(&mut tester, "9", "0").await;
    assert!(!rendered(&tester));
    tester.reload().await;
    assert_eq!(keys(&tester).len(), 9);
    tester.assert_not_contains("ant-data-table-more");

    recount(&mut tester, "4", "1").await;
    assert!(rendered(&tester), "the module shows other rows than the table would");
    assert_eq!(keys(&tester), [1, 2, 3, 4, 5, 6]);
    recount(&mut tester, "6", "0").await;
    assert!(rendered(&tester), "the module lost its last row");
    tester
        .fire_with("people", ACTION_EVENT, &[("action", RECOUNT_ACTION)])
        .await;
    assert!(
        rendered(&tester),
        "a recount that tells nothing renders the table again"
    );

    for shown in ["x", "-1", "1234567890123456", ""] {
        let mut tester = json_tester();
        tester.start::<JsonInfinitePage>(()).await;
        recount(&mut tester, shown, "1").await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_push_gives_a_table_of_json_rows_the_rows_that_changed_without_rendering_it() {
    let mut tester = json_tester();
    tester.start::<JsonInfinitePage>(()).await;
    let push = |data: &'static str| [("topic", "people"), ("data", data)];

    tester
        .fire_with("people", PUSH_EVENT, &push(r#"{"changed":["2","7"]}"#))
        .await;
    assert!(!rendered(&tester));
    assert_eq!(
        rows_calls(&tester),
        [json!({ "id": "bails-people", "row": {
            "key": "2", "number": 2, "selected": false, "data": { "id": 2, "name": "Person 074" } } })]
    );

    tester
        .fire_with("people", PUSH_EVENT, &push(r#"{"changed":["7"]}"#))
        .await;
    assert_eq!(rows_calls(&tester), Vec::<serde_json::Value>::new(), "a row not shown");

    tester.fire_with("people", PUSH_EVENT, &push(r#""refresh""#)).await;
    assert_eq!(rows_calls(&tester), [json!({ "id": "bails-people" })]);

    tester
        .fire_with("people", PUSH_EVENT, &push(r#"{"order":["3","1","2"]}"#))
        .await;
    assert!(!rendered(&tester));
    let calls = rows_calls(&tester);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        answered(&calls[0]["answer"]),
        [
            ("3".to_owned(), 1, "Person 111".to_owned()),
            ("1".to_owned(), 2, "Person 037".to_owned()),
            ("2".to_owned(), 3, "Person 074".to_owned()),
        ]
    );
    assert_eq!(
        (&calls[0]["answer"]["itemCount"], &calls[0]["answer"]["currentPage"]),
        (&json!(9), &json!(0))
    );

    tester
        .fire_with("people", PUSH_EVENT, &push(r#"{"changed":["1"]}"#))
        .await;
    assert_eq!(
        rows_calls(&tester)[0]["row"]["number"],
        json!(2),
        "numbered in the order pushed"
    );
}

#[tokio::test]
async fn a_handler_gives_a_table_of_json_rows_a_row_again_or_its_rows_inline() {
    let mut tester = json_tester();
    tester.start::<JsonInfinitePage>(()).await;
    act(&mut tester, "_antilia-select", "2").await;

    act(&mut tester, "greet", "2").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        rows_calls(&tester),
        [json!({ "id": "bails-people", "row": {
            "key": "2", "number": 2, "selected": true, "data": { "id": 2, "name": "Greeted" } } })]
    );

    act(&mut tester, "add", "").await;
    let calls = rows_calls(&tester);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        answered(&calls[0]["answer"]),
        [
            ("1".to_owned(), 1, "Person 037".to_owned()),
            ("2".to_owned(), 2, "Person 074".to_owned()),
        ]
    );
    assert_eq!(calls[0]["answer"]["itemCount"], json!(2));
}

#[tokio::test]
async fn the_navigator_is_left_out_for_one_page_or_none_unless_asked_for() {
    for people in [0, 3] {
        let mut tester = three_tester().with_extension(Db::of(people));
        tester.start::<SinglePage<false>>(()).await;
        assert!(!tester.html().contains("class=\"navigator\""), "{people}");
        tester.assert_contains("class=\"navigatorLabel\"");

        let mut tester = three_tester().with_extension(Db::of(people));
        tester.start::<SinglePage<true>>(()).await;
        tester
            .assert_contains("class=\"navigator\"")
            .assert_contains("data-dt-action=\"_bails-next\" title=\"Go to next page\" aria-disabled=\"true\"");
    }
    let mut two = three_tester().with_extension(Db::of(4));
    two.start::<SinglePage<false>>(()).await;
    two.assert_contains("class=\"navigator\"")
        .assert_contains("title=\"Go to page 2\"");
}

#[tokio::test]
async fn a_navigation_that_would_hold_only_its_label_is_left_out_unless_the_navigator_is_asked_for() {
    for people in [0, 3] {
        let mut tester = three_tester().with_extension(Db::of(people));
        tester.start::<UnpagedPage<false>>(()).await;
        assert!(!tester.html().contains("class=\"navigation\""), "{people}");

        let mut tester = three_tester().with_extension(Db::of(people));
        tester.start::<UnpagedPage<true>>(()).await;
        tester
            .assert_contains("class=\"navigation\"")
            .assert_contains("class=\"navigator\"");
    }
    let mut two = three_tester().with_extension(Db::of(4));
    two.start::<UnpagedPage<false>>(()).await;
    two.assert_contains("class=\"navigation\"")
        .assert_contains("Showing 1 to 3 of 4")
        .assert_contains("class=\"navigator\"");
}

#[tokio::test]
async fn markup_that_breaks_the_tables_contract_fails_its_check() {
    let mut tester = three_tester();
    tester.start::<ThreePage>(()).await;
    let contract = markup_contract::contract("data-table");
    let html = neutral(tester.html());
    let check = |page: &str| markup_contract::check(&contract, "paged", "paged.html", page, "#bails-people");
    assert_eq!(check(&html), Vec::<String>::new());
    // A link of the table that sends another action, a navigation that is no status, and a table its module would
    // not find.
    for (from, to) in [
        ("/people?action=_bails-next", "/people?action=_bails-last"),
        ("role=\"status\"", "role=\"log\""),
        ("data-antilia-table=\"\"", "data-antilia-tables=\"\""),
    ] {
        assert!(html.contains(from), "{from}");
        assert!(!check(&html.replacen(from, to, 1)).is_empty(), "{from} -> {to}");
    }
    assert_eq!(
        check(&html.replace("id=\"bails-people\"", "")),
        ["the page has no #bails-people"]
    );
}

// The table as Advanced Widgets' grids show it (#411): the rows a page shows chosen, the links of the pages, an action
// of the table, how many rows are selected and the bar that selects them all, at the top and the bottom, and the rows
// in a body of a height. `CLEAR` clears the selection when the table shows another page.

struct GridPage<const CLEAR: bool>;

impl<const CLEAR: bool> DataPage for GridPage<CLEAR> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        paged(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(
            table()
                .selection(Selection::Many)
                .rows_per_page([20, 50, 2000])
                .page_links(10)
                .navigation(Place::Both)
                .selection_count()
                .selection_bar(Place::Both)
                .clear_selection_on_navigation(CLEAR)
                .body_height(Some(BodyHeight::Pixels(320)))
                .toolbar_action(ToolbarAction::new("add", "add", PLUS), |page: &mut View, cx| {
                    page.greeted = Some("a new one".to_owned());
                    cx.add(&GREETED);
                })
                .waiting_toolbar_action(
                    ToolbarAction::new("wait", "add", PLUS),
                    |page: &mut View, cx: &mut EventContext<'_>| {
                        Box::pin(async move {
                            let mut waited = false;
                            poll_fn(|context| {
                                if waited {
                                    return Poll::Ready(());
                                }
                                waited = true;
                                context.waker().wake_by_ref();
                                Poll::Pending
                            })
                            .await;
                            page.greeted = Some("waited".to_owned());
                            cx.add(&GREETED);
                        })
                    },
                )
                .on_selection(|page: &mut View, cx| {
                    page.greeted = Some(format!("{} selected", page.people.selected_count(900)));
                    cx.add(&GREETED);
                })
                .on_navigation(|page: &mut View, cx| {
                    if CLEAR {
                        return;
                    }
                    page.greeted = Some(format!("at page {}", page.people.page()));
                    cx.add(&GREETED);
                }),
        )
    }
}

/// The table with an action of the whole table, disabled.
struct DisabledPage;

impl DataPage for DisabledPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        paged(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = table().toolbar_action(ToolbarAction::new("add", "add", PLUS), |_: &mut View, _| {});
        Box::new(view(table).enabled_when(|_: &View| false))
    }
}

/// What in the tester's table breaks the contract's optional `parts`.
fn parts_check(tester: &Tester, parts: &[&str]) -> Vec<String> {
    let contract = markup_contract::contract("data-table");
    markup_contract::parts(&contract, parts, &neutral(tester.html()), "#bails-people")
}

#[tokio::test]
async fn the_body_of_a_height_scrolls_in_the_scroll_bars_of_advanced_widgets() {
    let mut tester = tester();
    tester.start::<GridPage<false>>(()).await;
    let contract = markup_contract::contract("scrollbar");
    assert_eq!(
        markup_contract::parts(
            &contract,
            &["wrapper", "wrapped"],
            &neutral(tester.html()),
            "#bails-people td.ant-data-table-body-cell"
        ),
        Vec::<String>::new()
    );
    tester.assert_contains(
        r#"<div class="antilia-scrollbar"><div class="ant-data-table-body" data-dt-body-height="320px" id="#,
    );
    assert!(
        tester.html().contains("/widgets/modules/scrollbar-"),
        "the scroll bars' module"
    );
}

/// Sends the table the choice of `rows` rows a page.
async fn choose_rows(tester: &mut Tester, rows: &str) {
    tester
        .fire_with(
            "people",
            ACTION_EVENT,
            &[("action", ROWS_PER_PAGE_ACTION), ("value", rows)],
        )
        .await;
}

#[tokio::test]
async fn the_grids_navigation_chooses_the_rows_a_page_shows_and_turns_to_a_page() {
    let mut tester = tester();
    tester.start::<GridPage<false>>(()).await;
    assert_eq!(
        parts_check(
            &tester,
            &[
                "navigation-row",
                "navigation",
                "page-size",
                "page-size-choice",
                "paging",
                "navigator",
                "page-number",
                "page",
                "current-page",
                "actions",
                "action",
                "selection-bar",
                "body-row",
                "body-cell",
                "body",
                "rows",
                "rows-column",
                "row",
                "row-select",
            ],
        ),
        Vec::<String>::new()
    );
    tester
        .assert_contains("<span>Rows per page</span>")
        .assert_contains("<option value=\"20\" selected>20</option><option value=\"50\">50</option></select>")
        .assert_contains("data-dt-body-height=\"320px\"")
        .assert_contains(">Showing 1 to 20 of 900</div>");
    assert_eq!(
        tester.html().matches("<tr class=\"navigation\">").count(),
        2,
        "at the top and the bottom"
    );
    assert_eq!(tester.html().matches("ant-data-table-page-size").count(), 2);
    assert!(
        !tester.html().contains("<option value=\"2000\""),
        "more rows a page than a page may show are no choice"
    );

    choose_rows(&mut tester, "50").await;
    tester.assert_status(StatusCode::OK).assert_updated("people");
    tester.assert_text("greeted", "at page 0");
    tester
        .assert_contains(">Showing 1 to 50 of 900</div>")
        .assert_contains("<option value=\"50\" selected>50</option>");

    act(&mut tester, "_antilia-page:3", "").await;
    tester.assert_status(StatusCode::OK).assert_updated("people");
    tester.assert_updated("greeted").assert_text("greeted", "at page 3");
    tester.assert_contains(">Showing 151 to 200 of 900</div>");
    assert_eq!(rows(&tester)[0].number, 151);
    tester.assert_contains("title=\"Go to page 4\" aria-disabled=\"true\" aria-current=\"page\"><span>4</span>");

    act(&mut tester, "_antilia-page:99", "").await;
    tester.assert_contains(">Showing 851 to 900 of 900</div>");
    act(&mut tester, "_bails-sort:name", "").await;
    tester.assert_updated("greeted").assert_text("greeted", "at page 0");
    act(&mut tester, "_antilia-page:99", "").await;

    // Without JavaScript, a page's link follows its URL.
    let url = link(&tester, "people", "_antilia-page:9", None);
    tester.get(&url).await;
    tester.assert_contains(">Showing 451 to 500 of 900</div>");

    for refused in ["7", "2000", "abc", "123456789012345678901"] {
        let mut tester = tester_with(&Db::new());
        tester.start::<GridPage<false>>(()).await;
        choose_rows(&mut tester, refused).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn choosing_the_rows_a_page_shows_stays_at_the_rows_being_read() {
    let mut tester = tester();
    tester.start::<GridPage<false>>(()).await;
    act(&mut tester, "_antilia-page:7", "").await;
    tester.assert_contains(">Showing 141 to 160 of 900</div>");

    choose_rows(&mut tester, "50").await;
    tester.assert_status(StatusCode::OK).assert_text("greeted", "at page 2");
    tester.assert_contains(">Showing 101 to 150 of 900</div>");

    choose_rows(&mut tester, "20").await;
    tester.assert_text("greeted", "at page 5");
    tester.assert_contains(">Showing 101 to 120 of 900</div>");

    act(&mut tester, "_antilia-page:44", "").await;
    tester.assert_contains(">Showing 881 to 900 of 900</div>");
    choose_rows(&mut tester, "50").await;
    tester.assert_text("greeted", "at page 17");
    tester.assert_contains(">Showing 851 to 900 of 900</div>");
}

#[tokio::test]
async fn every_row_the_filter_keeps_is_selected_from_the_bar_counted_and_cleared() {
    let mut tester = tester();
    tester.start::<GridPage<false>>(()).await;
    tester.assert_contains("<tr class=\"ant-data-table-selection-toolbar\" hidden><td colspan=\"5\"></td></tr>");
    assert!(!tester.html().contains("ant-data-table-selection-count"));

    act(&mut tester, "_antilia-select-page", "").await;
    tester.assert_status(StatusCode::OK).assert_updated("people");
    tester
        .assert_contains("<span>All 20 rows on this page are selected.</span>")
        .assert_contains(">Select all 900 rows</a>")
        .assert_contains("<span role=\"status\">20 selected</span>")
        .assert_contains(&greeted("20 selected"));
    assert_eq!(
        parts_check(
            &tester,
            &[
                "selection-bar-shown",
                "selection-bar-action",
                "selection-count",
                "selection-count-label",
                "selection-clear",
                "select-page-all",
            ],
        ),
        Vec::<String>::new()
    );

    act(&mut tester, "_antilia-select-all", "").await;
    tester
        .assert_contains("<span>All 900 rows are selected.</span>")
        .assert_contains(">Clear selection</a>")
        .assert_contains("<span role=\"status\">900 selected</span>");

    // A page the browser had not shown is selected too; leaving out one of its rows keeps those it shows.
    act(&mut tester, "_bails-next", "").await;
    tester.assert_contains("<span role=\"status\">900 selected</span>");
    let first = rows(&tester)[0].key.to_string();
    act(&mut tester, "_antilia-deselect", &first).await;
    tester
        .assert_contains("<span role=\"status\">19 selected</span>")
        .assert_contains(&greeted("19 selected"));

    act(&mut tester, "_antilia-clear-selection", "").await;
    assert!(!tester.html().contains("ant-data-table-selection-count"));
    tester.assert_contains(&greeted("0 selected"));

    // Without JavaScript, the bar's link selects them all.
    act(&mut tester, "_antilia-select-page", "").await;
    let url = link(&tester, "people", "_antilia-select-all", None);
    tester.get(&url).await;
    tester.assert_contains("<span>All 900 rows are selected.</span>");
}

#[tokio::test]
async fn the_selection_is_kept_or_cleared_when_the_grid_shows_another_page() {
    for (clear, kept) in [
        (false, "<span role=\"status\">1 selected</span>".to_owned()),
        (true, greeted("0 selected")),
    ] {
        let mut tester = tester();
        if clear {
            tester.start::<GridPage<true>>(()).await;
        } else {
            tester.start::<GridPage<false>>(()).await;
        }
        let first = rows(&tester)[0].key.to_string();
        act(&mut tester, "_antilia-select", &first).await;
        act(&mut tester, "_antilia-page:2", "").await;
        tester.assert_contains(&kept);
        choose_rows(&mut tester, "50").await;
        tester.assert_contains(">Showing 1 to 50 of 900</div>");
    }
}

#[tokio::test]
async fn a_sort_clears_the_selection_and_tells_its_handler_if_a_row_was_selected() {
    for select in ["_antilia-select-page", "_antilia-select-all"] {
        let mut tester = tester();
        tester.start::<GridPage<true>>(()).await;
        act(&mut tester, select, "").await;
        tester.assert_contains("<span role=\"status\">");
        act(&mut tester, "_bails-sort:name", "").await;
        tester.assert_updated("people").assert_text("greeted", "0 selected");
        assert!(!tester.html().contains("<span role=\"status\">"));

        act(&mut tester, "_bails-sort:name", "").await;
        tester.assert_updated("people").assert_not_updated("greeted");
    }

    let mut tester = tester();
    tester.start::<GridPage<false>>(()).await;
    let first = rows(&tester)[0].key.to_string();
    act(&mut tester, "_antilia-select", &first).await;
    tester.assert_contains("<span role=\"status\">1 selected</span>");
    act(&mut tester, "_bails-sort:name", "").await;
    tester.assert_text("greeted", "at page 0");
    assert!(!tester.html().contains("<span role=\"status\">"));
}

#[tokio::test]
async fn an_action_of_the_grid_runs_its_handler_and_no_row_takes_it() {
    let mut tester = tester();
    tester.start::<GridPage<false>>(()).await;
    tester.assert_contains(
        "<span><a role=\"button\" class=\"ant-data-table-action ant-data-table-icon-action\" \
         data-dt-action=\"add\" title=\"Add a person\" aria-label=\"Add a person\" href=\"",
    );
    act(&mut tester, "add", "").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains(&greeted("a new one"));

    let first = rows(&tester)[0].key.to_string();
    act(&mut tester, "add", &first).await;
    tester.assert_updated("people").assert_not_updated("greeted");
}

#[tokio::test]
async fn without_javascript_the_link_of_an_action_of_the_grid_runs_its_handler() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<GridPage<false>>(()).await;
    for (action, greeted) in [("add", "a new one"), ("wait", "waited")] {
        let url = link(&tester, "people", action, None);
        tester.get(&url).await;
        tester.assert_status(StatusCode::OK).assert_text("greeted", greeted);
    }
}

#[tokio::test]
async fn an_action_of_a_disabled_grid_is_no_link() {
    let mut tester = tester();
    tester.start::<DisabledPage>(()).await;
    tester.assert_contains(
        "data-dt-action=\"add\" title=\"Add a person\" aria-label=\"Add a person\" aria-disabled=\"true\"><svg",
    );
    assert_eq!(try_link(&tester, "people", "add", None), None);
}

#[tokio::test]
async fn an_action_of_the_grid_that_waits_answers_once_its_handler_is_done() {
    let mut tester = tester();
    tester.start::<GridPage<false>>(()).await;
    tester.assert_contains("data-dt-action=\"wait\"");
    act(&mut tester, "wait", "").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains(&greeted("waited"));

    let first = rows(&tester)[0].key.to_string();
    act(&mut tester, "wait", &first).await;
    tester.assert_updated("people").assert_not_updated("greeted");
}

const OVERLAY: &str = "<caption class=\"ant-data-table-overlay\" data-dt-close=\"_antilia-close-overlay\">";

#[tokio::test]
async fn an_action_that_asks_runs_only_once_confirmed() {
    let mut tester = tester();
    tester.start::<AskingPage<false>>(()).await;

    act(&mut tester, "greet", "1").await;
    tester
        .assert_contains(OVERLAY)
        .assert_contains("Greet &lt;Person 037&gt;?")
        .assert_text("greeted", "");

    act(&mut tester, CANCEL_ACTION, "").await;
    tester.assert_not_contains(OVERLAY).assert_text("greeted", "");
    act(&mut tester, CONFIRM_ACTION, "").await;
    tester.assert_text("greeted", "");

    act(&mut tester, "greet", "1").await;
    act(&mut tester, CONFIRM_ACTION, "").await;
    tester.assert_not_contains(OVERLAY).assert_text("greeted", "Person 037");
}

#[tokio::test]
async fn a_question_about_a_row_no_longer_shown_runs_nothing() {
    let mut tester = tester();
    tester.start::<AskingPage<false>>(()).await;

    act(&mut tester, "greet", "1").await;
    tester.click("last").await;
    tester.assert_not_contains(OVERLAY);
    act(&mut tester, CONFIRM_ACTION, "").await;

    tester.assert_text("greeted", "");
}

#[tokio::test]
async fn an_action_disabled_on_its_row_asks_nothing() {
    let mut tester = tester();
    tester.start::<AskingPage<false>>(()).await;

    act(&mut tester, "greet", "7").await;

    tester.assert_not_contains(OVERLAY).assert_text("greeted", "");
}

#[tokio::test]
async fn a_question_is_asked_and_answered_by_links_over_the_page() {
    let mut tester = tester();
    tester.start::<AskingPage<true>>(()).await;

    act(&mut tester, "greet", "1").await;
    tester.assert_contains("<caption class=\"ant-data-table-overlay ant-data-table-overlay-body\"");
    let confirm = link(&tester, "people", CONFIRM_ACTION, None);
    tester.get(&confirm).await;

    tester.assert_text("greeted", "Person 037");
}

/// A contact of the rows of the contract's `json-filled.html`.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Contact {
    id: u32,
    name: String,
    email: String,
    phone: String,
    status: String,
    page: String,
}

impl Keyed for Contact {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// The contacts as the rows of `json-filled.html` are: a plain class, a link of the page and a text to copy; a class
/// of two words and a `javascript:` link; no class and a link of another origin.
fn contacts() -> Vec<Contact> {
    let contact = |id: u32, name: &str, phone: &str, status: &str, page: &str| Contact {
        id,
        name: name.to_owned(),
        email: format!("{}@example.com", name.to_lowercase()),
        phone: phone.to_owned(),
        status: status.to_owned(),
        page: page.to_owned(),
    };
    vec![
        contact(1, "Ana", "555-0101", "vip", "/people/1"),
        contact(2, "Ben", "555-0102 & 3", "new member", "javascript:alert(1)"),
        contact(3, "Cy", "", "", "https://elsewhere.example/3"),
    ]
}

struct Contacts;

impl DataProvider for Contacts {
    type Row = Contact;
    type Filter = String;

    async fn count(&self, _filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(contacts().len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Contact>> {
        Ok(query.slice(&contacts()).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Contact>> {
        Ok(contacts().into_iter().find(|contact| contact.id == *id))
    }
}

#[template("templates/filled.html")]
struct FilledView;

#[derive(Default, Serialize, Deserialize)]
struct FilledShown {
    contacts: TableState<String>,
}

struct FilledData {
    contacts: TableData<Contact>,
}

type Filled = Loaded<FilledShown, FilledData>;

struct FilledPage;

impl DataPage for FilledPage {
    type Params = ();
    type State = FilledShown;
    type Data = FilledData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<FilledShown> {
        Ok(FilledShown::default())
    }

    async fn load(shown: &FilledShown, cx: &PageContext<'_>) -> Result<FilledData> {
        Ok(FilledData {
            contacts: Reading::new().per_page(3).load(&Contacts, &shown.contacts, cx).await?,
        })
    }

    fn build(_page: &Filled) -> Box<dyn Component<Filled>> {
        Box::new(FilledView {
            contacts: AntiliaTable::new(InState(lens!(FilledShown => contacts)), |page: &Filled| {
                &page.data().contacts
            })
            .resizable_columns(None)
            .columns(filled_view::Contacts {
                name: Column::new(fields!(Contact: name)).header("name"),
                contact: Column::new(fields!(Contact: email, phone, status, page)).header("contact"),
            }),
        })
    }
}

/// The cells of each row of the table in `html`, by its key, each written with its attributes in order but the
/// `data-dt-field` and `data-dt-attr-*` by which the module fills a row of its template, which Bails fills on the
/// server.
fn filled_cells(html: &str) -> Vec<(String, Vec<String>)> {
    fn write(element: scraper::ElementRef<'_>, out: &mut String) {
        let mut attributes: Vec<_> = element
            .value()
            .attrs()
            .filter(|(name, _)| *name != "data-dt-field" && !name.starts_with("data-dt-attr-"))
            .collect();
        attributes.sort_unstable();
        out.push_str(&format!("<{}{attributes:?}>", element.value().name()));
        for child in element.children() {
            match scraper::ElementRef::wrap(child) {
                Some(child) => write(child, out),
                None => out.push_str(&format!("{:?}", child.value().as_text().map(|text| &**text))),
            }
        }
        out.push_str("</>");
    }
    let page = scraper::Html::parse_document(html);
    let rows = scraper::Selector::parse("tr[data-key]").expect("a selector");
    page.select(&rows)
        .map(|row| {
            let cells = row
                .child_elements()
                .map(|cell| {
                    let mut written = String::new();
                    write(cell, &mut written);
                    written
                })
                .collect();
            (row.value().attr("data-key").unwrap_or_default().to_owned(), cells)
        })
        .collect()
}

#[tokio::test]
async fn the_rows_the_server_writes_fill_a_class_links_and_the_clipboards_text_as_the_module_fills_the_contracts() {
    let texts = Texts::builder()
        .add("en", "name = Name\ncontact = Contact\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<FilledPage>("/contacts")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<FilledPage>(()).await;
    tester.assert_status(StatusCode::OK);

    let written = filled_cells(tester.html());
    assert_eq!(
        written,
        filled_cells(&markup_contract::fixture("data-table", "json-filled.html"))
    );
    assert_eq!(written.len(), 3);
}

/// The people's table, whose columns are resized as by default, or not for `RESIZED` false.
struct ResizedPage<const RESIZED: bool>;

impl<const RESIZED: bool> DataPage for ResizedPage<RESIZED> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(shown())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        three(shown, cx, false).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(if RESIZED {
            AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
        } else {
            table()
        })
    }
}

#[tokio::test]
async fn the_columns_are_resized_by_default_with_a_filler_after_them_and_neither_when_turned_off() {
    let mut tester = tester();
    tester.start::<ResizedPage<true>>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("data-dt-resize=\"stretch\"")
        .assert_contains("antilia-col-resizer")
        .assert_contains("ant-data-table-filler");

    tester.start::<ResizedPage<false>>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_not_contains("data-dt-resize")
        .assert_not_contains("antilia-col-resizer")
        .assert_not_contains("ant-data-table-filler");
}
