//! The columns of the data table as the user arranges them (#410): chosen, hidden at first, moved among those that
//! move, resized, kept in a store for the session and reset.

use std::sync::{Arc, LazyLock};

use antilia_widgets::fields;
use antilia_widgets::table::{
    ACTION_EVENT, AntiliaTable, Column, KeptColumns, MOVE_COLUMN_ACTION, RESIZE_COLUMNS_ACTION, ROWS_PER_PAGE_ACTION,
    Reading, Resizing, SELECT_ACTION, SHOW_COLUMNS_ACTION, SORT_ACTION_PREFIX, Selection, SessionColumnStore,
    TableData, TableState,
};
use antilia_widgets::{Icon, WidgetTextsExt};
use bails::data::MemoryCrud;
use bails::{
    App, Component, ComponentExt, DataPage, Handle, InState, Keyed, Label, Link, Loaded, Mode, PageContext, Result,
    Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};

const PEOPLE_TABLE: Handle = Handle::new();
const HEARD: Handle = Handle::new();

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Person {
    id: u64,
    name: String,
    city: String,
    email: String,
}

impl Keyed for Person {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

static PEOPLE: LazyLock<MemoryCrud<Person>> = LazyLock::new(|| {
    let person = |name: &str, city: &str| Person {
        name: name.into(),
        city: city.into(),
        email: format!("{}@example.org", name.to_lowercase()),
        ..Person::default()
    };
    MemoryCrud::builder(|person: &mut Person, id| person.id = id)
        .sort("name", |a, b| a.name.cmp(&b.name))
        .record(person("Ana", "Lima"))
        .record(person("Ben", "Oslo"))
        .build()
});

/// The columns of every page, kept in the session.
static STORE: LazyLock<Arc<SessionColumnStore>> = LazyLock::new(|| Arc::new(SessionColumnStore::new()));

/// The rows a page the tables offer.
const ROWS: [u64; 2] = [1, 20];

fn reading() -> Reading {
    Reading::new().sortable(["name"])
}

fn kept() -> KeptColumns {
    KeptColumns::new(STORE.clone(), "people")
}

#[template("templates/arranged.html")]
struct ArrangedView;

#[derive(Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
    heard: String,
}

struct Data {
    people: TableData<Person>,
}

type View = Loaded<Shown, Data>;

/// The icons of the column chooser and of the button that clears the selection, for `FIT` true.
const CHOOSER: Icon = Icon::font("fa-solid fa-table-columns");
const CLEAR: Icon = Icon::font("fa-solid fa-trash-can");

/// A page of the people whose columns the user arranges: chosen, moved and stretching the table as they are resized
/// for `FIT` false; keeping the table's width, as wide as the page, by the columns' shares for `FIT` true.
struct ArrangedPage<const FIT: bool>;

impl<const FIT: bool> DataPage for ArrangedPage<FIT> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Shown> {
        let mut people = TableState::default();
        kept().restore(&mut people, &reading(), &ROWS, cx);
        Ok(Shown {
            people,
            heard: String::new(),
        })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            people: reading().load(&*PEOPLE, &shown.people, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let share = |share: f64| if FIT { share } else { 0.0 };
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
            .columns(arranged_view::People {
                id: Column::new(fields!(Person: id))
                    .header("number")
                    .fixed_width()
                    .proportion(share(1.0)),
                name: Column::new(fields!(Person: name))
                    .header("name")
                    .sortable("name")
                    .hideable()
                    .movable()
                    .proportion(share(2.0)),
                city: Column::new(fields!(Person: city))
                    .header("city")
                    .hidden()
                    .movable()
                    .proportion(share(1.0)),
                email: Column::new(fields!(Person: email))
                    .header("email")
                    .hideable()
                    .movable()
                    .proportion(share(3.0)),
            })
            .selection(Selection::Many)
            .selection_count()
            .column_chooser()
            .movable_columns()
            .resizable_columns(Some(if FIT { Resizing::Fit } else { Resizing::Stretch }))
            .full_width(FIT)
            .keep_columns(kept())
            .rows_per_page(ROWS)
            .on_columns(|page: &mut View, cx| {
                let columns = page.people.columns().cloned().unwrap_or_default();
                page.heard = format!("chosen {:?} {:?}", columns.hidden.unwrap_or_default(), columns.order);
                cx.add(&HEARD);
            })
            .on_columns_resized(|page: &mut View, cx| {
                let columns = page.people.columns().cloned().unwrap_or_default();
                page.heard = format!("resized {:?}", columns.widths);
                cx.add(&HEARD);
            });
        let table = if FIT {
            table
                .column_chooser_label("choose")
                .column_chooser_icon(CHOOSER)
                .selection_clear_icon(CLEAR)
        } else {
            table
        };
        Box::new(ArrangedView {
            people: table.handle(PEOPLE_TABLE),
            heard: Label::new(InState(lens!(Shown => heard))).handle(HEARD),
            reset: Link::new(|page: &mut View, cx| {
                kept().reset(&mut page.people, cx);
                cx.add(&PEOPLE_TABLE);
            }),
        })
    }
}

