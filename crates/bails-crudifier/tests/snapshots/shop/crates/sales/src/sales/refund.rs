//! The page of the table "refund".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::sales::refund::*;

#[template("sales-refund.html")]
struct View;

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
    /// The groups of the panel's chart, or of its rows, while it shows them.
    pub groups: bails::data::Groups,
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
        let key = opened.open.filter(|key| key.len() <= shop_admin_shared::MAX_KEY);
        if let Some(key) = key.and_then(|key| key.parse().ok()) {
            state.crud.open(&RECORDS, &key, cx).await?;
        }
        Ok(state)
    }

    async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown {
            rows: state.crud.rows(&RECORDS, PER_PAGE, cx).await?,
            groups: state.crud.groups(&RECORDS, cx).await?,
        })
    }

    async fn load_for_event(
        state: &State,
        target: &bails::ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {
        let rows = state.crud.rows_for_event(&RECORDS, PER_PAGE, "crud", target, cx).await?;
        Ok(rows.map(|rows| Shown {
            rows,
            groups: bails::data::Groups::default(),
        }))
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: shop_admin_shared::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .permits(|write| shop_admin_shared::access::permits("sales.refund", write))
            .views(shop_admin_shared::views::of("/sales/refund", "sales.refund"))
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("refund.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("refund.xlsx"))
            })
            .filter(ColumnFilter::range("refund_id", "refund_id"))
            .filter(ColumnFilter::dates("payment_paid_at", "payment_paid_at"))
            .filter(ColumnFilter::range("payment_id", "payment_id"))
            .collapsible_filters()
            .chart(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    refund_id: Column::new(fields!(Refund: refund_id))
                        .sortable("refund_id")
                        .hideable()
                        .movable(),
                    payment_paid_at: Column::new(fields!(Refund: payment_paid_at))
                        .shown(|record: &Refund| shop_admin_shared::shown::Shown::shown(&record.payment_paid_at))
                        .export(|record: &Refund| shop_admin_shared::shown::Exported::exported(&record.payment_paid_at))
                        .sortable("payment_paid_at")
                        .hideable()
                        .movable(),
                    payment_id: Column::new(fields!(Refund: payment_id))
                        .sortable("payment_id")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    payment_paid_at: antilia_widgets::ZonedDatePicker::new(lens!(Refund => payment_paid_at), |_: &Refund| shop_admin_shared::zone()).required(),
                    payment_id: bails::TextField::new(lens!(Refund => payment_id)).required().drawn_as_field(),
                }),
            })
            .describe(|record: &Refund| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}

/// The columns the chart and the groups group the rows by, and the amounts they sum and average.
fn charting() -> antilia_widgets::crud::Charting {
    antilia_widgets::crud::Charting::new()
        .by_date("payment_paid_at", "payment_paid_at")
}
