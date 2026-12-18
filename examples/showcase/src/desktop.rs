//! The desktop, `/desktop`: the grids, the drop-downs and the keys in windows over the page, in two panes, a launcher
//! of notes and of lists of people, and what the server knows of them told below.

use antilia_widgets::desktop::{DesktopAt, DesktopPane};
use antilia_widgets::table::{AntiliaTable, TableData, TableState};
use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, ButtonSize, Desktop, DesktopState, DesktopWindow, Dropdown, MultiDropdown,
    NotifyExt, TaskbarSide, font_awesome,
};
use bails::form::Level;
use bails::{
    Args, Button, Component, ComponentExt, Container, DataPage, EventContext, Form, InState, Label, ListView, Loaded,
    PageContext, Result, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::bean_grid::MAX_SEARCH;
use crate::catalog::Demo;
use crate::dropdown::{SIZES, SKILLS, countries, skill_name};
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::json_grid::{GridOptions, search_look};
use crate::names;
use crate::users::{self, User, UserRecords, UsersFooter};
use crate::users_grid;

#[template("desktop.html")]
struct DesktopView;

/// The size the windows of the grids start with, in pixels.
const GRID: (u32, u32) = (900, 460);

/// The width the window of the drop-downs starts with, as high as the grids'.
const DROPDOWNS_WIDTH: u32 = 700;

/// The people a list the launcher opens shows.
const PEOPLE: usize = 8;

/// The height of the bodies of the grids, in pixels.
const BODY_HEIGHT: i32 = 260;

/// The page's state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Office {
    /// The frame's.
    pub frame: Frame,
    /// The desktop's: its windows, its panes, its taskbar.
    pub desktop: DesktopState,
    /// The JSON grid's.
    pub json_users: TableState<String>,
    /// The bean grid's.
    pub bean_users: TableState<String>,
    /// The size chosen.
    pub size: String,
    /// The country chosen.
    pub country: Option<String>,
    /// The skills chosen.
    pub skills: Vec<String>,
}

