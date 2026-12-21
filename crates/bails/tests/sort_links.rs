//! Links that sort a view's rows in the page's own markup (#1388): a `SortLink` on a list of cards, and a
//! `SortHeader` around one in a table of the page's own, over the same `TableState` as the data table.

use bails::data::{DataProvider, Query, SortOrder};
use bails::table::{DataView, PagingNavigator, SortHeader, SortLink, TableRows, TableState, TableTextsExt};
use bails::{
    App, Component, ComponentExt, Constant, Container, DataPage, InState, Keyed, Label, Loaded, Mode, PageContext,
    Result, Texts, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
struct User {
    name: &'static str,
    age: u32,
}

impl Keyed for User {
    type Key = &'static str;

    fn key(&self) -> &'static str {
        self.name
    }
}

const USERS: [User; 3] = [
    User { name: "Bea", age: 40 },
    User { name: "Ana", age: 50 },
    User { name: "Carl", age: 30 },
];

struct Users;

impl DataProvider for Users {
    type Row = User;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(3)
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let mut users = USERS.to_vec();
        if let Some(sort) = query.sort {
            match sort.key.as_str() {
                "name" => users.sort_by_key(|user| user.name),
                "age" => users.sort_by_key(|user| user.age),
                other => panic!("no column `{other}`"),
            }
            if sort.order == SortOrder::Descending {
                users.reverse();
            }
        }
        Ok(query.slice(&users).to_vec())
    }

    async fn row(&self, name: &&'static str, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(USERS.iter().find(|user| user.name == *name).cloned())
    }
}

#[template("templates/sort_links.html")]
struct UsersView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    table: TableState,
    cards: TableState,
}

struct Data {
    table: TableRows<User>,
    cards: TableRows<User>,
}

type View = Loaded<Shown, Data>;

struct UsersPage;

impl DataPage for UsersPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            table: TableRows::load(&Users, &shown.table, 10, cx).await?,
            cards: TableRows::load(&Users, &shown.cards, 2, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(UsersView {
            table: Container::new(users_view::Table {
                by_name: SortHeader::new(users_view::table::ByName {
                    link: SortLink::new(InState(lens!(Shown => table)), "name"),
                }),
                by_age: SortHeader::new(users_view::table::ByAge {
                    link: SortLink::new(InState(lens!(Shown => table)), "age").with_children(
                        users_view::table::by_age::Link {
                            title: Label::new(Constant("Age")),
                        },
                    ),
                }),
                rows: DataView::new(
                    |page: &View| &page.data().table,
                    |user: &User| users_view::table::Rows {
                        name: Label::new(Constant(user.name)),
                    },
                ),
            })
            .with_markup_id(),
            cards: Container::new(users_view::Cards {
                by_name: SortLink::new(InState(lens!(Shown => cards)), "name"),
                by_age: SortLink::new(InState(lens!(Shown => cards)), "age"),
                off: SortLink::new(InState(lens!(Shown => cards)), "age").enabled_when(Constant(false)),
                rows: DataView::new(
                    |page: &View| &page.data().cards,
                    |user: &User| users_view::cards::Rows {
                        name: Label::new(Constant(user.name)),
                    },
                ),
                navigator: PagingNavigator::new(InState(lens!(Shown => cards)), |page: &View| &page.data().cards),
            })
            .with_markup_id(),
        })
    }
}

fn texts() -> Texts {
    Texts::builder()
        .table_texts(&["en"])
        .default_language("en")
        .build()
        .unwrap()
}

