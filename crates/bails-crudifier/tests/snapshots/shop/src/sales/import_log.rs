//! The table "import_log": its record, how it lists it, and its page, which only lists it.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState, ReadOnly};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, InRequest};
use bails::{Component, DataPage, InState, Keyed, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlList, Table};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "import_log".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ImportLog {
    /// Its place in the list, which keys it.
    pub bails_place: i64,
    /// The column "line".
    pub line: Option<String>,
    /// The column "read_at".
    pub read_at: Option<chrono::NaiveDateTime>,
}

impl Keyed for ImportLog {
    type Key = i64;

    fn key(&self) -> i64 {
        self.bails_place
    }
}

impl FromRow<'_, PgRow> for ImportLog {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            bails_place: row.try_get(bails_sqlx::records::PLACE)?,
            line: row.try_get("line")?,
            read_at: row.try_get("read_at")?,
        })
    }
}

/// The rows of the table, which are only listed: searched, filtered and sorted, each keyed by its place.
pub type Records = SqlList<bails_sqlx::Postgres, ImportLog>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("import_log")
        .searched(["line"])
        .sort("line", "line")
        .sort("read_at", "read_at")
        .filter("line", "line", Filtered::Text)
        .filter("read_at", "read_at", Filtered::Date);
    SqlList::new(pool, table).placed_by(["line", "read_at"])
}

#[template("sales-import_log.html")]
struct View;

/// The rows of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());

/// How many rows a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of rows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<ImportLog, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The rows of the page of the list shown.
    pub rows: TableData<ImportLog>,
}

/// The page of the table, at `/sales/import_log`.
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
            .filter(ColumnFilter::text("line", "line"))
            .filter(ColumnFilter::dates("read_at", "read_at"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    line: Column::new(fields!(ImportLog: line))
                        .sortable("line")
                        .hideable()
                        .movable(),
                    read_at: Column::new(fields!(ImportLog: read_at))
                        .shown(|record: &ImportLog| crate::shown::Shown::shown(&record.read_at))
                        .sortable("read_at")
                        .hideable()
                        .movable(),
                }),
            }),
        })
    }
}
