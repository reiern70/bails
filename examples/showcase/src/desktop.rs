//! The desktop, `/desktop`: the grids, the drop-downs and the keys in windows over the page, in two panes, a launcher
//! of notes and of bean grids, and what the server knows of them told below.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use antilia_widgets::crud::{Columns, Crud, CrudState, Fields};
use antilia_widgets::desktop::{DesktopAt, DesktopPane, WindowState};
use antilia_widgets::table::{DOWNLOAD, TableData};
use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, ButtonSize, Desktop, DesktopState, DesktopWindow, Dropdown, Icon,
    MultiDropdown, Placement, TaskbarSide, font_awesome,
};
use bails::{
    Args, Button, Component, ComponentExt, ComponentPath, Container, DataPage, EventContext, Form, Handle, InState,
    Label, Lens, ListView, Loaded, PageContext, Result, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::dropdown::{COMMON_COUNTRIES, Dropdowns, SIZES, SKILLS, countries, skill_name};
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text, text_with};
use crate::json_grid::{Copying, GridOptions, JCARD_ACTION, PER_PAGE, checked, search_look};
use crate::names::{self, LANGUAGES};
use crate::users::{User, UserRecords, UsersFooter};
use crate::users_grid;

const STATES: Handle = Handle::new();
const OPTIONS: Handle = Handle::new();

/// The users' grid of a window: that of the window an event comes from, the nearest.
const USERS: Handle = Handle::new();
const DESKTOP: Handle = Handle::new();

#[template("desktop.html")]
struct DesktopView;

#[template("desktop_users.html")]
struct DesktopUsers;

#[template("desktop_beans.html")]
struct DesktopBeans;

/// A letter on a rounded square of a color.
macro_rules! badge {
    ($color:literal, $letter:literal) => {
        Icon::svg(concat!(
            "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" aria-hidden=\"true\" focusable=\"false\">",
            "<rect width=\"24\" height=\"24\" rx=\"6\" fill=\"",
            $color,
            "\"/><text x=\"12\" y=\"17\" text-anchor=\"middle\" font-size=\"14\" font-weight=\"700\" ",
            "font-family=\"sans-serif\" fill=\"#ffffff\">",
            $letter,
            "</text></svg>"
        ))
    };
}

const JSON_ICON: Icon = badge!("#e2711d", "J");
const BEAN_ICON: Icon = badge!("#7a4fd6", "B");
const DROPDOWNS_ICON: Icon = badge!("#e2711d", "D");

/// A sheet with lines.
const NOTES_ICON: Icon = Icon::svg(concat!(
    "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" aria-hidden=\"true\" focusable=\"false\" fill=\"none\" ",
    "stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
    "<path d=\"M6 3h9l4 4v14H6z M9 11h7 M9 15h7\"/></svg>"
));

/// The kind of the bean grids the launcher opens.
const BEAN_KIND: &str = "bean-grid";

/// The key of the window of the keyboard.
const KEYBOARD: &str = "keyboard";

/// The size the windows of the grids start with, in pixels.
const GRID: (u32, u32) = (900, 460);

/// Where the windows start, in pixels; the drop-downs' where the JSON grid's, in their own pane.
const JSON_AT: (u32, u32) = (16, 16);
const BEAN_AT: (u32, u32) = (56, 56);
const KEYBOARD_AT: (u32, u32) = (560, 16);

/// The size the window of the keys starts with, in pixels.
const KEYBOARD_SIZE: (u32, u32) = (640, 620);

/// The smallest size of the windows of the grids and of the drop-downs, in pixels.
const LEAST: (u32, u32) = (320, 160);

/// The width the window of the drop-downs starts with, as high as the grids'.
const DROPDOWNS_WIDTH: u32 = 700;

/// The height of the bodies of the grids, in pixels.
const BODY_HEIGHT: i32 = 260;

/// The page's state.
#[derive(Default, Serialize, Deserialize)]
pub struct Office {
    /// The frame's.
    pub frame: Frame,
    /// The desktop's: its windows, its panes, its taskbar.
    pub desktop: DesktopState,
    /// The grids', by the keys of their windows.
    pub grids: BTreeMap<String, CrudState<User>>,
    /// The drop-downs'.
    pub dropdowns: Dropdowns,
}