/// What a page that offers other rows a page and sorts takes of what the store keeps.
struct NarrowedPage;

impl DataPage for NarrowedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Shown> {
        let mut people = TableState::default();
        kept().restore(&mut people, &Reading::new().sortable(["city"]), &[20], cx);
        let heard = format!("{:?} {:?}", people.per_page(), people.sort());
        Ok(Shown { people, heard })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        ArrangedPage::<false>::load(shown, cx).await
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        ArrangedPage::<false>::build(page)
    }
}

const TEXTS: &str = "
name = Name
number = Number
city = City
email = Email
choose = Choose <columns>
";

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ArrangedPage<false>>("/arranged")
        .mount::<ArrangedPage<true>>("/fitted")
        .mount::<NarrowedPage>("/narrowed")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

fn select<'a>(html: &'a Html, selector: &str) -> Vec<scraper::ElementRef<'a>> {
    html.select(&Selector::parse(selector).expect("a selector")).collect()
}

/// The ids of the table's header cells.
fn headers(tester: &Tester) -> Vec<String> {
    let html = Html::parse_document(tester.html());
    select(
        &html,
        "#bails-people tr.ant-data-table-headers > th:not(.ant-data-table-filler)",
    )
    .iter()
    .map(|th| th.attr("data-dt-column-id").unwrap_or("?").to_owned())
    .collect()
}

/// The ids of the table's header cells that hold `inner`.
fn holding(tester: &Tester, inner: &str) -> Vec<String> {
    let html = Html::parse_document(tester.html());
    let inner = Selector::parse(inner).expect("a selector");
    select(
        &html,
        "#bails-people tr.ant-data-table-headers > th:not(.ant-data-table-filler)",
    )
    .iter()
    .filter(|th| th.select(&inner).next().is_some())
    .map(|th| th.attr("data-dt-column-id").unwrap_or("?").to_owned())
    .collect()
}

/// The texts of the cells of the table's first row.
fn first_row(tester: &Tester) -> Vec<String> {
    let html = Html::parse_document(tester.html());
    select(&html, "#bails-people tr[data-key] > td:not(.ant-data-table-filler)")
        .iter()
        .take(headers(tester).len())
        .map(|td| td.text().collect::<String>().trim().to_owned())
        .collect()
}

/// The widths of the columns of the table's own colgroup, none without one.
fn widths(tester: &Tester) -> Vec<String> {
    let html = Html::parse_document(tester.html());
    select(&html, "#bails-people > colgroup.ant-data-table-colgroup > col")
        .iter()
        .map(|col| col.attr("data-dt-width").unwrap_or("").to_owned())
        .collect()
}

/// The columns of the chooser, with whether each is shown.
fn chooser(tester: &Tester) -> Vec<(String, bool)> {
    let html = Html::parse_document(tester.html());
    select(
        &html,
        "#bails-people details.ant-data-table-column-chooser [data-dt-column]",
    )
    .iter()
    .map(|button| {
        (
            button.attr("data-dt-column").unwrap_or("").to_owned(),
            button.attr("aria-pressed") == Some("true"),
        )
    })
    .collect()
}

