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

const FIRST_GALLERY_ITEM: &str = "dashboard";

const APPLICATION: &str = "cases:application_case:application";

const DOCUMENT: &str = "cases:application_case:document";

const APPLICATION_STATUS: &str = "cases:application_case:application_status";

/// The recent documents, each its key and the number of its lines, `{key}-lines` in the texts.
const RECENT: [(&str, usize); 3] = [("notes", 3), ("todo", 2), ("report", 3)];

const UNTITLED: &str = "untitled";

const MAX_LINES: usize = 12;

const MAX_UNDO: usize = 20;

const ZOOMS: [u16; 5] = [80, 90, 100, 125, 150];

const NORMAL_ZOOM: usize = 2;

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

const APPLICATION_MENU: &[Entry] = &[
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

/// A line of a recent document, by the key of the document and its place there: written in the page's language.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub document: String,
    pub index: usize,
}

/// The document the application's menu edits: the key of its name and its lines.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub name: String,
    pub lines: Vec<Line>,
}

impl Document {
    /// The recent document `key`, with all its lines.
    fn recent(key: &str) -> Self {
        let count = RECENT
            .iter()
            .find(|(recent, _)| *recent == key)
            .map_or(0, |(_, count)| *count);
        Self {
            name: key.to_owned(),
            lines: (0..count)
                .map(|index| Line {
                    document: key.to_owned(),
                    index,
                })
                .collect(),
        }
    }
}

/// What the server did with the document, which the application's status says.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Done {
    /// An item that only says it was chosen, by its path, and whether the page was loaded anew.
    Chose(Vec<String>, bool),
    Created(String),
    Opened(String, usize),
    Saved(String, usize),
    Exported(String, String, usize),
    Undone(String),
    Redone(String),
    Cut(Line),
    Copied(Line),
    Pasted(Line),
    Zoomed(u16),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MenusDemo {
    pub frame: Frame,
    pub case: String,
    pub section: String,
    pub document: Document,
    pub undone: Vec<Document>,
    pub redone: Vec<Document>,
    pub clipboard: Option<Line>,
    pub zoom: usize,
    pub application: Option<Done>,
    pub settings: Option<Choice>,
    pub view: String,
    pub vertical: bool,
    pub design: Design,
    pub inline: bool,
    pub hover: bool,
    pub gallery: Vec<String>,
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
            document: Document::recent(RECENT[0].0),
            zoom: NORMAL_ZOOM,
            view: FIRST_VIEW.to_owned(),
            design: Design::Pills,
            gallery: vec![FIRST_GALLERY_ITEM.to_owned(); DESIGNS.len() * 2],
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
            .items(items(APPLICATION_MENU, &[], &|entry, path| told(entry, path)))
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
                            .items(items(APPLICATION_MENU, &[], &|entry, path| edited(entry, path)))
                            .with_markup_id(),
                        document: Written
                            .append_attribute(
                                "class",
                                |state: &MenusDemo| format!("menus-demo__document--zoom-{}", state.zoom),
                                " ",
                            )
                            .with_markup_id(),
                        application_status: Told.with_markup_id(),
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
            if entry.icon.is_empty() {
                item
            } else {
                item.icon(MenuIcon::svg_trusted(entry.icon))
            }
        })
        .collect()
}

fn told(entry: &'static Entry, path: Vec<String>) -> MenuItem<MenusDemo> {
    let request = matches!(entry.kind, Kind::Request);
    match entry.kind {
        Kind::Page => MenuItem::link(entry.key, "/"),
        Kind::Off => MenuItem::event(entry.key, |_: &mut MenusDemo, _: &mut EventContext<'_>| {})
            .enabled_when(|_: &MenusDemo| false),
        _ => MenuItem::event(entry.key, move |state: &mut MenusDemo, cx: &mut EventContext<'_>| {
            state.settings = Some(Choice {
                path: path.clone(),
                request,
            });
            if !request {
                cx.add(SETTINGS_STATUS);
            }
        }),
    }
}

