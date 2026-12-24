//! The menus, `/menus`.

use antilia_widgets::menu::{Design, Orientation};
use antilia_widgets::{Dropdown, Icon, Menu, MenuItem, font_awesome};
use bails::{
    Args, CheckBox, Component, ComponentExt, Container, EventContext, Form, Handle, Label, ListView, Markup, Page,
    PageContext, RenderContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};

const SIDEBAR_MENU: Handle = Handle::new();
const CONTENT: Handle = Handle::new();
const PREVIEW: Handle = Handle::new();

#[template("menus.html")]
struct MenusView;

const DESIGNS: [Design; 4] = [Design::Bar, Design::Pills, Design::Underline, Design::Sidebar];

const FIRST_SECTION: &str = "welcome";

const FIRST_VIEW: &str = "sales";

const FIRST_GALLERY_ITEM: &str = "dashboard";

const APPLICATION_STATUS: Handle = Handle::new();
const SETTINGS_STATUS: Handle = Handle::new();

/// The items with a tooltip, `{key}-tooltip` in the texts.
const TOOLTIPS: [&str; 5] = ["save", "start-again", "redo", "paste", "home-page"];

#[derive(Clone, Copy)]
enum Kind {
    Ajax,
    Request,
    Page,
    Off,
    Line,
}

struct Entry {
    key: &'static str,
    icon: Option<Icon>,
    kind: Kind,
    items: &'static [Entry],
}

const fn item(key: &'static str, icon: Option<Icon>) -> Entry {
    Entry {
        key,
        icon,
        kind: Kind::Ajax,
        items: &[],
    }
}

const fn of(kind: Kind, key: &'static str, icon: Option<Icon>) -> Entry {
    Entry {
        key,
        icon,
        kind,
        items: &[],
    }
}

const fn menu(key: &'static str, icon: Option<Icon>, items: &'static [Entry]) -> Entry {
    Entry {
        key,
        icon,
        kind: Kind::Ajax,
        items,
    }
}

const LINE: Entry = of(Kind::Line, "", None);

const APPLICATION_MENU: &[Entry] = &[
    menu(
        "file",
        Some(font_awesome::FOLDER_OPEN),
        &[
            item("new", Some(font_awesome::FILE)),
            menu(
                "recent",
                None,
                &[
                    item("notes", Some(font_awesome::FILE_LINES)),
                    item("todo", Some(font_awesome::FILE_LINES)),
                    item("report", Some(font_awesome::FILE_LINES)),
                ],
            ),
            LINE,
            item("save", Some(font_awesome::FLOPPY_DISK)),
            menu(
                "export",
                Some(font_awesome::FILE_EXPORT),
                &[
                    item("pdf", Some(font_awesome::FILE_PDF)),
                    item("csv", Some(font_awesome::FILE_CSV)),
                ],
            ),
            LINE,
            of(Kind::Request, "start-again", Some(font_awesome::ARROWS_ROTATE)),
        ],
    ),
    menu(
        "edit",
        None,
        &[
            item("undo", Some(font_awesome::ROTATE_LEFT)),
            of(Kind::Off, "redo", Some(font_awesome::ROTATE_RIGHT)),
            LINE,
            item("cut", Some(font_awesome::SCISSORS)),
            item("copy", Some(font_awesome::COPY)),
            of(Kind::Off, "paste", Some(font_awesome::PASTE)),
        ],
    ),
    menu(
        "view",
        None,
        &[
            item("zoom-in", Some(font_awesome::MAGNIFYING_GLASS_PLUS)),
            item("zoom-out", Some(font_awesome::MAGNIFYING_GLASS_MINUS)),
        ],
    ),
    menu(
        "help",
        Some(font_awesome::CIRCLE_QUESTION),
        &[
            item("about", Some(font_awesome::CIRCLE_INFO)),
            LINE,
            of(Kind::Page, "home-page", Some(font_awesome::HOUSE)),
        ],
    ),
];

