//! The JSON grid, `/dynamic-data-table`: the users in the CRUD panel, on the data table whose cells are templates
//! filled with each row's JSON.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use antilia_widgets::crud::{Columns, Crud, CrudState};
use antilia_widgets::table::{
    BodyHeight, Column, Export, FileColumnStore, KeptColumns, Place, Reading, Resizing, RowsPush, Selection,
    SessionColumnStore, TableData, ToolbarAction,
};
use antilia_widgets::{DialogSize, Dropdown, Icon, NotifyExt, fields};
use bails::form::{Level, Range, ValidationError};
use bails::{
    Component, ComponentExt, Container, DataPage, EventContext, Form, Head, InState, Link, Loaded, Markup, PageContext,
    RenderContext, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text};
use crate::names;
use crate::progress;
use crate::users::{MAX_LENGTH, User, UserRecords, UsersFooter, countries, exported_day};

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

/// An hourglass, the icon of the slow action.
const HOURGLASS: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M6 3h12 \
     M6 21h12 M7 3c0 5 10 6 10 9s-10 4-10 9 M17 3c0 5-10 6-10 9s10 4 10 9\"></path></svg>",
);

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
}

/// How the grid navigates, selects and lays out its body, as its options panel sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridOptions {
    pub navigation: Place,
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
}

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
        match self {
            Self::Session => KeptColumns::new(IN_SESSION.clone(), COLUMNS_KEY),
            Self::File => KeptColumns::new(IN_FILE.clone(), COLUMNS_KEY),
        }
    }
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
        }
    }
}

impl GridOptions {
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
    const ALL: [Self; 3] = [Self::Pixels, Self::Parent, Self::Window];

