//! The table "payment": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "payment".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Payment {
    /// The column "payment_id".
    pub payment_id: Option<i32>,
    /// The column "rental_id".
    pub rental_id: Option<i64>,
    /// The column "amount".
    #[serde(with = "rust_decimal::serde::str_option")]
    pub amount: Option<rust_decimal::Decimal>,
    /// The column "paid_at".
    pub paid_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Identifiable for Payment {
    type Id = bails_sqlx::records::CompositeKey<(chrono::DateTime<chrono::Utc>, i32)>;

    fn id(&self) -> Option<Self::Id> {
        Some(bails_sqlx::records::CompositeKey((self.paid_at?, self.payment_id?)))
    }
}

impl FromRow<'_, PgRow> for Payment {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            payment_id: row.try_get("payment_id")?,
            rental_id: row.try_get("rental_id")?,
            amount: row.try_get("amount")?,
            paid_at: row.try_get("paid_at")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Payment {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.rental_id)
            .add(self.amount);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Payment>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("payment")
        .written_key(["paid_at", "payment_id"])
        .without_version()
        .columns(["rental_id", "amount"])
        .searched([])
        .sort("payment_id", "payment_id")
        .sort("rental_id", "rental_id")
        .sort("amount", "amount")
        .sort("paid_at", "paid_at")
        .filter("payment_id", "payment_id", Filtered::Number)
        .filter("rental_id", "rental_id", Filtered::Number)
        .filter("amount", "amount", Filtered::Number)
        .filter("paid_at", "paid_at", Filtered::Date);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("sales-payment.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Payment, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Payment>,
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

/// The page of the table, at `/sales/payment`.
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
            .permits(|write| crate::access::permits("sales.payment", write))
            .key_fields(["paid_at", "payment_id"])
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("payment_id", "payment_id"))
            .filter(ColumnFilter::range("rental_id", "rental_id"))
            .filter(ColumnFilter::range("amount", "amount"))
            .filter(ColumnFilter::dates("paid_at", "paid_at"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    payment_id: Column::new(fields!(Payment: payment_id))
                        .sortable("payment_id")
                        .hideable()
                        .movable(),
                    rental_id: Column::new(fields!(Payment: rental_id))
                        .shown(|record: &Payment| crate::shown::Shown::shown(&record.rental_id))
                        .sortable("rental_id")
                        .hideable()
                        .movable(),
                    amount: Column::new(fields!(Payment: amount))
                        .shown(|record: &Payment| crate::shown::Shown::shown(&record.amount))
                        .sortable("amount")
                        .hideable()
                        .movable(),
                    paid_at: Column::new(fields!(Payment: paid_at))
                        .shown(|record: &Payment| crate::shown::Shown::shown(&record.paid_at))
                        .sortable("paid_at")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    payment_id: bails::TextField::new(lens!(Payment => payment_id)).required().drawn_as_field(),
                    rental_id: bails::TextField::new(lens!(Payment => rental_id)).drawn_as_field(),
                    amount: bails::TextField::new(lens!(Payment => amount)).localized().required().drawn_as_field(),
                    paid_at: antilia_widgets::ZonedDatePicker::new(lens!(Payment => paid_at), |_: &Payment| crate::zone()).required(),
                }),
            })
            .describe(|record: &Payment| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}
