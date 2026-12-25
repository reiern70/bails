//! The page of the table "film".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, Identifiable, InRequest};
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::SqlCrud;
use sqlx::postgres::PgPool;

pub use shop_admin_shared::public::film::*;

#[template("public-film.html")]
struct View;

/// How many records a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of records.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<Film, Filters>,
    /// The row whose rows a page of a row's details lists, by its key as text, once its records gave it.
    pub master: Option<bails::data::Reference<String>>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The records of the page of the list shown.
    pub rows: TableData<Film>,
    /// The groups of the panel's chart, or of its rows, while it shows them.
    pub groups: bails::data::Groups,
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
            groups: bails::data::Groups::default(),
        }))
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: shop_admin_shared::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .permits(|write| shop_admin_shared::access::permits("public.film", write))
            .views(shop_admin_shared::views::of("/public/film", "public.film"))
            .row_action("sales-rental-film_id", antilia_widgets::font_awesome::LIST, |_, record: &Film, cx| {
                if let Some(key) = record.id() {
                    shop_admin_shared::pages::open("/sales/rental/film_id", &key, cx);
                }
            })
            .table(|table| {
                table.action("language_id", |_, record: &Film, cx| {
                    if let Some(to) = &record.language_id {
                        shop_admin_shared::pages::open("/public/language", &to.id, cx);
                    }
                })
            })
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("film.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("film.xlsx"))
            })
            .filter(ColumnFilter::range("film_id", "film_id"))
            .filter(ColumnFilter::text("title", "title"))
            .facet(antilia_widgets::crud::Facet::values("description", "description"))
            .filter(ColumnFilter::range("release_year", "release_year"))
            .facet(antilia_widgets::crud::Facet::values("language_id", "language_id"))
            .filter(ColumnFilter::range("rental_rate", "rental_rate"))
            .filter(ColumnFilter::range("length", "length"))
            .facet(antilia_widgets::crud::Facet::values("rating", "rating"))
            .filter(ColumnFilter::range("title_length", "title_length"))
            .chart(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
            .grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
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
                        .export(|record: &Film| record.language_id.as_ref().map(|language_id| language_id.label.clone()))
                        .sortable("language_id")
                        .hideable()
                        .movable(),
                    rental_rate: Column::new(fields!(Film: rental_rate))
                        .shown(|record: &Film| shop_admin_shared::shown::Shown::shown(&record.rental_rate))
                        .export(|record: &Film| shop_admin_shared::shown::Exported::exported(&record.rental_rate))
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
                    special_features: Column::new(fields!(Film: special_features))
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
                    release_year: bails::TextField::new(lens!(Film => release_year))
                        .validator(bails::form::Range::between(1901_i32, 2155_i32))
                        .drawn_as_field(),
                    language_id: antilia_widgets::Autocomplete::new(
                        lens!(Film => language_id),
                        antilia_widgets::crud::Lookup::new(shop_admin_shared::public::language::RECORDS, shop_admin_shared::public::language::label)
                            .read_when(|_| shop_admin_shared::access::reads("/public/language")),
                    ).required(),
                    rental_rate: bails::TextField::new(lens!(Film => rental_rate)).localized().required()
                        .validator(bails::form::Digits::new(4, 2))
                        .validator(bails::form::Range::min(rust_decimal::Decimal::new(0, 0)))
                        .drawn_as_field(),
                    length: bails::TextField::new(lens!(Film => length))
                        .validator(bails::form::Range::min(1_i16))
                        .drawn_as_field(),
                    rating: antilia_widgets::Dropdown::new(lens!(Film => rating), |_: &Film| shop_admin_shared::public::MpaaRating::choices())
                        .renderer((shop_admin_shared::public::MpaaRating::choice_name, shop_admin_shared::public::MpaaRating::choice_name)),
                    special_features: bails::Label::new(|record: &Film| record.special_features.clone().unwrap_or_default()),
                }),
            })
            .describe(label),
        })
    }
}