    fn name(self) -> &'static str {
        match self {
            Self::Pixels => "pixels",
            Self::Parent => "parent",
            Self::Window => "window",
        }
    }

    /// The height the body takes when the unit is chosen: 800 pixels, or all of the parent's or the window's.
    fn first_height(self) -> i32 {
        if self == Self::Pixels { BODY_HEIGHT } else { 100 }
    }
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
            options: GridOptions::default(),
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
        .inspect(|shown| progress::shown(shown.users.rows().iter().map(|user| user.id), cx))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let options = page.options;
        let share = move |value: f64| if options.proportions { value } else { 0.0 };
        Box::new(JsonGridView {
            layout: demo(page.frame.notifications, Demo::shown_by("json_grid.rs")),
            copying: Copying,
            options: Form::new(json_grid_view::Options {
                navigation: choice(InState(lens!(JsonGrid => options.navigation)), PLACES.to_vec(), place)
                    .on_update("change", redrawn),
                selection: choice(
                    InState(lens!(JsonGrid => options.selection)),
                    SELECTIONS.to_vec(),
                    |selection: &Selection| match selection {
                        Selection::None => "none",
                        Selection::One => "one",
                        Selection::Many => "many",
                    },
                )
                .on_update("change", |page: &mut View, cx: &mut EventContext<'_>| {
                    page.users.table_mut().clear_selection();
                    cx.add("users");
                }),
                count: choice(
                    InState(lens!(JsonGrid => options.count)),
                    vec![true, false],
                    |shown: &bool| {
                        if *shown { "count-shown" } else { "count-hidden" }
                    },
                )
                .on_update("change", redrawn),
                clear: choice(
                    InState(lens!(JsonGrid => options.clear)),
                    vec![false, true],
                    |clear: &bool| {
                        if *clear { "clear-on" } else { "clear-off" }
                    },
                )
                .on_update("change", redrawn),
                bar: choice(InState(lens!(JsonGrid => options.bar)), PLACES.to_vec(), place)
                    .on_update("change", redrawn),
                unit: choice(
                    InState(lens!(JsonGrid => options.unit)),
                    HeightUnit::ALL.to_vec(),
                    |unit: &HeightUnit| unit.name(),
                )
                .on_update("change", |page: &mut View, cx: &mut EventContext<'_>| {
                    page.options.height = page.options.unit.first_height();
                    cx.add("options:body_height");
                    cx.add("users");
                }),
                body_height: TextField::new(InState(lens!(JsonGrid => options.height)))
                    .required()
                    .validator(Range::between(-MOST_HEIGHT, MOST_HEIGHT))
                    .on_update("change", redrawn),
                resize: choice(
                    InState(lens!(JsonGrid => options.resize)),
                    vec![None, Some(Resizing::Fit), Some(Resizing::Stretch)],
                    |resize: &Option<Resizing>| match resize {
                        None => "resize-none",
                        Some(Resizing::Fit) => "resize-fit",
                        Some(Resizing::Stretch) => "resize-stretch",
                    },
                )
                .on_update("change", resized),
                width: choice(
                    InState(lens!(JsonGrid => options.full)),
                    vec![false, true],
                    |full: &bool| {
                        if *full { "width-parent" } else { "width-content" }
                    },
                )
                .on_update("change", resized),
                proportions: choice(
                    InState(lens!(JsonGrid => options.proportions)),
                    vec![false, true],
                    |set: &bool| {
                        if *set { "proportions-set" } else { "proportions-content" }
                    },
                )
                .on_update("change", resized),
                state: choice(
                    InState(lens!(JsonGrid => options.kept)),
                    vec![KeptIn::Session, KeptIn::File],
                    |kept: &KeptIn| match kept {
                        KeptIn::Session => "state-session",
                        KeptIn::File => "state-file",
                    },
                )
                .on_update("change", |page: &mut View, cx: &mut EventContext<'_>| {
                    page.users.table_mut().set_columns(None);
                    cx.add("users");
                }),
            }),
            reset_columns: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                page.options.kept.columns().reset(page.users.table_mut(), cx);
                cx.add("users");
            }),
            push_rows: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                cx.keep_page();
                let reversed = page.data().users.rows().iter().rev().map(|user| user.id);
                cx.push(cx.page_key(), RowsPush::order(reversed).fire(progress::TOPIC));
                cx.notify(Level::Info, text("grid-pushed"));
            }),
            users: Crud::new(
                UserRecords::shared(),
                InState(lens!(JsonGrid => users)),
                |page: &View| &page.data().users,
            )
            .rows_per_page(PER_PAGE)
            .dialog_size(DialogSize::Medium)
            .with_children(json_grid_view::Users {
                columns: Columns::new(json_grid_view::users::Columns {
                    number: shared(
                        Column::new(fields!(User: id))
                            .header("grid-number")
                            .fixed_width()
                            .not_exported(),
                        share(0.4),
                    ),
                    id: shared(
                        Column::new(fields!(User: id)).header("grid-id").fixed_width(),
                        share(0.5),
                    ),
                    first_name: arranged(
                        Column::new(fields!(User: first_name))
                            .header("grid-first-name")
                            .sortable("first_name")
                            .footer_export("users"),
                        share(1.1),
                    ),
                    last_name: arranged(
                        Column::new(fields!(User: last_name))
                            .header("grid-last-name")
                            .sortable("last_name"),
                        share(1.1),
                    ),
                    born: arranged(
                        Column::new(fields!(User: born))
                            .header("grid-born")
                            .sortable("born")
                            .export(|user: &User| user.born.map(exported_day))
                            .footer_export("age"),
                        share(0.9),
                    ),
                    address: arranged(
                        Column::new(fields!(User: address, city, country_name)).header("grid-address"),
                        share(2.0),
                    ),
                    phones: arranged(
                        Column::new(fields!(User: home_phone, cell_phone))
                            .header("grid-phones")
                            .export(|user: &User| format!("{} / {}", user.home_phone, user.cell_phone)),
                        share(2.4),
                    ),
                    progress: arranged(
                        Column::new(fields!(User: progress))
                            .header("grid-progress")
                            .progress_bar()
                            .export_format("0\"%\""),
                        share(1.2),
                    ),
                    home_phone: arranged(
                        Column::new(fields!(User: home_phone)).header("grid-home-phone"),
                        share(1.1),
                    )
                    .hidden(),
                    cell_phone: arranged(
                        Column::new(fields!(User: cell_phone)).header("grid-cell-phone"),
                        share(1.1),
                    )
                    .hidden(),
                    city: arranged(Column::new(fields!(User: city)).header("grid-city"), share(1.0)).hidden(),
                    country: arranged(
                        Column::new(fields!(User: country_name)).header("grid-country"),
                        share(1.0),
                    )
                    .hidden(),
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
            .table(move |table| {
                let table = table
                    .rows_per_page(ROWS_PER_PAGE)
                    .page_numbers()
                    .navigation(options.navigation)
                    .selection(options.selection)
                    .clear_selection_on_navigation(options.clear)
                    .selection_bar(options.bar)
                    .body_height(options.body_height())
                    .column_chooser()
                    .movable_columns()
                    .resizable_columns(options.resize)
                    .full_width(options.full)
                    .keep_columns(options.kept.columns())
                    .pushed_rows(progress::TOPIC)
                    .export(Export::csv(UserRecords::shared()).file_name("users.csv").with_footer())
                    .export(
                        Export::xlsx(UserRecords::shared())
                            .file_name("users.xlsx")
                            .with_footer(),
                    )
                    .waiting_toolbar_action(
                        ToolbarAction::new("slow", "grid-slow", HOURGLASS),
                        |_: &mut View, cx: &mut EventContext<'_>| {
                            Box::pin(async move {
                                tokio::time::sleep(SLOW).await;
                                cx.notify(Level::Info, text("grid-slow-done"));
                            })
                        },
                    );
                if options.count { table.selection_count() } else { table }
            })
            .describe(|user: &User| format!("{} {}", user.first_name, user.last_name))
            .validator(checked)
            .append_attribute(
                "class",
                |page: &View| (page.options.unit == HeightUnit::Parent).then_some("ant-dataview-sized"),
                " ",
            ),
        })
    }
}