/// The keys of the rows shown.
fn keys(tester: &Tester) -> Vec<String> {
    let html = Html::parse_document(tester.html());
    select(&html, "#bails-people tr[data-key]")
        .iter()
        .map(|row| row.attr("data-key").unwrap_or("?").to_owned())
        .collect()
}

async fn act(tester: &mut Tester, action: &str, value: &str) -> StatusCode {
    tester
        .fire_with("people", ACTION_EVENT, &[("action", action), ("value", value)])
        .await;
    tester.status()
}

#[tokio::test]
async fn the_headers_carry_the_handles_that_move_and_the_edges_that_resize_their_columns() {
    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;

    let html = Html::parse_document(tester.html());
    let filler = "#bails-people tr.ant-data-table-headers > th.ant-data-table-filler:last-child[aria-hidden=true]";
    assert_eq!(select(&html, filler).len(), 1);
    let filler = "#bails-people tr[data-key] > td.ant-data-table-filler:last-child[aria-hidden=true]";
    assert_eq!(select(&html, filler).len(), 2, "one a row");
    assert_eq!(headers(&tester), ["_selection", "id", "name", "email"]);
    let html = Html::parse_document(tester.html());
    let table = select(&html, "#bails-people")[0];
    assert!(
        table
            .value()
            .classes()
            .any(|class| class == "antilia-resizable-columns")
    );
    assert_eq!(table.attr("data-dt-resize"), Some("stretch"));
    assert_eq!(table.attr("data-dt-min-width"), Some("80"));
    assert_eq!(table.attr("data-dt-fill"), None);
    assert_eq!(
        holding(&tester, ".ant-data-table-header > button.antilia-col-mover"),
        ["name", "email"]
    );
    assert_eq!(
        select(
            &html,
            "#bails-people th[data-dt-column-id=name] button.antilia-col-mover"
        )[0]
        .attr("aria-label"),
        Some("Move the column: drag it, or use the arrow keys")
    );
    assert_eq!(
        holding(&tester, ":scope > .antilia-col-resizer"),
        ["name", "email"],
        "the id has a fixed width"
    );
    let edge = select(&html, "#bails-people th > .antilia-col-resizer")[0];
    assert_eq!(edge.attr("role"), Some("separator"));
    assert_eq!(edge.attr("tabindex"), Some("0"));
    assert_eq!(edge.attr("aria-label"), Some("Resize column"));
    assert!(
        widths(&tester).iter().all(String::is_empty),
        "the columns are as wide as their content, which the module measures (#797)"
    );
    let head: Vec<String> = tester.head().iter().map(|item| format!("{item:?}")).collect();
    for asset in ["/modules/columns-", "/movable-columns-", "/resizable-columns-"] {
        assert!(head.iter().any(|item| item.contains(asset)), "{asset} in {head:?}");
    }
}

