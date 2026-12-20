//! The table "film_actor": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "film_actor".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FilmActor {
    /// The column "actor_id".
    pub actor_id: Option<i32>,
    /// The column "film_id".
    pub film_id: Option<i32>,
}

impl Identifiable for FilmActor {
    type Id = bails_sqlx::records::CompositeKey<(i32, i32)>;

    fn id(&self) -> Option<Self::Id> {
        Some(bails_sqlx::records::CompositeKey((self.actor_id?, self.film_id?)))
    }
}

impl FromRow<'_, PgRow> for FilmActor {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            actor_id: row.try_get("actor_id")?,
            film_id: row.try_get("film_id")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for FilmActor {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        let _ = values;
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, FilmActor>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("film_actor")
        .written_key(["actor_id", "film_id"])
        .without_version()
        .columns([])
        .searched([])
        .sort("actor_id", "actor_id")
        .sort("film_id", "film_id")
        .filter("actor_id", "actor_id", Filtered::Number)
        .filter("film_id", "film_id", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("public-film_actor.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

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
        let key = opened.open.filter(|key| key.len() <= crate::MAX_KEY);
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

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: crate::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .permits(|write| crate::access::permits("public.film_actor", write))
            .key_fields(["actor_id", "film_id"])
            .json_rows(|rows| rows)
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