/// The places of the navigation and of the bar of the selection.
const PLACES: [Place; 3] = [Place::Top, Place::Bottom, Place::Both];

/// The ways users may be selected.
const SELECTIONS: [Selection; 3] = [Selection::None, Selection::One, Selection::Many];

fn place(place: &Place) -> &'static str {
    match place {
        Place::Top => "top",
        Place::Bottom => "bottom",
        Place::Both => "both",
    }
}

/// A drop-down of an option of the grid among `choices`, each named by `name` and labelled by the text
/// `grid-option-<name>`.
fn choice<L, T>(lens: L, choices: Vec<T>, name: fn(&T) -> &'static str) -> impl Component<View>
where
    L: bails::Lens<View, Target = T> + Send + Sync + 'static,
    T: Clone + Send + Sync + 'static,
{
    Dropdown::new(lens, move |_: &View| choices.clone())
        .renderer((
            move |value: &T| name(value).to_owned(),
            move |value: &T| text(&format!("grid-option-{}", name(value))),
        ))
        .required()
}

/// A column whose share of the grid's width is `share`, none when it is 0.
fn shared(column: Column<User>, share: f64) -> Column<User> {
    column.proportion(share)
}

/// A column the user hides, moves and resizes, whose share of the grid's width is `share`.
fn arranged(column: Column<User>, share: f64) -> Column<User> {
    shared(column.hideable().movable(), share)
}

/// Draws the grid again after the way its columns are sized changed, which forgets the widths they were resized to.
fn resized(page: &mut View, cx: &mut EventContext<'_>) {
    let kept = page.options.kept.columns();
    let session = cx.page_context().session_key();
    let columns = page
        .users
        .table()
        .columns()
        .cloned()
        .or_else(|| kept.load(session.as_ref()));
    if let Some(mut columns) = columns {
        columns.widths.clear();
        kept.save(session.as_ref(), &columns);
        page.users.table_mut().set_columns(Some(columns));
    }
    cx.add("users");
}

/// Draws the grid again after one of its options changed.
fn redrawn(_page: &mut View, cx: &mut EventContext<'_>) {
    cx.add("users");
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
