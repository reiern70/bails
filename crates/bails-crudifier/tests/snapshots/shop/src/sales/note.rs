//! The table "Note": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "Note".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    /// The column "id".
    pub id: Option<i32>,
    /// The column "Text".
    pub text: Option<String>,
    /// The column "order".
    pub order: Option<i32>,
    /// The column "reference".
    pub reference: Option<uuid::Uuid>,
    /// The column "data".
    #[serde(with = "crate::json_text")]
    pub data: Option<serde_json::Value>,
}

impl Identifiable for Note {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.id
    }
}

impl FromRow<'_, PgRow> for Note {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            text: row.try_get("Text")?,
            order: row.try_get("order")?,
            reference: row.try_get("reference")?,
            data: row.try_get("data")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Note {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.text)
            .add(self.order)
            .add(self.reference)
            .add(&self.data);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Note>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("\"Note\"")
        .key("id")
        .without_version()
        .columns(["\"Text\"", "\"order\"", "reference", "data"])
        .searched(["\"Text\""])
        .sort("id", "id")
        .sort("text", "\"Text\"")
        .sort("order", "\"order\"")
        .sort("reference", "reference")
        .filter("id", "id", Filtered::Number)
        .filter("text", "\"Text\"", Filtered::Text)
        .filter("order", "\"order\"", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("sales-note.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Note, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Note>,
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

/// The page of the table, at `/sales/note`.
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
            .permits(|write| crate::access::permits("sales.Note", write))
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("id", "id"))
            .filter(ColumnFilter::text("text", "text"))
            .filter(ColumnFilter::range("order", "order"))
            .collapsible_filters()
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    id: Column::new(fields!(Note: id))
                        .sortable("id")
                        .hideable()
                        .movable(),
                    text: Column::new(fields!(Note: text))
                        .sortable("text")
                        .hideable()
                        .movable(),
                    order: Column::new(fields!(Note: order))
                        .sortable("order")
                        .hideable()
                        .movable(),
                    reference: Column::new(fields!(Note: reference))
                        .sortable("reference")
                        .hideable()
                        .movable(),
                    data: Column::new(fields!(Note: data))
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    text: bails::TextField::new(lens!(Note => text)).required().drawn_as_field(),
                    order: bails::TextField::new(lens!(Note => order)).drawn_as_field(),
                    reference: bails::TextField::new(lens!(Note => reference)).drawn_as_field(),
                    data: bails::TextArea::new(lens!(Note => data)).drawn_as_field(),
                }),
            })
            .describe(label),
        })
    }
}

/// What names a record: its "Text", as a reference to it shows it.
pub fn label(record: &Note) -> String {
    record.text.as_deref().unwrap_or_default().trim().to_owned()
}
