//! The JSON grid, `/dynamic-data-table`: the users in the CRUD panel, on the data table whose cells are templates
//! filled with each row's JSON.

use antilia_widgets::crud::{Columns, Crud, CrudState};
use antilia_widgets::table::{BodyHeight, Column, Place, Reading, Selection, TableData};
use antilia_widgets::{DialogSize, Dropdown, fields};
use bails::form::ValidationError;
use bails::{
    Component, Container, DataPage, Head, InState, Loaded, Markup, PageContext, RenderContext, Result, TextField, lens,
    template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};
use crate::names;
use crate::users::{MAX_LENGTH, User, UserRecords, UsersFooter, countries};

#[template("json_grid.html")]
struct JsonGridView;

/// The rows a page of the grid shows.
pub const PER_PAGE: u64 = 25;

/// The rows a page of the grid may show, as the user chooses them.
pub const ROWS_PER_PAGE: [u64; 4] = [25, 50, 100, 500];

/// The height of the grid's body, in pixels, under its header.
pub const BODY_HEIGHT: u16 = 800;

/// The keys the grid sorts by.
pub const SORTABLE: [&str; 3] = ["first_name", "last_name", "born"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JsonGrid {
    pub frame: Frame,
    pub users: CrudState<User>,
}

pub struct Shown {
    pub users: TableData<User>,
}

type View = Loaded<JsonGrid, Shown>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The JSON grid's page.
pub struct JsonGridPage;

impl DataPage for JsonGridPage {
    type Params = ();
    type State = JsonGrid;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<JsonGrid> {
        let mut users = CrudState::new();
        users.table_mut().sort_by("first_name");
        Ok(JsonGrid {
            frame: Frame::of(cx),
            users,
        })
    }

    async fn load(grid: &JsonGrid, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            users: Reading::new()
                .per_page(PER_PAGE)
                .sortable(SORTABLE)
                .load_with_footer(&UserRecords::shared(), grid.users.table(), &UsersFooter, cx)
                .await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(JsonGridView {
            layout: demo(page.frame.notifications, Demo::shown_by("json_grid.rs")),
            copying: Copying,
            users: Crud::new(
                UserRecords::shared(),
                InState(lens!(JsonGrid => users)),
                |page: &View| &page.data().users,
            )
            .rows_per_page(PER_PAGE)
            .dialog_size(DialogSize::Medium)
            .with_children(json_grid_view::Users {
                columns: Columns::new(json_grid_view::users::Columns {
                    number: Column::new(fields!(User: id)).header("grid-number"),
                    id: Column::new(fields!(User: id)).header("grid-id"),
                    first_name: Column::new(fields!(User: first_name))
                        .header("grid-first-name")
                        .sortable("first_name"),
                    last_name: Column::new(fields!(User: last_name))
                        .header("grid-last-name")
                        .sortable("last_name"),
                    born: Column::new(fields!(User: born)).header("grid-born").sortable("born"),
                    address: Column::new(fields!(User: address, city, country_name)).header("grid-address"),
                    phones: Column::new(fields!(User: home_phone, cell_phone)).header("grid-phones"),
                }),
                form: Container::new(json_grid_view::users::Form {
                    first_name: TextField::new(lens!(User => first_name))
                        .required()
                        .max_length(MAX_LENGTH),
                    last_name: TextField::new(lens!(User => last_name))
                        .required()
                        .max_length(MAX_LENGTH),
                    country: Dropdown::new(lens!(User => country), |_: &User| countries())
                        .renderer((|code: &String| code.clone(), |code: &String| names::country(code)))
                        .required(),
                    city: TextField::new(lens!(User => city)).required().max_length(MAX_LENGTH),
                    address: TextField::new(lens!(User => address)).required().max_length(MAX_LENGTH),
                }),
            })
            .in_navigation()
            .table(|table| {
                table
                    .rows_per_page(ROWS_PER_PAGE)
                    .page_numbers()
                    .navigation(Place::Top)
                    .selection(Selection::Many)
                    .selection_count()
                    .selection_bar(Place::Top)
                    .body_height(Some(BodyHeight::Pixels(BODY_HEIGHT)))
            })
            .describe(|user: &User| format!("{} {}", user.first_name, user.last_name))
            .validator(checked),
        })
    }
}

/// Refuses a new user once the grids hold as many as they may, and a text too long.
pub fn checked(user: &User) -> std::result::Result<(), ValidationError> {
    if let Some(field) = user.too_long() {
        return Err(ValidationError::new("grid-too-long").at(field));
    }
    if user.id == 0 && UserRecords::shared().full() {
        return Err(ValidationError::new("grid-full"));
    }
    Ok(())
}

/// Asks for the module that copies a phone number on a double click, which the cells' templates write; it writes
/// nothing.
pub struct Copying;

impl<S> Component<S> for Copying {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        antilia_widgets::copying(head);
        Ok(())
    }
}
