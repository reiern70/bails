//! The JSON grid, `/dynamic-data-table`: the users in the CRUD panel, on the data table whose cells are templates
//! filled with each row's JSON.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use antilia_widgets::crud::{Changed, Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION, NEW_ACTION};
use antilia_widgets::table::{
    BodyHeight, DOWNLOAD, FileColumnStore, JsonRows, KeptColumns, MountedRows, Place, Reading, Resizing, Selection,
    SessionColumnStore, TableData, TableState,
};
use antilia_widgets::{Dropdown, Icon, Placement, font_awesome};
use bails::form::ValidationError;
use bails::{
    Component, ComponentExt, Container, DataPage, EventContext, Form, Head, InState, Link, Loaded, Markup, PageContext,
    RenderContext, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::bean_grid::placement_name;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text};
use crate::grid_options::{self, Settings};
use crate::names;
use crate::progress;
use crate::tree_grid::FontAwesomeStyle;
use crate::user_details;
use crate::users::{MAX_LENGTH, User, UserRecords, UsersFooter, countries};
use crate::users_grid;

#[template("json_grid.html")]
struct JsonGridView;

/// The rows a page of the grid shows.
pub const PER_PAGE: u64 = 25;

/// The rows a page of the grid may show, as the user chooses them.
pub const ROWS_PER_PAGE: [u64; 4] = [25, 50, 100, 500];

/// The height of the grid's body, in pixels, under its header.
pub const BODY_HEIGHT: i32 = 800;

/// The highest height of the grid's body the options take, in any unit.
pub const MOST_HEIGHT: i32 = 9999;

/// How long the slow action of the grid's navigation takes.
pub const SLOW: Duration = Duration::from_secs(2);

/// The key the grid's columns are kept under, in either store.
pub const COLUMNS_KEY: &str = "json-grid-users";

/// The columns of the grid as each session arranged them.
static IN_SESSION: LazyLock<Arc<SessionColumnStore>> = LazyLock::new(|| Arc::new(SessionColumnStore::new()));

/// The columns of the grid in a file of the temporary folder, the same for everyone, which survives restarts.
static IN_FILE: LazyLock<Arc<FileColumnStore>> = LazyLock::new(|| {
    Arc::new(FileColumnStore::new(
        std::env::temp_dir().join("bails-showcase-columns"),
    ))
});

/// The keys the grid sorts by.
pub const SORTABLE: [&str; 3] = ["first_name", "last_name", "born"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JsonGrid {
    pub frame: Frame,
    pub users: CrudState<User>,
    #[serde(default)]
    pub options: GridOptions,
    /// Where the edit form and the delete question show.
    #[serde(default = "over_page")]
    pub placement: Placement,
    /// The user whose details show below the table.
    #[serde(default)]
    pub shown: Option<u32>,
}

/// How the grid navigates, selects and lays out its body, as its options panel sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridOptions {
    pub navigation: Place,
    /// Whether the rows grow in one list as its end shows, instead of a page at a time.
    #[serde(default)]
    pub infinite: bool,
    pub selection: Selection,
    /// Whether the navigation says how many users are selected.
    pub count: bool,
    /// Whether another page leaves every user unselected.
    pub clear: bool,
    /// Where the bar that selects every user shows.
    pub bar: Place,
    pub unit: HeightUnit,
    /// The body's height in `unit`; none, the rows' own, when not above zero.
    pub height: i32,
    /// How the columns are resized; not at all for `None`.
    #[serde(default = "stretching")]
    pub resize: Option<Resizing>,
    /// Whether the grid is as wide as the page, else as its columns.
    #[serde(default = "yes")]
    pub full: bool,
    /// Whether the columns share the width by the proportions the page sets, else by their content.
    #[serde(default)]
    pub proportions: bool,
    #[serde(default)]
    pub kept: KeptIn,
    #[serde(default)]
    pub icons: ActionIcons,
    #[serde(default)]
    pub rows: RowsFrom,
}