impl Default for Office {
    fn default() -> Self {
        Self {
            frame: Frame::default(),
            desktop: DesktopState::default(),
            json_users: TableState::default(),
            bean_users: TableState::default(),
            size: "M".into(),
            country: Some("DE".into()),
            skills: vec!["rust".into(), "bails".into()],
        }
    }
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

/// The users' grid of the JSON grid and the Bean grid, in a window.
fn windowed<C>(table: AntiliaTable<View, User, String, C>) -> AntiliaTable<View, User, String, C> {
    users_grid::grid(table, &grid_options()).search_with(MAX_SEARCH, search_look())
}

/// The users the grids show.
pub struct Grids {
    /// The JSON grid's.
    pub json_users: TableData<User>,
    /// The bean grid's.
    pub bean_users: TableData<User>,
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
        for key in ["json", "bean", "dropdowns", "keyboard"] {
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

    /// The title of window `key`, of its kind for a window the launcher opened.
    fn title(&self, key: &str) -> String {
        let kind = self
            .desktop
            .launched
            .iter()
            .find(|launched| launched.key == key)
            .map_or(key, |launched| launched.kind.as_str());
        text(&format!("desktop-{kind}"))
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
        desktop.add_pane(text("desktop-pane-dropdowns"));
        Ok(Office {
            frame: Frame::of(cx),
            desktop,
            ..Office::default()
        })
    }

    async fn load(office: &Office, cx: &PageContext<'_>) -> Result<Grids> {
        let reading = grid_options().reading();
        let records = UserRecords::shared();
        Ok(Grids {
            json_users: reading
                .load_with_footer(&records, &office.json_users, &UsersFooter, cx)
                .await?,
            bean_users: reading
                .load_with_footer(&records, &office.bean_users, &UsersFooter, cx)
                .await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(DesktopView {
            layout: demo(page.frame.notifications, Demo::shown_by("desktop.rs")),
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
                    cx.add("desktop");
                    cx.add("states");
                }),
                open_keyboard: WidgetButton::new(|_: &View| {
                    ButtonOptions::new(text("desktop-open-keyboard"))
                        .icon(font_awesome::KEYBOARD)
                        .size(ButtonSize::Small)
                })
                .on("click", |page: &mut View, cx: &mut EventContext<'_>| {
                    page.desktop.activate("keyboard");
                    DesktopAt::new("desktop").activate(cx, "keyboard");
                    cx.add("states");
                }),
            })
            .with_markup_id(),
            desktop: Desktop::new(InState(lens!(Office => desktop)))
                .window(
                    DesktopWindow::new("json")
                        .title("desktop-json")
                        .icon(font_awesome::FILE_CODE)
                        .at(16, 16)
                        .size(GRID.0, GRID.1),
                )
                .window(
                    DesktopWindow::new("bean")
                        .title("desktop-bean")
                        .icon(font_awesome::TABLE)
                        .at(56, 56)
                        .size(GRID.0, GRID.1),
                )
                .window(
                    DesktopWindow::new("dropdowns")
                        .title("desktop-dropdowns")
                        .icon(font_awesome::SQUARE_CARET_DOWN)
                        .at(16, 16)
                        .size(DROPDOWNS_WIDTH, GRID.1)
                        .pane("1"),
                )
                .window(
                    DesktopWindow::new("keyboard")
                        .title("desktop-keyboard")
                        .icon(font_awesome::KEYBOARD)
                        .at(560, 16)
                        .size(640, 620)
                        .min_size(320, 200)
                        .closable(true)
                        .minimized(true)
                        .asks(false),
                )
                .kind(
                    DesktopWindow::new("notes")
                        .title("desktop-notes")
                        .icon(font_awesome::NOTE_STICKY)
                        .at(200, 40)
                        .size(360, 240),
                )
                .kind(
                    DesktopWindow::new("people")
                        .title("desktop-people")
                        .icon(font_awesome::USERS)
                        .at(240, 80)
                        .size(320, 300)
                        .asks(false),
                )
                .launched("opened")
                .on_change(|_: &mut View, cx: &mut EventContext<'_>| {
                    cx.add("options");
                    cx.add("states");
                })
                .with_children(desktop_view::Desktop {
                    json: Container::new(desktop_view::desktop::Json {
                        users: windowed(
                            AntiliaTable::new(InState(lens!(Office => json_users)), |page: &View| {
                                &page.data().json_users
                            })
                            .columns(desktop_view::desktop::json::Users {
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
                        ),
                    }),
                    bean: Container::new(desktop_view::desktop::Bean {
                        users: windowed(
                            AntiliaTable::new(InState(lens!(Office => bean_users)), |page: &View| {
                                &page.data().bean_users
                            })
                            .columns(desktop_view::desktop::bean::Users {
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
                        ),
                    }),
                    dropdowns: Form::new(desktop_view::desktop::Dropdowns {
                        size: Dropdown::new(InState(lens!(Office => size)), |_: &View| {
                            SIZES.map(str::to_owned).to_vec()
                        })
                        .required(),
                        country: Dropdown::new(InState(lens!(Office => country)), |_: &View| countries())
                            .renderer((
                                |code: &Option<String>| code.clone().unwrap_or_default(),
                                |code: &Option<String>| code.as_deref().map_or_else(String::new, names::country),
                            ))
                            .configure(|options| options.placeholder = Some(text("country-none"))),
                        skills: MultiDropdown::new(InState(lens!(Office => skills)), |_: &View| {
                            SKILLS.map(str::to_owned).to_vec()
                        })
                        .renderer((|skill: &String| skill.clone(), |skill: &String| skill_name(skill))),
                        send: Button::new(|page: &mut View, cx: &mut EventContext<'_>| {
                            cx.notify(
                                Level::Success,
                                text_with("desktop-sent", &Args::new().with("choices", page.choices())),
                            );
                            cx.add("desktop:dropdowns");
                        }),
                    }),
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
                                notes: Container::empty().visible_when(move |_: &View| notes),
                                people: Container::new(desktop_view::desktop::opened::People {
                                    person: ListView::new(
                                        |_: &View| {
                                            users::found("")
                                                .into_iter()
                                                .take(PEOPLE)
                                                .map(|user| user.id)
                                                .collect::<Vec<_>>()
                                        },
                                        |id: u32| desktop_view::desktop::opened::people::Person {
                                            name: Label::new(move |_: &View| {
                                                users::user(id).map_or_else(String::new, |user| {
                                                    format!("{} {}", user.first_name, user.last_name)
                                                })
                                            }),
                                        },
                                    ),
                                })
                                .visible_when(move |_: &View| !notes),
                            }
                        },
                    ),
                }),
            states: Label::new(|page: &View| page.states()).with_markup_id(),
        })
    }
}

impl Office {
    /// The drop-downs' choices in words.
    fn choices(&self) -> String {
        let country = self.country.as_deref().map_or_else(|| text("nothing"), names::country);
        let skills: Vec<String> = self.skills.iter().map(|skill| skill_name(skill)).collect();
        let skills = if skills.is_empty() {
            text("nothing")
        } else {
            skills.join(", ")
        };
        text_with(
            "desktop-choices",
            &Args::new()
                .with("size", self.size.clone())
                .with("country", country)
                .with("skills", skills),
        )
    }
}
