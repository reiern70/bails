//! The page of the view "film_list", which only lists it.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::Filters;
use bails::{Component, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::public::film_list::*;

#[template("public-film_list.html")]
struct View;

/// How many rows a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of rows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<FilmList, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The rows of the page of the list shown.
    pub rows: TableData<FilmList>,
}

/// The page of the view, at `/public/film_list`.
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
            .views(shop_admin_shared::views::of("/public/film_list", "public.film_list"))
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("film_list.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("film_list.xlsx"))
            })
            .filter(ColumnFilter::range("film_id", "film_id"))
            .filter(ColumnFilter::text("title", "title"))
            .filter(ColumnFilter::text("language", "language"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    film_id: Column::new(fields!(FilmList: film_id))
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    title: Column::new(fields!(FilmList: title))
                        .sortable("title")
                        .hideable()
                        .movable(),
                    language: Column::new(fields!(FilmList: language))
                        .sortable("language")
                        .hideable()
                        .movable(),
                }),
            }),
        })
    }
}
