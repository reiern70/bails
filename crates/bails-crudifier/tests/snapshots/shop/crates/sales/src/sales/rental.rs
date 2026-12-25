//! The page of the table "rental".

use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, ComponentExt, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::SqlCrud;
use sqlx::postgres::PgPool;

pub use shop_admin_shared::sales::rental::*;

#[template("sales-rental.html")]
struct View;

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Rental, Filters>,
    /// The row whose rows a page of a row's details lists, by its key as text, once its records gave it.
    pub master: Option<bails::data::Reference<String>>,
    /// The state of the panel that picks the rows "film_id" is narrowed to.
    pub picker0: CrudState<shop_admin_shared::public::film::Film, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Rental>,
    /// The groups of the panel's chart, or of its rows, while it shows them.
    pub groups: bails::data::Groups,
    /// The rows to narrow "film_id" to, while the user picks them.
    pub picker0: TableData<shop_admin_shared::public::film::Film>,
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
        let key = opened.open.filter(|key| key.len() <= shop_admin_shared::MAX_KEY);
        if let Some(key) = key.and_then(|key| key.parse().ok()) {
            state.crud.open(&RECORDS, &key, cx).await?;
        }
        Ok(state)
    }

    async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown {
            rows: state.crud.rows(&RECORDS, PER_PAGE, cx).await?,
            groups: state.crud.groups(&RECORDS, cx).await?,
            picker0: if state.picker0.is_picking() && shop_admin_shared::access::reads("/public/film") {
                state.picker0.rows(&shop_admin_shared::public::film::RECORDS, PER_PAGE, cx).await?
            } else {
                TableData::default()
            },
        })
    }

    async fn load_for_event(
        state: &State,
        target: &bails::ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {
        if target.segments().next() == Some("picker0") && state.picker0.is_picking() && shop_admin_shared::access::reads("/public/film") {
            let picker0 = state
                .picker0
                .rows_for_event(&shop_admin_shared::public::film::RECORDS, PER_PAGE, "picker0:pick:list", target, cx)
                .await?;
            return Ok(picker0.map(|picker0| Shown {
                rows: TableData::default(),
                picker0,
                groups: bails::data::Groups::default(),
            }));
        }
        let rows = state.crud.rows_for_event(&RECORDS, PER_PAGE, "crud", target, cx).await?;
        Ok(rows.map(|rows| Shown {
            rows,
            groups: bails::data::Groups::default(),
            picker0: TableData::default(),
        }))
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: shop_admin_shared::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .permits(|write| shop_admin_shared::access::permits("sales.rental", write))
            .views(shop_admin_shared::views::of("/sales/rental", "sales.rental"))
            .table(|table| {
                table.action("film_id", |_, record: &Rental, cx| {
                    if let Some(to) = &record.film_id {
                        shop_admin_shared::pages::open("/public/film", &to.id, cx);
                    }
                })
            })
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("rental.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("rental.xlsx"))
            })
            .filter(ColumnFilter::range("rental_id", "rental_id"))
            .facet(shop_admin_shared::access::picked(
                antilia_widgets::crud::Facet::values("film_id", "film_id"),
                "film_id",
                "/public/film",
            ))
            .filter(ColumnFilter::dates("rented_at", "rented_at"))
            .filter(ColumnFilter::dates("returned_at", "returned_at"))
            .chart(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    rental_id: Column::new(fields!(Rental: rental_id))
                        .shown(|record: &Rental| shop_admin_shared::shown::Shown::shown(&record.rental_id))
                        .sortable("rental_id")
                        .hideable()
                        .movable(),
                    film_id: Column::new(fields!(Rental: film_id))
                        .export(|record: &Rental| record.film_id.as_ref().map(|film_id| film_id.label.clone()))
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    rented_at: Column::new(fields!(Rental: rented_at))
                        .shown(|record: &Rental| shop_admin_shared::shown::Shown::shown(&record.rented_at))
                        .export(|record: &Rental| shop_admin_shared::shown::Exported::exported(&record.rented_at))
                        .sortable("rented_at")
                        .hideable()
                        .movable(),
                    returned_at: Column::new(fields!(Rental: returned_at))
                        .shown(|record: &Rental| shop_admin_shared::shown::Shown::shown(&record.returned_at))
                        .export(|record: &Rental| shop_admin_shared::shown::Exported::exported(&record.returned_at))
                        .sortable("returned_at")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(view::crud::Form {
                    film_id: antilia_widgets::Autocomplete::new(
                        lens!(Rental => film_id),
                        antilia_widgets::crud::Lookup::new(shop_admin_shared::public::film::RECORDS, shop_admin_shared::public::film::label)
                            .read_when(|_| shop_admin_shared::access::reads("/public/film")),
                    ).required(),
                    rented_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => rented_at), |_: &Rental| shop_admin_shared::zone()).required(),
                    returned_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => returned_at), |_: &Rental| shop_admin_shared::zone()),
                }),
            })
            .describe(|record: &Rental| record.id().map(|id| id.to_string()).unwrap_or_default()),
            picker0: Crud::new(
                antilia_widgets::crud::ReadOnly(shop_admin_shared::public::film::RECORDS),
                InState(lens!(State => picker0)),
                |page: &Loaded<State, Shown>| &page.data().picker0,
            )
            .rows_per_page(PER_PAGE)
            .json_rows(|rows| rows)
            .picks("film_id", shop_admin_shared::public::film::label)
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
                    film_id: Column::new(fields!(shop_admin_shared::public::film::Film: film_id))
                        .header("picker0-film_id")
                        .sortable("film_id")
                        .hideable()
                        .movable(),
                    title: Column::new(fields!(shop_admin_shared::public::film::Film: title))
                        .header("picker0-title")
                        .sortable("title")
                        .hideable()
                        .movable(),
                    description: Column::new(fields!(shop_admin_shared::public::film::Film: description))
                        .header("picker0-description")
                        .sortable("description")
                        .hideable()
                        .movable(),
                    release_year: Column::new(fields!(shop_admin_shared::public::film::Film: release_year))
                        .header("picker0-release_year")
                        .sortable("release_year")
                        .hideable()
                        .movable(),
                    language_id: Column::new(fields!(shop_admin_shared::public::film::Film: language_id))
                        .header("picker0-language_id")
                        .sortable("language_id")
                        .hideable()
                        .movable(),
                    rental_rate: Column::new(fields!(shop_admin_shared::public::film::Film: rental_rate))
                        .header("picker0-rental_rate")
                        .shown(|record: &shop_admin_shared::public::film::Film| shop_admin_shared::shown::Shown::shown(&record.rental_rate))
                        .sortable("rental_rate")
                        .hideable()
                        .movable(),
                    length: Column::new(fields!(shop_admin_shared::public::film::Film: length))
                        .header("picker0-length")
                        .sortable("length")
                        .hideable()
                        .movable(),
                    rating: Column::new(fields!(shop_admin_shared::public::film::Film: rating))
                        .header("picker0-rating")
                        .sortable("rating")
                        .hideable()
                        .movable(),
                    special_features: Column::new(fields!(shop_admin_shared::public::film::Film: special_features))
                        .header("picker0-special_features")
                        .hideable()
                        .movable(),
                    title_length: Column::new(fields!(shop_admin_shared::public::film::Film: title_length))
                        .header("picker0-title_length")
                        .sortable("title_length")
                        .hideable()
                        .movable(),
                }),
            })
            .visible_when(|_: &Loaded<State, Shown>| shop_admin_shared::access::reads("/public/film")),
        })
    }
}

