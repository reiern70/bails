//! The view "film_list": its record, how it lists it, and its page, which only lists it.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState, ReadOnly};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, InRequest};
use bails::{Component, DataPage, InState, Keyed, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlList, Table};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the view "film_list".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FilmList {
    /// Its place in the list, which keys it.
    pub bails_place: i64,
    /// The column "film_id".
    pub film_id: Option<i32>,
    /// The column "title".
    pub title: Option<String>,
    /// The column "language".
    pub language: Option<String>,
}

impl Keyed for FilmList {
    type Key = i64;

    fn key(&self) -> i64 {
        self.bails_place
    }
}

impl FromRow<'_, PgRow> for FilmList {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            bails_place: row.try_get(bails_sqlx::records::PLACE)?,
            film_id: row.try_get("film_id")?,
            title: row.try_get("title")?,
            language: row.try_get("language")?,
        })
    }
}

/// The rows of the view, which are only listed: searched, filtered and sorted, each keyed by its place.
pub type Records = SqlList<bails_sqlx::Postgres, FilmList>;

/// The [`Records`] of the view in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("film_list")
        .searched(["title", "language"])
        .sort("film_id", "film_id")
        .sort("title", "title")
        .sort("language", "language")
        .filter("film_id", "film_id", Filtered::Number)
        .filter("title", "title", Filtered::Text)
        .filter("language", "language", Filtered::Text);
    SqlList::new(pool, table).placed_by(["film_id", "title", "language"])
}

#[template("public-film_list.html")]
struct View;

/// The rows of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());

/// How many rows a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of rows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<FilmList, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The rows of the page of the list shown.
    pub rows: TableData<FilmList>,
}

/// The page of the view, at `/public/film_list`.
pub struct Page;

impl DataPage for Page {
    type Params = ();
    type State = State;
    type Data = Shown;

    async fn init((): (), _cx: &PageContext<'_>) -> bails::Result<State> {
        Ok(State::default())
    }

    async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown {
            rows: state.crud.rows(&RECORDS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: crate::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("film_id", "film_id"))
            .filter(ColumnFilter::text("title", "title"))
            .filter(ColumnFilter::text("language", "language"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    film_id: Column::new(fields!(FilmList: film_id))
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    title: Column::new(fields!(FilmList: title))
                        .sortable("title")
                        .hideable()
                        .movable(),
                    language: Column::new(fields!(FilmList: language))
                        .sortable("language")
                        .hideable()
                        .movable(),
                }),
            }),
        })
    }
}
