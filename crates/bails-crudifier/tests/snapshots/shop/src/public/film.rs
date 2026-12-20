//! The table "film": its record, how it reads and writes it, and its page.

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "film": A film the shop rents.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Film {
    /// The column "film_id".
    pub film_id: Option<i32>,
    /// The column "title".
    pub title: Option<String>,
    /// The column "description".
    pub description: Option<String>,
    /// The column "release_year".
    pub release_year: Option<i32>,
    /// The column "language_id".
    pub language_id: Option<bails::data::Reference<i32>>,
    /// What a rental costs
    #[serde(with = "rust_decimal::serde::str_option")]
    pub rental_rate: Option<rust_decimal::Decimal>,
    /// The column "length".
    pub length: Option<i16>,
    /// The column "rating".
    pub rating: Option<crate::public::MpaaRating>,
    /// The column "title_length".
    pub title_length: Option<i32>,
}

impl Identifiable for Film {
    type Id = i32;

    fn id(&self) -> Option<Self::Id> {
        self.film_id
    }
}

impl FromRow<'_, PgRow> for Film {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            film_id: row.try_get("film_id")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            release_year: row.try_get("release_year")?,
            language_id: crate::reference(row.try_get("language_id")?, row.try_get("bails_label_4")?),
            rental_rate: row.try_get("rental_rate")?,
            length: row.try_get("length")?,
            rating: row.try_get("rating")?,
            title_length: row.try_get("title_length")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Film {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(&self.title)
            .add(&self.description)
            .add(self.release_year)
            .add(self.language_id.as_ref().map(|language_id| language_id.id))
            .add(self.rental_rate)
            .add(self.length)
            .add(self.rating);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Film>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("film")
        .key("film_id")
        .without_version()
        .columns(["title", "description", "release_year", "language_id", "rental_rate", "length", "rating"])
        .join(bails_sqlx::records::Join::new("language_id", "language", "name").key("language_id").read_as("bails_label_4"))
        .searched(["title", "description"])
        .sort("film_id", "film_id")
        .sort("title", "title")
        .sort("description", "description")
        .sort("release_year", "release_year")
        .sort("language_id", "bails_label_4")
        .sort("rental_rate", "rental_rate")
        .sort("length", "length")
        .sort("rating", "rating")
        .sort("title_length", "title_length")
        .filter("film_id", "film_id", Filtered::Number)
        .filter("title", "title", Filtered::Text)
        .filter("description", "description", Filtered::Text)
        .filter("release_year", "release_year", Filtered::Number)
        .filter("language_id", "language_id", Filtered::Reference)
        .filter("rental_rate", "rental_rate", Filtered::Number)
        .filter("length", "length", Filtered::Number)
        .filter("rating", "rating", Filtered::Values)
        .filter("title_length", "title_length", Filtered::Number);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("public-film.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Film, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Film>,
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

/// The page of the table, at `/public/film`.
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
            .permits(|write| crate::access::permits("public.film", write))
            .row_action("sales-rental-film_id", antilia_widgets::font_awesome::LIST, |_, record: &Film, cx| {
                if let Some(key) = record.id() {
                    let _ = cx.redirect::<crate::sales::rental::by_film_id::Page>(crate::sales::rental::by_film_id::Opened::of(&key));
                }
            })
            .link_to::<crate::public::language::Page, _, _, _>(
                "language_id",
                |record: &Film| record.language_id.as_ref(),
                crate::public::language::Opened::of,
            )
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("film_id", "film_id"))
            .filter(ColumnFilter::text("title", "title"))
            .facet(antilia_widgets::crud::Facet::values("description", "description"))
            .filter(ColumnFilter::range("release_year", "release_year"))
            .facet(antilia_widgets::crud::Facet::values("language_id", "language_id"))
            .filter(ColumnFilter::range("rental_rate", "rental_rate"))
            .filter(ColumnFilter::range("length", "length"))
            .facet(antilia_widgets::crud::Facet::values("rating", "rating"))
            .filter(ColumnFilter::range("title_length", "title_length"))
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    film_id: Column::new(fields!(Film: film_id))
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    title: Column::new(fields!(Film: title))
                        .sortable("title")
                        .hideable()
                        .movable(),
                    description: Column::new(fields!(Film: description))
                        .sortable("description")
                        .hideable()
                        .movable(),
                    release_year: Column::new(fields!(Film: release_year))
                        .sortable("release_year")
                        .hideable()
                        .movable(),
                    language_id: Column::new(fields!(Film: language_id))
                        .sortable("language_id")
                        .hideable()
                        .movable(),
                    rental_rate: Column::new(fields!(Film: rental_rate))
                        .shown(|record: &Film| crate::shown::Shown::shown(&record.rental_rate))
                        .sortable("rental_rate")
                        .hideable()
                        .movable(),
                    length: Column::new(fields!(Film: length))
                        .sortable("length")
                        .hideable()
                        .movable(),
                    rating: Column::new(fields!(Film: rating))
                        .sortable("rating")
                        .hideable()
                        .movable(),
                    title_length: Column::new(fields!(Film: title_length))
                        .sortable("title_length")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    title: bails::TextField::new(lens!(Film => title)).required().drawn_as_field(),
                    description: bails::TextField::new(lens!(Film => description)).drawn_as_field(),
                    release_year: bails::TextField::new(lens!(Film => release_year)).drawn_as_field(),
                    language_id: antilia_widgets::Autocomplete::new(
                        lens!(Film => language_id),
                        antilia_widgets::crud::Lookup::new(crate::public::language::RECORDS, crate::public::language::label),
                    ).required(),
                    rental_rate: bails::TextField::new(lens!(Film => rental_rate)).localized().required().drawn_as_field(),
                    length: bails::TextField::new(lens!(Film => length)).drawn_as_field(),
                    rating: antilia_widgets::Dropdown::new(lens!(Film => rating), |_: &Film| crate::public::MpaaRating::choices())
                        .renderer((crate::public::MpaaRating::choice_name, crate::public::MpaaRating::choice_name)),
                }),
            })
            .describe(label),
        })
    }
}

