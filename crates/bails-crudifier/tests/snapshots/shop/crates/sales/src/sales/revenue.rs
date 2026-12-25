//! The page of the view "revenue", which only lists it.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::Filters;
use bails::{Component, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::sales::revenue::*;

#[template("sales-revenue.html")]
struct View;

/// How many rows a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of rows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Revenue, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The rows of the page of the list shown.
    pub rows: TableData<Revenue>,
    /// The groups of the panel's chart, or of its rows, while it shows them.
    pub groups: bails::data::Groups,
}

/// The page of the view, at `/sales/revenue`.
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
            .views(shop_admin_shared::views::of("/sales/revenue", "sales.revenue"))
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("revenue.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("revenue.xlsx"))
            })
            .filter(ColumnFilter::dates("month", "month"))
            .filter(ColumnFilter::range("total", "total"))
            .collapsible_filters()
            .chart(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    month: Column::new(fields!(Revenue: month))
                        .shown(|record: &Revenue| shop_admin_shared::shown::Shown::shown(&record.month))
                        .export(|record: &Revenue| shop_admin_shared::shown::Exported::exported(&record.month))
                        .sortable("month")
                        .hideable()
                        .movable(),
                    total: Column::new(fields!(Revenue: total))
                        .shown(|record: &Revenue| shop_admin_shared::shown::Shown::shown(&record.total))
                        .export(|record: &Revenue| shop_admin_shared::shown::Exported::exported(&record.total))
                        .sortable("total")
                        .hideable()
                        .movable(),
                }),
            }),
        })
    }
}

/// The columns the chart and the groups group the rows by, and the amounts they sum and average.
fn charting() -> antilia_widgets::crud::Charting {
    antilia_widgets::crud::Charting::new()
        .by_date("month", "month")
        .number("total", "total")
}
