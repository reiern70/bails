//! The table "language": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "language".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Language {
    /// The column "language_id".
    pub language_id: Option<i32>,
    /// The column "name".
    pub name: Option<String>,
    /// The column "last_update".
    pub last_update: Option<chrono::DateTime<chrono::Utc>>,
}

impl Identifiable for Language {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.language_id
    }
}

impl FromRow<'_, PgRow> for Language {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            language_id: row.try_get("language_id")?,
            name: row.try_get("name")?,
            last_update: row.try_get("last_update")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Language {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.name)
            .add(self.last_update);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Language>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("language")
        .key("language_id")
        .without_version()
        .columns(["name", "last_update"])
        .searched(["name"])
        .sort("language_id", "language_id")
        .sort("name", "name")
        .sort("last_update", "last_update")
        .filter("language_id", "language_id", Filtered::Number)
        .filter("name", "name", Filtered::Text)
        .filter("last_update", "last_update", Filtered::Date);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("public-language.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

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
            .permits(|write| crate::access::permits("public.language", write))
            .row_action("public-film-language_id", antilia_widgets::font_awesome::LIST, |_, record: &Language, cx| {
                if let Some(key) = record.id() {
                    let _ = cx.redirect::<crate::public::film::by_language_id::Page>(crate::public::film::by_language_id::Opened::of(&key));
                }
            })
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("language_id", "language_id"))
            .filter(ColumnFilter::text("name", "name"))
            .filter(ColumnFilter::dates("last_update", "last_update"))
            .collapsible_filters()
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
                        .shown(|record: &Language| crate::shown::Shown::shown(&record.last_update))
                        .sortable("last_update")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    name: bails::TextField::new(lens!(Language => name)).required().drawn_as_field(),
                    last_update: antilia_widgets::ZonedDatePicker::new(lens!(Language => last_update), |_: &Language| crate::zone()).required(),
                }),
            })
            .describe(label),
        })
    }
}

/// What names a record: its "name", as a reference to it shows it.
pub fn label(record: &Language) -> String {
    record.name.as_deref().unwrap_or_default().trim().to_owned()
}