/// An item of the application's menu, which edits the document on the server.
fn edited(entry: &'static Entry, path: Vec<String>) -> MenuItem<MenusDemo> {
    let key = entry.key;
    match entry.kind {
        Kind::Page => MenuItem::link(key, "/"),
        Kind::Request => MenuItem::event(key, move |state: &mut MenusDemo, _: &mut EventContext<'_>| {
            state.start_again();
            state.application = Some(Done::Chose(path.clone(), true));
        }),
        _ => MenuItem::event(key, move |state: &mut MenusDemo, cx: &mut EventContext<'_>| {
            state.application = Some(state.edit(key, &path));
            cx.add(APPLICATION);
            cx.add(DOCUMENT);
            cx.add(APPLICATION_STATUS);
        })
        .enabled_when(move |state: &MenusDemo| state.can(key)),
    }
}

impl MenusDemo {
    /// Whether the application's item `key` can act on the document as it is.
    fn can(&self, key: &str) -> bool {
        match key {
            "undo" => !self.undone.is_empty(),
            "redo" => !self.redone.is_empty(),
            "cut" | "copy" => !self.document.lines.is_empty(),
            "paste" => self.clipboard.is_some() && self.document.lines.len() < MAX_LINES,
            "zoom-in" => self.zoom + 1 < ZOOMS.len(),
            "zoom-out" => self.zoom > 0,
            _ => true,
        }
    }

    /// Does what the application's item `key`, at `path`, does to the document.
    fn edit(&mut self, key: &str, path: &[String]) -> Done {
        let name = self.document.name.clone();
        let lines = self.document.lines.len();
        match key {
            "new" => {
                self.change(Document {
                    name: UNTITLED.to_owned(),
                    lines: Vec::new(),
                });
                Done::Created(self.document.name.clone())
            }
            "notes" | "todo" | "report" => {
                self.change(Document::recent(key));
                Done::Opened(self.document.name.clone(), self.document.lines.len())
            }
            "save" => Done::Saved(name, lines),
            "pdf" | "csv" => Done::Exported(name, key.to_owned(), lines),
            "undo" | "redo" => {
                let (from, to) = if key == "undo" {
                    (&mut self.undone, &mut self.redone)
                } else {
                    (&mut self.redone, &mut self.undone)
                };
                if let Some(document) = from.pop() {
                    to.push(std::mem::replace(&mut self.document, document));
                }
                if key == "undo" {
                    Done::Undone(self.document.name.clone())
                } else {
                    Done::Redone(self.document.name.clone())
                }
            }
            "cut" => {
                let mut document = self.document.clone();
                let line = document.lines.pop().unwrap_or_default();
                self.change(document);
                self.clipboard = Some(line.clone());
                Done::Cut(line)
            }
            "copy" => {
                let line = self.document.lines.last().cloned().unwrap_or_default();
                self.clipboard = Some(line.clone());
                Done::Copied(line)
            }
            "paste" => {
                let line = self.clipboard.clone().unwrap_or_default();
                let mut document = self.document.clone();
                document.lines.push(line.clone());
                self.change(document);
                Done::Pasted(line)
            }
            "zoom-in" | "zoom-out" => {
                self.zoom = if key == "zoom-in" {
                    (self.zoom + 1).min(ZOOMS.len() - 1)
                } else {
                    self.zoom.saturating_sub(1)
                };
                Done::Zoomed(ZOOMS[self.zoom])
            }
            _ => Done::Chose(path.to_vec(), false),
        }
    }

    /// Makes `document` the one edited, the one before the first to undo.
    fn change(&mut self, document: Document) {
        self.undone.push(std::mem::replace(&mut self.document, document));
        if self.undone.len() > MAX_UNDO {
            self.undone.remove(0);
        }
        self.redone.clear();
    }