const NAVIGATION: &[Entry] = &[
    item("welcome", Some(font_awesome::HOUSE)),
    menu(
        "products",
        Some(font_awesome::STORE),
        &[
            item("laptops", Some(font_awesome::LAPTOP)),
            item("phones", Some(font_awesome::MOBILE_SCREEN)),
            menu(
                "accessories",
                Some(font_awesome::PLUG),
                &[item("chargers", None), item("covers", None)],
            ),
        ],
    ),
    menu(
        "services",
        Some(font_awesome::HEADSET),
        &[
            item("support", Some(font_awesome::HEADSET)),
            item("training", Some(font_awesome::GRADUATION_CAP)),
        ],
    ),
    item("company", Some(font_awesome::CIRCLE_INFO)),
];

const SIDEBAR: &[Entry] = &[
    item("dashboard", Some(font_awesome::GAUGE)),
    menu(
        "reports",
        Some(font_awesome::CHART_PIE),
        &[
            item("sales", Some(font_awesome::CHART_LINE)),
            item("inventory", Some(font_awesome::BOX_ARCHIVE)),
            menu(
                "archive",
                Some(font_awesome::CALENDAR),
                &[item("last-year", None), item("this-year", None)],
            ),
        ],
    ),
    menu(
        "people",
        Some(font_awesome::USERS),
        &[
            item("members", Some(font_awesome::USER)),
            item("roles", Some(font_awesome::USER_SHIELD)),
        ],
    ),
    item("preferences", Some(font_awesome::GEAR)),
];

