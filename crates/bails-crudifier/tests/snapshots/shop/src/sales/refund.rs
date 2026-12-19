//! The table "refund": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "refund".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Refund {
    /// The column "refund_id".
    pub refund_id: Option<i32>,
    /// The column "payment_paid_at".
    pub payment_paid_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The column "payment_id".
    pub payment_id: Option<i32>,
}

impl Identifiable for Refund {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.refund_id
    }
}

impl FromRow<'_, PgRow> for Refund {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            refund_id: row.try_get("refund_id")?,
            payment_paid_at: row.try_get("payment_paid_at")?,
            payment_id: row.try_get("payment_id")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Refund {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.payment_paid_at)
            .add(self.payment_id);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Refund>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("refund")
        .key("refund_id")
        .without_version()
        .columns(["payment_paid_at", "payment_id"])
        .searched([])
        .sort("refund_id", "refund_id")
        .sort("payment_paid_at", "payment_paid_at")
        .sort("payment_id", "payment_id")
        .filter("refund_id", "refund_id", Filtered::Number)
        .filter("payment_paid_at", "payment_paid_at", Filtered::Date)
        .filter("payment_id", "payment_id", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("sales-refund.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Refund, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Refund>,
}

/// What the address of the page asks: the record it opens, if any, by its key as text.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Opened {
    /// The key of the record the page opens.
    pub open: Option<String>,
}

impl Opened {
    /// The page that opens the record whose key is `key`.
    pub fn of(key: &impl ToString) -> Self {
        Self {
            open: Some(key.to_string()),
        }
    }
}

/// The page of the table, at `/sales/refund`.
pub struct Page;

impl DataPage for Page {
    type Params = Opened;
    type State = State;
    type Data = Shown;

    async fn init(opened: Opened, cx: &PageContext<'_>) -> bails::Result<State> {
        let mut state = State::default();
        let key = opened.open.filter(|key| key.len() <= crate::MAX_KEY);
        if let Some(key) = key.and_then(|key| key.parse().ok()) {
            state.crud.open(&RECORDS, &key, cx).await?;
        }
        Ok(state)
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
            .permits(|write| crate::access::permits("sales.refund", write))
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("refund_id", "refund_id"))
            .filter(ColumnFilter::dates("payment_paid_at", "payment_paid_at"))
            .filter(ColumnFilter::range("payment_id", "payment_id"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    refund_id: Column::new(fields!(Refund: refund_id))
                        .sortable("refund_id")
                        .hideable()
                        .movable(),
                    payment_paid_at: Column::new(fields!(Refund: payment_paid_at))
                        .shown(|record: &Refund| crate::shown::Shown::shown(&record.payment_paid_at))
                        .sortable("payment_paid_at")
                        .hideable()
                        .movable(),
                    payment_id: Column::new(fields!(Refund: payment_id))
                        .sortable("payment_id")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    payment_paid_at: antilia_widgets::ZonedDatePicker::new(lens!(Refund => payment_paid_at), |_: &Refund| crate::zone()).required(),
                    payment_id: bails::TextField::new(lens!(Refund => payment_id)).required().drawn_as_field(),
                }),
            })
            .describe(|record: &Refund| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}
