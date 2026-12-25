//! The page of the table "coupon".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::Filters;
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::sales::coupon::*;

#[template("sales-coupon.html")]
struct View;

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
            .permits(|write| shop_admin_shared::access::permits("sales.coupon", write))
            .views(shop_admin_shared::views::of("/sales/coupon", "sales.coupon"))
            .key_fields(["coupon_id"])
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("coupon.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("coupon.xlsx"))
            })
            .filter(ColumnFilter::range("percent", "percent"))
            .filter(ColumnFilter::text("access_token", "access_token"))
            .filter(ColumnFilter::text("kind", "kind"))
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
                    kind: Column::new(fields!(Coupon: kind))
                        .sortable("kind")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    coupon_id: bails::TextField::new(lens!(Coupon => coupon_id)).required().drawn_as_field(),
                    percent: bails::TextField::new(lens!(Coupon => percent)).required()
                        .validator(bails::form::Range::between(1_i16, 100_i16))
                        .drawn_as_field(),
                    access_token: bails::TextField::new(lens!(Coupon => access_token)).drawn_as_field(),
                    kind: bails::TextField::new(lens!(Coupon => kind))
                        .validator(bails::form::Length::max(10))
                        .validator(bails::form::OneOf::new(["gift", "sale"]))
                        .drawn_as_field(),
                }),
            })
            .describe(label),
        })
    }
}
