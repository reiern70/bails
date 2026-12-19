//! The table "coupon": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "coupon".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Coupon {
    /// The column "coupon_id".
    pub coupon_id: Option<uuid::Uuid>,
    /// The column "percent".
    pub percent: Option<i16>,
    /// The column "access_token".
    pub access_token: Option<String>,
}

impl Identifiable for Coupon {
    type Id = uuid::Uuid;

    fn id(&self) -> Option<Self::Id> {
        self.coupon_id
    }
}

impl FromRow<'_, PgRow> for Coupon {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            coupon_id: row.try_get("coupon_id")?,
            percent: row.try_get("percent")?,
            access_token: row.try_get("access_token")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Coupon {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.percent)
            .add(&self.access_token);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Coupon>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("coupon")
        .written_key(["coupon_id"])
        .without_version()
        .columns(["percent", "access_token"])
        .searched(["access_token"])
        .sort("coupon_id", "coupon_id")
        .sort("percent", "percent")
        .sort("access_token", "access_token")
        .filter("percent", "percent", Filtered::Number)
        .filter("access_token", "access_token", Filtered::Text);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("sales-coupon.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Coupon, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Coupon>,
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

/// The page of the table, at `/sales/coupon`.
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
            .permits(|write| crate::access::permits("sales.coupon", write))
            .key_fields(["coupon_id"])
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("percent", "percent"))
            .filter(ColumnFilter::text("access_token", "access_token"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    coupon_id: Column::new(fields!(Coupon: coupon_id))
                        .sortable("coupon_id")
                        .hideable()
                        .movable(),
                    percent: Column::new(fields!(Coupon: percent))
                        .sortable("percent")
                        .hideable()
                        .movable(),
                    access_token: Column::new(fields!(Coupon: access_token))
                        .sortable("access_token")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    coupon_id: bails::TextField::new(lens!(Coupon => coupon_id)).required().drawn_as_field(),
                    percent: bails::TextField::new(lens!(Coupon => percent)).required().drawn_as_field(),
                    access_token: bails::TextField::new(lens!(Coupon => access_token)).drawn_as_field(),
                }),
            })
            .describe(label),
        })
    }
}

/// What names a record: its "access_token", as a reference to it shows it.
pub fn label(record: &Coupon) -> String {
    record.access_token.as_deref().unwrap_or_default().trim().to_owned()
}