/// The case and the section of the site shown, kept in the page's address.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Place {
    /// The case shown.
    pub case: Option<String>,
    /// The section the navigation is at.
    pub section: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Choice {
    pub path: Vec<String>,
    pub request: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MenusDemo {
    pub frame: Frame,
    pub case: String,
    pub section: String,
    pub application: Option<Choice>,
    pub settings: Option<Choice>,
    pub view: String,
    pub vertical: bool,
    pub design: Design,
    pub inline: bool,
    pub hover: bool,
}

impl Framed for MenusDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The menus' page.
pub struct MenusPage;

impl Page for MenusPage {
    type Params = Place;
    type State = MenusDemo;

    async fn init(place: Place, cx: &PageContext<'_>) -> Result<MenusDemo> {
        let section = place.section.filter(|section| !path_of(NAVIGATION, section).is_empty());
        let case = match (place.case, &section) {
            (Some(case), _) => case,
            (None, Some(_)) => "navigation_case".to_owned(),
            (None, None) => String::new(),
        };
        Ok(MenusDemo {
            frame: Frame::of(cx),
            case,
            section: section.unwrap_or_else(|| FIRST_SECTION.to_owned()),
            view: FIRST_VIEW.to_owned(),
            design: Design::Pills,
            ..MenusDemo::default()
        })
    }

    fn params(state: &MenusDemo) -> Option<Place> {
        Some(Place {
            case: Some(state.case.clone()).filter(|case| !case.is_empty()),
            section: Some(state.section.clone()).filter(|section| section != FIRST_SECTION),
        })
    }

    fn build(state: &MenusDemo) -> Box<dyn Component<MenusDemo>> {
        let orientation = if state.vertical {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        };
        let mut settings = Menu::new()
            .items(items(APPLICATION_MENU, &[], &|entry, path| {
                told(entry, path, SETTINGS_STATUS)
            }))
            .orientation(orientation)
            .design(state.design);
        if state.inline {
            settings = settings.inline();
        }
        if state.hover {
            settings = settings.open_on_hover();
        }
        Box::new(MenusView {
            layout: demo(state.frame.notifications, Demo::shown_by("menus.rs")),
            cases: antilia_widgets::Tabs::new("case", bails::lens!(MenusDemo => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(menus_view::Cases {
                    application_case: Container::new(menus_view::cases::ApplicationCase {
                        application: Menu::new()
                            .items(items(APPLICATION_MENU, &[], &|entry, path| {
                                told(entry, path, APPLICATION_STATUS)
                            }))
                            .with_markup_id(),
                        application_status: Trail(|state: &MenusDemo| said(&state.application, "application-start"))
                            .handle(APPLICATION_STATUS),
                    }),
                    navigation_case: Container::new(menus_view::cases::NavigationCase {
                        navigation: Menu::new()
                            .items(items(NAVIGATION, &[], &|entry, _| {
                                let key = entry.key;
                                let href = if key == FIRST_SECTION {
                                    "/menus?case=navigation_case".to_owned()
                                } else {
                                    format!("/menus?case=navigation_case&section={key}")
                                };
                                MenuItem::link(key, href).current_when(move |state: &MenusDemo| state.section == key)
                            }))
                            .design(Design::Underline)
                            .open_on_hover()
                            .with_markup_id(),
                        r#where: Trail(|state: &MenusDemo| ("at", path_of(NAVIGATION, &state.section))),
                        address: Label::text("address", |state: &MenusDemo| {
                            Args::new().with("section", state.section.clone())
                        }),
                    }),
                    sidebar_case: Container::new(menus_view::cases::SidebarCase {
                        sidebar: Menu::new()
                            .items(items(SIDEBAR, &[], &|entry, _| {
                                let key = entry.key;
                                MenuItem::event(key, move |state: &mut MenusDemo, cx: &mut EventContext<'_>| {
                                    key.clone_into(&mut state.view);
                                    cx.add(&SIDEBAR_MENU);
                                    cx.add(&CONTENT);
                                })
                                .current_when(move |state: &MenusDemo| state.view == key)
                            }))
                            .orientation(Orientation::Vertical)
                            .design(Design::Sidebar)
                            .inline()
                            .handle(SIDEBAR_MENU),
                        content: Container::new(menus_view::cases::sidebar_case::Content {
                            heading: Trail(|state: &MenusDemo| ("trail", path_of(SIDEBAR, &state.view))),
                        })
                        .handle(CONTENT),
                    }),
                    settings_case: Container::new(menus_view::cases::SettingsCase {
                        form: Form::new(menus_view::cases::settings_case::Form {
                            vertical: CheckBox::new(bails::lens!(MenusDemo => vertical)).on_update("change", redrawn),
                            design: Dropdown::new(bails::lens!(MenusDemo => design), |_: &MenusDemo| DESIGNS.to_vec())
                                .renderer((
                                    |design: &Design| name(*design).to_owned(),
                                    |design: &Design| crate::frame::text(&format!("design-{}", name(*design))),
                                ))
                                .required()
                                .on_update("change", redrawn),
                            inline: CheckBox::new(bails::lens!(MenusDemo => inline)).on_update("change", redrawn),
                            hover: CheckBox::new(bails::lens!(MenusDemo => hover)).on_update("change", redrawn),
                        }),
                        preview: Container::new(menus_view::cases::settings_case::Preview {
                            settings: settings.with_markup_id(),
                        })
                        .handle(PREVIEW),
                        settings_status: Trail(|state: &MenusDemo| said(&state.settings, "settings-start"))
                            .handle(SETTINGS_STATUS),
                    }),
                    gallery_case: Container::new(menus_view::cases::GalleryCase {
                        top_designs: ListView::new(
                            |_: &MenusDemo| DESIGNS.map(|design| name(design).to_owned()).to_vec(),
                            |key: String| menus_view::cases::gallery_case::TopDesigns {
                                name: design_name(&key),
                                menu: gallery(&key, Orientation::Horizontal).with_markup_id(),
                            },
                        ),
                        side_designs: ListView::new(
                            |_: &MenusDemo| DESIGNS.map(|design| name(design).to_owned()).to_vec(),
                            |key: String| menus_view::cases::gallery_case::SideDesigns {
                                name: design_name(&key),
                                menu: gallery(&key, Orientation::Vertical).with_markup_id(),
                            },
                        ),
                    }),
                }),
        })
    }
}

/// A text naming items by their labels, `{ $path }`.
struct Trail<F>(F);

impl<F> Component<MenusDemo> for Trail<F>
where
    F: Fn(&MenusDemo) -> (&'static str, Vec<String>) + Send + Sync,
{
    fn render(&self, markup: &Markup, state: &MenusDemo, cx: &mut RenderContext<'_>) -> Result<()> {
        let (key, path) = (self.0)(state);
        let labels = path.iter().map(|key| cx.text(key)).collect::<Result<Vec<_>>>()?;
        let text = cx.text_with(key, &Args::new().with("path", labels.join(" › ")))?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

fn said(choice: &Option<Choice>, start: &'static str) -> (&'static str, Vec<String>) {
    match choice {
        Some(choice) => (if choice.request { "linked" } else { "chose" }, choice.path.clone()),
        None => (start, Vec::new()),
    }
}

type Leaf<'a> = &'a dyn Fn(&'static Entry, Vec<String>) -> MenuItem<MenusDemo>;

fn items(entries: &'static [Entry], path: &[String], leaf: Leaf<'_>) -> Vec<MenuItem<MenusDemo>> {
    entries
        .iter()
        .map(|entry| {
            if let Kind::Line = entry.kind {
                return MenuItem::separator();
            }
            let mut here = path.to_vec();
            here.push(entry.key.to_owned());
            let item = if entry.items.is_empty() {
                leaf(entry, here)
            } else {
                MenuItem::submenu(entry.key, items(entry.items, &here, leaf))
            };
            let item = if TOOLTIPS.contains(&entry.key) {
                item.tooltip(format!("{}-tooltip", entry.key))
            } else {
                item
            };
            match entry.icon {
                Some(icon) => item.icon(icon),
                None => item,
            }
        })
        .collect()
}

/// An item of the application's menu, which the status that carries `status` tells was chosen.
fn told(entry: &'static Entry, path: Vec<String>, status: Handle) -> MenuItem<MenusDemo> {
    let request = matches!(entry.kind, Kind::Request);
    match entry.kind {
        Kind::Page => MenuItem::link(entry.key, "/"),
        Kind::Off => MenuItem::event(entry.key, |_: &mut MenusDemo, _: &mut EventContext<'_>| {})
            .enabled_when(|_: &MenusDemo| false),
        _ => MenuItem::event(entry.key, move |state: &mut MenusDemo, cx: &mut EventContext<'_>| {
            let choice = Some(Choice {
                path: path.clone(),
                request,
            });
            if status == APPLICATION_STATUS {
                state.application = choice;
            } else {
                state.settings = choice;
            }
            if !request {
                cx.add(&status);
            }
        }),
    }
}

fn gallery(key: &str, orientation: Orientation) -> Menu<MenusDemo> {
    let design = DESIGNS
        .into_iter()
        .find(|design| name(*design) == key)
        .unwrap_or_default();
    Menu::new()
        .items(items(SIDEBAR, &[], &|entry, _| {
            let item = entry.key;
            MenuItem::event(item, |_: &mut MenusDemo, cx: &mut EventContext<'_>| {
                cx.add(&SIDEBAR_MENU);
            })
            .current_when(move |_: &MenusDemo| item == FIRST_GALLERY_ITEM)
        }))
        .orientation(orientation)
        .design(design)
}

fn path_of(entries: &'static [Entry], key: &str) -> Vec<String> {
    for entry in entries {
        if let Kind::Line = entry.kind {
            continue;
        }
        if entry.key == key {
            return vec![key.to_owned()];
        }
        let inside = path_of(entry.items, key);
        if !inside.is_empty() {
            let mut path = vec![entry.key.to_owned()];
            path.extend(inside);
            return path;
        }
    }
    Vec::new()
}

fn redrawn(_state: &mut MenusDemo, cx: &mut EventContext<'_>) {
    cx.add(&PREVIEW);
}

fn name(design: Design) -> &'static str {
    match design {
        Design::Bar => "bar",
        Design::Pills => "pills",
        Design::Underline => "underline",
        Design::Sidebar => "sidebar",
    }
}

fn design_name(key: &str) -> impl Component<MenusDemo> + use<> {
    let key = format!("design-{key}");
    Label::new(move |_: &MenusDemo| crate::frame::text(&key))
}