/// The columns the chart and the groups group the rows by, and the amounts they sum and average.
fn charting() -> antilia_widgets::crud::Charting {
    antilia_widgets::crud::Charting::new()
        .by("description", "description")
        .by("language_id", "language_id")
        .by("rating", "rating")
        .number("rental_rate", "rental_rate")
        .number("length", "length")
        .number("title_length", "title_length")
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

    /// The page of the rows of a row of "language".
    pub struct Page;

    impl DataPage for Page {
        type Params = Opened;
        type State = State;
        type Data = Shown;

        async fn init(opened: Opened, cx: &PageContext<'_>) -> bails::Result<State> {
            let mut state = State::default();
            if let Some(of) = opened.of.filter(|key| key.len() <= shop_admin_shared::MAX_KEY)
                && let Ok(key) = of.parse::<i32>()
                && let Some(row) = shop_admin_shared::public::language::RECORDS.row(&key, cx).await?
            {
                // Who may not read the row sees its key.
                let label = if shop_admin_shared::access::reads("/public/language") { shop_admin_shared::public::language::label(&row) } else { of.clone() };
                state.master = Some(Reference::new(of, label));
            }
            Ok(state)
        }

        async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
            let key = master(state);
            Ok(Shown {
                rows: state
                    .crud
                    .detail_rows(&RECORDS, PER_PAGE, &shop_admin_shared::public::language::RECORDS, key.as_ref(), cx)
                    .await?,
                groups: state.crud.detail_groups(&RECORDS, &shop_admin_shared::public::language::RECORDS, key.as_ref(), cx).await?,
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
                    &shop_admin_shared::public::language::RECORDS,
                    key.as_ref(),
                    "crud",
                    target,
                    cx,
                )
                .await?;
            Ok(rows.map(|rows| Shown {
                rows,
                groups: bails::data::Groups::default(),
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
                .permits(|write| shop_admin_shared::access::permits("public.film", write))
                .views(shop_admin_shared::views::of("/public/film/language_id", "public.film"))
                .detail_of(shop_admin_shared::public::language::RECORDS, |page: &Loaded<State, Shown>| master(page))
                .on_new(|page: &Loaded<State, Shown>, record: &mut Film| {
                    record.language_id = master(page).map(|key| Reference::new(key, master_label(page)));
                })
                .row_action("sales-rental-film_id", antilia_widgets::font_awesome::LIST, |_, record: &Film, cx| {
                    if let Some(key) = record.id() {
                        shop_admin_shared::pages::open("/sales/rental/film_id", &key, cx);
                    }
                })
                .table(|table| {
                    table.action("language_id", |_, record: &Film, cx| {
                        if let Some(to) = &record.language_id {
                            shop_admin_shared::pages::open("/public/language", &to.id, cx);
                        }
                    })
                })
                .json_rows(|rows| rows)
                .table(|table| {
                    table
                        .export(antilia_widgets::table::Export::csv(RECORDS).file_name("film.csv"))
                        .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("film.xlsx"))
                })
                .filter(ColumnFilter::range("film_id", "film_id"))
                .filter(ColumnFilter::text("title", "title"))
                .facet(antilia_widgets::crud::Facet::values("description", "description"))
                .filter(ColumnFilter::range("release_year", "release_year"))
                .filter(ColumnFilter::range("rental_rate", "rental_rate"))
                .filter(ColumnFilter::range("length", "length"))
                .facet(antilia_widgets::crud::Facet::values("rating", "rating"))
                .filter(ColumnFilter::range("title_length", "title_length"))
                .chart(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
                .grouped(charting(), |page: &Loaded<State, Shown>| &page.data().groups)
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
                            .export(|record: &Film| record.language_id.as_ref().map(|language_id| language_id.label.clone()))
                            .sortable("language_id")
                            .hideable()
                            .movable(),
                        rental_rate: Column::new(fields!(Film: rental_rate))
                            .shown(|record: &Film| shop_admin_shared::shown::Shown::shown(&record.rental_rate))
                            .export(|record: &Film| shop_admin_shared::shown::Exported::exported(&record.rental_rate))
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
                        special_features: Column::new(fields!(Film: special_features))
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
                        release_year: bails::TextField::new(lens!(Film => release_year))
                            .validator(bails::form::Range::between(1901_i32, 2155_i32))
                            .drawn_as_field(),
                        rental_rate: bails::TextField::new(lens!(Film => rental_rate)).localized().required()
                            .validator(bails::form::Digits::new(4, 2))
                            .validator(bails::form::Range::min(rust_decimal::Decimal::new(0, 0)))
                            .drawn_as_field(),
                        length: bails::TextField::new(lens!(Film => length))
                            .validator(bails::form::Range::min(1_i16))
                            .drawn_as_field(),
                        rating: antilia_widgets::Dropdown::new(lens!(Film => rating), |_: &Film| shop_admin_shared::public::MpaaRating::choices())
                            .renderer((shop_admin_shared::public::MpaaRating::choice_name, shop_admin_shared::public::MpaaRating::choice_name)),
                        special_features: bails::Label::new(|record: &Film| record.special_features.clone().unwrap_or_default()),
                    }),
                })
                .describe(label),
            })
        }
    }

    /// The columns the chart and the groups group the rows by, and the amounts they sum and average.
    fn charting() -> antilia_widgets::crud::Charting {
        antilia_widgets::crud::Charting::new()
            .by("description", "description")
            .by("rating", "rating")
            .number("rental_rate", "rental_rate")
            .number("length", "length")
            .number("title_length", "title_length")
    }
}
