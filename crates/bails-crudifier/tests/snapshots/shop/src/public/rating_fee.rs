//! The table "rating_fee": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "rating_fee".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RatingFee {
    /// The column "rating".
    pub rating: Option<crate::public::MpaaRating>,
    /// The column "fee".
    #[serde(with = "rust_decimal::serde::str_option")]
    pub fee: Option<rust_decimal::Decimal>,
}

impl Identifiable for RatingFee {
    type Id = bails_sqlx::records::SingleKey<crate::public::MpaaRating>;

    fn id(&self) -> Option<Self::Id> {
        self.rating.map(bails_sqlx::records::SingleKey)
    }
}

impl FromRow<'_, PgRow> for RatingFee {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            rating: row.try_get("rating")?,
            fee: row.try_get("fee")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for RatingFee {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.fee);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, RatingFee>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("rating_fee")
        .written_key(["rating"])
        .without_version()
        .columns(["fee"])
        .searched([])
        .sort("rating", "rating")
        .sort("fee", "fee")
        .filter("rating", "rating", Filtered::Values)
        .filter("fee", "fee", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("public-rating_fee.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<RatingFee, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<RatingFee>,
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

/// The page of the table, at `/public/rating_fee`.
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
            .permits(|write| crate::access::permits("public.rating_fee", write))
            .key_fields(["rating"])
            .json_rows(|rows| rows)
            .filter(ColumnFilter::values("rating", "rating", crate::public::MpaaRating::ALL.map(|value| (value.name(), value.name()))))
            .filter(ColumnFilter::range("fee", "fee"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    rating: Column::new(fields!(RatingFee: rating))
                        .sortable("rating")
                        .hideable()
                        .movable(),
                    fee: Column::new(fields!(RatingFee: fee))
                        .shown(|record: &RatingFee| crate::shown::Shown::shown(&record.fee))
                        .sortable("fee")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    rating: antilia_widgets::Dropdown::new(lens!(RatingFee => rating), |_: &RatingFee| crate::public::MpaaRating::choices())
                        .renderer((crate::public::MpaaRating::choice_name, crate::public::MpaaRating::choice_name)).required(),
                    fee: bails::TextField::new(lens!(RatingFee => fee)).localized().required().drawn_as_field(),
                }),
            })
            .describe(|record: &RatingFee| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}