async fn tester() -> Tester {
    let app = App::builder()
        .mount::<UsersPage>("/users")
        .texts(texts())
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<UsersPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The names of the rows of `view`, in the order the page shows them.
fn names(tester: &Tester, view: &str) -> Vec<&'static str> {
    let html = tester.html();
    let mut found: Vec<(usize, &'static str)> = USERS
        .iter()
        .filter_map(|user| {
            let at = html.find(&format!("\"{view}:rows:{}\"", user.name))?;
            Some((at, user.name))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, name)| name).collect()
}

#[tokio::test]
async fn a_header_sorts_up_then_down_and_says_so_with_aria_sort() {
    let mut tester = tester().await;
    tester
        .assert_attribute("table:by_name", "aria-sort", "none")
        .assert_attribute("table:by_name", "class", "name wicket_orderNone")
        .assert_attribute("table:by_name:link", "class", "wicket_orderNone")
        .assert_text("table:by_age:link:title", "Age");
    assert_eq!(names(&tester, "table"), ["Bea", "Ana", "Carl"]);

    tester.click("table:by_name:link").await;
    tester
        .assert_updated("table")
        .assert_not_updated("cards")
        .assert_attribute("table:by_name", "aria-sort", "ascending")
        .assert_attribute("table:by_name", "class", "name wicket_orderUp")
        .assert_attribute("table:by_name:link", "class", "wicket_orderUp")
        .assert_no_attribute("table:by_name:link", "aria-labelledby")
        .assert_attribute("table:by_age", "aria-sort", "none");
    assert_eq!(names(&tester, "table"), ["Ana", "Bea", "Carl"]);

    tester.click("table:by_name:link").await;
    tester
        .assert_attribute("table:by_name", "aria-sort", "descending")
        .assert_attribute("table:by_name", "class", "name wicket_orderDown");
    assert_eq!(names(&tester, "table"), ["Carl", "Bea", "Ana"]);

    tester.click("table:by_age:link").await;
    tester
        .assert_attribute("table:by_name", "aria-sort", "none")
        .assert_attribute("table:by_age", "aria-sort", "ascending");
    assert_eq!(names(&tester, "table"), ["Carl", "Bea", "Ana"]);
}

#[tokio::test]
async fn a_link_on_a_list_of_cards_says_the_order_in_its_name() {
    let mut tester = tester().await;
    tester
        .assert_attribute("cards:by_name", "class", "chip wicket_orderNone")
        .assert_no_attribute("cards:by_name", "aria-sort")
        .assert_no_attribute("cards:by_name", "aria-labelledby")
        .assert_text("cards:by_name", "Name");

    tester.click("cards:by_name").await;
    tester
        .assert_updated("cards")
        .assert_not_updated("table")
        .assert_attribute("cards:by_name", "class", "chip wicket_orderUp")
        .assert_attribute(
            "cards:by_name",
            "aria-labelledby",
            "bails-cards:by_name bails-cards:by_name-order",
        )
        .assert_contains("<span id=\"bails-cards:by_name-order\" hidden>sorted ascending</span>");
    tester.click("cards:by_name").await;
    tester.assert_contains("hidden>sorted descending</span>");

    // What the template says names the link still does.
    tester.click("cards:by_age").await;
    tester.assert_attribute("cards:by_age", "aria-labelledby", "ages bails-cards:by_age-order");
}

#[tokio::test]
async fn a_sort_starts_from_the_first_page() {
    let mut tester = tester().await;
    tester.click("cards:navigator:last").await;
    assert_eq!(names(&tester, "cards"), ["Carl"]);
    tester.click("cards:by_name").await;
    assert_eq!(names(&tester, "cards"), ["Ana", "Bea"]);
}

#[tokio::test]
async fn it_sorts_without_javascript_too() {
    let mut tester = tester().await;
    tester.set_javascript(false).click("table:by_name:link").await;
    tester.assert_attribute("table:by_name", "aria-sort", "ascending");
    tester.click("cards:by_age").await;
    assert_eq!(names(&tester, "cards"), ["Carl", "Bea"]);
    assert_eq!(
        names(&tester, "table"),
        ["Ana", "Bea", "Carl"],
        "each has its own state"
    );
}

#[tokio::test]
async fn a_disabled_link_sorts_nothing() {
    let tester = tester().await;
    tester
        .assert_disabled("cards:off")
        .assert_attribute("cards:off", "aria-disabled", "true")
        .assert_no_attribute("cards:off", "href")
        .assert_no_attribute("cards:off", "data-bails-on-click");
}

#[template("templates/sort_header_wrong.html")]
struct WrongView;

#[derive(Default, Serialize, Deserialize)]
struct Wrong {
    table: TableState,
}

struct WrongPage;

impl bails::Page for WrongPage {
    type Params = ();
    type State = Wrong;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Wrong> {
        Ok(Wrong::default())
    }

    fn build(_state: &Wrong) -> Box<dyn Component<Wrong>> {
        Box::new(WrongView {
            by_name: SortHeader::new(wrong_view::ByName {
                link: SortLink::new(lens!(Wrong => table), "name"),
            }),
        })
    }
}

#[tokio::test]
async fn a_header_that_is_no_header_cell_is_an_error() {
    let app = App::builder()
        .mount::<WrongPage>("/")
        .texts(texts())
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.get("/").await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("needs a &lt;th&gt;");
}
