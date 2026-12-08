//! The menus, `/menus`.

use antilia_widgets::menu::{Design, Orientation};
use antilia_widgets::{Dropdown, Menu, MenuIcon, MenuItem};
use bails::{
    Args, CheckBox, Component, ComponentExt, Container, EventContext, Form, Label, ListView, Markup, Page, PageContext,
    RenderContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};
use crate::icons;

#[template("menus.html")]
struct MenusView;

const DESIGNS: [Design; 4] = [Design::Bar, Design::Pills, Design::Underline, Design::Sidebar];

const FIRST_SECTION: &str = "welcome";

const FIRST_VIEW: &str = "sales";

const APPLICATION_STATUS: &str = "cases:application_case:application_status";

const SETTINGS_STATUS: &str = "cases:settings_case:settings_status";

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
    icon: &'static str,
    kind: Kind,
    items: &'static [Entry],
}

const fn item(key: &'static str, icon: &'static str) -> Entry {
    Entry {
        key,
        icon,
        kind: Kind::Ajax,
        items: &[],
    }
}

const fn of(kind: Kind, key: &'static str, icon: &'static str) -> Entry {
    Entry {
        key,
        icon,
        kind,
        items: &[],
    }
}

const fn menu(key: &'static str, icon: &'static str, items: &'static [Entry]) -> Entry {
    Entry {
        key,
        icon,
        kind: Kind::Ajax,
        items,
    }
}

const LINE: Entry = of(Kind::Line, "", "");

const APPLICATION: &[Entry] = &[
    menu(
        "file",
        icons::FOLDER_OPEN,
        &[
            item("new", icons::FILE),
            menu(
                "recent",
                "",
                &[
                    item("notes", icons::FILE_LINES),
                    item("todo", icons::FILE_LINES),
                    item("report", icons::FILE_LINES),
                ],
            ),
            LINE,
            item("save", icons::SAVE),
            menu(
                "export",
                icons::EXPORT,
                &[item("pdf", icons::PDF), item("csv", icons::CSV)],
            ),
            LINE,
            of(Kind::Request, "start-again", icons::RELOAD),
        ],
    ),
    menu(
        "edit",
        "",
        &[
            item("undo", icons::UNDO),
            of(Kind::Off, "redo", icons::REDO),
            LINE,
            item("cut", icons::SCISSORS),
            item("copy", icons::COPY),
            of(Kind::Off, "paste", icons::PASTE),
        ],
    ),
    menu(
        "view",
        "",
        &[item("zoom-in", icons::ZOOM_IN), item("zoom-out", icons::ZOOM_OUT)],
    ),
    menu(
        "help",
        icons::QUESTION,
        &[
            item("about", icons::INFO),
            LINE,
            of(Kind::Page, "home-page", icons::HOME),
        ],
    ),
];

const NAVIGATION: &[Entry] = &[
    item("welcome", icons::HOME),
    menu(
        "products",
        icons::STORE,
        &[
            item("laptops", icons::LAPTOP),
            item("phones", icons::PHONE),
            menu("accessories", icons::PLUG, &[item("chargers", ""), item("covers", "")]),
        ],
    ),
    menu(
        "services",
        icons::HEADSET,
        &[item("support", icons::HEADSET), item("training", icons::CAP)],
    ),
    item("company", icons::INFO),
];

const SIDEBAR: &[Entry] = &[
    item("dashboard", icons::GAUGE),
    menu(
        "reports",
        icons::PIE,
        &[
            item("sales", icons::LINE),
            item("inventory", icons::ARCHIVE),
            menu(
                "archive",
                icons::CALENDAR,
                &[item("last-year", ""), item("this-year", "")],
            ),
        ],
    ),
    menu(
        "people",
        icons::USERS,
        &[item("members", icons::USER), item("roles", icons::USER_SHIELD)],
    ),
    item("preferences", icons::GEAR),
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
            .items(items(APPLICATION, &[], &|entry, path| {
                told(entry, path, SETTINGS_STATUS, |state| &mut state.settings)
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
                            .items(items(APPLICATION, &[], &|entry, path| {
                                told(entry, path, APPLICATION_STATUS, |state| &mut state.application)
                            }))
                            .with_markup_id(),
                        application_status: Trail(|state: &MenusDemo| said(&state.application, "application-start"))
                            .with_markup_id(),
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
                                    cx.add("cases:sidebar_case:sidebar");
                                    cx.add("cases:sidebar_case:content");
                                })
                                .current_when(move |state: &MenusDemo| state.view == key)
                            }))
                            .orientation(Orientation::Vertical)
                            .design(Design::Sidebar)
                            .inline()
                            .with_markup_id(),
                        content: Container::new(menus_view::cases::sidebar_case::Content {
                            heading: Trail(|state: &MenusDemo| ("trail", path_of(SIDEBAR, &state.view))),
                        })
                        .with_markup_id(),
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
                        .with_markup_id(),
                        settings_status: Trail(|state: &MenusDemo| said(&state.settings, "settings-start"))
                            .with_markup_id(),
                    }),
                    gallery_case: Container::new(menus_view::cases::GalleryCase {
                        top_designs: ListView::new(
                            |_: &MenusDemo| DESIGNS.map(|design| name(design).to_owned()).to_vec(),
                            |key: String| menus_view::cases::gallery_case::TopDesigns {
                                name: design_name(&key),
                                menu: gallery(&key, Orientation::Horizontal),
                            },
                        ),
                        side_designs: ListView::new(
                            |_: &MenusDemo| DESIGNS.map(|design| name(design).to_owned()).to_vec(),
                            |key: String| menus_view::cases::gallery_case::SideDesigns {
                                name: design_name(&key),
                                menu: gallery(&key, Orientation::Vertical),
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
            if entry.icon.is_empty() {
                item
            } else {
                item.icon(MenuIcon::svg_trusted(entry.icon))
            }
        })
        .collect()
}

fn told(
    entry: &'static Entry,
    path: Vec<String>,
    status: &'static str,
    choice: fn(&mut MenusDemo) -> &mut Option<Choice>,
) -> MenuItem<MenusDemo> {
    let request = matches!(entry.kind, Kind::Request);
    match entry.kind {
        Kind::Page => MenuItem::link(entry.key, "/"),
        Kind::Off => MenuItem::event(entry.key, |_: &mut MenusDemo, _: &mut EventContext<'_>| {})
            .enabled_when(|_: &MenusDemo| false),
        _ => MenuItem::event(entry.key, move |state: &mut MenusDemo, cx: &mut EventContext<'_>| {
            *choice(state) = Some(Choice {
                path: path.clone(),
                request,
            });
            if !request {
                cx.add(status);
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
            let key = entry.key;
            MenuItem::event(key, |_: &mut MenusDemo, cx: &mut EventContext<'_>| cx.keep_page())
                .current_when(move |_: &MenusDemo| key == "dashboard")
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
    cx.add("cases:settings_case:preview");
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