/// What the grid's actions are drawn as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionIcons {
    /// The panel's own: words for the rows' actions, a plus for «New», an hourglass for the slow action.
    #[default]
    BuiltIn,
    /// Font Awesome's icons as inline SVG.
    Svg,
    /// The same icons drawn by Font Awesome's font.
    Font,
}

impl ActionIcons {
    pub const ALL: [Self; 3] = [Self::BuiltIn, Self::Svg, Self::Font];

    pub fn name(self) -> &'static str {
        match self {
            Self::BuiltIn => "icons-built-in",
            Self::Svg => "icons-svg",
            Self::Font => "icons-font",
        }
    }

    /// The icon of the slow action.
    pub fn slow(self, built_in: Icon) -> Icon {
        self.pick(font_awesome::HOURGLASS_HALF, "fa-solid fa-hourglass-half")
            .unwrap_or(built_in)
    }

    /// The icons of the panel's actions, «New», «Edit», «Delete» and «jCard»; none when the panel draws its own.
    pub fn panel(self) -> Vec<(&'static str, Icon)> {
        [
            (NEW_ACTION, font_awesome::USER_PLUS, "fa-solid fa-user-plus"),
            (EDIT_ACTION, font_awesome::PEN, "fa-solid fa-pen"),
            (DELETE_ACTION, font_awesome::TRASH_CAN, "fa-solid fa-trash-can"),
            (JCARD_ACTION, font_awesome::DOWNLOAD, "fa-solid fa-download"),
        ]
        .into_iter()
        .filter_map(|(action, svg, font)| Some((action, self.pick(svg, font)?)))
        .collect()
    }

    fn pick(self, svg: Icon, font: &'static str) -> Option<Icon> {
        match self {
            Self::BuiltIn => None,
            Self::Svg => Some(svg),
            Self::Font => Some(Icon::font(font)),
        }
    }
}

/// Where the browser gets the grid's rows from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowsFrom {
    /// The page, whose rows the server writes.
    #[default]
    Page,
    /// The table's resource, as JSON the data table module fills the rows with, a page at a time.
    Json,
    /// The same JSON from a resource the application mounts, [`UsersRows`] (#673).
    Mounted,
}

impl RowsFrom {
    pub fn name(self) -> &'static str {
        match self {
            Self::Page => "rows-page",
            Self::Json => "rows-json",
            Self::Mounted => "rows-mounted",
        }
    }
}

/// The grid's users at `/api/users` (#673), as the grid reads them.
pub struct UsersRows;

impl MountedRows for UsersRows {
    type Provider = UserRecords;

    fn rows() -> JsonRows<UserRecords> {
        JsonRows::new(
            Reading::new().per_page(PER_PAGE).sortable(SORTABLE),
            UserRecords::shared(),
        )
        .footer(UsersFooter)
    }
}

/// The rows' action that downloads a user's jCard.
pub const JCARD_ACTION: &str = "grid-jcard";

/// Where the grid keeps its columns as the user arranged them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeptIn {
    #[default]
    Session,
    File,
}

impl KeptIn {
    /// The grid's columns kept there.
    pub fn columns(self) -> KeptColumns {
        self.columns_under(COLUMNS_KEY)
    }

    /// The columns of a grid kept there under `key`.
    pub fn columns_under(self, key: &'static str) -> KeptColumns {
        match self {
            Self::Session => KeptColumns::new(IN_SESSION.clone(), key),
            Self::File => KeptColumns::new(IN_FILE.clone(), key),
        }
    }
}

fn over_page() -> Placement {
    Placement::Page
}

fn stretching() -> Option<Resizing> {
    Some(Resizing::Stretch)
}

fn yes() -> bool {
    true
}

