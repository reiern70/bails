//! The page of the table "actor".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::Filters;
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::public::actor::*;

#[template("public-actor.html")]
struct View;

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Actor, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Actor>,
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

/// The page of the table, at `/public/actor`.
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
            .permits(|write| shop_admin_shared::access::permits("public.actor", write))
            .views(shop_admin_shared::views::of("/public/actor", "public.actor"))
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("actor.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("actor.xlsx"))
            })
            .filter(ColumnFilter::range("actor_id", "actor_id"))
            .filter(ColumnFilter::text("first_name", "first_name"))
            .filter(ColumnFilter::text("last_name", "last_name"))
            .filter(ColumnFilter::text("email", "email"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    actor_id: Column::new(fields!(Actor: actor_id))
                        .sortable("actor_id")
                        .hideable()
                        .movable(),
                    first_name: Column::new(fields!(Actor: first_name))
                        .sortable("first_name")
                        .hideable()
                        .movable(),
                    last_name: Column::new(fields!(Actor: last_name))
                        .sortable("last_name")
                        .hideable()
                        .movable(),
                    email: Column::new(fields!(Actor: email))
                        .sortable("email")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    first_name: bails::TextField::new(lens!(Actor => first_name)).required().drawn_as_field(),
                    last_name: bails::TextField::new(lens!(Actor => last_name)).required().drawn_as_field(),
                    email: bails::TextField::new(lens!(Actor => email)).drawn_as_field(),
                }),
            })
            .describe(label),
        })
    }
}