/// What names a record: its "title", as a reference to it shows it.
pub fn label(record: &Film) -> String {
    record.title.as_deref().unwrap_or_default().trim().to_owned()
}

/// The page of the rows of the table "film" whose column "language_id" refers to one row of "language": a detail of it,
/// at `/public/film/language_id?of=<key>`.
pub mod by_language_id {
    use bails::Label;
    use bails::data::{DataProvider, Master, Reference};

    use super::*;

    /// Names the records of the rows of one row of "language".
    pub struct Scoped;

    /// The records of the table that refer to the row the request's master is.
    pub type Records = SqlCrud<bails_sqlx::Postgres, Film, Scoped>;

    /// The [`Records`] of the table in the database of `pool`, kept to the row of the request's master.
    pub fn records(pool: PgPool) -> Records {
        super::records(pool).named::<Scoped>().scope("language_id", Master::key::<i32>)
    }

    /// The records of the request, which the application puts into its extensions.
    pub const RECORDS: InRequest<Records> = InRequest::new();

    #[template("public-film-language_id.html")]
    struct View;

    /// What the page keeps between requests: the panel's state, and the row whose rows it lists.
    #[derive(Default, serde::Serialize, serde::Deserialize)]
    pub struct State {
        /// The panel's state.
        pub crud: CrudState<Film, Filters>,
        /// The row of "language" whose rows the page lists, once its records gave it.
        pub master: Option<Reference<i32>>,
    }

    /// What the page loads for each request.
    pub struct Shown {
        /// The records of the page of the list shown.
        pub rows: TableData<Film>,
    }

    /// What the address of the page asks: the row whose rows it lists, by its key as text.
    #[derive(Default, serde::Serialize, serde::Deserialize)]
    pub struct Opened {
        /// The key of the row.
        pub of: Option<String>,
    }

    impl Opened {
        /// The page of the rows of the row whose key is `key`.
        pub fn of(key: &impl ToString) -> Self {
            Self {
                of: Some(key.to_string()),
            }
        }
    }

    /// The id of the row whose rows the page of `page` lists.
    fn master(page: &Loaded<State, Shown>) -> Option<i32> {
        page.master.as_ref().map(|master| master.id)
    }

    /// The page of the rows of a row of "language".
    pub struct Page;

    impl DataPage for Page {
        type Params = Opened;
        type State = State;
        type Data = Shown;

        async fn init(opened: Opened, cx: &PageContext<'_>) -> bails::Result<State> {
            let mut state = State::default();
            let key = opened.of.filter(|key| key.len() <= crate::MAX_KEY);
            if let Some(key) = key.and_then(|key| key.parse::<i32>().ok())
                && let Some(row) = crate::public::language::RECORDS.row(&key, cx).await?
            {
                state.master = Some(Reference::new(key, crate::public::language::label(&row)));
            }
            Ok(state)
        }