impl Default for GridOptions {
    fn default() -> Self {
        Self {
            navigation: Place::Top,
            infinite: false,
            selection: Selection::Many,
            count: true,
            clear: false,
            bar: Place::Top,
            unit: HeightUnit::Pixels,
            height: BODY_HEIGHT,
            resize: stretching(),
            full: true,
            proportions: false,
            kept: KeptIn::Session,
            icons: ActionIcons::BuiltIn,
            rows: RowsFrom::Page,
        }
    }
}

impl GridOptions {
    /// A column's share of the grid's width: `value` when the columns share it by proportions, else none.
    pub fn share(&self, value: f64) -> f64 {
        if self.proportions { value } else { 0.0 }
    }

    /// How the grid's rows are read.
    pub fn reading(&self) -> Reading {
        let reading = Reading::new().per_page(PER_PAGE).sortable(SORTABLE);
        if self.infinite && self.rows == RowsFrom::Page {
            reading.infinite()
        } else {
            reading
        }
    }

    /// The body's height, if it has one of its own.
    pub fn body_height(&self) -> Option<BodyHeight> {
        let height = u16::try_from(self.height.clamp(0, MOST_HEIGHT))
            .ok()
            .filter(|height| *height > 0)?;
        Some(match self.unit {
            HeightUnit::Pixels => BodyHeight::Pixels(height),
            HeightUnit::Parent => BodyHeight::Parent(height),
            HeightUnit::Window => BodyHeight::Window(height),
        })
    }
}

/// The unit of the height of the grid's body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeightUnit {
    Pixels,
    /// Hundredths of the height of the grid's parent, 600 pixels high.
    Parent,
    /// Hundredths of the height of the window.
    Window,
}

impl HeightUnit {
    pub const ALL: [Self; 3] = [Self::Pixels, Self::Parent, Self::Window];

    pub fn name(self) -> &'static str {
        match self {
            Self::Pixels => "pixels",
            Self::Parent => "parent",
            Self::Window => "window",
        }
    }

    /// The height the body takes when the unit is chosen: 800 pixels, or all of the parent's or the window's.
    pub fn first_height(self) -> i32 {
        if self == Self::Pixels { BODY_HEIGHT } else { 100 }
    }
}

pub struct Shown {
    pub users: TableData<User>,
}

type View = Loaded<JsonGrid, Shown>;

impl Settings for JsonGrid {
    const GRID: &'static str = "users";
    const COLUMNS_KEY: &'static str = COLUMNS_KEY;

    fn options(&self) -> &GridOptions {
        &self.options
    }

    fn options_mut(&mut self) -> &mut GridOptions {
        &mut self.options
    }

    fn table_mut(&mut self) -> &mut TableState<String> {
        self.users.table_mut()
    }

