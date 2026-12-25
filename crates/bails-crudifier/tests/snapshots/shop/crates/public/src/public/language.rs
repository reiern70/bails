//! The page of the table "language".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::public::language::*;

#[template("public-language.html")]
struct View;

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Language, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Language>,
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

/// The page of the table, at `/public/language`.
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
            .permits(|write| shop_admin_shared::access::permits("public.language", write))
            .views(shop_admin_shared::views::of("/public/language", "public.language"))
            .row_action("public-film-language_id", antilia_widgets::font_awesome::LIST, |_, record: &Language, cx| {
                if let Some(key) = record.id() {
                    shop_admin_shared::pages::open("/public/film/language_id", &key, cx);
                }
            })
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("language.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("language.xlsx"))
            })
            .filter(ColumnFilter::range("language_id", "language_id"))
            .filter(ColumnFilter::text("name", "name"))
            .filter(ColumnFilter::dates("last_update", "last_update"))
            .collapsible_filters()
            .chart(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    language_id: Column::new(fields!(Language: language_id))
                        .sortable("language_id")
                        .hideable()
                        .movable(),
                    name: Column::new(fields!(Language: name))
                        .sortable("name")
                        .hideable()
                        .movable(),
                    last_update: Column::new(fields!(Language: last_update))
                        .shown(|record: &Language| shop_admin_shared::shown::Shown::shown(&record.last_update))
                        .export(|record: &Language| shop_admin_shared::shown::Exported::exported(&record.last_update))
                        .sortable("last_update")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    name: bails::TextField::new(lens!(Language => name)).required()
                        .validator(bails::form::Length::max(20))
                        .drawn_as_field(),
                    last_update: antilia_widgets::ZonedDatePicker::new(lens!(Language => last_update), |_: &Language| shop_admin_shared::zone()).required(),
                }),
            })
            .describe(label),
        })
    }
}

/// The columns the chart and the groups group the rows by, and the amounts they sum and average.
fn charting() -> antilia_widgets::crud::Charting {
    antilia_widgets::crud::Charting::new()
        .by_date("last_update", "last_update")
}
