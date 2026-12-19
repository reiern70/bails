//! The table "rental": its record, how it reads and writes it, and its page.

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, ComponentExt, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{Filtered, SqlCrud, Table, TableRecord, Values};
use sqlx::postgres::{PgPool, PgRow};
use sqlx::{FromRow, Row};

/// A row of the table "rental".
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rental {
    /// The column "rental_id".
    pub rental_id: Option<i64>,
    /// The column "film_id".
    pub film_id: Option<bails::data::Reference<i32>>,
    /// The column "rented_at".
    pub rented_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The column "returned_at".
    pub returned_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Identifiable for Rental {
    type Id = i64;

    fn id(&self) -> Option<Self::Id> {
        self.rental_id
    }
}

impl FromRow<'_, PgRow> for Rental {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            rental_id: row.try_get("rental_id")?,
            film_id: crate::reference(row.try_get("film_id")?, row.try_get("bails_label_1")?),
            rented_at: row.try_get("rented_at")?,
            returned_at: row.try_get("returned_at")?,
        })
    }
}

impl TableRecord<sqlx::Postgres> for Rental {
    fn bind<'q>(&'q self, values: &mut Values<'q, sqlx::Postgres>) {
        values
            .add(self.film_id.as_ref().map(|film_id| film_id.id))
            .add(self.rented_at)
            .add(self.returned_at);
    }
}

/// The records of the table: read, searched, filtered, sorted and written by key, at the version they were read at.
pub type Records = SqlCrud<bails_sqlx::Postgres, Rental>;

/// The [`Records`] of the table in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    let table = Table::new("rental")
        .key("rental_id")
        .without_version()
        .columns(["film_id", "rented_at", "returned_at"])
        .join(bails_sqlx::records::Join::new("film_id", "film", "title").key("film_id").read_as("bails_label_1"))
        .searched([])
        .sort("rental_id", "rental_id")
        .sort("film_id", "bails_label_1")
        .sort("rented_at", "rented_at")
        .sort("returned_at", "returned_at")
        .filter("rental_id", "rental_id", Filtered::Number)
        .filter("film_id", "film_id", Filtered::Reference)
        .filter("rented_at", "rented_at", Filtered::Date)
        .filter("returned_at", "returned_at", Filtered::Date);
    SqlCrud::new(pool, table).audited(crate::audit::LOG, crate::access::who)
}

#[template("sales-rental.html")]
struct View;

/// The records of the request, which the application puts into its extensions.
pub const RECORDS: InRequest<Records> = InRequest::new();

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Rental, Filters>,
    /// The state of the panel that picks the rows "film_id" is narrowed to.
    pub picker0: CrudState<crate::public::film::Film, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Rental>,
    /// The rows to narrow "film_id" to, while the user picks them.
    pub picker0: TableData<crate::public::film::Film>,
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

