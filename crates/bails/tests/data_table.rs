//! The data table (#32): a thousand people a page at a time, with a navigator, headers that sort them, a filter row,
//! a link in each row and a panel in each row; by Ajax, which updates the table alone, and without JavaScript, by
//! post/redirect/get; and an event for a row the page does not show, gone since or never there, which finds nothing.
//! Driven with the tester (#8); the requests no page would send go by hand.

use std::sync::{Arc, Mutex};

use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::table::{
    DataTable, LinkColumn, PanelColumn, PropertyColumn, TableRows, TableState, TableTextsExt, TextFilter, Toolbar,
};
use bails::{
    App, Component, ComponentExt, Constant, DataPage, Error, ErrorKind, Form, Handle, InState, Keyed, Label, Loaded,
    Mode, PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{ACCEPT_LANGUAGE, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const GREETED: Handle = Handle::new();

// The database: a thousand people in four cities.

#[derive(Clone, Debug)]
struct Person {
    id: u32,
    name: String,
    city: &'static str,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// The people, which the application puts into the requests' extensions, as it would a database pool; a test takes
/// some away.
#[derive(Clone)]
struct Db(Arc<Mutex<Vec<Person>>>);

const CITIES: [&str; 4] = ["Panamá", "David", "Colón", "Chitré"];

impl Db {
    /// Person `id` is called `Person <id * 37 % 1000>`, so the names are all different, and sorting by them is not
    /// sorting by id: `Person 001` is person 973, `Person 999` person 27.
    fn new() -> Self {
        let people = (1..=1000)
            .map(|id: u32| Person {
                id,
                name: format!("Person {:03}", id * 37 % 1000),
                city: CITIES[(id % 4) as usize],
            })
            .collect();
        Self(Arc::new(Mutex::new(people)))
    }

    fn remove(&self, id: u32) {
        self.0.lock().unwrap().retain(|person| person.id != id);
    }
}

/// Everyone whose name holds the filter's text, sorted by name, by city or else by id.
struct Everyone;

impl Everyone {
    fn kept(cx: &PageContext<'_>, filter: &str) -> Result<Vec<Person>> {
        let db = cx
            .extension::<Db>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the application adds the database"))?;
        let people = db.0.lock().unwrap();
        Ok(people
            .iter()
            .filter(|person| person.name.contains(filter))
            .cloned()
            .collect())
    }
}

impl DataProvider for Everyone {
    type Row = Person;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        Ok(u64::try_from(Self::kept(cx, filter)?.len()).expect("a thousand fits"))
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Person>> {
        let mut rows = Self::kept(cx, query.filter)?;
        if let Some(Sort { key, order }) = query.sort {
            match key.as_str() {
                "name" => rows.sort_by(|a, b| a.name.cmp(&b.name)),
                "city" => rows.sort_by(|a, b| (a.city, a.id).cmp(&(b.city, b.id))),
                other => return Err(Error::new(ErrorKind::Internal, format!("no sort by {other}"))),
            }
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

// The page: the table in a form, for its filter row, and what its rows' links did.

const PER_PAGE: u64 = 20;

#[template("templates/directory.html")]
struct DirectoryView;

#[derive(Default, Serialize, Deserialize)]
struct Directory {
    people: TableState<String>,
    greeted: Option<String>,
}

struct Shown {
    people: TableRows<Person>,
}

type View = Loaded<Directory, Shown>;

struct DirectoryPage;

impl DataPage for DirectoryPage {
    type Params = ();
    type State = Directory;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Directory> {
        Ok(Directory::default())
    }

    async fn load(directory: &Directory, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: TableRows::load(&Everyone, &directory.people, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let people = DataTable::new(InState(lens!(Directory => people)), |page: &View| &page.data().people)
            .column(
                PropertyColumn::new("name", lens!(Person => name))
                    .sortable("name")
                    .filter(TextFilter::new(InState(lens!(Directory => people.filter))).label("search")),
            )
            .column(
                PanelColumn::new("city", |person: &Person| {
                    Label::new(Constant(person.city)).set_attribute("class", Constant("city"))
                })
                .sortable("city")
                .class("where"),
            )
            .column(PropertyColumn::new("number", |person: &Person| person.id))
            .column(
                LinkColumn::new("greet", |page: &mut View, person: &Person, cx| {
                    page.greeted = Some(person.name.clone());
                    cx.add(&GREETED);
                })
                .text("hello")
                .filter_buttons(),
            )
            .top_toolbars([Toolbar::Navigation, Toolbar::Headers, Toolbar::Filters]);
        Box::new(DirectoryView {
            form: Form::new(directory_view::Form { people }),
            greeted: Label::new(InState(lens!(Directory => greeted?))).handle(GREETED),
        })
    }
}

const ENGLISH: &str = "
name = Name
city = City
number = Number
greet = Greet
hello = Say hello
search = Search by name
";

const SPANISH: &str = "
name = Nombre
city = Ciudad
number = Número
greet = Saludar
hello = Decir hola
search = Buscar por nombre
";

fn texts(table: &[&str]) -> Texts {
    Texts::builder()
        .add("en", ENGLISH)
        .add("es", SPANISH)
        .table_texts(table)
        .default_language("en")
        .build()
        .unwrap()
}

fn app_with(texts: Texts) -> App {
    App::builder()
        .mount::<DirectoryPage>("/people")
        .texts(texts)
        .mode(Mode::Development)
        .build()
}

fn tester_with(db: &Db) -> Tester {
    Tester::new(app_with(texts(&["en", "es"]))).with_extension(db.clone())
}

fn tester() -> Tester {
    tester_with(&Db::new())
}

const TABLE: &str = "form:people";

/// The path of `rest` in the table.
fn at(rest: &str) -> String {
    format!("{TABLE}:{rest}")
}

/// The keys of the rows the page shows, in their order.
fn shown(tester: &Tester) -> Vec<u32> {
    let html = tester.html();
    let marker = format!("bails:path=\"{TABLE}:rows:");
    html.match_indices(&marker)
        .filter_map(|(at, _)| {
            let rest = &html[at + marker.len()..];
            let key = &rest[..rest.find('"')?];
            key.parse().ok()
        })
        .collect()
}

/// The name of person `id`.
fn name(id: u32) -> String {
    format!("Person {:03}", id * 37 % 1000)
}

// The tests.

#[tokio::test]
async fn the_table_shows_a_page_of_rows_with_its_navigator_and_its_headers() {
    let mut tester = tester();
    tester.start::<DirectoryPage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text(&at("top:navigation:label"), "Showing 1 to 20 of 1000")
        .assert_text(&at("rows:1:name"), "Person 037")
        .assert_text(&at("rows:1:city"), "David")
        .assert_attribute(&at("rows:1:city"), "class", "city")
        .assert_text(&at("rows:1:number"), "1")
        .assert_text(&at("rows:1:greet:link"), "Say hello")
        .assert_attribute(&at("rows:1"), "class", "even")
        .assert_attribute(&at("rows:2"), "class", "odd")
        .assert_text(&at("top:headers:name:title"), "Name")
        .assert_text(&at("top:headers:city:title"), "City")
        .assert_invisible(&at("top:headers:number"))
        .assert_invisible(&at("bottom:no-records"))
        .assert_contains("<th class=\"wicket_orderNone\" aria-sort=\"none\"><div class=\"ant-data-table-header\">")
        .assert_contains(
            "<th><div class=\"ant-data-table-header\"><span class=\"ant-data-table-sort-title\">Number</span>",
        )
        .assert_contains("<td class=\"where\">")
        .assert_attribute(&at("top:navigation"), "class", "navigation")
        .assert_attribute(&at("top:headers"), "class", "headers")
        .assert_attribute(&at("top:filters"), "class", "filters")
        .assert_contains("bails:path=\"form:people:top:navigation\"><td colspan=\"4\">");
    assert!(
        !tester.html().contains("<colgroup"),
        "no column gives attributes of its own"
    );
    assert_eq!(shown(&tester), (1..=20).collect::<Vec<_>>());

    tester
        .assert_attribute(&at("top:navigation:first"), "aria-disabled", "true")
        .assert_attribute(&at("top:navigation:first"), "title", "Go to first page")
        .assert_attribute(&at("top:navigation:next"), "title", "Go to next page")
        .assert_no_attribute(&at("top:navigation:next"), "aria-disabled")
        .assert_attribute(&at("top:navigation:pages:1:page"), "aria-disabled", "true")
        .assert_attribute(&at("top:navigation:pages:2:page"), "title", "Go to page 2")
        .assert_text(&at("top:navigation:pages:10:page"), "10")
        .assert_invisible(&at("top:navigation:pages:11"));
}

#[tokio::test]
async fn the_navigator_turns_the_pages_by_ajax_and_updates_the_table_alone() {
    let mut tester = tester();
    tester.start::<DirectoryPage>(()).await;

    tester.click(&at("top:navigation:next")).await;
    tester
        .assert_updated(TABLE)
        .assert_not_updated("greeted")
        .assert_text(&at("top:navigation:label"), "Showing 21 to 40 of 1000")
        .assert_no_attribute(&at("top:navigation:first"), "aria-disabled")
        .assert_attribute(&at("top:navigation:pages:2:page"), "aria-disabled", "true");
    assert_eq!(shown(&tester), (21..=40).collect::<Vec<_>>());

    tester.click(&at("top:navigation:last")).await;
    tester
        .assert_updated(TABLE)
        .assert_text(&at("top:navigation:label"), "Showing 981 to 1000 of 1000")
        .assert_attribute(&at("top:navigation:next"), "aria-disabled", "true")
        .assert_invisible(&at("top:navigation:pages:40"))
        .assert_visible(&at("top:navigation:pages:41"))
        .assert_attribute(&at("top:navigation:pages:50:page"), "aria-disabled", "true");

    tester.click(&at("top:navigation:pages:45:page")).await;
    tester.assert_text(&at("top:navigation:label"), "Showing 881 to 900 of 1000");

    tester.click(&at("top:navigation:previous")).await;
    tester.assert_text(&at("top:navigation:label"), "Showing 861 to 880 of 1000");

    tester.click(&at("top:navigation:first")).await;
    assert_eq!(shown(&tester)[0], 1);
}

#[tokio::test]
async fn a_header_sorts_the_rows_up_then_down_from_the_first_page() {
    let mut tester = tester();
    tester.start::<DirectoryPage>(()).await;
    tester.click(&at("top:navigation:next")).await;

    tester.click(&at("top:headers:name")).await;
    tester
        .assert_updated(TABLE)
        .assert_text(&at("top:navigation:label"), "Showing 1 to 20 of 1000")
        .assert_contains("<th class=\"wicket_orderUp\" aria-sort=\"ascending\">")
        .assert_contains("<th class=\"where wicket_orderNone\" aria-sort=\"none\">");
    assert_eq!(shown(&tester)[..3], [1000, 973, 946], "Person 000, 001 and 002");

    tester.click(&at("top:headers:name")).await;
    tester.assert_contains("<th class=\"wicket_orderDown\" aria-sort=\"descending\">");
    assert_eq!(shown(&tester)[..2], [27, 54], "Person 999 and 998");

    tester.click(&at("top:headers:city")).await;
    tester.assert_contains("<th class=\"where wicket_orderUp\" aria-sort=\"ascending\">");
    assert_eq!(shown(&tester)[..2], [3, 7], "Chitré first");
}

#[tokio::test]
async fn the_filter_row_filters_from_the_first_page_and_clears_the_filter() {
    let mut tester = tester();
    tester.start::<DirectoryPage>(()).await;
    tester.click(&at("top:navigation:next")).await;
    tester
        .assert_attribute(&at("top:filters:name:field"), "placeholder", "Search by name")
        .assert_attribute(&at("top:filters:name:field"), "aria-label", "Search by name")
        .assert_text(&at("top:filters:greet:go"), "Filter")
        .assert_text(&at("top:filters:greet:clear"), "Clear");

    tester
        .form("form")
        .fill("people:top:filters:name:field", "Person 00")
        .submit_with("people:top:filters:greet:go")
        .await;
    tester
        .assert_updated(TABLE)
        .assert_invisible(&at("top:navigation"))
        .assert_value(&at("top:filters:name:field"), "Person 00");
    let mut found = shown(&tester);
    found.sort_unstable();
    let mut expected: Vec<u32> = (1..=1000).filter(|id| name(*id).starts_with("Person 00")).collect();
    expected.sort_unstable();
    assert_eq!(found, expected);
    assert_eq!(found.len(), 10);

    tester
        .form("form")
        .fill("people:top:filters:name:field", "nobody")
        .submit_with("people:top:filters:greet:go")
        .await;
    tester
        .assert_text(&at("bottom:no-records"), "No Records Found")
        .assert_contains("<td colspan=\"4\">No Records Found</td></tr>")
        .assert_invisible(&at("top:navigation"));
    assert!(shown(&tester).is_empty());

    tester
        .form("form")
        .fill("people:top:filters:name:field", "ignored")
        .submit_with("people:top:filters:greet:clear")
        .await;
    tester
        .assert_text(&at("top:navigation:label"), "Showing 1 to 20 of 1000")
        .assert_value(&at("top:filters:name:field"), "")
        .assert_invisible(&at("bottom:no-records"));
}

#[tokio::test]
async fn a_link_in_a_row_runs_its_handler_with_its_row() {
    let mut tester = tester();
    tester.start::<DirectoryPage>(()).await;
    tester.click(&at("top:headers:name")).await;

    tester.click(&at("rows:946:greet:link")).await;

    tester
        .assert_updated("greeted")
        .assert_not_updated(TABLE)
        .assert_text("greeted", "Person 002");
}

#[tokio::test]
async fn without_javascript_the_table_works_by_post_and_redirect() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<DirectoryPage>(()).await;

    tester.click(&at("top:navigation:next")).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text(&at("top:navigation:label"), "Showing 21 to 40 of 1000");
    assert!(tester.ajax_answer().is_none());

    tester.click(&at("top:headers:name")).await;
    assert_eq!(shown(&tester)[0], 1000, "Person 000");

    tester
        .form("form")
        .fill("people:top:filters:name:field", "Person 99")
        .submit_with("people:top:filters:greet:go")
        .await;
    let mut expected: Vec<u32> = (1..=1000).filter(|id| name(*id).starts_with("Person 99")).collect();
    expected.sort_by_key(|id| name(*id));
    assert_eq!(shown(&tester), expected, "sorted by name still");
    tester.assert_invisible(&at("top:navigation"));

    let first = shown(&tester)[0];
    tester.click(&at(&format!("rows:{first}:greet:link"))).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("greeted", &name(first));
}

#[tokio::test]
async fn an_event_for_a_row_gone_since_the_page_was_shown_finds_nothing() {
    let db = Db::new();
    let mut tester = tester_with(&db);
    tester.start::<DirectoryPage>(()).await;

    db.remove(5);
    tester.click(&at("rows:5:greet:link")).await;

    tester.assert_status(StatusCode::NOT_FOUND);
    assert!(
        tester
            .html()
            .contains("no component at `form:people:rows:5:greet:link`"),
        "{}",
        tester.html()
    );
}

#[tokio::test]
async fn the_table_speaks_the_language_of_the_request() {
    let mut tester = tester();
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<DirectoryPage>(()).await;

    tester
        .assert_text(&at("top:navigation:label"), "Mostrando de 1 a 20 de 1000")
        .assert_attribute(&at("top:navigation:next"), "title", "Ir a página siguiente")
        .assert_text(&at("top:headers:name:title"), "Nombre")
        .assert_text(&at("top:filters:greet:go"), "Filtrar");
}

#[tokio::test]
async fn an_application_without_the_tables_texts_is_told_where_they_are() {
    let mut tester = Tester::new(app_with(texts(&[]))).with_extension(Db::new());
    tester.start::<DirectoryPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(tester.html().contains("table_texts"), "{}", tester.html());
}

// Requests no page sends: events for rows, pages and headers the page does not show.

/// A browser, in memory, that builds its requests by hand.
struct Browser {
    app: App,
    db: Db,
    cookie: Option<String>,
}

struct Answer {
    status: StatusCode,
    location: Option<String>,
    body: String,
}

impl Answer {
    /// The content of the `<meta name="…">` element.
    fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = self
            .body
            .find(&start)
            .unwrap_or_else(|| panic!("no meta {name} in {}", self.body))
            + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }
}

impl Browser {
    async fn send(&mut self, request: http::request::Builder, body: String) -> Answer {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let mut request = request.body(Full::new(Bytes::from(body))).unwrap();
        request.extensions_mut().insert(self.db.clone());
        let response = self.app.call(request).await.unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        Answer {
            status: parts.status,
            location: parts
                .headers
                .get(LOCATION)
                .map(|location| location.to_str().unwrap().to_owned()),
            body: String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap(),
        }
    }

    /// Sends a click to the component at `path` of `page`, by a plain `POST` to the page's URL `url`, with its tokens.
    async fn click(&mut self, page: &Answer, url: &str, path: &str) -> Answer {
        let form = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &page.meta("bails-state"))
            .append_pair("bails-token", &page.meta("bails-token"))
            .finish();
        let request = Request::post(format!("{url}?e={path}.click"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test");
        self.send(request, form).await
    }
}

#[tokio::test]
async fn an_event_for_a_row_page_or_header_the_page_does_not_show_finds_nothing() {
    let db = Db::new();
    let mut browser = Browser {
        app: app_with(texts(&["en"])),
        db: db.clone(),
        cookie: None,
    };
    let page = browser.send(Request::get("/people"), String::new()).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert!(page.body.contains(&format!("bails:path=\"{TABLE}:rows:20\"")));

    for forged in [
        "rows:21:greet:link",
        "rows:500:greet:link",
        "rows:1001:greet:link",
        "rows:x:greet:link",
        // The key 20 as Rust's `parse` also reads it, and as it wraps around in a `u32`: no row shows as them.
        "rows:020:greet:link",
        "rows:-20:greet:link",
        "rows:-0:greet:link",
        "rows:4294967316:greet:link",
        "rows:1:nothing",
        "top:navigation:pages:11:page",
        "top:navigation:pages:0:page",
        "top:headers:number",
        "top:headers:nothing",
        "top:filters:city",
        "bottom:navigation",
    ] {
        let answer = browser.click(&page, "/people", &at(forged)).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{forged}: {}", answer.body);
        assert!(answer.body.contains("no component at"), "{forged}: {}", answer.body);
    }

    let answer = browser.click(&page, "/people", &at("rows:20:greet:link")).await;
    assert_eq!(
        answer.status,
        StatusCode::SEE_OTHER,
        "a row the page shows: {}",
        answer.body
    );
    let shown = browser
        .send(Request::get(answer.location.unwrap()), String::new())
        .await;
    assert!(shown.body.contains("Person 740"), "person 20 greeted: {}", shown.body);
}
