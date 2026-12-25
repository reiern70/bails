//! The page of the table "Note".

use antilia_widgets::FieldExt as _;
use antilia_widgets::crud::{ColumnFilter, Columns, Crud, CrudState};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::Filters;
use bails::{Component, Container, DataPage, InState, Loaded, PageContext, lens, template};

pub use shop_admin_shared::sales::note::*;

#[template("sales-note.html")]
struct View;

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
            .permits(|write| shop_admin_shared::access::permits("sales.Note", write))
            .views(shop_admin_shared::views::of("/sales/note", "sales.Note"))
            .json_rows(|rows| rows)
            .table(|table| {
                table
                    .export(antilia_widgets::table::Export::csv(RECORDS).file_name("note.csv"))
                    .export(antilia_widgets::table::Export::xlsx(RECORDS).file_name("note.xlsx"))
            })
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