/// The page of the table, at `/sales/rental`.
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
            picker0: if state.picker0.is_picking() && crate::access::reads("/public/film") {
                state.picker0.rows(&crate::public::film::RECORDS, PER_PAGE, cx).await?
            } else {
                TableData::default()
            },
        })
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: crate::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .permits(|write| crate::access::permits("sales.rental", write))
            .link_to::<crate::public::film::Page, _, _, _>(
                "film_id",
                |record: &Rental| record.film_id.as_ref(),
                crate::public::film::Opened::of,
            )
            .json_rows(|rows| rows)
            .filter(ColumnFilter::range("rental_id", "rental_id"))
            .facet(crate::access::picked(
                antilia_widgets::crud::Facet::values("film_id", "film_id"),
                "film_id",
                "/public/film",
            ))
            .filter(ColumnFilter::dates("rented_at", "rented_at"))
            .filter(ColumnFilter::dates("returned_at", "returned_at"))
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    rental_id: Column::new(fields!(Rental: rental_id))
                        .shown(|record: &Rental| crate::shown::Shown::shown(&record.rental_id))
                        .sortable("rental_id")
                        .hideable()
                        .movable(),
                    film_id: Column::new(fields!(Rental: film_id))
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    rented_at: Column::new(fields!(Rental: rented_at))
                        .shown(|record: &Rental| crate::shown::Shown::shown(&record.rented_at))
                        .sortable("rented_at")
                        .hideable()
                        .movable(),
                    returned_at: Column::new(fields!(Rental: returned_at))
                        .shown(|record: &Rental| crate::shown::Shown::shown(&record.returned_at))
                        .sortable("returned_at")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    film_id: antilia_widgets::Autocomplete::new(
                        lens!(Rental => film_id),
                        antilia_widgets::crud::Lookup::new(crate::public::film::RECORDS, crate::public::film::label),
                    ).required(),
                    rented_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => rented_at), |_: &Rental| crate::zone()).required(),
                    returned_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => returned_at), |_: &Rental| crate::zone()),
                }),
            })
            .describe(|record: &Rental| record.id().map(|id| id.to_string()).unwrap_or_default()),
            picker0: Crud::new(
                antilia_widgets::crud::ReadOnly(crate::public::film::RECORDS),
                InState(lens!(State => picker0)),
                |page: &Loaded<State, Shown>| &page.data().picker0,
            )
            .rows_per_page(PER_PAGE)
            .json_rows(|rows| rows)
            .picks("film_id", crate::public::film::label)
            .filter(ColumnFilter::range("film_id", "picker0-film_id"))
            .filter(ColumnFilter::text("title", "picker0-title"))
            .facet(antilia_widgets::crud::Facet::values("description", "picker0-description"))
            .filter(ColumnFilter::range("release_year", "picker0-release_year"))
            .facet(antilia_widgets::crud::Facet::values("language_id", "picker0-language_id"))
            .filter(ColumnFilter::range("rental_rate", "picker0-rental_rate"))
            .filter(ColumnFilter::range("length", "picker0-length"))
            .facet(antilia_widgets::crud::Facet::values("rating", "picker0-rating"))
            .filter(ColumnFilter::range("title_length", "picker0-title_length"))
            .with_children(view::Picker0 {
                columns: Columns::new(view::picker0::Columns {
                    film_id: Column::new(fields!(crate::public::film::Film: film_id))
                        .header("picker0-film_id")
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    title: Column::new(fields!(crate::public::film::Film: title))
                        .header("picker0-title")
                        .sortable("title")
                        .hideable()
                        .movable(),
                    description: Column::new(fields!(crate::public::film::Film: description))
                        .header("picker0-description")
                        .sortable("description")
                        .hideable()
                        .movable(),
                    release_year: Column::new(fields!(crate::public::film::Film: release_year))
                        .header("picker0-release_year")
                        .sortable("release_year")
                        .hideable()
                        .movable(),
                    language_id: Column::new(fields!(crate::public::film::Film: language_id))
                        .header("picker0-language_id")
                        .sortable("language_id")
                        .hideable()
                        .movable(),
                    rental_rate: Column::new(fields!(crate::public::film::Film: rental_rate))
                        .header("picker0-rental_rate")
                        .shown(|record: &crate::public::film::Film| crate::shown::Shown::shown(&record.rental_rate))
                        .sortable("rental_rate")
                        .hideable()
                        .movable(),
                    length: Column::new(fields!(crate::public::film::Film: length))
                        .header("picker0-length")
                        .sortable("length")
                        .hideable()
                        .movable(),
                    rating: Column::new(fields!(crate::public::film::Film: rating))
                        .header("picker0-rating")
                        .sortable("rating")
                        .hideable()
                        .movable(),
                    title_length: Column::new(fields!(crate::public::film::Film: title_length))
                        .header("picker0-title_length")
                        .sortable("title_length")
                        .hideable()
                        .movable(),
                }),
            })
            .visible_when(|_: &Loaded<State, Shown>| crate::access::reads("/public/film")),
        })
    }
}

/// The page of the rows of the table "rental" whose column "film_id" refers to one row of "film": a detail of it,
/// at `/sales/rental/film_id?of=<key>`.
pub mod by_film_id {
    use bails::Label;
    use bails::data::{DataProvider, Master, Reference};

