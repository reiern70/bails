//! The table "rental": its record, how it reads and writes it, and its page.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "rental".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rental {
    /// The column "rental_id".
    pub rental_id: Option<i64>,
    /// The column "film_id".
    pub film_id: Option<i32>,
    /// The column "rented_at".
    pub rented_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The column "returned_at".
    pub returned_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Identifiable for Rental {
    type Id = i64;

    fn id(&self) -> Option<Self::Id> {
        self.rental_id
    }
}

impl FromRow<'_, PgRow> for Rental {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            rental_id: row.try_get("rental_id")?,
            film_id: row.try_get("film_id")?,
            rented_at: row.try_get("rented_at")?,
            returned_at: row.try_get("returned_at")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Rental {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.film_id)
            .add(self.rented_at)
            .add(self.returned_at);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Rental>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("rental")
        .key("rental_id")
        .without_version()
        .columns(["film_id", "rented_at", "returned_at"])
        .searched([])
        .sort("rental_id", "rental_id")
        .sort("film_id", "film_id")
        .sort("rented_at", "rented_at")
        .sort("returned_at", "returned_at")
        .filter("rental_id", "rental_id", Filtered::Number)
        .filter("film_id", "film_id", Filtered::Number)
        .filter("rented_at", "rented_at", Filtered::Date)
        .filter("returned_at", "returned_at", Filtered::Date);
    SqlCrud::new(pool, table)
}

#[template("sales-rental.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Rental, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Rental>,
}

/// The page of the table, at `/sales/rental`.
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
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .filter(ColumnFilter::range("rental_id", "rental_id"))
            .filter(ColumnFilter::range("film_id", "film_id"))
            .filter(ColumnFilter::dates("rented_at", "rented_at"))
            .filter(ColumnFilter::dates("returned_at", "returned_at"))
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    rental_id: Column::new(fields!(Rental: rental_id))
                        .sortable("rental_id")
                        .hideable()
                        .movable(),
                    film_id: Column::new(fields!(Rental: film_id))
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    rented_at: Column::new(fields!(Rental: rented_at))
                        .sortable("rented_at")
                        .hideable()
                        .movable(),
                    returned_at: Column::new(fields!(Rental: returned_at))
                        .sortable("returned_at")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    film_id: bails::TextField::new(lens!(Rental => film_id)).required(),
                    rented_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => rented_at), |_: &Rental| crate::zone()).required(),
                    returned_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => returned_at), |_: &Rental| crate::zone()),
                }),
            })
            .describe(|record: &Rental| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}
