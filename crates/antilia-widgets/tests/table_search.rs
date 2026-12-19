//! The data table's own search (#542): in its navigation, before its paging, as the CRUD panel's; the text typed,
//! trimmed, becomes the table's filter, read on the server from the first page, and a text too long is refused.

use antilia_widgets::crud::SearchLook;
use antilia_widgets::table::{AntiliaTable, Column, Reading, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query};
use bails::table::TableTextsExt;
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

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

#[template("templates/search_people.html")]
struct SearchPeopleView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
}

struct Data {
    people: TableData<Person>,
}

type View = Loaded<Shown, Data>;

struct SearchPage;

impl DataPage for SearchPage {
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
        Box::new(SearchPeopleView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
                .columns(search_people_view::People {
                    name: Column::new(fields!(Person: name)).header("name"),
                })
                .search(10),
        })
    }
}

/// The same page, its search a «Filter» with a placeholder and no button (#797).
struct FilterPage;

impl DataPage for FilterPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        SearchPage::load(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(SearchPeopleView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
                .columns(search_people_view::People {
                    name: Column::new(fields!(Person: name)).header("name"),
                })
                .search_with(
                    10,
                    SearchLook::new()
                        .label("filter")
                        .placeholder("filter-hint")
                        .without_button(),
                ),
        })
    }
}

/// The same page, its search after the table's actions.
struct LastPage;

impl DataPage for LastPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        SearchPage::load(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(SearchPeopleView {
            people: AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
                .columns(search_people_view::People {
                    name: Column::new(fields!(Person: name)).header("name"),
                })
                .search_with(10, SearchLook::new().after_actions()),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\nfilter = Filter\nfilter-hint = a name\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<SearchPage>("/people")
        .mount::<FilterPage>("/filter")
        .mount::<LastPage>("/last")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

#[tokio::test]
async fn the_search_is_in_the_navigation_and_filters_the_rows_from_the_first_page() {
    let mut tester = tester();
    tester.start::<SearchPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("-rows\"><div bails:id=\"prefix\" class=\"antilia-crud-prefix\"")
        .assert_contains("maxlength=\"10\"")
        .assert_contains("class=\"antilia-crud-hidden\" bails:path=\"people:search:search:caption\">Search</span>")
        .assert_contains("bails:id=\"find\"")
        .assert_contains("/_bails/widgets/crud-")
        .assert_contains("Showing 1 to 10 of 30");

    tester
        .fire_with("people", "action", &[("action", "_bails-next"), ("key", "")])
        .await;
    tester.assert_contains("Showing 11 to 20 of 30");

    tester
        .form("people:search:search")
        .fill("text", " Person 2 ")
        .submit_with("find")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("people")
        .assert_value("people:search:search:text", "Person 2")
        .assert_contains("Showing 1 to 10 of 11")
        .assert_contains(">Person 2<")
        .assert_not_contains(">Person 3<");
}

#[tokio::test]
async fn a_search_longer_than_the_table_takes_is_refused_and_leaves_the_filter() {
    let mut tester = tester();
    tester.start::<SearchPage>(()).await;
    tester
        .fire_with("people", "action", &[("action", "_bails-next"), ("key", "")])
        .await;
    tester
        .form("people:search:search")
        .fill("text", "Person 29 x")
        .submit_with("find")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Showing 11 to 20 of 30")
        .assert_contains(">Person 11<");
}

#[tokio::test]
async fn a_search_shows_its_label_and_placeholder_and_searches_without_a_button() {
    let mut tester = tester();
    tester.start::<FilterPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains(
            "class=\"antilia-crud-search-caption\" bails:path=\"people:search:search:caption\">Filter</span>",
        )
        .assert_contains("placeholder=\"a name\"")
        .assert_not_contains("bails:id=\"find\"");

    tester
        .form("people:search:search")
        .fill("text", "Person 2")
        .submit()
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_contains("Showing 1 to 10 of 11")
        .assert_not_contains(">Person 3<");

    let text = "people:search:search:text";
    tester.fire_with(text, "input", &[("text", "Person 3")]).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("people")
        .assert_contains("Showing 1 to 2 of 2")
        .assert_not_contains(">Person 2<");
}

#[tokio::test]
async fn the_search_comes_after_the_actions_when_its_look_says_so() {
    let mut tester = tester();
    tester.start::<LastPage>(()).await;
    tester.assert_contains("<div class=\"ant-data-table-actions\"><div class=\"ant-data-table-navigation-prefix\"");
    tester
        .form("people:search:search")
        .fill("text", "Person 2")
        .submit_with("find")
        .await;
    tester
        .assert_value("people:search:search:text", "Person 2")
        .assert_contains("Showing 1 to 10 of 11");
}
