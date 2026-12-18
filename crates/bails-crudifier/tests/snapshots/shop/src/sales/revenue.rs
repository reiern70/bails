//! The view "revenue": its record, how it lists it, and its page, which only lists it.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState, ReadOnly};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, InRequest};
use bails::{Component, DataPage, InState, Keyed, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlList, Table};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the view "revenue".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Revenue {
    /// Its place in the list, which keys it.
    pub bails_place: i64,
    /// The column "month".
    pub month: Option<chrono::DateTime<chrono::Utc>>,
    /// The column "total".
    #[serde(with = "rust_decimal::serde::str_option")]
    pub total: Option<rust_decimal::Decimal>,
}

impl Keyed for Revenue {
    type Key = i64;

    fn key(&self) -> i64 {
        self.bails_place
    }
}

impl FromRow<'_, PgRow> for Revenue {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            bails_place: row.try_get(bails_sqlx::records::PLACE)?,
            month: row.try_get("month")?,
            total: row.try_get("total")?,
        })
    }
}

/// The rows of the view, which are only listed: searched, filtered and sorted, each keyed by its place.
pub type Records = SqlList<bails_sqlx::Postgres, Revenue>;

/// The [`Records`] of the view in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("revenue")
        .searched([])
        .sort("month", "month")
        .sort("total", "total")
        .filter("month", "month", Filtered::Date)
        .filter("total", "total", Filtered::Number);
    SqlList::new(pool, table).placed_by(["month", "total"])
}

#[template("sales-revenue.html")]
struct View;

/// The rows of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());

/// How many rows a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of rows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Revenue, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The rows of the page of the list shown.
    pub rows: TableData<Revenue>,
}

/// The page of the view, at `/sales/revenue`.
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
            .filter(ColumnFilter::dates("month", "month"))
            .filter(ColumnFilter::range("total", "total"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    month: Column::new(fields!(Revenue: month))
                        .shown(|record: &Revenue| crate::shown::Shown::shown(&record.month))
                        .sortable("month")
                        .hideable()
                        .movable(),
                    total: Column::new(fields!(Revenue: total))
                        .shown(|record: &Revenue| crate::shown::Shown::shown(&record.total))
                        .sortable("total")
                        .hideable()
                        .movable(),
                }),
            }),
        })
    }
}