/// The settings of the grids of the windows: their bodies lower than the window, as wide as their columns, the window
/// scrolling sideways.
fn grid_options() -> GridOptions {
    GridOptions {
        height: BODY_HEIGHT,
        full: false,
        ..GridOptions::default()
    }
}

/// A grid of users as a window opens with, sorted by first name.
fn opened_grid() -> CrudState<User> {
    let mut grid = CrudState::new();
    grid.table_mut().sort_by("first_name");
    grid
}

/// The grid of the window of this key.
struct GridOf(String);

impl Lens<Office> for GridOf {
    type Target = CrudState<User>;

    fn get<'s>(&self, office: &'s Office) -> Option<&'s CrudState<User>> {
        office.grids.get(&self.0)
    }

    fn get_mut<'s>(&self, office: &'s mut Office) -> Option<&'s mut CrudState<User>> {
        office.grids.get_mut(&self.0)
    }
}

static NO_USERS: LazyLock<TableData<User>> = LazyLock::new(TableData::default);

/// Writes the function `$name`, the users' grid of the window `key`, with its form and its question over the
/// page, as the template of `$view` draws its rows.
macro_rules! windowed_users {
    ($(#[$doc:meta])* $name:ident, $view:ident, $module:ident) => {
        $(#[$doc])*
        fn $name(key: &str) -> impl Component<View> + use<> {
            let shown = key.to_owned();
            $view {
                users: Crud::new(UserRecords::shared(), InState(GridOf(key.to_owned())), move |page: &View| {
                    page.data().users.get(&shown).unwrap_or(&NO_USERS)
                })
                .rows_per_page(PER_PAGE)
                .floating(|_: &View| Placement::Page)
                .with_children($module::Users {
                    columns: Columns::new($module::users::Columns {
                        number: users_grid::number(0.0),
                        id: users_grid::id(0.0),
                        first_name: users_grid::first_name(0.0),
                        last_name: users_grid::last_name(0.0),
                        born: users_grid::born(0.0),
                        address: users_grid::address(0.0),
                        phones: users_grid::phones(0.0),
                        progress: users_grid::progress_filled(0.0),
                        home_phone: users_grid::home_phone(0.0),
                        cell_phone: users_grid::cell_phone(0.0),
                        city: users_grid::city(0.0),
                        country: users_grid::country(0.0),
                    }),
                    form: Fields::new(users_grid::fields()),
                })
                .in_navigation()
                .search_look(search_look())
                .table(|table| users_grid::grid(table, &grid_options()))
                .actions_after("number")
                .row_action(JCARD_ACTION, DOWNLOAD, |_: &mut View, user: &User, cx| {
                    users_grid::download_jcard(&USERS, user.id, cx);
                })
                .describe(|user: &User| format!("{} {}", user.first_name, user.last_name))
                .validator(checked)
                .with_resource(users_grid::JCARD, |params, _: &mut View, _| users_grid::jcard(params)).handle(USERS),
            }
        }
    };
}

windowed_users!(
    /// The grid of the JSON Grid demo.
    json_users,
    DesktopUsers,
    desktop_users
);
windowed_users!(
    /// The grid of the Bean Grid demo, whose last names are links that edit.
    bean_users,
    DesktopBeans,
    desktop_beans
);

/// The users the grids show, by the keys of their windows.
pub struct Grids {
    pub users: BTreeMap<String, TableData<User>>,
}

type View = Loaded<Office, Grids>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Office {
    /// The side of the taskbar, whether the desktop fills the page, its panes and its windows, as the server knows
    /// them, in words.
    pub fn states(&self) -> String {
        let desktop = &self.desktop;
        let side = lowered(&text(&format!("desktop-taskbar-{}", desktop.taskbar.name())));
        let layout = text_with("desktop-layout", &Args::new().with("side", side));
        let mut told = vec![if desktop.expanded {
            format!("{layout}, {}", text("desktop-filling"))
        } else {
            layout
        }];
        let panes = desktop.panes();
        let named = |id: &str| panes.iter().find(|pane| pane.id == id).map(pane_name);
        let listed: Vec<String> = panes.iter().map(pane_name).collect();
        told.push(text_with(
            "desktop-panes",
            &Args::new()
                .with("panes", listed.join(", "))
                .with("shown", named(desktop.shown_pane()).unwrap_or_default()),
        ));
        let mut keys: Vec<&str> = desktop.windows.iter().map(|window| window.key.as_str()).collect();
        for key in ["json", "bean", "dropdowns", KEYBOARD] {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        for key in keys {
            let title = self.title(key);
            let Some(window) = desktop.window(key) else {
                told.push(format!("{title} {}", text("desktop-nowhere")));
                continue;
            };
            let mut each = match window.x.zip(window.y) {
                Some((x, y)) => text_with(
                    "desktop-state",
                    &Args::new()
                        .with("title", title)
                        .with("x", x.to_string())
                        .with("y", y.to_string())
                        .with("width", pixels(window.width))
                        .with("height", pixels(window.height)),
                ),
                None => format!("{title} {}", text("desktop-nowhere")),
            };
            if let Some(pane) = named(&window.pane) {
                each = format!(
                    "{each} {}",
                    text_with("desktop-in-pane", &Args::new().with("pane", pane))
                );
            }
            let flags = [
                (window.minimized, "desktop-minimized"),
                (window.maximized, "desktop-maximized"),
                (window.folded, "desktop-folded"),
                (window.closed, "desktop-closed"),
            ];
            for (on, flag) in flags {
                if on {
                    each = format!("{each}, {}", text(flag));
                }
            }
            told.push(each);
        }
        text_with("desktop-states", &Args::new().with("states", told.join("; ")))
    }

    /// Gives each bean grid launched a grid of its own, and drops those of the windows closed for good.
    fn keep_grids(&mut self) {
        let launched: Vec<String> = self
            .desktop
            .launched
            .iter()
            .filter(|launched| launched.kind == BEAN_KIND)
            .map(|launched| launched.key.clone())
            .collect();
        self.grids
            .retain(|key, _| key == "json" || key == "bean" || launched.contains(key));
        for key in launched {
            self.grids.entry(key).or_insert_with(opened_grid);
        }
    }

    /// The title of window `key`, of its kind for a window the launcher opened.
    fn title(&self, key: &str) -> String {
        let kind = self
            .desktop
            .launched
            .iter()
            .find(|launched| launched.key == key)
            .map_or(key, |launched| launched.kind.as_str());
        text(&format!("desktop-{}", if kind == BEAN_KIND { "bean" } else { kind }))
    }
}

fn pane_name(pane: &DesktopPane) -> String {
    pane.name
        .clone()
        .unwrap_or_else(|| text("antilia-desktop-default-pane"))
}

fn pixels(value: Option<u32>) -> String {
    value.map_or_else(|| "?".to_owned(), |value| value.to_string())
}

/// `told` with its first letter small, as it goes inside a sentence.
fn lowered(told: &str) -> String {
    let mut letters = told.chars();
    letters
        .next()
        .map_or_else(String::new, |first| first.to_lowercase().chain(letters).collect())
}

/// The page.
pub struct DesktopPage;

impl DataPage for DesktopPage {
    type Params = ();
    type State = Office;
    type Data = Grids;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Office> {
        let mut desktop = DesktopState::default();
        desktop.name_default_pane(text("desktop-pane-grids"));
        let dropdowns = desktop.add_pane(text("desktop-pane-dropdowns"));
        let window = |key: &str, (x, y), (width, height), pane: &str| WindowState {
            key: key.to_owned(),
            x: Some(x),
            y: Some(y),
            width: Some(width),
            height: Some(height),
            minimized: key == KEYBOARD,
            pane: pane.to_owned(),
            ..WindowState::default()
        };
        desktop.windows = vec![
            window("json", JSON_AT, GRID, ""),
            window("bean", BEAN_AT, GRID, ""),
            window("dropdowns", JSON_AT, (DROPDOWNS_WIDTH, GRID.1), &dropdowns),
            window(KEYBOARD, KEYBOARD_AT, KEYBOARD_SIZE, "0"),
        ];
        Ok(Office {
            frame: Frame::of(cx),
            desktop,
            grids: ["json", "bean"].map(|key| (key.to_owned(), opened_grid())).into(),
            dropdowns: Dropdowns::default(),
        })
    }

    async fn load(office: &Office, cx: &PageContext<'_>) -> Result<Grids> {
        let reading = grid_options().reading();
        let records = UserRecords::shared();
        let mut users = BTreeMap::new();
        for (key, grid) in &office.grids {
            let shown = reading
                .load_with_footer(&records, grid.table(), &UsersFooter, cx)
                .await?;
            users.insert(key.clone(), shown);
        }
        Ok(Grids { users })
    }

    async fn load_for_event(office: &Office, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Grids>> {
        // The grid of a window is at `desktop:<key>:users`; the other windows' grids are not asked.
        let Some(key) = target.segments().nth(1) else {
            return Ok(None);
        };
        let Some(grid) = office.grids.get(key) else {
            return Ok(None);
        };
        let path = format!("desktop:{key}:users");
        let users = grid_options().rows_for_event(grid, &path, target, cx).await?;
        Ok(users.map(|users| Grids {
            users: BTreeMap::from([(key.to_owned(), users)]),
        }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(DesktopView {
            layout: demo(page.frame.notifications, Demo::shown_by("desktop.rs")),
            copying: Copying,
            options: Form::new(desktop_view::Options {
                taskbar: Dropdown::new(InState(lens!(Office => desktop.taskbar)), |_: &View| {
                    TaskbarSide::ALL.to_vec()
                })
                .renderer((
                    |side: &TaskbarSide| side.name().to_owned(),
                    |side: &TaskbarSide| text(&format!("desktop-taskbar-{}", side.name())),
                ))
                .required()
                .on_update("change", |_: &mut View, cx: &mut EventContext<'_>| {
                    cx.add(&DESKTOP);
                    cx.add(&STATES);
                }),
                open_keyboard: WidgetButton::new(|_: &View| {
                    ButtonOptions::new(text("desktop-open-keyboard"))
                        .icon(font_awesome::KEYBOARD)
                        .size(ButtonSize::Small)
                })
                .on("click", |page: &mut View, cx: &mut EventContext<'_>| {
                    page.desktop.activate(KEYBOARD);
                    DesktopAt::new(&DESKTOP).activate(cx, KEYBOARD);
                    cx.add(&STATES);
                }),
            })
            .handle(OPTIONS),
            desktop: Desktop::new(InState(lens!(Office => desktop)))
                .window(
                    DesktopWindow::new("json")
                        .title("desktop-json")
                        .icon(JSON_ICON)
                        .at(JSON_AT.0, JSON_AT.1)
                        .size(GRID.0, GRID.1)
                        .min_size(LEAST.0, LEAST.1)
                        .closable(true),
                )
                .window(
                    DesktopWindow::new("bean")
                        .title("desktop-bean")
                        .icon(BEAN_ICON)
                        .at(BEAN_AT.0, BEAN_AT.1)
                        .size(GRID.0, GRID.1)
                        .min_size(LEAST.0, LEAST.1)
                        .closable(true),
                )
                .window(
                    DesktopWindow::new("dropdowns")
                        .title("desktop-dropdowns")
                        .icon(DROPDOWNS_ICON)
                        .at(JSON_AT.0, JSON_AT.1)
                        .size(DROPDOWNS_WIDTH, GRID.1)
                        .min_size(LEAST.0, LEAST.1)
                        .closable(true)
                        .pane("1"),
                )
                .window(
                    DesktopWindow::new(KEYBOARD)
                        .title("desktop-keyboard")
                        .icon(font_awesome::KEYBOARD)
                        .at(KEYBOARD_AT.0, KEYBOARD_AT.1)
                        .size(KEYBOARD_SIZE.0, KEYBOARD_SIZE.1)
                        .min_size(320, 200)
                        .closable(true)
                        .minimized(true)
                        .asks(false),
                )
                .kind(
                    DesktopWindow::new("notes")
                        .title("desktop-notes")
                        .icon(NOTES_ICON)
                        .at(200, 40)
                        .size(360, 240),
                )
                .kind(
                    DesktopWindow::new(BEAN_KIND)
                        .title("desktop-bean")
                        .icon(BEAN_ICON)
                        .at(96, 56)
                        .size(GRID.0, GRID.1)
                        .min_size(LEAST.0, LEAST.1),
                )
                .launched("opened")
                .on_change(|page: &mut View, cx: &mut EventContext<'_>| {
                    page.keep_grids();
                    cx.add(&OPTIONS);
                    cx.add(&STATES);
                })
                .with_children(desktop_view::Desktop {
                    json: json_users("json"),
                    bean: bean_users("bean"),
                    dropdowns: Container::new(desktop_view::desktop::Dropdowns {
                        form: Form::new(desktop_view::desktop::dropdowns::Form {
                            size: Dropdown::new(InState(lens!(Office => dropdowns.size)), sizes)
                                .required()
                                .on_update("change", told),
                            country: Dropdown::new(InState(lens!(Office => dropdowns.country)), |_: &View| countries())
                                .renderer((
                                    |code: &Option<String>| code.clone().unwrap_or_default(),
                                    |code: &Option<String>| code.as_deref().map_or_else(String::new, names::country),
                                ))
                                .groups(|code: &Option<String>| {
                                    code.as_deref().map(|code| {
                                        text(if COMMON_COUNTRIES.contains(&code) {
                                            "country-common"
                                        } else {
                                            "country-others"
                                        })
                                    })
                                })
                                .configure(|options| options.placeholder = Some(text("country-none")))
                                .on_update("change", told),
                            skills: MultiDropdown::new(InState(lens!(Office => dropdowns.skills)), |_: &View| {
                                SKILLS.map(str::to_owned).to_vec()
                            })
                            .renderer((|skill: &String| skill.clone(), |skill: &String| skill_name(skill)))
                            .on_update("change", told),
                            languages: MultiDropdown::new(InState(lens!(Office => dropdowns.languages)), |_: &View| {
                                LANGUAGES.map(|(code, _)| code.to_owned()).to_vec()
                            })
                            .renderer((
                                |code: &String| code.clone(),
                                |code: &String| names::own_name(code).to_owned(),
                            ))
                            .configure(|options| {
                                options.placeholder = Some(text("languages-none"));
                                options.filter_threshold = Some(0);
                            })
                            .on_update("change", told),
                            disabled: Dropdown::new(InState(lens!(Office => dropdowns.disabled)), sizes)
                                .enabled_when(|_: &View| false),
                            send: Button::new(|page: &mut View, cx: &mut EventContext<'_>| {
                                cx.info(text_with(
                                    "sent",
                                    &Args::new().with("choices", page.dropdowns.choices()),
                                ));
                                cx.add_inside(&DESKTOP, "dropdowns");
                                cx.add(&NOTIFICATIONS);
                            }),
                        }),
                        choices: Label::new(|page: &View| page.dropdowns.choices()).with_markup_id(),
                    })
                    .with_markup_id(),
                    keyboard: Container::empty(),
                    opened: ListView::new(
                        |page: &View| {
                            page.desktop
                                .launched
                                .iter()
                                .map(|launched| launched.key.clone())
                                .collect::<Vec<_>>()
                        },
                        |key: String| {
                            let notes = key.starts_with("notes-");
                            desktop_view::desktop::Opened {
                                notes: Label::new(|_: &View| text("desktop-notes-text"))
                                    .visible_when(move |_: &View| notes),
                                bean: bean_users(&key).visible_when(move |_: &View| !notes),
                            }
                        },
                    ),
                })
                .handle(DESKTOP),
            states: Label::new(|page: &View| page.states()).handle(STATES),
        })
    }
}

fn sizes(_: &View) -> Vec<String> {
    SIZES.map(str::to_owned).to_vec()
}

/// Tells the choices of the drop-downs by Ajax.
fn told(_: &mut View, cx: &mut EventContext<'_>) {
    cx.add_inside(&DESKTOP, "dropdowns:choices");
}