    fn infinite_chosen(&mut self, cx: &mut EventContext<'_>) {
        if self.options.infinite && self.options.rows != RowsFrom::Page {
            self.options.rows = RowsFrom::Page;
            cx.add("options:rows");
        }
    }
}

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
            options: GridOptions::default(),
            placement: over_page(),
            shown: None,
        })
    }

    async fn load(grid: &JsonGrid, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            users: grid
                .options
                .reading()
                .load_with_footer(&UserRecords::shared(), grid.users.table(), &UsersFooter, cx)
                .await?,
        })
        .inspect(|shown| progress::shown(shown.users.rows().iter().map(|user| user.id), cx))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let options = page.options;
        let share = move |value: f64| options.share(value);
        let json = options.rows != RowsFrom::Page;
        let mut users = Crud::new(
            UserRecords::shared(),
            InState(lens!(JsonGrid => users)),
            |page: &View| &page.data().users,
        )
        .rows_per_page(PER_PAGE)
        .floating(|page: &View| page.placement)
        .with_children(json_grid_view::Users {
            columns: Columns::new(json_grid_view::users::Columns {
                number: users_grid::number(share(0.4)),
                id: users_grid::id(share(0.5)),
                first_name: users_grid::first_name(share(1.1)),
                last_name: users_grid::last_name(share(1.1)),
                born: users_grid::born(share(0.9)),
                address: users_grid::address(share(2.0)),
                phones: users_grid::phones(share(2.4)),
                progress: if json {
                    users_grid::progress_filled(share(1.2))
                } else {
                    users_grid::progress(share(1.2))
                },
                home_phone: users_grid::home_phone(share(1.1)),
                cell_phone: users_grid::cell_phone(share(1.1)),
                city: users_grid::city(share(1.0)),
                country: users_grid::country(share(1.0)),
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
        .table(move |table| users_grid::grid(table, &options, options.kept.columns()).pushed_rows(progress::TOPIC))
        .actions_after("number")
        .row_action(JCARD_ACTION, DOWNLOAD, |_: &mut View, user: &User, cx| {
            users_grid::download_jcard("users", user.id, cx);
        })
        .on_edit(|page: &mut View, user: &User, cx| {
            page.shown = Some(user.id);
            cx.add("details");
        })
        .describe(|user: &User| format!("{} {}", user.first_name, user.last_name))
        .validator(checked);
        for (action, icon) in options.icons.panel() {
            users = users.action_icon(action, icon);
        }
        if json {
            users = users.json_rows(|rows| match options.rows {
                RowsFrom::Mounted => rows.footer(UsersFooter).mounted::<UsersRows>(),
                _ => rows.footer(UsersFooter),
            });
        }
        let users = users
            .with_resource(users_grid::JCARD, |params, _: &mut View, _| users_grid::jcard(params))
            .append_attribute(
                "class",
                |page: &View| (page.options.unit == HeightUnit::Parent).then_some("ant-dataview-sized"),
                " ",
            );
        Box::new(JsonGridView {
            layout: demo(page.frame.notifications, Demo::shown_by("json_grid.rs")),
            copying: Copying,
            font_awesome: FontAwesomeStyle,
            options: Form::new(json_grid_view::Options {
                settings: grid_options::panel(),
                overlay: Dropdown::new(InState(lens!(JsonGrid => placement)), |_: &View| {
                    vec![Placement::Container, Placement::Page]
                })
                .renderer((
                    |placement: &Placement| placement_name(*placement).to_owned(),
                    |placement: &Placement| text(&format!("grid-option-overlay-{}", placement_name(*placement))),
                ))
                .required()
                .on_update("change", |_: &mut View, cx: &mut EventContext<'_>| {
                    cx.add("users:edit");
                    cx.add("users:delete");
                }),
                icons: grid_options::choice(
                    InState(lens!(JsonGrid => options.icons)),
                    ActionIcons::ALL.to_vec(),
                    |icons: &ActionIcons| icons.name(),
                )
                .on_update("change", |_: &mut View, cx: &mut EventContext<'_>| cx.add("users")),
                rows: grid_options::choice(
                    InState(lens!(JsonGrid => options.rows)),
                    vec![RowsFrom::Page, RowsFrom::Json, RowsFrom::Mounted],
                    |rows: &RowsFrom| rows.name(),
                )
                .on_update("change", |page: &mut View, cx: &mut EventContext<'_>| {
                    if page.options.rows != RowsFrom::Page && page.options.infinite {
                        page.options.infinite = false;
                        page.users.table_mut().set_page(0);
                        cx.add("options:settings:infinite");
                    }
                    cx.add("users");
                }),
            }),
            reset_columns: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                page.options.kept.columns().reset(page.users.table_mut(), cx);
                cx.add("users");
            }),
            push_rows: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                progress::push_reversed(page.data().users.rows().iter().map(|user| user.id), cx);
            }),
            users,
            details: user_details::details(|page: &View| page.shown).on_announce(
                |changed: &Changed<User>, page: &mut View, cx| {
                    match changed {
                        Changed::Added { key, .. } | Changed::Saved { key, .. } => page.shown = Some(*key),
                        Changed::Deleted { key } if page.shown == Some(*key) => page.shown = None,
                        _ => {}
                    }
                    cx.add(cx.path().clone());
                },
            ),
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
