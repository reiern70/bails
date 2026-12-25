//! The page of the table "payment".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::sales::payment::*;

#[template("sales-payment.html")]
struct View;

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
        let key = opened.open.filter(|key| key.len() <= shop_admin_shared::MAX_KEY);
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

    async fn load_for_event(
        state: &State,
        target: &bails::ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {
        let rows = state.crud.rows_for_event(&RECORDS, PER_PAGE, "crud", target, cx).await?;
        Ok(rows.map(|rows| Shown {
            rows,
        }))
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: shop_admin_shared::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .permits(|write| shop_admin_shared::access::permits("sales.payment", write))
            .views(shop_admin_shared::views::of("/sales/payment", "sales.payment"))
            .key_fields(["paid_at", "payment_id"])
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("payment.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("payment.xlsx"))
            })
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
                        .shown(|record: &Payment| shop_admin_shared::shown::Shown::shown(&record.rental_id))
                        .sortable("rental_id")
                        .hideable()
                        .movable(),
                    amount: Column::new(fields!(Payment: amount))
                        .shown(|record: &Payment| shop_admin_shared::shown::Shown::shown(&record.amount))
                        .export(|record: &Payment| shop_admin_shared::shown::Exported::exported(&record.amount))
                        .sortable("amount")
                        .hideable()
                        .movable(),
                    paid_at: Column::new(fields!(Payment: paid_at))
                        .shown(|record: &Payment| shop_admin_shared::shown::Shown::shown(&record.paid_at))
                        .export(|record: &Payment| shop_admin_shared::shown::Exported::exported(&record.paid_at))
                        .sortable("paid_at")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    payment_id: bails::TextField::new(lens!(Payment => payment_id)).required().drawn_as_field(),
                    rental_id: bails::TextField::new(lens!(Payment => rental_id)).drawn_as_field(),
                    amount: bails::TextField::new(lens!(Payment => amount)).localized().required()
                        .validator(bails::form::Digits::new(5, 2))
                        .drawn_as_field(),
                    paid_at: antilia_widgets::ZonedDatePicker::new(lens!(Payment => paid_at), |_: &Payment| shop_admin_shared::zone()).required(),
                }),
            })
            .describe(|record: &Payment| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}