#[tokio::test]
async fn the_chooser_shows_the_columns_chosen_and_hides_the_others_it_offers() {
    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(
        chooser(&tester),
        [("name".into(), true), ("city".into(), false), ("email".into(), true)],
        "the id may not be hidden, the city is at first"
    );
    assert_eq!(first_row(&tester)[1..], ["1", "Ana", "ana@example.org"]);

    assert_eq!(
        act(&mut tester, SHOW_COLUMNS_ACTION, "city,name,nobody").await,
        StatusCode::OK
    );
    tester.assert_updated("heard");
    tester.assert_contains("chosen [&quot;email&quot;] []");
    tester.reload().await;

    assert_eq!(headers(&tester), ["_selection", "id", "name", "city"]);
    assert_eq!(first_row(&tester)[1..], ["1", "Ana", "Lima"]);
    assert_eq!(
        chooser(&tester),
        [("name".into(), true), ("city".into(), true), ("email".into(), false)]
    );

    assert_eq!(
        act(&mut tester, SHOW_COLUMNS_ACTION, &"x,".repeat(129)).await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn the_chooser_and_the_button_that_clears_the_selection_take_other_icons_and_the_chooser_another_label() {
    async fn drawn(tester: &mut Tester) -> [(String, String); 3] {
        tester
            .fire_with("people", ACTION_EVENT, &[("action", SELECT_ACTION), ("key", "1")])
            .await;
        let html = Html::parse_document(tester.html());
        [
            "details.ant-data-table-column-chooser > summary",
            "div.ant-data-table-column-chooser-menu",
            "button.ant-data-table-selection-clear",
        ]
        .map(|selector| {
            let element = select(&html, &format!("#bails-people {selector}"))[0];
            assert!(
                element
                    .attr("title")
                    .is_none_or(|title| element.attr("aria-label") == Some(title))
            );
            (
                element.attr("aria-label").unwrap_or_default().to_owned(),
                element.inner_html(),
            )
        })
    }

    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;
    let [chooser, menu, clear] = drawn(&mut tester).await;
    assert_eq!(
        [&*chooser.0, &*menu.0, &*clear.0],
        ["Columns", "Columns", "Clear selection"]
    );
    assert!(chooser.1.contains("M3 4h18v16H3z"), "{}", chooser.1);
    assert!(clear.1.contains("M4 7h16"), "{}", clear.1);

    tester.start::<ArrangedPage<true>>(()).await;
    let [chooser, menu, clear] = drawn(&mut tester).await;
    assert_eq!(
        [&*chooser.0, &*menu.0, &*clear.0],
        ["Choose <columns>", "Choose <columns>", "Clear selection"]
    );
    assert_eq!(
        chooser.1,
        r#"<i class="fa-solid fa-table-columns" aria-hidden="true"></i>"#
    );
    assert_eq!(clear.1, r#"<i class="fa-solid fa-trash-can" aria-hidden="true"></i>"#);
}

#[tokio::test]
async fn a_column_moves_among_those_that_move_and_the_others_keep_their_places() {
    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;

    assert_eq!(act(&mut tester, MOVE_COLUMN_ACTION, "2,1").await, StatusCode::OK);
    tester.reload().await;
    assert_eq!(headers(&tester), ["_selection", "id", "email", "name"]);
    assert_eq!(first_row(&tester)[1..], ["1", "ana@example.org", "Ana"]);
    tester.assert_contains("chosen []");

    for refused in ["0,2", "1,0", "1,2", "2,9", "two,one", "2"] {
        assert_eq!(
            act(&mut tester, MOVE_COLUMN_ACTION, refused).await,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
        tester.start::<ArrangedPage<false>>(()).await;
    }
    assert_eq!(headers(&tester), ["_selection", "id", "email", "name"]);
}

#[tokio::test]
async fn the_widths_the_columns_were_resized_to_size_them_stretching_the_table() {
    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;

    let value = "_selection:40,id:60,name:200.4,email:180";
    assert_eq!(act(&mut tester, RESIZE_COLUMNS_ACTION, value).await, StatusCode::OK);
    tester.assert_updated("heard");
    tester.assert_contains("resized {");
    tester.reload().await;
    assert_eq!(widths(&tester), ["40px", "60px", "200px", "180px", "48px"]);
    let html = Html::parse_document(tester.html());
    assert_eq!(select(&html, "#bails-people")[0].attr("data-dt-fill"), None);

    for refused in ["name:0", "name:10000", "nobody:100", "name:wide", "name", "name:NaN"] {
        assert_eq!(
            act(&mut tester, RESIZE_COLUMNS_ACTION, refused).await,
            StatusCode::BAD_REQUEST,
            "{refused}"
        );
        tester.start::<ArrangedPage<false>>(()).await;
    }
    let long = format!("name:{}", "1".repeat(4096));
    assert_eq!(
        act(&mut tester, RESIZE_COLUMNS_ACTION, &long).await,
        StatusCode::BAD_REQUEST
    );
    tester.start::<ArrangedPage<false>>(()).await;

    assert_eq!(
        act(&mut tester, SHOW_COLUMNS_ACTION, "name,city,email").await,
        StatusCode::OK
    );
    tester.reload().await;
    assert_eq!(
        widths(&tester),
        ["40px", "60px", "200px", "146px", "180px", "48px"],
        "the city, whose width is not known, takes the mean of the others'"
    );
}

#[tokio::test]
async fn a_table_that_keeps_its_width_shares_it_by_the_shares_and_then_by_the_widths_resized() {
    let mut tester = tester();
    tester.start::<ArrangedPage<true>>(()).await;

    let html = Html::parse_document(tester.html());
    let table = select(&html, "#bails-people")[0];
    assert_eq!(table.attr("data-dt-fill"), Some(""));
    assert_eq!(table.attr("data-dt-resize"), Some("fit"));
    assert_eq!(widths(&tester), ["6.2500%", "15.6250%", "31.2500%", "46.8750%", "3em"]);
    assert_eq!(
        holding(&tester, ":scope > .antilia-col-resizer"),
        ["name"],
        "the last column takes from none"
    );

    assert_eq!(
        act(
            &mut tester,
            RESIZE_COLUMNS_ACTION,
            "_selection:50,id:50,name:250,email:150"
        )
        .await,
        StatusCode::OK
    );
    tester.reload().await;
    assert_eq!(widths(&tester), ["10.0000%", "10.0000%", "50.0000%", "30.0000%", "3em"]);
}

#[tokio::test]
async fn the_columns_come_back_in_the_same_session_never_in_another_and_are_reset() {
    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(act(&mut tester, MOVE_COLUMN_ACTION, "2,1").await, StatusCode::OK);
    assert_eq!(
        act(&mut tester, SHOW_COLUMNS_ACTION, "email,city").await,
        StatusCode::OK
    );

    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(headers(&tester), ["_selection", "id", "email", "city"]);

    let mut other = self::tester();
    other.start::<ArrangedPage<false>>(()).await;
    assert_eq!(headers(&other), ["_selection", "id", "name", "email"]);

    tester.click("reset").await;
    assert_eq!(headers(&tester), ["_selection", "id", "name", "email"]);
    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(headers(&tester), ["_selection", "id", "name", "email"]);
}

#[tokio::test]
async fn the_rows_a_page_and_the_sort_come_back_with_the_columns_until_they_are_reset() {
    let sort = format!("{SORT_ACTION_PREFIX}name");
    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(act(&mut tester, &sort, "").await, StatusCode::OK);
    assert_eq!(act(&mut tester, &sort, "").await, StatusCode::OK);
    assert_eq!(act(&mut tester, ROWS_PER_PAGE_ACTION, "1").await, StatusCode::OK);
    assert_eq!(act(&mut tester, MOVE_COLUMN_ACTION, "2,1").await, StatusCode::OK);

    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(keys(&tester), ["2"], "one row a page, from the last name down");
    assert_eq!(act(&mut tester, &sort, "").await, StatusCode::OK);
    assert_eq!(keys(&tester), ["1"], "the header turns the sort it shows");

    let mut other = self::tester();
    other.start::<ArrangedPage<false>>(()).await;
    assert_eq!(keys(&other), ["1", "2"]);

    tester.click("reset").await;
    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(keys(&tester), ["1", "2"]);
}

#[tokio::test]
async fn a_page_takes_no_rows_or_sort_it_no_longer_offers() {
    let mut tester = tester();
    tester.start::<ArrangedPage<false>>(()).await;
    assert_eq!(act(&mut tester, ROWS_PER_PAGE_ACTION, "1").await, StatusCode::OK);
    assert_eq!(
        act(&mut tester, &format!("{SORT_ACTION_PREFIX}name"), "").await,
        StatusCode::OK
    );
    tester.start::<NarrowedPage>(()).await;
    let html = Html::parse_document(tester.html());
    let heard = select(&html, "#bails-heard")[0].text().collect::<String>();
    assert_eq!(heard, "None None");
}
