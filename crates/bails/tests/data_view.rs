//! A provider's rows a page at a time in a page's own markup (#498): a list of them with a `DataView`, a grid of three
//! columns with a `GridView`, each turned by a `PagingNavigator` of its own; by Ajax, which updates the view's section
//! alone, and without JavaScript; and an event for a row, a grid row or a page the page does not show, which finds
//! nothing.

use bails::data::{DataProvider, Query};
use bails::table::{DataView, GridView, PagingNavigator, TableRows, TableState, TableTextsExt};
use bails::{
    App, Component, ComponentExt, Constant, Container, DataPage, Handle, InState, Keyed, Label, Link, Loaded, Mode,
    PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const GREETED: Handle = Handle::new();

#[derive(Clone, Debug)]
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

const PEOPLE: u32 = 23;

fn everyone() -> Vec<Person> {
    (1..=PEOPLE)
        .map(|id| Person {
            id,
            name: format!("Person {id}"),
        })
        .collect()
}

struct Everyone;

impl DataProvider for Everyone {
    type Row = Person;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(u64::from(PEOPLE))
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<Person>> {
        Ok(query.slice(&everyone()).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Person>> {
        Ok(everyone().into_iter().find(|person| person.id == *id))
    }
}

#[template("templates/people_views.html")]
struct PeopleView;

#[derive(Default, Serialize, Deserialize)]
struct People {
    list: TableState,
    grid: TableState,
    greeted: Option<String>,
}

struct Shown {
    list: TableRows<Person>,
    grid: TableRows<Person>,
}

type View = Loaded<People, Shown>;

struct PeoplePage;

/// A link that says it greeted `person`.
fn greet(person: &Person) -> impl Fn(&mut View, &mut bails::EventContext<'_>) + Send + Sync + use<> {
    let name = person.name.clone();
    move |page: &mut View, cx| {
        page.greeted = Some(name.clone());
        cx.add(&GREETED);
    }
}

impl DataPage for PeoplePage {
    type Params = ();
    type State = People;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<People> {
        Ok(People::default())
    }

    async fn load(people: &People, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            list: TableRows::load(&Everyone, &people.list, 5, cx).await?,
            grid: TableRows::load(&Everyone, &people.grid, 7, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(PeopleView {
            list: Container::new(people_view::List {
                people: DataView::new(
                    |page: &View| &page.data().list,
                    |person: &Person| people_view::list::People {
                        name: Label::new(Constant(person.name.clone())),
                        greet: Link::new(greet(person)),
                    },
                ),
                navigator: PagingNavigator::new(InState(lens!(People => list)), |page: &View| &page.data().list),
            })
            .with_markup_id(),
            gallery: Container::new(people_view::Gallery {
                grid: GridView::new(
                    |page: &View| &page.data().grid,
                    |cells| people_view::gallery::Grid { cells },
                    |person: &Person| people_view::gallery::grid::Cells {
                        pick: Link::new(greet(person)).with_children(people_view::gallery::grid::cells::Pick {
                            name: Label::new(Constant(person.name.clone())),
                        }),
                    },
                )
                .columns(3),
                navigator: PagingNavigator::new(InState(lens!(People => grid)), |page: &View| &page.data().grid),
            })
            .with_markup_id(),
            greeted: Label::new(InState(lens!(People => greeted?))).handle(GREETED),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<PeoplePage>("/people")
        .texts(
            Texts::builder()
                .table_texts(&["en"])
                .default_language("en")
                .build()
                .unwrap(),
        )
        .mode(Mode::Development)
        .build()
}

fn tester() -> Tester {
    Tester::new(app())
}

/// The keys the page shows right under `prefix`, in their order.
fn shown(tester: &Tester, prefix: &str) -> Vec<u32> {
    let html = tester.html();
    let marker = format!("bails:path=\"{prefix}:");
    html.match_indices(&marker)
        .filter_map(|(at, _)| {
            let rest = &html[at + marker.len()..];
            rest[..rest.find('"')?].parse().ok()
        })
        .collect()
}

/// The people of each row of the grid.
fn grid(tester: &Tester) -> Vec<Vec<u32>> {
    let rows = shown(tester, "gallery:grid");
    rows.iter()
        .map(|row| shown(tester, &format!("gallery:grid:{row}:cells")))
        .collect()
}

#[tokio::test]
async fn a_data_view_repeats_the_rows_of_its_page_in_the_templates_markup() {
    let mut tester = tester();
    tester.start::<PeoplePage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("list:people:1:name", "Person 1")
        .assert_text("list:people:5:greet", "Hello")
        .assert_contains(
            "<li bails:id=\"people\" id=\"bails-list:people:3\" bails:path=\"list:people:3\"><span bails:id=\"name\"",
        )
        .assert_text("list:navigator:label", "Showing 1 to 5 of 23")
        .assert_attribute("list:navigator:first", "aria-disabled", "true")
        .assert_attribute("list:navigator:next", "title", "Go to next page")
        .assert_attribute("list:navigator:pages:1:page", "aria-disabled", "true")
        .assert_text("list:navigator:pages:5:page", "5")
        .assert_invisible("list:navigator:pages:6");
    assert_eq!(shown(&tester, "list:people"), [1, 2, 3, 4, 5]);
}

#[tokio::test]
async fn a_grid_view_lays_the_rows_out_in_rows_of_its_columns() {
    let mut tester = tester();
    tester.start::<PeoplePage>(()).await;

    assert_eq!(grid(&tester), [vec![1, 2, 3], vec![4, 5, 6], vec![7]]);
    tester
        .assert_text("gallery:grid:3:cells:7:pick:name", "Person 7")
        .assert_text("gallery:navigator:label", "Showing 1 to 7 of 23")
        .assert_contains(
            "</a></td><td bails:id=\"cells\" bails:path=\"gallery:grid:3:cells\"></td>\
             <td bails:id=\"cells\" bails:path=\"gallery:grid:3:cells\"></td></tr>",
        );
    assert_eq!(
        tester
            .html()
            .matches("bails:path=\"gallery:grid:3:cells\"></td>")
            .count(),
        2,
        "the last row's empty cells"
    );

    tester.click("gallery:navigator:last").await;
    assert_eq!(grid(&tester), [vec![22, 23]]);
    assert_eq!(
        tester
            .html()
            .matches("bails:path=\"gallery:grid:1:cells\"></td>")
            .count(),
        1
    );

    tester.click("gallery:grid:1:cells:23:pick").await;
    tester.assert_updated("greeted").assert_text("greeted", "Person 23");
}

#[tokio::test]
async fn a_navigator_turns_the_pages_by_ajax_and_updates_its_section_alone() {
    let mut tester = tester();
    tester.start::<PeoplePage>(()).await;

    tester.click("list:navigator:next").await;
    tester
        .assert_updated("list")
        .assert_not_updated("gallery")
        .assert_text("list:navigator:label", "Showing 6 to 10 of 23")
        .assert_attribute("list:navigator:pages:2:page", "aria-disabled", "true");
    assert_eq!(shown(&tester, "list:people"), [6, 7, 8, 9, 10]);
    assert_eq!(grid(&tester)[0], [1, 2, 3], "the grid keeps its page");

    tester.click("list:navigator:last").await;
    tester.assert_attribute("list:navigator:next", "aria-disabled", "true");
    assert_eq!(shown(&tester, "list:people"), [21, 22, 23]);

    tester.click("list:navigator:pages:3:page").await;
    tester.click("list:navigator:previous").await;
    assert_eq!(shown(&tester, "list:people"), [6, 7, 8, 9, 10]);

    tester.click("list:people:7:greet").await;
    tester
        .assert_updated("greeted")
        .assert_not_updated("list")
        .assert_text("greeted", "Person 7");

    tester.click("gallery:navigator:next").await;
    tester.assert_updated("gallery").assert_not_updated("list");
    assert_eq!(grid(&tester), [vec![8, 9, 10], vec![11, 12, 13], vec![14]]);

    tester.click("list:navigator:first").await;
    assert_eq!(shown(&tester, "list:people")[0], 1);
}

#[tokio::test]
async fn without_javascript_the_navigators_turn_the_pages_by_post_and_redirect() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<PeoplePage>(()).await;

    tester.click("list:navigator:next").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("list:navigator:label", "Showing 6 to 10 of 23");
    assert!(tester.ajax_answer().is_none());

    tester.click("gallery:navigator:pages:2:page").await;
    assert_eq!(grid(&tester), [vec![8, 9, 10], vec![11, 12, 13], vec![14]]);
    assert_eq!(
        shown(&tester, "list:people"),
        [6, 7, 8, 9, 10],
        "the list keeps its page"
    );

    tester.click("gallery:grid:2:cells:12:pick").await;
    tester.assert_status(StatusCode::OK).assert_text("greeted", "Person 12");
}

// Events the page would not send, by hand.

struct Browser {
    app: App,
    cookie: Option<String>,
}

struct Answer {
    status: StatusCode,
    location: Option<String>,
    body: String,
}

impl Answer {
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
        let response = self
            .app
            .call(request.body(Full::new(Bytes::from(body))).unwrap())
            .await
            .unwrap();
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

    async fn click(&mut self, page: &Answer, path: &str) -> Answer {
        let form = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &page.meta("bails-state"))
            .append_pair("bails-token", &page.meta("bails-token"))
            .finish();
        let request = Request::post(format!("/people?e={path}.click"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test");
        self.send(request, form).await
    }
}

#[tokio::test]
async fn an_event_for_a_row_grid_row_or_page_the_page_does_not_show_finds_nothing() {
    let mut browser = Browser {
        app: app(),
        cookie: None,
    };
    let page = browser.send(Request::get("/people"), String::new()).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);

    for forged in [
        "list:people:6:greet",
        "list:people:05:greet",
        "list:people:x:greet",
        "list:people:4294967301:greet",
        "list:navigator:pages:6:page",
        "list:navigator:pages:0:page",
        "gallery:grid:0:cells:1:pick",
        "gallery:grid:01:cells:1:pick",
        "gallery:grid:4:cells:8:pick",
        "gallery:grid:2:cells:1:pick",
        "gallery:grid:1:cells:01:pick",
        "gallery:grid:1:cells:4:pick",
    ] {
        let answer = browser.click(&page, forged).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{forged}: {}", answer.body);
        assert!(answer.body.contains("no component at"), "{forged}: {}", answer.body);
    }

    let answer = browser.click(&page, "gallery:grid:2:cells:5:pick").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let shown = browser
        .send(Request::get(answer.location.unwrap()), String::new())
        .await;
    assert!(shown.body.contains(">Person 5</p>"), "{}", shown.body);
}
