//! The page of the table "film_actor".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::public::film_actor::*;

#[template("public-film_actor.html")]
struct View;

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<FilmActor, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<FilmActor>,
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

/// The page of the table, at `/public/film_actor`.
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
            .permits(|write| shop_admin_shared::access::permits("public.film_actor", write))
            .views(shop_admin_shared::views::of("/public/film_actor", "public.film_actor"))
            .key_fields(["actor_id", "film_id"])
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("film_actor.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("film_actor.xlsx"))
            })
            .filter(ColumnFilter::range("actor_id", "actor_id"))
            .filter(ColumnFilter::range("film_id", "film_id"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    actor_id: Column::new(fields!(FilmActor: actor_id))
                        .sortable("actor_id")
                        .hideable()
                        .movable(),
                    film_id: Column::new(fields!(FilmActor: film_id))
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    actor_id: bails::TextField::new(lens!(FilmActor => actor_id)).required().drawn_as_field(),
                    film_id: bails::TextField::new(lens!(FilmActor => film_id)).required().drawn_as_field(),
                }),
            })
            .describe(|record: &FilmActor| record.id().map(|id| id.to_string()).unwrap_or_default()),
        })
    }
}
