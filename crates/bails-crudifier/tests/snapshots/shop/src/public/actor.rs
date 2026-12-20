//! The table "actor": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "actor".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Actor {
    /// The column "actor_id".
    pub actor_id: Option<i32>,
    /// The column "first_name".
    pub first_name: Option<String>,
    /// The column "last_name".
    pub last_name: Option<String>,
    /// The column "email".
    pub email: Option<String>,
}

impl Identifiable for Actor {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.actor_id
    }
}

impl FromRow<'_, PgRow> for Actor {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            actor_id: row.try_get("actor_id")?,
            first_name: row.try_get("first_name")?,
            last_name: row.try_get("last_name")?,
            email: row.try_get_unchecked("email")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Actor {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.first_name)
            .add(&self.last_name)
            .add(&self.email);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Actor>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("actor")
        .key("actor_id")
        .without_version()
        .columns(["first_name", "last_name", "email"])
        .searched(["first_name", "last_name", "email"])
        .sort("actor_id", "actor_id")
        .sort("first_name", "first_name")
        .sort("last_name", "last_name")
        .sort("email", "email")
        .filter("actor_id", "actor_id", Filtered::Number)
        .filter("first_name", "first_name", Filtered::Text)
        .filter("last_name", "last_name", Filtered::Text)
        .filter("email", "email", Filtered::Text);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("public-actor.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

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
            .permits(|write| crate::access::permits("public.actor", write))
            .json_rows(|rows| rows)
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

/// What names a record: its "first_name", as a reference to it shows it.
pub fn label(record: &Actor) -> String {
    record.first_name.as_deref().unwrap_or_default().trim().to_owned()
}