    /// The document and its view as the page starts them.
    fn start_again(&mut self) {
        self.document = Document::recent(RECENT[0].0);
        self.undone.clear();
        self.redone.clear();
        self.clipboard = None;
        self.zoom = NORMAL_ZOOM;
    }
}

/// The text of `line` in the page's language.
fn line_text(line: &Line, cx: &RenderContext<'_>) -> Result<String> {
    let lines = cx.text(&format!("{}-lines", line.document))?;
    Ok(lines.lines().nth(line.index).unwrap_or_default().to_owned())
}

/// The document as the page shows it: its name, then its lines.
struct Written;

impl Component<MenusDemo> for Written {
    fn render(&self, markup: &Markup, state: &MenusDemo, cx: &mut RenderContext<'_>) -> Result<()> {
        let document = &state.document;
        let body = if document.lines.is_empty() {
            cx.text("document-empty")?
        } else {
            let lines = document
                .lines
                .iter()
                .map(|line| line_text(line, cx))
                .collect::<Result<Vec<_>>>()?;
            lines.join("\n")
        };
        let text = format!("{}\n\n{body}", cx.text(&document.name)?);
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// What the application's status says the server did.
struct Told;

impl Component<MenusDemo> for Told {
    fn render(&self, markup: &Markup, state: &MenusDemo, cx: &mut RenderContext<'_>) -> Result<()> {
        let named = |key: &str, cx: &RenderContext<'_>| -> Result<Args> { Ok(Args::new().with("name", cx.text(key)?)) };
        let (key, args) = match &state.application {
            None => ("application-start", Args::new()),
            Some(Done::Chose(path, request)) => {
                let labels = path.iter().map(|key| cx.text(key)).collect::<Result<Vec<_>>>()?;
                let key = if *request { "linked" } else { "chose" };
                (key, Args::new().with("path", labels.join(" › ")))
            }
            Some(Done::Created(name)) => ("created", named(name, cx)?),
            Some(Done::Opened(name, lines)) => ("opened", named(name, cx)?.with("lines", *lines)),
            Some(Done::Saved(name, lines)) => ("saved", named(name, cx)?.with("lines", *lines)),
            Some(Done::Exported(name, format, lines)) => (
                "exported",
                named(name, cx)?.with("format", cx.text(format)?).with("lines", *lines),
            ),
            Some(Done::Undone(name)) => ("undone", named(name, cx)?),
            Some(Done::Redone(name)) => ("redone", named(name, cx)?),
            Some(Done::Cut(line)) => ("cut-line", Args::new().with("line", line_text(line, cx)?)),
            Some(Done::Copied(line)) => ("copied", Args::new().with("line", line_text(line, cx)?)),
            Some(Done::Pasted(line)) => ("pasted", Args::new().with("line", line_text(line, cx)?)),
            Some(Done::Zoomed(percent)) => ("zoomed", Args::new().with("percent", *percent)),
        };
        let text = cx.text_with(key, &args)?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

fn gallery(key: &str, orientation: Orientation) -> Menu<MenusDemo> {
    let design = DESIGNS
        .into_iter()
        .find(|design| name(*design) == key)
        .unwrap_or_default();
    let index = DESIGNS.iter().position(|each| *each == design).unwrap_or_default();
    let (list, index) = match orientation {
        Orientation::Horizontal => ("top_designs", index),
        Orientation::Vertical => ("side_designs", DESIGNS.len() + index),
    };
    let menu = format!("cases:gallery_case:{list}:{key}:menu");
    Menu::new()
        .items(items(SIDEBAR, &[], &|entry, _| {
            let item = entry.key;
            let menu = menu.clone();
            MenuItem::event(item, move |state: &mut MenusDemo, cx: &mut EventContext<'_>| {
                if let Some(chosen) = state.gallery.get_mut(index) {
                    item.clone_into(chosen);
                }
                cx.add(menu.clone());
            })
            .current_when(move |state: &MenusDemo| state.gallery.get(index).is_some_and(|chosen| chosen == item))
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