    use super::*;

    /// Names the records of the rows of one row of "film".
    pub struct Scoped;

    /// The records of the table that refer to the row the request's master is.
    pub type Records = SqlCrud<bails_sqlx::Postgres, Rental, Scoped>;

    /// The [`Records`] of the table in the database of `pool`, kept to the row of the request's master.
    pub fn records(pool: PgPool) -> Records {
        super::records(pool).named::<Scoped>().scope("film_id", Master::key::<i32>)
    }

    /// The records of the request, which the application puts into its extensions.
    pub const RECORDS: InRequest<Records> = InRequest::new();

    #[template("sales-rental-film_id.html")]
    struct View;

    /// What the page keeps between requests: the panel's state, and the row whose rows it lists.
    #[derive(Default, serde::Serialize, serde::Deserialize)]
    pub struct State {
        /// The panel's state.
        pub crud: CrudState<Rental, Filters>,
        /// The row of "film" whose rows the page lists, once its records gave it.
        pub master: Option<Reference<i32>>,
    }

    /// What the page loads for each request.
    pub struct Shown {
        /// The records of the page of the list shown.
        pub rows: TableData<Rental>,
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

    /// The page of the rows of a row of "film".
    pub struct Page;

    impl DataPage for Page {
        type Params = Opened;
        type State = State;
        type Data = Shown;

        async fn init(opened: Opened, cx: &PageContext<'_>) -> bails::Result<State> {
            let mut state = State::default();
            let key = opened.of.filter(|key| key.len() <= crate::MAX_KEY);
            if let Some(key) = key.and_then(|key| key.parse::<i32>().ok())
                && let Some(row) = crate::public::film::RECORDS.row(&key, cx).await?
            {
                state.master = Some(Reference::new(key, crate::public::film::label(&row)));
            }
            Ok(state)
        }

        async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
            let key = state.master.as_ref().map(|master| master.id);
            Ok(Shown {
                rows: state
                    .crud
                    .detail_rows(&RECORDS, PER_PAGE, &crate::public::film::RECORDS, key.as_ref(), cx)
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
                .permits(|write| crate::access::permits("sales.rental", write))
                .detail_of(crate::public::film::RECORDS, master)
                .on_new(|page: &Loaded<State, Shown>, record: &mut Rental| {
                    record.film_id.clone_from(&page.master);
                })
                .link_to::<crate::public::film::Page, _, _, _>(
                    "film_id",
                    |record: &Rental| record.film_id.as_ref(),
                    crate::public::film::Opened::of,
                )
                .json_rows(|rows| rows)
                .filter(ColumnFilter::range("rental_id", "rental_id"))
                .filter(ColumnFilter::dates("rented_at", "rented_at"))
                .filter(ColumnFilter::dates("returned_at", "returned_at"))
                .collapsible_filters()
                .with_children(view::Crud {
                    columns: Columns::new(view::crud::Columns {
                        rental_id: Column::new(fields!(Rental: rental_id))
                            .shown(|record: &Rental| crate::shown::Shown::shown(&record.rental_id))
                            .sortable("rental_id")
                            .hideable()
                            .movable(),
                        film_id: Column::new(fields!(Rental: film_id))
                            .sortable("film_id")
                            .hideable()
                            .movable(),
                        rented_at: Column::new(fields!(Rental: rented_at))
                            .shown(|record: &Rental| crate::shown::Shown::shown(&record.rented_at))
                            .sortable("rented_at")
                            .hideable()
                            .movable(),
                        returned_at: Column::new(fields!(Rental: returned_at))
                            .shown(|record: &Rental| crate::shown::Shown::shown(&record.returned_at))
                            .sortable("returned_at")
                            .hideable()
                            .movable(),
                    }),
                    form: Container::new(view::crud::Form {
                        rented_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => rented_at), |_: &Rental| crate::zone()).required(),
                        returned_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => returned_at), |_: &Rental| crate::zone()),
                    }),
                })
                .describe(|record: &Rental| record.id().map(|id| id.to_string()).unwrap_or_default()),
            })
        }
    }
}
