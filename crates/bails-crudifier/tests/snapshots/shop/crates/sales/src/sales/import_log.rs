//! The page of the table "import_log", which only lists it.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::Filters;
use bails::{Component, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::sales::import_log::*;

#[template("sales-import_log.html")]
struct View;

/// How many rows a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of rows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<ImportLog, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The rows of the page of the list shown.
    pub rows: TableData<ImportLog>,
}

/// The page of the table, at `/sales/import_log`.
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

    async fn load_for_event(
        state: &State,
        target: &bails::ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {
        let rows = state.crud.rows_for_event(&RECORDS, PER_PAGE, "crud", target, cx).await?;
        Ok(rows.map(|rows| Shown { rows }))
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: shop_admin_shared::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .views(shop_admin_shared::views::of("/sales/import_log", "sales.import_log"))
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("import_log.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("import_log.xlsx"))
            })
            .filter(ColumnFilter::text("line", "line"))
            .filter(ColumnFilter::dates("read_at", "read_at"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    line: Column::new(fields!(ImportLog: line))
                        .sortable("line")
                        .hideable()
                        .movable(),
                    read_at: Column::new(fields!(ImportLog: read_at))
                        .shown(|record: &ImportLog| shop_admin_shared::shown::Shown::shown(&record.read_at))
                        .export(|record: &ImportLog| shop_admin_shared::shown::Exported::exported(&record.read_at))
                        .sortable("read_at")
                        .hideable()
                        .movable(),
                }),
            }),
        })
    }
}