/// The columns the chart and the groups group the rows by, and the amounts they sum and average.
fn charting() -> antilia_widgets::crud::Charting {
    antilia_widgets::crud::Charting::new()
        .by("film_id", "film_id")
        .by_date("rented_at", "rented_at")
        .by_date("returned_at", "returned_at")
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

    /// The id of the row whose rows the page of `state` lists.
    fn master(state: &State) -> Option<i32> {
        state.master.as_ref().and_then(|master| master.id.parse().ok())
    }

    /// What names that row.
    fn master_label(state: &State) -> String {
        state.master.as_ref().map(|master| master.label.clone()).unwrap_or_default()
    }

    /// The page of the rows of a row of "film".
    pub struct Page;

    impl DataPage for Page {
        type Params = Opened;
        type State = State;
        type Data = Shown;

        async fn init(opened: Opened, cx: &PageContext<'_>) -> bails::Result<State> {
            let mut state = State::default();
            if let Some(of) = opened.of.filter(|key| key.len() <= shop_admin_shared::MAX_KEY)
                && let Ok(key) = of.parse::<i32>()
                && let Some(row) = shop_admin_shared::public::film::RECORDS.row(&key, cx).await?
            {
                // Who may not read the row sees its key.
                let label = if shop_admin_shared::access::reads("/public/film") { shop_admin_shared::public::film::label(&row) } else { of.clone() };
                state.master = Some(Reference::new(of, label));
            }
            Ok(state)
        }

        async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
            let key = master(state);
            Ok(Shown {
                rows: state
                    .crud
                    .detail_rows(&RECORDS, PER_PAGE, &shop_admin_shared::public::film::RECORDS, key.as_ref(), cx)
                    .await?,
                groups: state.crud.detail_groups(&RECORDS, &shop_admin_shared::public::film::RECORDS, key.as_ref(), cx).await?,
                picker0: TableData::default(),
            })
        }

        async fn load_for_event(
            state: &State,
            target: &bails::ComponentPath,
            cx: &PageContext<'_>,
        ) -> bails::Result<Option<Shown>> {
            let key = master(state);
            let rows = state
                .crud
                .detail_rows_for_event(
                    &RECORDS,
                    PER_PAGE,
                    &shop_admin_shared::public::film::RECORDS,
                    key.as_ref(),
                    "crud",
                    target,
                    cx,
                )
                .await?;
            Ok(rows.map(|rows| Shown {
                rows,
                groups: bails::data::Groups::default(),
                picker0: TableData::default(),
            }))
        }

        fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
            Box::new(View {
                layout: shop_admin_shared::layout::layout(),
                master: Label::new(|page: &Loaded<State, Shown>| master_label(page)),
                crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                    &page.data().rows
                })
                .rows_per_page(PER_PAGE)
                .permits(|write| shop_admin_shared::access::permits("sales.rental", write))
                .views(shop_admin_shared::views::of("/sales/rental/film_id", "sales.rental"))
                .detail_of(shop_admin_shared::public::film::RECORDS, |page: &Loaded<State, Shown>| master(page))
                .on_new(|page: &Loaded<State, Shown>, record: &mut Rental| {
                    record.film_id = master(page).map(|key| Reference::new(key, master_label(page)));
                })
                .table(|table| {
                    table.action("film_id", |_, record: &Rental, cx| {
                        if let Some(to) = &record.film_id {
                            shop_admin_shared::pages::open("/public/film", &to.id, cx);
                        }
                    })
                })
                .json_rows(|rows| rows)
                .table(|table| {
                    table
                        .export(antilia_widgets::table::Export::csv(RECORDS).file_name("rental.csv"))
                        .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("rental.xlsx"))
                })
                .filter(ColumnFilter::range("rental_id", "rental_id"))
                .filter(ColumnFilter::dates("rented_at", "rented_at"))
                .filter(ColumnFilter::dates("returned_at", "returned_at"))
                .collapsible_filters()
                .chart(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
                .grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
                .with_children(view::Crud {
                    columns: Columns::new(view::crud::Columns {
                        rental_id: Column::new(fields!(Rental: rental_id))
                            .shown(|record: &Rental| shop_admin_shared::shown::Shown::shown(&record.rental_id))
                            .sortable("rental_id")
                            .hideable()
                            .movable(),
                        film_id: Column::new(fields!(Rental: film_id))
                            .export(|record: &Rental| record.film_id.as_ref().map(|film_id| film_id.label.clone()))
                            .sortable("film_id")
                            .hideable()
                            .movable(),
                        rented_at: Column::new(fields!(Rental: rented_at))
                            .shown(|record: &Rental| shop_admin_shared::shown::Shown::shown(&record.rented_at))
                            .export(|record: &Rental| shop_admin_shared::shown::Exported::exported(&record.rented_at))
                            .sortable("rented_at")
                            .hideable()
                            .movable(),
                        returned_at: Column::new(fields!(Rental: returned_at))
                            .shown(|record: &Rental| shop_admin_shared::shown::Shown::shown(&record.returned_at))
                            .export(|record: &Rental| shop_admin_shared::shown::Exported::exported(&record.returned_at))
                            .sortable("returned_at")
                            .hideable()
                            .movable(),
                    }),
                    form: Container::new(view::crud::Form {
                        rented_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => rented_at), |_: &Rental| shop_admin_shared::zone()).required(),
                        returned_at: antilia_widgets::ZonedDatePicker::new(lens!(Rental => returned_at), |_: &Rental| shop_admin_shared::zone()),
                    }),
                })
                .describe(|record: &Rental| record.id().map(|id| id.to_string()).unwrap_or_default()),
            })
        }
    }

    /// The columns the chart and the groups group the rows by, and the amounts they sum and average.
    fn charting() -> antilia_widgets::crud::Charting {
        antilia_widgets::crud::Charting::new()
            .by_date("rented_at", "rented_at")
            .by_date("returned_at", "returned_at")
    }
}
