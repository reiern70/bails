//! The page of the table "rating_fee".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::public::rating_fee::*;

#[template("public-rating_fee.html")]
struct View;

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
            .permits(|write| shop_admin_shared::access::permits("public.rating_fee", write))
            .views(shop_admin_shared::views::of("/public/rating_fee", "public.rating_fee"))
            .key_fields(["rating"])
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("rating_fee.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("rating_fee.xlsx"))
            })
            .filter(ColumnFilter::values("rating", "rating", shop_admin_shared::public::MpaaRating::ALL.map(|value| (value.name(), value.name()))))
            .filter(ColumnFilter::range("fee", "fee"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    rating: Column::new(fields!(RatingFee: rating))
                        .sortable("rating")
                        .hideable()
                        .movable(),
                    fee: Column::new(fields!(RatingFee: fee))
                        .shown(|record: &RatingFee| shop_admin_shared::shown::Shown::shown(&record.fee))
                        .export(|record: &RatingFee| shop_admin_shared::shown::Exported::exported(&record.fee))
                        .sortable("fee")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    rating: antilia_widgets::Dropdown::new(lens!(RatingFee => rating), |_: &RatingFee| shop_admin_shared::public::MpaaRating::choices())
                        .renderer((shop_admin_shared::public::MpaaRating::choice_name, shop_admin_shared::public::MpaaRating::choice_name)).required(),
                    fee: bails::TextField::new(lens!(RatingFee => fee)).localized().required()
                        .validator(bails::form::Digits::new(4, 2))
                        .drawn_as_field(),
                }),
            })
            .describe(|record: &RatingFee| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}
