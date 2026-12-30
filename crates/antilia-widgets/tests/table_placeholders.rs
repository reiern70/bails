//! A cell's template that takes a field the rows do not have fails the page in development (#1825).

use antilia_widgets::table::{AntiliaTable, Column, JsonRows, Reading, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query};
use bails::table::TableTextsExt;
use bails::{
    App, Component, ComponentExt, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize)]
struct Size {
    seats: u32,
}

#[derive(Clone, Serialize)]
struct Room {
    id: u32,
    name: String,
    size: Size,
    is_public: bool,
    /// Its name in the row's JSON is another, and it is not there without one.
    #[serde(rename = "remark", skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

impl Keyed for Room {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

struct Rooms;

fn rooms() -> Vec<Room> {
    vec![Room {
        id: 1,
        name: "Attic".to_owned(),
        size: Size { seats: 4 },
        is_public: true,
        note: None,
    }]
}

impl DataProvider for Rooms {
    type Row = Room;
    type Filter = String;

    async fn count(&self, _filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(1)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Room>> {
        Ok(query.slice(&rooms()).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Room>> {
        Ok(rooms().into_iter().find(|room| room.id == *id))
    }
}

#[template("templates/placeholders.html")]
struct PlaceholdersView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    rooms: TableState<String>,
}

struct Data {
    rooms: TableData<Room>,
}

type View = Loaded<Shown, Data>;

/// The rooms, in the table whose templates are right, or in the one with a wrong one, their rows JSON or not.
struct RoomsPage<const WRONG: bool, const JSON: bool>;

impl<const WRONG: bool, const JSON: bool> DataPage for RoomsPage<WRONG, JSON> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            rooms: Reading::new().load(&Rooms, &shown.rooms, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = || AntiliaTable::new(InState(lens!(Shown => rooms)), |page: &View| &page.data().rooms);
        let right = table().columns(placeholders_view::Right {
            name: Column::new(fields!(Room: name)),
            note: Column::new(fields!(Room: note)),
        });
        let wrong = table().columns(placeholders_view::Wrong {
            name: Column::new(fields!(Room: name)),
            public: Column::new(fields!(Room: is_public)),
        });
        let rows = || JsonRows::new(Reading::new(), Rooms);
        Box::new(PlaceholdersView {
            right: if JSON { right.json_rows(rows()) } else { right }.visible_when(|_: &View| !WRONG),
            wrong: if JSON { wrong.json_rows(rows()) } else { wrong }.visible_when(|_: &View| WRONG),
        })
    }
}

async fn page<const WRONG: bool, const JSON: bool>(mode: Mode) -> Tester {
    let texts = Texts::builder()
        .add("en", "name = Name\nnote = Note\npublic = Public\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<RoomsPage<WRONG, JSON>>("/")
        .texts(texts)
        .mode(mode)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<RoomsPage<WRONG, JSON>>(()).await;
    tester
}

#[tokio::test]
async fn a_placeholder_that_names_no_field_of_the_rows_fails_the_page_in_development() {
    for tester in [
        page::<true, false>(Mode::Development).await,
        page::<true, true>(Mode::Development).await,
    ] {
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains("the column `public` of the table")
            .assert_contains("shows `public`, which its rows do not have")
            .assert_contains("the column uses `is_public`");
    }
    page::<true, false>(Mode::Production)
        .await
        .assert_status(StatusCode::OK);
}

#[tokio::test]
async fn a_field_of_another_name_in_the_rows_or_a_part_of_one_is_none_of_those() {
    page::<false, false>(Mode::Development)
        .await
        .assert_status(StatusCode::OK)
        .assert_contains("Attic 4 1");
    page::<false, true>(Mode::Development)
        .await
        .assert_status(StatusCode::OK);
}