        async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
            let key = state.master.as_ref().map(|master| master.id);
            Ok(Shown {
                rows: state
                    .crud
                    .detail_rows(&RECORDS, PER_PAGE, &crate::public::language::RECORDS, key.as_ref(), cx)
                    .await?,
            })
        }

        fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
            Box::new(View {
                layout: crate::layout::layout(),
                master: Label::new(|page: &Loaded<State, Shown>| {
                    page.master.as_ref().map(|master| master.label.clone()).unwrap_or_default()
                }),
                crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                    &page.data().rows
                })
                .rows_per_page(PER_PAGE)
                .permits(|write| crate::access::permits("public.film", write))
                .detail_of(crate::public::language::RECORDS, master)
                .on_new(|page: &Loaded<State, Shown>, record: &mut Film| {
                    record.language_id.clone_from(&page.master);
                })
                .row_action("sales-rental-film_id", antilia_widgets::font_awesome::LIST, |_, record: &Film, cx| {
                    if let Some(key) = record.id() {
                        let _ = cx.redirect::<crate::sales::rental::by_film_id::Page>(crate::sales::rental::by_film_id::Opened::of(&key));
                    }
                })
                .link_to::<crate::public::language::Page, _, _, _>(
                    "language_id",
                    |record: &Film| record.language_id.as_ref(),
                    crate::public::language::Opened::of,
                )
                .json_rows(|rows| rows)
                .filter(ColumnFilter::range("film_id", "film_id"))
                .filter(ColumnFilter::text("title", "title"))
                .filter(ColumnFilter::text("description", "description"))
                .filter(ColumnFilter::range("release_year", "release_year"))
                .filter(ColumnFilter::range("rental_rate", "rental_rate"))
                .filter(ColumnFilter::range("length", "length"))
                .filter(ColumnFilter::values("rating", "rating", crate::public::MpaaRating::ALL.map(|value| (value.name(), value.name()))))
                .filter(ColumnFilter::range("title_length", "title_length"))
                .collapsible_filters()
                .with_children(view::Crud {
                    columns: Columns::new(view::crud::Columns {
                        film_id: Column::new(fields!(Film: film_id))
                            .sortable("film_id")
                            .hideable()
                            .movable(),
                        title: Column::new(fields!(Film: title))
                            .sortable("title")
                            .hideable()
                            .movable(),
                        description: Column::new(fields!(Film: description))
                            .sortable("description")
                            .hideable()
                            .movable(),
                        release_year: Column::new(fields!(Film: release_year))
                            .sortable("release_year")
                            .hideable()
                            .movable(),
                        language_id: Column::new(fields!(Film: language_id))
                            .sortable("language_id")
                            .hideable()
                            .movable(),
                        rental_rate: Column::new(fields!(Film: rental_rate))
                            .shown(|record: &Film| crate::shown::Shown::shown(&record.rental_rate))
                            .sortable("rental_rate")
                            .hideable()
                            .movable(),
                        length: Column::new(fields!(Film: length))
                            .sortable("length")
                            .hideable()
                            .movable(),
                        rating: Column::new(fields!(Film: rating))
                            .sortable("rating")
                            .hideable()
                            .movable(),
                        title_length: Column::new(fields!(Film: title_length))
                            .sortable("title_length")
                            .hideable()
                            .movable(),
                    }),
                    form: Container::new(view::crud::Form {
                        title: bails::TextField::new(lens!(Film => title)).required().drawn_as_field(),
                        description: bails::TextField::new(lens!(Film => description)).drawn_as_field(),
                        release_year: bails::TextField::new(lens!(Film => release_year)).drawn_as_field(),
                        rental_rate: bails::TextField::new(lens!(Film => rental_rate)).localized().required().drawn_as_field(),
                        length: bails::TextField::new(lens!(Film => length)).drawn_as_field(),
                        rating: antilia_widgets::Dropdown::new(lens!(Film => rating), |_: &Film| crate::public::MpaaRating::choices())
                            .renderer((crate::public::MpaaRating::choice_name, crate::public::MpaaRating::choice_name)),
                    }),
                })
                .describe(label),
            })
        }
    }
}
