//! Advanced Widgets' desktop (#418): windows over the page that are not modal, a taskbar, and panes, the places of the
//! windows kept in the page state.
//!
//! The windows are the children of the desktop's element in the template, each a window: its `bails:id` is the
//! window's key, and its element, the window's content, which holds the window's components. The server writes each
//! into a window of Advanced Widgets' markup, `section.antilia-window` with its title bar, its body and its handles,
//! in the order the windows are stacked, then the taskbar, which Advanced Widgets' `desktop.css` draws as it is.
//! [`DesktopWindow`] gives a window its title, its icon, where it starts and what the user may do with it.
//!
//! ```html
//! <div bails:id="desktop">
//!   <div bails:id="notes"><textarea></textarea></div>
//!   <div bails:id="users"><table bails:id="table"></table></div>
//!   <div bails:id="opened"><div bails:id="note">…</div></div>
//! </div>
//! ```
//!
//! A child that is a list, named by [`Desktop::launched`], holds the windows the launcher of the taskbar opens, a row
//! for each, keyed as the window: kinds of windows the page registers with [`Desktop::kind`]. Closing one of them
//! takes it out of the state. A handler closes one, or one of the page's own, with [`DesktopState::close`] and
//! [`DesktopAt::close`].
//!
//! The desktop keeps where its windows are, how large, whether minimized, maximized, folded or closed and in which
//! pane, the panes, the one shown, the window in front, the side of the taskbar and whether the desktop fills the page
//! in a [`DesktopState`] of the page state, which it reaches through a lens. The module `desktop.js` moves, resizes and
//! stacks the windows in the browser and sends the server what the user changed as the desktop's event `change`; the
//! server checks it, keeps it, and runs [`Desktop::on_change`]. A window the launcher opens comes by the event
//! `launch`, which renders it into the desktop by Ajax, and leaves by the event `dispose`.
//!
//! Without JavaScript, the windows show where the style sheet puts them, stacked as the state keeps them, those
//! minimized, closed or in another pane hidden.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::future::ready;
use std::panic::Location;
use std::sync::Arc;

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::form::FormPart;
use bails::handle::Address;
use bails::markup::{Element, ElementKind};
use bails::{
    Announcement, Answer, Args, BoxFuture, Child, Children, Component, ComponentPath, Error, ErrorKind, Event,
    EventContext, Given, Head, Lens, Markup, Model, Named, Params, RenderContext, ResourceContext, Result,
    WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::icon::Icon;
use crate::look::{Look, Part, WidgetLook};
use crate::shared::{child_id, visible, warn_unknown};
use crate::{assets, modules};

/// The event the module sends with what the user changed: the fields `windows`, `panes`, `pane`, `front`,
/// `taskbar` and `expanded`.
pub const CHANGE_EVENT: &str = "change";

/// The event the launcher sends to open a window of the kind in the field `kind`, in the pane of the field `pane`.
pub const LAUNCH_EVENT: &str = "launch";

/// The event the module sends as a window the launcher opened is closed, named in the field `window`.
pub const DISPOSE_EVENT: &str = "dispose";

/// The function of the module that brings a window to the front, which [`DesktopAt::activate`] calls.
pub const ACTIVATE_CALL: &str = "antilia-desktop-activate";

/// The function of the module that closes a window without asking, which [`DesktopAt::close`] calls.
pub const CLOSE_CALL: &str = "antilia-desktop-close";

/// The id of the pane every desktop has, which cannot be removed.
pub const DEFAULT_PANE: &str = "0";

/// The most pixels of a place or a size the browser sends.
pub const MOST_PIXELS: u32 = 10_000;

/// The most panes a desktop has.
pub const MOST_PANES: usize = 12;

/// The most characters of the name of a pane.
pub const MOST_PANE_NAME: usize = 40;

/// The most windows the launcher opens at once.
pub const MOST_LAUNCHED: usize = 24;

/// The most bytes of a field of the event `change`.
const MOST_FIELD: usize = 64 * 1024;

/// The most digits of the id of a pane.
const MOST_PANE_ID: usize = 4;

/// The child of the desktop that is its taskbar, which an update renders again.
const TASKBAR: &str = "-taskbar";

/// What names the area of the windows, into which a window the launcher opens goes.
const AREA: &str = "-area";

/// What the module puts the title of the window into, in the question asked before it closes.
const WINDOW_PLACEHOLDER: &str = "{window}";

/// What the module puts the name of the pane into, in the title of the dialog renaming it.
const PANE_PLACEHOLDER: &str = "{pane}";

/// Where the name of a new pane has its number, filled in by the module.
const NUMBER_PLACEHOLDER: &str = "{number}";

/// The smallest size of a window that says none.
const MIN_WIDTH: u32 = 180;
const MIN_HEIGHT: u32 = 100;

/// The element of a window, around its content.
static WINDOW_MARKUP: Markup = Markup::new(
    "",
    Element::new("section", &[], ElementKind::Normal),
    &[],
    "a window of antilia-widgets' desktop",
);

/// The element of the taskbar.
static TASKBAR_MARKUP: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the taskbar of antilia-widgets' desktop",
);

macro_rules! icon {
    ($($path:literal),+) => {
        icon!(attributes ""; $($path),+)
    };
    (attributes $attributes:literal; $($path:literal),+) => {
        concat!(
            r#"<svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true" focusable="false""#,
            $attributes,
            ">",
            $(r#"<path d=""#, $path, r#"" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,)+
            "</svg>"
        )
    };
}

const MINIMIZE_ICON: &str = icon!("M5 18h14");
const MAXIMIZE_ICON: &str = icon!(attributes r#" data-icon="maximize""#; "M5 5h14v14H5z");
const MAXIMIZE_HIDDEN_ICON: &str = icon!(attributes r#" data-icon="maximize" display="none""#; "M5 5h14v14H5z");
const RESTORE_ICON: &str = icon!(attributes r#" data-icon="restore""#; "M9 9h10v10H9z", "M5 15V5h10");
const RESTORE_HIDDEN_ICON: &str =
    icon!(attributes r#" data-icon="restore" display="none""#; "M9 9h10v10H9z", "M5 15V5h10");
const CLOSE_ICON: &str = icon!("M6 6l12 12", "M18 6L6 18");
const PANE_ICON: &str = icon!("M13 5h7v14h-7", "M4 12h10", "M10 8l4 4-4 4");
const GRIP_ICON: &str = icon!(
    "M9 6h.01",
    "M15 6h.01",
    "M9 12h.01",
    "M15 12h.01",
    "M9 18h.01",
    "M15 18h.01"
);
const MENU_ICON: &str = icon!("M4 7h16", "M4 12h16", "M4 17h16");
const LAUNCHER_ICON: &str = icon!("M5 5h14v14H5z", "M12 9v6", "M9 12h6");
const ADD_ICON: &str = icon!("M12 6v12", "M6 12h12");
const RENAME_ICON: &str = icon!("M5 19h4L18 10l-4-4-9 9z", "M12 8l4 4");
const REMOVE_ICON: &str = icon!("M5 7h14", "M10 7V5h4v2", "M7 7l1 12h8l1-12");
const GRID_ICON: &str = icon!("M4 4h6v6H4z", "M14 4h6v6h-6z", "M4 14h6v6H4z", "M14 14h6v6h-6z");
const COLUMNS_ICON: &str = icon!("M4 4h6v16H4z", "M14 4h6v16h-6z");
const ROWS_ICON: &str = icon!("M4 4h16v6H4z", "M4 14h16v6H4z");
const CASCADE_ICON: &str = icon!("M3 3h10v7H3z", "M7 7h10v7H7z", "M11 11h10v9H11z");
const EXPAND_ICON: &str =
    icon!(attributes r#" data-icon="expand""#; "M4 10V4h6", "M14 4h6v6", "M20 14v6h-6", "M10 20H4v-6");
const EXPAND_HIDDEN_ICON: &str =
    icon!(attributes r#" data-icon="expand" display="none""#; "M4 10V4h6", "M14 4h6v6", "M20 14v6h-6", "M10 20H4v-6");
const COLLAPSE_ICON: &str =
    icon!(attributes r#" data-icon="collapse""#; "M10 4v6H4", "M14 4v6h6", "M20 14h-6v6", "M4 14h6v6");
const COLLAPSE_HIDDEN_ICON: &str =
    icon!(attributes r#" data-icon="collapse" display="none""#; "M10 4v6H4", "M14 4v6h6", "M20 14h-6v6", "M4 14h6v6");

/// The edges and corners a window is resized by.
const HANDLES: [&str; 8] = ["n", "s", "e", "w", "ne", "nw", "se", "sw"];

/// How the tiling buttons lay the windows out, and their icons.
const TILINGS: [(&str, &str); 4] = [
    ("grid", GRID_ICON),
    ("columns", COLUMNS_ICON),
    ("rows", ROWS_ICON),
    ("cascade", CASCADE_ICON),
];

/// The texts the module reads from the desktop's element, by the names of their attributes.
const MODULE_TEXTS: [(&str, &str); 12] = [
    ("data-text-maximize", "antilia-desktop-maximize"),
    ("data-text-restore", "antilia-desktop-restore"),
    ("data-text-expand", "antilia-desktop-expand"),
    ("data-text-collapse", "antilia-desktop-collapse"),
    ("data-text-menu", "antilia-desktop-menu"),
    ("data-text-open-windows", "antilia-desktop-open-windows"),
    ("data-text-closed-windows", "antilia-desktop-closed-windows"),
    ("data-text-move-to-pane", "antilia-desktop-move-to-pane"),
    ("data-text-move-to-new-pane", "antilia-desktop-move-to-new-pane"),
    ("data-text-default-pane", "antilia-desktop-default-pane"),
    ("data-text-new-pane", "antilia-desktop-new-pane"),
    ("data-text-new-window", "antilia-desktop-new-window"),
];

/// The side of the desktop its taskbar is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskbarSide {
    /// Below the windows.
    #[default]
    Bottom,
    /// Above them.
    Top,
    /// On their left.
    Left,
    /// On their right.
    Right,
}

/// The buttons of the panes on the taskbar of a [`Desktop`], and what the user may do with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Panes {
    /// No buttons: the user stays on the pane shown.
    Hidden,
    /// Buttons that show a pane; the user neither adds, renames nor removes one.
    Fixed,
    /// Buttons that show a pane, and the user adds, renames and removes them.
    #[default]
    Editable,
}

impl TaskbarSide {
    /// Every side, in the order the page offers them.
    pub const ALL: [TaskbarSide; 4] = [Self::Bottom, Self::Top, Self::Left, Self::Right];

    /// Its name in the markup and in the event `change`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// The side named `name`.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|side| side.name() == name)
    }

    fn vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Where a window is and what the user did with it; `None` for a place or a size where the window's
/// [`DesktopWindow`] says, or where the style sheet puts it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    /// The window's key.
    pub key: String,
    /// Its left edge in the area of the windows, in pixels.
    pub x: Option<u32>,
    /// Its top edge.
    pub y: Option<u32>,
    /// Its width.
    pub width: Option<u32>,
    /// Its height.
    pub height: Option<u32>,
    /// Whether it is minimized to the taskbar.
    pub minimized: bool,
    /// Whether it fills the area.
    pub maximized: bool,
    /// Whether it is folded to its title bar.
    pub folded: bool,
    /// Whether it is closed, to be opened again from the menu of the taskbar.
    pub closed: bool,
    /// The id of its pane; empty for the one it starts in.
    pub pane: String,
}

/// A pane of the desktop, whose windows show while it is shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopPane {
    /// Its id, digits: [`DEFAULT_PANE`] for the default one.
    pub id: String,
    /// Its name; the default pane without one is called by the widget text `antilia-desktop-default-pane`.
    pub name: Option<String>,
}

/// A window the launcher opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchedWindow {
    /// Its key, the kind and a number: `notes-3`.
    pub key: String,
    /// The name of its kind.
    pub kind: String,
}

/// What the desktop keeps in the page state: see [the module](self).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopState {
    /// The windows whose state the desktop knows, from the one at the back to the one in front.
    pub windows: Vec<WindowState>,
    /// The panes; none but the default one when empty.
    pub panes: Vec<DesktopPane>,
    /// The id of the pane shown; the default one when it names none.
    pub pane: String,
    /// The key of the window in front.
    pub front: Option<String>,
    /// The side of the taskbar.
    pub taskbar: TaskbarSide,
    /// Whether the desktop fills the page.
    pub expanded: bool,
    /// The windows the launcher opened.
    pub launched: Vec<LaunchedWindow>,
    /// The number the last window the launcher opened has.
    pub next: u32,
}

impl DesktopState {
    /// The panes, the default one first.
    pub fn panes(&self) -> Vec<DesktopPane> {
        let mut panes = self.panes.clone();
        if panes.first().is_none_or(|first| first.id != DEFAULT_PANE) {
            panes.retain(|pane| pane.id != DEFAULT_PANE);
            panes.insert(
                0,
                DesktopPane {
                    id: DEFAULT_PANE.to_owned(),
                    name: None,
                },
            );
        }
        panes
    }

    /// The id of the pane shown.
    pub fn shown_pane(&self) -> &str {
        if self.panes().iter().any(|pane| pane.id == self.pane) {
            &self.pane
        } else {
            DEFAULT_PANE
        }
    }

    /// Names the default pane.
    pub fn name_default_pane(&mut self, name: impl Into<String>) {
        self.panes = self.panes();
        self.panes[0].name = Some(name.into());
    }

    /// Adds a pane named `name`, and gives its id.
    pub fn add_pane(&mut self, name: impl Into<String>) -> String {
        self.panes = self.panes();
        let id = self
            .panes
            .iter()
            .filter_map(|pane| pane.id.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let id = id.to_string();
        self.panes.push(DesktopPane {
            id: id.clone(),
            name: Some(name.into()),
        });
        id
    }

    /// The state the desktop knows of window `key`.
    pub fn window(&self, key: &str) -> Option<&WindowState> {
        self.windows.iter().find(|window| window.key == key)
    }

    /// Brings window `key` to the front: opened again when closed, restored when minimized, its pane shown. For a page's
    /// `init`; a handler calls [`DesktopAt::activate`], which tells the browser too.
    pub fn activate(&mut self, key: &str) {
        let index = match self.windows.iter().position(|window| window.key == key) {
            Some(index) => index,
            None => {
                self.windows.push(WindowState {
                    key: key.to_owned(),
                    pane: self.shown_pane().to_owned(),
                    ..WindowState::default()
                });
                self.windows.len() - 1
            }
        };
        let mut window = self.windows.remove(index);
        window.closed = false;
        window.minimized = false;
        if window.pane.is_empty() {
            window.pane = self.shown_pane().to_owned();
        }
        self.pane = window.pane.clone();
        self.windows.push(window);
        self.front = Some(key.to_owned());
    }

    /// Closes window `key`: one the launcher opened leaves the state, one of the page's own is marked closed, to be
    /// opened again from the menu of the taskbar. The window behind it comes to the front. For a page's `init`; a
    /// handler calls [`DesktopAt::close`], which tells the browser too.
    pub fn close(&mut self, key: &str) {
        if self.launched.iter().any(|launched| launched.key == key) {
            self.launched.retain(|launched| launched.key != key);
            self.windows.retain(|window| window.key != key);
        } else if let Some(window) = self.windows.iter_mut().find(|window| window.key == key) {
            window.closed = true;
        } else {
            self.windows.insert(
                0,
                WindowState {
                    key: key.to_owned(),
                    closed: true,
                    ..WindowState::default()
                },
            );
        }
        if self.front.as_deref() == Some(key) {
            self.front = None;
        }
    }
}

/// What a window is called, how it looks, where it starts and what the user may do with it, for the window of the
/// desktop's child of its key, or for the windows of a kind the launcher opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopWindow {
    key: Cow<'static, str>,
    title: Option<Cow<'static, str>>,
    icon: Option<Icon>,
    x: Option<u32>,
    y: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
    min_width: u32,
    min_height: u32,
    closable: bool,
    minimizable: bool,
    maximizable: bool,
    foldable: bool,
    resizable: bool,
    minimized: bool,
    pane: Option<Cow<'static, str>>,
    asks: bool,
}

impl DesktopWindow {
    /// The window `key`, or the kind of windows `key`: titled by the text of its key, minimized, maximized, folded
    /// and resized, not closed, in the default pane, and asking before it closes with changes.
    pub fn new(key: impl Into<Cow<'static, str>>) -> Self {
        Self {
            key: key.into(),
            title: None,
            icon: None,
            x: None,
            y: None,
            width: None,
            height: None,
            min_width: MIN_WIDTH,
            min_height: MIN_HEIGHT,
            closable: false,
            minimizable: true,
            maximizable: true,
            foldable: true,
            resizable: true,
            minimized: false,
            pane: None,
            asks: true,
        }
    }

    /// The key of its title among the page's texts.
    pub fn title(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.title = Some(key.into());
        self
    }

    /// Its icon, in its title bar and on its button of the taskbar.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Where it starts, in pixels from the top left corner of the area of the windows.
    pub fn at(mut self, x: u32, y: u32) -> Self {
        self.x = Some(x.min(MOST_PIXELS));
        self.y = Some(y.min(MOST_PIXELS));
        self
    }

    /// How large it starts.
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.width = Some(width.clamp(1, MOST_PIXELS));
        self.height = Some(height.clamp(1, MOST_PIXELS));
        self
    }

    /// Its smallest size.
    pub fn min_size(mut self, width: u32, height: u32) -> Self {
        self.min_width = width.clamp(1, MOST_PIXELS);
        self.min_height = height.clamp(1, MOST_PIXELS);
        self
    }

    /// Whether the user closes it, to open it again from the menu of the taskbar.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Whether the user minimizes it.
    pub fn minimizable(mut self, minimizable: bool) -> Self {
        self.minimizable = minimizable;
        self
    }

    /// Whether the user maximizes it.
    pub fn maximizable(mut self, maximizable: bool) -> Self {
        self.maximizable = maximizable;
        self
    }

    /// Whether the user folds it to its title bar.
    pub fn foldable(mut self, foldable: bool) -> Self {
        self.foldable = foldable;
        self
    }

    /// Whether the user resizes it.
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Whether it starts minimized.
    pub fn minimized(mut self, minimized: bool) -> Self {
        self.minimized = minimized;
        self
    }

    /// The id of the pane it starts in.
    pub fn pane(mut self, pane: impl Into<Cow<'static, str>>) -> Self {
        self.pane = Some(pane.into());
        self
    }

    /// Whether closing it with changes asks first, and so does leaving the page: a field the user changed, or
    /// `data-modified` in it saying so, with the rules of the [tabs](crate::tabs#closing); closing it anyway puts its
    /// fields back.
    pub fn asks(mut self, asks: bool) -> Self {
        self.asks = asks;
        self
    }

    /// Its key.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn title_key(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.key)
    }

    /// The pane it starts in, the default one when `panes` lacks its own.
    fn first_pane(&self, panes: &[DesktopPane]) -> &str {
        self.pane
            .as_deref()
            .filter(|pane| panes.iter().any(|known| known.id == *pane))
            .unwrap_or(DEFAULT_PANE)
    }

    /// Its state as it starts.
    fn initial(&self, key: &str, panes: &[DesktopPane]) -> WindowState {
        WindowState {
            key: key.to_owned(),
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            minimized: self.minimized && self.minimizable,
            pane: self.first_pane(panes).to_owned(),
            ..WindowState::default()
        }
    }

    /// Its state as kept, what it may not be left out, its place and size where the state has none.
    fn kept(&self, kept: &WindowState, panes: &[DesktopPane], launched: bool) -> WindowState {
        let pane = if panes.iter().any(|pane| pane.id == kept.pane) {
            kept.pane.clone()
        } else if kept.pane.is_empty() {
            self.first_pane(panes).to_owned()
        } else {
            DEFAULT_PANE.to_owned()
        };
        WindowState {
            key: kept.key.clone(),
            x: kept.x.or(self.x),
            y: kept.y.or(self.y),
            width: kept.width.or(self.width),
            height: kept.height.or(self.height),
            minimized: kept.minimized && self.minimizable,
            maximized: kept.maximized && self.maximizable,
            folded: kept.folded && self.foldable,
            closed: kept.closed && !launched,
            pane,
        }
    }
}

type Handler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

type Title<S> = Box<dyn Fn(&S, &str) -> Option<String> + Send + Sync>;

/// The title of window `key`: the one `title` gives, else the text of `spec`.
fn title_of<S>(
    title: Option<&Title<S>>,
    state: &S,
    cx: &RenderContext<'_>,
    key: &str,
    spec: &DesktopWindow,
) -> Result<String> {
    match title.and_then(|title| title(state, key)) {
        Some(title) => Ok(title),
        None => cx.text(spec.title_key()),
    }
}

/// Advanced Widgets' desktop: see [the module](self).
///
/// ```
/// use antilia_widgets::desktop::{Desktop, DesktopState, DesktopWindow};
/// use bails::lens;
///
/// #[derive(Default)]
/// struct Office {
///     desktop: DesktopState,
/// }
///
/// let desktop = Desktop::new(lens!(Office => desktop))
///     .window(DesktopWindow::new("notes").at(16, 16).size(360, 240).closable(true))
///     .kind(DesktopWindow::new("note").title("new-note").size(300, 200))
///     .launched("opened");
/// # let _ = desktop;
/// ```
pub struct Desktop<S, L, C = ()> {
    state: L,
    windows: Vec<DesktopWindow>,
    kinds: Vec<DesktopWindow>,
    launched: Option<&'static str>,
    tiling: bool,
    expandable: bool,
    movable_taskbar: bool,
    menu: bool,
    panes: Panes,
    look: WidgetLook<S>,
    title: Option<Title<S>>,
    on_change: Option<Handler<S>>,
    children: C,
}

impl<S, L: Lens<S, Target = DesktopState>> Desktop<S, L> {
    /// A desktop that keeps its state where `state` points.
    pub fn new(state: L) -> Self {
        Self {
            state,
            windows: Vec::new(),
            kinds: Vec::new(),
            launched: None,
            tiling: true,
            expandable: true,
            movable_taskbar: true,
            menu: true,
            panes: Panes::default(),
            look: WidgetLook::default(),
            title: None,
            on_change: None,
            children: (),
        }
    }
}

impl<S, L, C> Desktop<S, L, C> {
    /// The same desktop, whose windows are the components of `children`, as the `#[template]` macro writes them.
    pub fn with_children<D>(self, children: D) -> Desktop<S, L, D> {
        Desktop {
            state: self.state,
            windows: self.windows,
            kinds: self.kinds,
            launched: self.launched,
            tiling: self.tiling,
            expandable: self.expandable,
            movable_taskbar: self.movable_taskbar,
            menu: self.menu,
            panes: self.panes,
            look: self.look,
            title: self.title,
            on_change: self.on_change,
            children,
        }
    }

    /// The same desktop, whose window of the key of `window` is as `window` says. A key no window has is
    /// logged as a warning (#1707).
    pub fn window(mut self, window: DesktopWindow) -> Self {
        self.windows.retain(|known| known.key != window.key);
        self.windows.push(window);
        self
    }

    /// The same desktop, whose launcher opens windows of the kind `kind`, keyed by its key and a number; a key that
    /// is no id of letters, digits, `_` and `-` is left out, and logged as a warning (#1707).
    #[track_caller]
    pub fn kind(mut self, kind: DesktopWindow) -> Self {
        if is_id(&kind.key) {
            self.kinds.retain(|known| known.key != kind.key);
            self.kinds.push(kind);
        } else {
            let problem = "the key of a kind has letters, digits, `_` and `-` alone, so it is left out";
            warn_unknown(Location::caller().file(), "kind", &kind.key, problem);
        }
        self
    }

    /// The same desktop, whose child `id`, a list, holds the windows the launcher opens, a row for each.
    pub fn launched(mut self, id: &'static str) -> Self {
        self.launched = Some(id);
        self
    }

    /// The same desktop, with or without the buttons of the taskbar that tile and cascade the windows.
    pub fn tiling(mut self, tiling: bool) -> Self {
        self.tiling = tiling;
        self
    }

    /// The same desktop, with or without the button that lets it fill the page.
    pub fn expandable(mut self, expandable: bool) -> Self {
        self.expandable = expandable;
        self
    }

    /// The same desktop, whose taskbar the user drags to another side, or not.
    pub fn movable_taskbar(mut self, movable: bool) -> Self {
        self.movable_taskbar = movable;
        self
    }

    /// The same desktop, with or without the menu of its windows on the taskbar.
    pub fn menu(mut self, menu: bool) -> Self {
        self.menu = menu;
        self
    }

    /// The same desktop, whose taskbar shows its panes as `panes` says: [`Panes::Editable`] when it is not called.
    pub fn panes(mut self, panes: Panes) -> Self {
        self.panes = panes;
        self
    }

    /// The same desktop, whose parts take the classes of the look `look` gives from the page's state.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }

    /// The same desktop, whose window's title, in its title bar and on the taskbar, is what `title` gives for its key,
    /// a launched one's too, else the text of its [`DesktopWindow::title`]. A handler that changes it calls
    /// [`DesktopAt::retitle`].
    pub fn title(mut self, title: impl Fn(&S, &str) -> Option<String> + Send + Sync + 'static) -> Self {
        self.title = Some(Box::new(title));
        self
    }

    /// Runs `handler` once what the user changed, or a window launched or disposed, is in the page state.
    pub fn on_change(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_change = Some(Arc::new(handler));
        self
    }
}

impl<S, L, C> WithChildren for Desktop<S, L, C> {
    type Children = C;
}

/// A window the desktop shows: its key, what it is, its state and its content.
struct Placed<'a, S> {
    key: String,
    spec: Cow<'a, DesktopWindow>,
    launched: bool,
    window: WindowState,
    content: Child<'a, S>,
}

/// A window found among the desktop's children: its key, what it is, whether the launcher opened it, its content.
type Found<'a, S> = (String, Cow<'a, DesktopWindow>, bool, Child<'a, S>);

impl<S, L, C> Desktop<S, L, C>
where
    L: Lens<S, Target = DesktopState>,
    C: Children<S>,
{
    fn kept(&self, state: &S) -> DesktopState {
        self.state.get(state).cloned().unwrap_or_default()
    }

    fn spec_of(&self, key: &str) -> Cow<'_, DesktopWindow> {
        self.windows
            .iter()
            .find(|window| window.key == key)
            .map_or_else(|| Cow::Owned(DesktopWindow::new(key.to_owned())), Cow::Borrowed)
    }

    fn kind_of(&self, launched: &LaunchedWindow) -> Cow<'_, DesktopWindow> {
        self.kinds
            .iter()
            .find(|kind| kind.key == launched.kind)
            .map_or_else(|| Cow::Owned(DesktopWindow::new(launched.kind.clone())), Cow::Borrowed)
    }

    /// The windows shown, from the back to the front: those the state does not know in the order of the markup, each
    /// list's rows in its place, then those it knows in its order, so that one it brought to the front is in front.
    /// Configured below the desktop's path `at`, when it is known.
    fn placed<'a>(
        &'a self,
        at: Option<&ComponentPath>,
        markup: &'a Markup,
        state: &S,
        kept: &DesktopState,
    ) -> Vec<Placed<'a, S>> {
        let panes = kept.panes();
        let mut found: Vec<Option<Found<'a, S>>> = Vec::new();
        for child in markup.children() {
            let Some(component) = self.children.get(child.id()) else {
                continue;
            };
            if !visible(component, at, child.id(), state) {
                continue;
            }
            if self.launched == Some(child.id()) {
                for launched in &kept.launched {
                    if let Some(row) = component
                        .child(child, state, &launched.key)
                        .filter(|row| visible(row.component(), at, &launched.key, state))
                    {
                        found.push(Some((launched.key.clone(), self.kind_of(launched), true, row)));
                    }
                }
                continue;
            }
            found.push(Some((
                child.id().to_owned(),
                self.spec_of(child.id()),
                false,
                Child::borrowed(component, child),
            )));
        }
        let mut known = Vec::with_capacity(kept.windows.len());
        for window in &kept.windows {
            let at = found
                .iter()
                .position(|each| each.as_ref().is_some_and(|(key, ..)| *key == window.key));
            if let Some((key, spec, launched, content)) = at.and_then(|at| found[at].take()) {
                let window = spec.kept(window, &panes, launched);
                known.push(Placed {
                    key,
                    spec,
                    launched,
                    window,
                    content,
                });
            }
        }
        let mut placed = Vec::with_capacity(found.len());
        for (key, spec, launched, content) in found.into_iter().flatten() {
            let window = spec.initial(&key, &panes);
            placed.push(Placed {
                key,
                spec,
                launched,
                window,
                content,
            });
        }
        placed.append(&mut known);
        placed
    }

    /// Whether `key` names a window of the desktop at `at`.
    fn knows(&self, at: &ComponentPath, key: &str, state: &S, kept: &DesktopState) -> bool {
        if kept.launched.iter().any(|launched| launched.key == key) {
            return true;
        }
        self.launched != Some(key)
            && key != TASKBAR
            && self
                .children
                .get(key)
                .is_some_and(|component| visible(component, Some(at), key, state))
    }

    /// Whether `key` names a window the launcher opened that is closed since: the browser may still send it.
    fn is_gone(&self, at: &ComponentPath, key: &str, state: &S, kept: &DesktopState) -> bool {
        let opened = self.kinds.iter().any(|kind| {
            key.strip_prefix(kind.key.as_ref())
                .and_then(|rest| rest.strip_prefix('-'))
                .and_then(|number| number.parse::<u32>().ok())
                .is_some_and(|number| (1..=kept.next).contains(&number))
        });
        opened && !self.knows(at, key, state, kept)
    }

    fn spec_for(&self, key: &str, kept: &DesktopState) -> (Cow<'_, DesktopWindow>, bool) {
        match kept.launched.iter().find(|launched| launched.key == key) {
            Some(launched) => (self.kind_of(launched), true),
            None => (self.spec_of(key), false),
        }
    }

    fn changed(&self, state: &mut S, cx: &mut EventContext<'_>) {
        cx.keep_page();
        if let Some(handler) = &self.on_change {
            handler(state, cx);
        }
    }

    fn state_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut DesktopState> {
        self.state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the desktop is not there"))
    }

    /// Takes what the user changed: see [`CHANGE_EVENT`].
    fn change(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let fields = event.form();
        let mut desktop = self.kept(state);
        if let Some(panes) = fields.get("panes") {
            desktop.panes = sent_panes(panes)?;
        }
        let panes = desktop.panes();
        if let Some(pane) = fields.get("pane") {
            if !panes.iter().any(|known| known.id == pane) {
                return Err(bad(format!("the desktop has no pane `{pane}`")));
            }
            desktop.pane = pane.to_owned();
        }
        if let Some(windows) = fields.get("windows") {
            let sent: Vec<SentWindow> = parsed(windows, "windows")?;
            let mut seen = HashSet::new();
            let mut windows = Vec::with_capacity(sent.len());
            let mut disposed = Vec::new();
            for window in sent {
                if self.is_gone(cx.path(), &window.key, state, &desktop) {
                    continue;
                }
                if !seen.insert(window.key.clone()) || !self.knows(cx.path(), &window.key, state, &desktop) {
                    return Err(bad(format!("the desktop has no window `{}`", window.key)));
                }
                if !panes.iter().any(|pane| pane.id == window.pane) {
                    return Err(bad(format!("the desktop has no pane `{}`", window.pane)));
                }
                let (spec, launched) = self.spec_for(&window.key, &desktop);
                if launched && window.closed {
                    disposed.push(window.key.clone());
                    continue;
                }
                let mut kept = window.kept(&spec)?;
                // The user closes no window that is not closable, but a handler may have.
                kept.closed &= spec.closable || desktop.window(&kept.key).is_some_and(|window| window.closed);
                windows.push(spec.kept(&kept, &panes, launched));
            }
            for old in &desktop.windows {
                if !seen.contains(&old.key) && self.knows(cx.path(), &old.key, state, &desktop) {
                    windows.insert(0, old.clone());
                }
            }
            desktop.windows = windows;
            desktop.launched.retain(|launched| !disposed.contains(&launched.key));
        }
        for window in &mut desktop.windows {
            if !panes.iter().any(|pane| pane.id == window.pane) {
                window.pane = DEFAULT_PANE.to_owned();
            }
        }
        if let Some(front) = fields.get("front") {
            desktop.front = if front.is_empty() || self.is_gone(cx.path(), front, state, &desktop) {
                None
            } else if desktop.windows.iter().any(|window| window.key == front) {
                Some(front.to_owned())
            } else {
                return Err(bad(format!("the desktop has no window `{front}` in front")));
            };
        }
        if desktop
            .front
            .as_ref()
            .is_some_and(|front| !desktop.windows.iter().any(|window| window.key == *front))
        {
            desktop.front = None;
        }
        if let Some(side) = fields.get("taskbar") {
            desktop.taskbar =
                TaskbarSide::named(side).ok_or_else(|| bad(format!("a taskbar is on no side `{side}`")))?;
        }
        if let Some(expanded) = fields.get("expanded") {
            desktop.expanded = match expanded {
                "true" => self.expandable,
                "false" => false,
                _ => return Err(bad(format!("a desktop is expanded or not, not `{expanded}`"))),
            };
        }
        let launched_before = self.kept(state).launched.len();
        let disposed = desktop.launched.len() != launched_before;
        *self.state_mut(state)? = desktop;
        if disposed {
            self.add_taskbar(cx)?;
        }
        self.changed(state, cx);
        Ok(())
    }

    fn add_taskbar(&self, cx: &mut EventContext<'_>) -> Result<()> {
        let taskbar = cx
            .path()
            .child(TASKBAR)
            .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))?;
        cx.add(taskbar.as_str());
        Ok(())
    }

    /// Opens a window of the kind the launcher asks for, and renders it into the desktop.
    fn launch(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if self.launched.is_none() {
            return Err(Error::new(ErrorKind::NotFound, "the desktop launches no windows"));
        }
        let fields = event.form();
        let name = fields.get("kind").unwrap_or_default();
        let kind = self
            .kinds
            .iter()
            .find(|kind| kind.key == name)
            .ok_or_else(|| bad(format!("the desktop launches no windows of the kind `{name}`")))?;
        let mut desktop = self.kept(state);
        if desktop.launched.len() >= MOST_LAUNCHED {
            cx.keep_page();
            return Ok(());
        }
        let panes = desktop.panes();
        let pane = fields
            .get("pane")
            .filter(|pane| panes.iter().any(|known| known.id == *pane))
            .unwrap_or(desktop.shown_pane())
            .to_owned();
        let mut number = desktop.next;
        let key = loop {
            number = number.saturating_add(1);
            let key = format!("{}-{number}", kind.key);
            if !self.knows(cx.path(), &key, state, &desktop) {
                break key;
            }
        };
        desktop.next = number;
        desktop.launched.push(LaunchedWindow {
            key: key.clone(),
            kind: kind.key.to_string(),
        });
        let mut window = kind.initial(&key, &panes);
        window.pane = pane.clone();
        desktop.windows.push(window);
        desktop.front = Some(key.clone());
        desktop.pane = pane;
        *self.state_mut(state)? = desktop;
        let path = cx.path().clone();
        let child = |id: &str| {
            path.child(id)
                .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))
        };
        cx.insert(child(&key)?.as_str(), child(AREA)?.as_str(), None);
        self.add_taskbar(cx)?;
        self.changed(state, cx);
        Ok(())
    }

    /// Takes a window the launcher opened out of the desktop, as it is closed.
    fn dispose(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let key = event.form().get("window").unwrap_or_default().to_owned();
        let mut desktop = self.kept(state);
        if self.is_gone(cx.path(), &key, state, &desktop) {
            cx.keep_page();
            return Ok(());
        }
        if !desktop.launched.iter().any(|launched| launched.key == key) {
            return Err(bad(format!("the desktop launched no window `{key}`")));
        }
        desktop.close(&key);
        *self.state_mut(state)? = desktop;
        self.add_taskbar(cx)?;
        self.changed(state, cx);
        Ok(())
    }

    /// The slot of window `id` among those shown, of the desktop at `at` when it is known.
    fn slot<'a>(&'a self, at: Option<&ComponentPath>, markup: &'a Markup, state: &S, id: &str) -> Option<Slot<'a, S>> {
        let kept = self.kept(state);
        let shown = kept.shown_pane().to_owned();
        let placed = self.placed(at, markup, state, &kept);
        let front = front_of(&placed, &kept, &shown);
        let count = placed.len();
        placed
            .into_iter()
            .enumerate()
            .find(|(_, placed)| placed.key == id)
            .map(|(index, placed)| Slot {
                active: front.as_deref() == Some(id),
                hidden: is_hidden(&placed.window, &shown),
                z: index + 1,
                pane_button: self.panes != Panes::Hidden,
                title: self.title.as_ref(),
                placed,
                count,
            })
    }
}

/// The key of the window in front: the state's when the pane shows it, else the frontmost window shown.
fn front_of<S>(placed: &[Placed<'_, S>], kept: &DesktopState, shown: &str) -> Option<String> {
    let visible = |placed: &&Placed<'_, S>| !is_hidden(&placed.window, shown);
    placed
        .iter()
        .filter(visible)
        .find(|placed| kept.front.as_deref() == Some(placed.key.as_str()))
        .or_else(|| placed.iter().rev().find(visible))
        .map(|placed| placed.key.clone())
}

fn is_hidden(window: &WindowState, shown: &str) -> bool {
    window.minimized || window.closed || window.pane != shown
}

/// The id of the element of the window at `path`, made of its content's.
fn window_id(path: &ComponentPath) -> String {
    format!("{}-window", path.markup_id())
}

fn bad(message: impl Into<Cow<'static, str>>) -> Error {
    Error::new(ErrorKind::BadRequest, message)
}

/// Whether `key` is an id of letters, digits, `_` and `-`, which a path segment may be.
fn is_id(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && !key.starts_with('-')
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn parsed<T: for<'de> Deserialize<'de>>(field: &str, name: &str) -> Result<T> {
    if field.len() > MOST_FIELD {
        return Err(bad(format!("the desktop's `{name}` is too long")));
    }
    serde_json::from_str(field).map_err(|error| bad(format!("the desktop's `{name}`: {error}")))
}

/// A window as the module sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SentWindow {
    key: String,
    x: Option<i64>,
    y: Option<i64>,
    width: Option<i64>,
    height: Option<i64>,
    #[serde(default)]
    minimized: bool,
    #[serde(default)]
    maximized: bool,
    #[serde(default)]
    folded: bool,
    #[serde(default)]
    closed: bool,
    pane: String,
}

impl SentWindow {
    /// Its state, its place within the pixels a place may have, its size within the window's smallest and the
    /// most; an error of kind [`BadRequest`](ErrorKind::BadRequest) for a place or a size out of them.
    fn kept(self, spec: &DesktopWindow) -> Result<WindowState> {
        let place = |value: Option<i64>, name: &str| -> Result<Option<u32>> {
            value
                .map(|value| {
                    u32::try_from(value)
                        .ok()
                        .filter(|value| *value <= MOST_PIXELS)
                        .ok_or_else(|| bad(format!("a window has no {name} `{value}`")))
                })
                .transpose()
        };
        let size = |value: Option<i64>, min: u32, name: &str| -> Result<Option<u32>> {
            Ok(place(value, name)?.map(|value| value.clamp(min, MOST_PIXELS)))
        };
        Ok(WindowState {
            x: place(self.x, "x")?,
            y: place(self.y, "y")?,
            width: size(self.width, spec.min_width, "width")?,
            height: size(self.height, spec.min_height, "height")?,
            key: self.key,
            minimized: self.minimized,
            maximized: self.maximized,
            folded: self.folded,
            closed: self.closed,
            pane: self.pane,
        })
    }
}

/// A pane as the module sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SentPane {
    id: String,
    name: Option<String>,
}

/// The panes the module sends, the default one first, each name trimmed, without control characters, at most
/// [`MOST_PANE_NAME`] characters long; an error of kind [`BadRequest`](ErrorKind::BadRequest) for more than
/// [`MOST_PANES`], an id that is no digits or is there twice, or no default pane first.
fn sent_panes(field: &str) -> Result<Vec<DesktopPane>> {
    let sent: Vec<SentPane> = parsed(field, "panes")?;
    if sent.is_empty() || sent.len() > MOST_PANES {
        return Err(bad("a desktop has between one and twelve panes"));
    }
    if sent[0].id != DEFAULT_PANE {
        return Err(bad("the default pane of a desktop comes first"));
    }
    let mut seen = HashSet::new();
    sent.into_iter()
        .map(|pane| {
            let digits = !pane.id.is_empty()
                && pane.id.len() <= MOST_PANE_ID
                && pane.id.bytes().all(|byte| byte.is_ascii_digit());
            if !digits || !seen.insert(pane.id.clone()) {
                return Err(bad(format!("a desktop has no pane `{}`", pane.id)));
            }
            let name = pane.name.map(|name| {
                name.chars()
                    .filter(|c| !c.is_control())
                    .collect::<String>()
                    .trim()
                    .chars()
                    .take(MOST_PANE_NAME)
                    .collect::<String>()
            });
            Ok(DesktopPane {
                id: pane.id,
                name: name.filter(|name| !name.is_empty()),
            })
        })
        .collect()
}

/// The name a pane shows: its own, or the default pane's text.
fn pane_name(pane: &DesktopPane, cx: &RenderContext<'_>) -> Result<String> {
    match &pane.name {
        Some(name) => Ok(name.clone()),
        None => cx.text("antilia-desktop-default-pane"),
    }
}

impl<S, L, C> Component<S> for Desktop<S, L, C>
where
    S: Send + Sync,
    L: Lens<S, Target = DesktopState>,
    C: Children<S>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let own = markup
            .element()
            .is_some_and(|element| markup.has_tag() && element.kind() != ElementKind::Void);
        if !own || cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a Desktop needs an element of its own that holds its windows",
                    markup.location()
                ),
            ));
        }
        for window in self.windows.iter().filter(|window| markup.find(&window.key).is_none()) {
            warn_unknown(
                markup.location(),
                "window",
                &window.key,
                "the desktop has no such window",
            );
        }
        let kept = self.kept(state);
        let look = self.look.get(state, cx);
        self.look.mark(state, cx);
        let side = kept.taskbar;
        cx.append_attribute(
            "class",
            &format!(
                "{} antilia-desktop-taskbar-{}",
                look.classes(&[Part::DESKTOP]),
                side.name()
            ),
            " ",
        );
        cx.set_attribute("data-antilia-desktop", side.name());
        cx.set_attribute("data-pane", kept.shown_pane());
        if self.movable_taskbar {
            cx.set_flag("data-movable-taskbar");
        }
        if kept.expanded && self.expandable {
            cx.set_flag("data-expanded");
        }
        if self.panes == Panes::Editable {
            cx.set_flag("data-editable-panes");
        }
        for (attribute, key) in MODULE_TEXTS {
            let text = cx.text(key)?;
            cx.set_attribute(attribute, &text);
        }
        let rename = cx.text_with(
            "antilia-desktop-rename-pane-title",
            &Args::new().with("pane", PANE_PLACEHOLDER),
        )?;
        cx.set_attribute("data-text-rename-pane-title", &rename);
        let new_name = cx.text_with(
            "antilia-desktop-new-pane-name",
            &Args::new().with("number", NUMBER_PLACEHOLDER),
        )?;
        cx.set_attribute("data-text-new-pane-name", &new_name);
        for (attribute, parts) in [
            ("data-menu-class", &[Part::DESKTOP_MENU][..]),
            ("data-menu-group-class", &[Part::DESKTOP_MENU_GROUP][..]),
            ("data-menu-heading-class", &[Part::DESKTOP_MENU_GROUP_HEADING][..]),
            ("data-menu-item-class", &[Part::DESKTOP_MENU_ITEM][..]),
            ("data-task-icon-class", &[Part::DESKTOP_TASK_ICON][..]),
            ("data-task-title-class", &[Part::DESKTOP_TASK_TITLE][..]),
            ("data-pane-class", &[Part::DESKTOP_PANE][..]),
        ] {
            cx.set_attribute(attribute, &look.classes(parts));
        }
        if cx.is_enabled() {
            cx.default_ajax_attributes(CHANGE_EVENT, bails::ajax::AjaxAttributes::new().no_veil());
            for event in [CHANGE_EVENT, LAUNCH_EVENT, DISPOSE_EVENT] {
                if event == LAUNCH_EVENT && (self.launched.is_none() || self.kinds.is_empty()) {
                    continue;
                }
                let url = cx.event_url(event);
                cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{event}"), &url);
            }
        }
        let path = cx.path().clone();
        let area = path
            .child(AREA)
            .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))?
            .markup_id();
        cx.open_tag(markup);
        cx.out().markup("<div");
        cx.out().attribute("class", &look.classes(&[Part::DESKTOP_AREA]));
        cx.out().attribute("id", &area);
        cx.out().markup(">");
        let shown = kept.shown_pane().to_owned();
        let placed = self.placed(Some(cx.path()), markup, state, &kept);
        let front = front_of(&placed, &kept, &shown);
        let count = placed.len();
        for (index, placed) in placed.into_iter().enumerate() {
            let key = placed.key.clone();
            let at = placed.content.markup();
            let slot = Slot {
                active: front.as_deref() == Some(key.as_str()),
                hidden: is_hidden(&placed.window, &shown),
                z: index + 1,
                pane_button: self.panes != Panes::Hidden,
                title: self.title.as_ref(),
                placed,
                count,
            };
            cx.render_child(&key, &slot, at, state)?;
        }
        cx.out().markup("</div>");
        cx.render_child(TASKBAR, &Taskbar { desktop: self, markup }, &TASKBAR_MARKUP, state)?;
        write_dialogs(cx, &look)?;
        cx.close_tag(markup);
        Ok(())
    }

    /// Its windows and its taskbar have ids made of its own.
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if id == TASKBAR {
            return Some(Child::owned(
                Box::new(Taskbar { desktop: self, markup }),
                &TASKBAR_MARKUP,
            ));
        }
        let desktop = bails::configure::path_of(markup);
        // One its configure step hides is still there, hidden, for an answer that names it, as when it is launched.
        let slot = self
            .slot(desktop.as_ref(), markup, state, id)
            .or_else(|| self.slot(None, markup, state, id))?;
        let at = slot.placed.content.markup();
        Some(Child::owned(Box::new(slot), at))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let kept = self.kept(state);
        let at = bails::configure::path_of(markup);
        let keys: Vec<String> = self
            .placed(at.as_ref(), markup, state, &kept)
            .into_iter()
            .map(|placed| placed.key)
            .collect();
        for key in keys {
            if let Some(slot) = self.slot(at.as_ref(), markup, state, &key) {
                let at = slot.placed.content.markup();
                visit(&key, Child::owned(Box::new(slot), at))?;
            }
        }
        Ok(())
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = match event.name() {
            CHANGE_EVENT => self.change(event, state, cx),
            LAUNCH_EVENT => self.launch(event, state, cx),
            DISPOSE_EVENT => self.dispose(event, state, cx),
            name => Err(Error::new(
                ErrorKind::NotFound,
                format!("the desktop takes no `{name}` events"),
            )),
        };
        Box::pin(ready(result))
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        head.script(modules::DESKTOP_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::BUTTON_CSS,
            &assets::DIALOG_CSS,
            &assets::DESKTOP_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    /// Gives the widgets in its windows its own look, if it has one.
    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.look.provide(state, given);
    }
}

impl<S, L, C> fmt::Debug for Desktop<S, L, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Desktop")
            .field("windows", &self.windows)
            .field("kinds", &self.kinds)
            .field("launched", &self.launched)
            .finish_non_exhaustive()
    }
}

/// Writes the dialogs the module shows, hidden: the one asking before a window with changes closes, and the one
/// asking for the name of a pane.
fn write_dialogs(cx: &mut RenderContext<'_>, look: &Look) -> Result<()> {
    let id = cx.path().markup_id();
    let window = Args::new().with("window", WINDOW_PLACEHOLDER);
    let confirm = Dialog {
        kind: "confirm",
        part: Part::DESKTOP_CONFIRM,
        title: cx.text_with("antilia-desktop-close-modified-title", &window)?,
        text: Some(cx.text_with("antilia-desktop-close-modified", &window)?),
        no: ("keep", cx.text("antilia-desktop-keep")?, Part::BUTTON_SECONDARY),
        yes: ("discard", cx.text("antilia-desktop-discard")?, Part::BUTTON_DANGER),
    };
    let prompt = Dialog {
        kind: "prompt",
        part: Part::DESKTOP_PROMPT,
        title: cx.text("antilia-desktop-new-pane")?,
        text: None,
        no: ("cancel", cx.text("antilia-desktop-cancel")?, Part::BUTTON_SECONDARY),
        yes: ("ok", cx.text("antilia-desktop-ok")?, Part::BUTTON_PRIMARY),
    };
    let label = cx.text("antilia-desktop-pane-name")?;
    for dialog in [confirm, prompt] {
        dialog.write(cx.out(), look, &id, &label);
    }
    Ok(())
}

/// A dialog of the desktop, hidden until the module shows it.
struct Dialog {
    kind: &'static str,
    part: Part,
    title: String,
    text: Option<String>,
    no: (&'static str, String, Part),
    yes: (&'static str, String, Part),
}

impl Dialog {
    fn write(&self, out: &mut bails::html::HtmlWriter, look: &Look, desktop: &str, label: &str) {
        let prefix = format!("{desktop}-{}", self.kind);
        out.markup("<div");
        out.attribute("class", &look.classes(&[Part::DIALOG_THEME, self.part]));
        out.attribute("data-desktop-dialog", self.kind);
        out.markup(" hidden><div");
        out.attribute("class", &look.classes(&[Part::DIALOG_OVERLAY]));
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::DIALOG, Part::DIALOG_SMALL]));
        out.markup(if self.text.is_some() {
            " role=\"alertdialog\""
        } else {
            " role=\"dialog\""
        });
        out.markup(" aria-modal=\"true\" tabindex=\"-1\"");
        out.attribute("aria-labelledby", &format!("{prefix}-title"));
        if self.text.is_some() {
            out.attribute("aria-describedby", &format!("{prefix}-text"));
        }
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::DIALOG_CONTENT]));
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::DIALOG_HEADER]));
        out.markup("><h1");
        out.attribute("class", &look.classes(&[Part::DIALOG_TITLE]));
        out.attribute("id", &format!("{prefix}-title"));
        if self.text.is_some() {
            out.attribute("data-text", &self.title);
        }
        out.markup(">");
        out.text(&self.title);
        out.markup("</h1></div><div");
        out.attribute("class", &look.classes(&[Part::DIALOG_BODY]));
        out.markup(">");
        match &self.text {
            Some(text) => {
                out.markup("<p");
                out.attribute("id", &format!("{prefix}-text"));
                out.attribute("data-text", text);
                out.markup(">");
                out.text(text);
                out.markup("</p>");
            }
            None => {
                out.markup("<div");
                out.attribute("class", &look.classes(&[Part::DESKTOP_PROMPT_FIELD]));
                out.markup("><label");
                out.attribute("for", &format!("{prefix}-input"));
                out.markup(">");
                out.text(label);
                out.markup("</label><input type=\"text\"");
                out.attribute("class", &look.classes(&[Part::DESKTOP_PROMPT_INPUT]));
                out.attribute("id", &format!("{prefix}-input"));
                out.attribute("maxlength", &MOST_PANE_NAME.to_string());
                out.markup(" autocomplete=\"off\"></div>");
            }
        }
        out.markup("</div><div");
        out.attribute("class", &look.classes(&[Part::DIALOG_FOOTER]));
        out.markup(">");
        for (name, text, variant) in [&self.no, &self.yes] {
            out.markup("<button type=\"button\"");
            out.attribute("class", &look.classes(&[Part::BUTTON, *variant, Part::BUTTON_SMALL]));
            out.attribute("data-confirm", name);
            out.markup("><span");
            out.attribute("class", &look.classes(&[Part::BUTTON_LABEL]));
            out.markup(">");
            out.text(text);
            out.markup("</span></button>");
        }
        out.markup("</div></div></div></div></div>");
    }
}

/// A window of the desktop: its content in the window's markup.
struct Slot<'a, S> {
    placed: Placed<'a, S>,
    active: bool,
    hidden: bool,
    z: usize,
    count: usize,
    pane_button: bool,
    title: Option<&'a Title<S>>,
}

/// Writes a button of a window's title bar or of the taskbar.
fn button(out: &mut bails::html::HtmlWriter, class: &str, action: &str, label: &str, icon: &'static str) {
    out.markup("<button type=\"button\"");
    out.attribute("class", class);
    out.attribute("data-action", action);
    out.attribute("title", label);
    out.attribute("aria-label", label);
    out.markup(">");
    out.markup(icon);
    out.markup("</button>");
}

fn flag(cx: &mut RenderContext<'_>, name: &'static str, on: bool) {
    if on {
        cx.set_flag(name);
    }
}

fn pixels(cx: &mut RenderContext<'_>, name: &'static str, value: Option<u32>) {
    if let Some(value) = value {
        cx.set_attribute(name, &value.to_string());
    }
}

impl<S> Component<S> for Slot<'_, S> {
    fn is_deaf(&self) -> bool {
        self.placed.content.component().is_deaf()
    }

    fn is_loadless(&self) -> bool {
        self.placed.content.component().is_loadless()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.placed.content.component().carries(handle)
    }

    fn timers(&self) -> usize {
        self.placed.content.component().timers()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Placed {
            key,
            spec,
            launched,
            window,
            content,
        } = &self.placed;
        // The content's element carries the path's id; the window's is made of it.
        let _ = cx.markup_id(markup);
        let section = window_id(cx.path());
        let look = Look::around(cx);
        let title = title_of(self.title, state, cx, key, spec)?;
        cx.set_attribute("id", &section);
        cx.set_attribute("class", &look.classes(&[Part::WINDOW]));
        cx.set_attribute("data-window", key);
        cx.set_attribute("role", "region");
        cx.set_attribute("aria-labelledby", &format!("{section}-title"));
        cx.set_attribute("tabindex", "-1");
        pixels(cx, "data-x", window.x);
        pixels(cx, "data-y", window.y);
        pixels(cx, "data-width", window.width);
        pixels(cx, "data-height", window.height);
        cx.set_attribute("data-z", &self.z.to_string());
        cx.set_attribute("data-order", &format!("{}/{}", self.z, self.count));
        cx.set_attribute("data-min-width", &spec.min_width.to_string());
        cx.set_attribute("data-min-height", &spec.min_height.to_string());
        cx.set_attribute("data-pane", &window.pane);
        flag(cx, "data-active", self.active);
        flag(cx, "data-maximized", window.maximized);
        flag(cx, "data-folded", window.folded);
        flag(cx, "data-minimized", window.minimized);
        flag(cx, "data-closed", window.closed);
        flag(cx, "hidden", self.hidden);
        flag(cx, "data-closable", spec.closable || *launched);
        flag(cx, "data-minimizable", spec.minimizable);
        flag(cx, "data-maximizable", spec.maximizable);
        flag(cx, "data-foldable", spec.foldable);
        flag(cx, "data-resizable", spec.resizable);
        flag(cx, "data-launched", *launched);
        flag(cx, "data-asks", spec.asks);
        cx.open_tag(&WINDOW_MARKUP);
        let control = look.classes(&[Part::WINDOW_CONTROL]);
        let texts = [
            cx.text("antilia-desktop-move-to-pane")?,
            cx.text("antilia-desktop-minimize")?,
            cx.text(if window.maximized {
                "antilia-desktop-restore"
            } else {
                "antilia-desktop-maximize"
            })?,
            cx.text("antilia-desktop-close")?,
        ];
        let out = cx.out();
        out.markup("<header");
        out.attribute("class", &look.classes(&[Part::WINDOW_HEADER]));
        out.markup("><span");
        out.attribute("class", &look.classes(&[Part::WINDOW_ICON]));
        out.markup(" aria-hidden=\"true\">");
        if let Some(icon) = &spec.icon {
            icon.write(out);
        }
        out.markup("</span><span");
        out.attribute("class", &look.classes(&[Part::WINDOW_TITLE]));
        out.attribute("id", &format!("{section}-title"));
        out.markup(">");
        out.text(&title);
        out.markup("</span><span");
        out.attribute("class", &look.classes(&[Part::WINDOW_CONTROLS]));
        out.markup(">");
        if self.pane_button {
            out.markup("<button type=\"button\"");
            out.attribute("class", &format!("{control} antilia-window-control-pane"));
            out.attribute("data-action", "pane");
            out.attribute("title", &texts[0]);
            out.attribute("aria-label", &texts[0]);
            out.markup(" aria-haspopup=\"menu\" aria-expanded=\"false\">");
            out.markup(PANE_ICON);
            out.markup("</button>");
        }
        if spec.minimizable {
            button(out, &control, "minimize", &texts[1], MINIMIZE_ICON);
        }
        if spec.maximizable {
            out.markup("<button type=\"button\"");
            out.attribute("class", &control);
            out.attribute("data-action", "maximize");
            out.attribute("title", &texts[2]);
            out.attribute("aria-label", &texts[2]);
            out.markup(">");
            if window.maximized {
                out.markup(MAXIMIZE_HIDDEN_ICON);
                out.markup(RESTORE_ICON);
            } else {
                out.markup(MAXIMIZE_ICON);
                out.markup(RESTORE_HIDDEN_ICON);
            }
            out.markup("</button>");
        }
        if spec.closable || *launched {
            button(
                out,
                &format!("{control} antilia-window-control-close"),
                "close",
                &texts[3],
                CLOSE_ICON,
            );
        }
        out.markup("</span></header><div");
        out.attribute("class", &look.classes(&[Part::WINDOW_BODY]));
        out.markup(">");
        content.component().render(markup, state, cx)?;
        cx.out().markup("</div>");
        if spec.resizable {
            let handle = look.classes(&[Part::WINDOW_HANDLE]);
            for side in HANDLES {
                let out = cx.out();
                out.markup("<span");
                out.attribute("class", &format!("{handle} antilia-window-handle-{side}"));
                out.attribute("data-handle", side);
                out.markup(" aria-hidden=\"true\"></span>");
            }
        }
        cx.close_tag(&WINDOW_MARKUP);
        Ok(())
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.placed.content.component().is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.placed.content.component().is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<bails::form::MessageText> {
        self.placed.content.component().field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, S>> {
        self.placed.content.component().form_submitter(event)
    }

    fn configure(&self, state: &S, configure: &mut bails::configure::Configure) {
        self.placed.content.component().configure(state, configure);
    }

    fn hears_presence(&self) -> bool {
        self.placed.content.component().hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<S>> {
        self.placed.content.component().row_presence()
    }

    fn presence(&self, state: &S, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        self.placed.content.component().presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: bails::hooks::Stage, cx: &mut bails::RenderContext<'_>) {
        self.placed.content.component().rendering(state, stage, cx);
    }

    /// The content carries the path's id, so that its window can be updated by Ajax.
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        self.placed.content.component().child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.placed.content.component().for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.placed.content.component().child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.placed
            .content
            .component()
            .for_each_closed_child(markup, state, visit)
    }

    fn on_event<'b>(
        &'b self,
        event: &'b Event,
        state: &'b mut S,
        cx: &'b mut EventContext<'_>,
    ) -> BoxFuture<'b, Result<()>> {
        self.placed.content.component().on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.placed.content.component().on_announcement(announcement);
    }

    fn on_resource<'b>(
        &'b self,
        name: &'b str,
        params: &'b Params,
        state: &'b mut S,
        cx: &'b ResourceContext<'_>,
    ) -> BoxFuture<'b, Result<Answer>> {
        self.placed.content.component().on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.placed.content.component().resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.placed.content.component().head(state, head)
    }

    fn control_id(&self, id: String) -> String {
        self.placed.content.component().control_id(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.placed.content.component().form_part()
    }

    fn feedback_panel(&self) -> Option<&bails::form::FeedbackPanel> {
        self.placed.content.component().feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.placed.content.component().type_name()
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.placed.content.component().provide(state, given);
    }
}

/// The taskbar: the desktop's child `-taskbar`, rendered into its own markup, whose texts are the desktop's.
struct Taskbar<'a, S, L, C> {
    desktop: &'a Desktop<S, L, C>,
    /// The desktop's markup.
    markup: &'a Markup,
}

impl<S, L, C> Component<S> for Taskbar<'_, S, L, C>
where
    L: Lens<S, Target = DesktopState>,
    C: Children<S>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let desktop = self.desktop;
        let _ = cx.markup_id(markup);
        let parent_path = cx.path().parent().unwrap_or_else(ComponentPath::root);
        let parent = parent_path.markup_id();
        let kept = desktop.kept(state);
        let look = desktop.look.get(state, cx);
        let side = kept.taskbar;
        let shown = kept.shown_pane().to_owned();
        cx.set_attribute("class", &look.classes(&[Part::DESKTOP_TASKBAR]));
        cx.set_attribute("role", "toolbar");
        let label = cx.text("antilia-desktop-taskbar")?;
        cx.set_attribute("aria-label", &label);
        cx.set_attribute(
            "aria-orientation",
            if side.vertical() { "vertical" } else { "horizontal" },
        );
        let placed = desktop.placed(Some(&parent_path), self.markup, state, &kept);
        let front = front_of(&placed, &kept, &shown);
        let mut tasks = Vec::with_capacity(placed.len());
        for placed in &placed {
            let section = parent_path
                .child(&placed.key)
                .map(|path| window_id(&path))
                .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))?;
            tasks.push((
                title_of(desktop.title.as_ref(), state, cx, &placed.key, &placed.spec)?,
                placed.spec.icon,
                placed.key.clone(),
                placed.window.clone(),
                section,
            ));
        }
        let mut kinds = Vec::with_capacity(desktop.kinds.len());
        if desktop.launched.is_some() {
            for kind in &desktop.kinds {
                kinds.push((cx.text(kind.title_key())?, kind.icon, kind.key.clone()));
            }
        }
        let panes = kept.panes();
        let mut names = Vec::with_capacity(panes.len());
        for pane in &panes {
            names.push((pane.id.clone(), pane_name(pane, cx)?));
        }
        let text = |key: &str| cx.text(key);
        let texts = Texts {
            move_: text("antilia-desktop-move")?,
            menu: text("antilia-desktop-menu")?,
            new_window: text("antilia-desktop-new-window")?,
            panes: text("antilia-desktop-panes")?,
            add: text("antilia-desktop-new-pane")?,
            rename: text("antilia-desktop-rename-pane")?,
            remove: text("antilia-desktop-remove-pane")?,
            tiling: [
                text("antilia-desktop-grid")?,
                text("antilia-desktop-columns")?,
                text("antilia-desktop-rows")?,
                text("antilia-desktop-cascade")?,
            ],
            expand: text(if kept.expanded {
                "antilia-desktop-collapse"
            } else {
                "antilia-desktop-expand"
            })?,
        };
        cx.open_tag(markup);
        let out = cx.out();
        if desktop.movable_taskbar {
            out.markup("<button type=\"button\"");
            out.attribute("class", &look.classes(&[Part::DESKTOP_GRIP]));
            out.attribute("data-action", "grip");
            out.attribute("title", &texts.move_);
            out.attribute("aria-label", &texts.move_);
            out.markup(" aria-keyshortcuts=\"ArrowUp ArrowDown ArrowLeft ArrowRight\">");
            out.markup(GRIP_ICON);
            out.markup("</button>");
        }
        if desktop.menu {
            out.markup("<button type=\"button\"");
            out.attribute("class", &look.classes(&[Part::DESKTOP_MENU_BUTTON]));
            out.attribute("data-action", "menu");
            out.attribute("title", &texts.menu);
            out.attribute("aria-label", &texts.menu);
            out.markup(" aria-haspopup=\"menu\" aria-expanded=\"false\">");
            out.markup(MENU_ICON);
            out.markup("</button>");
        }
        if !kinds.is_empty() {
            out.markup("<button type=\"button\"");
            out.attribute("class", &look.classes(&[Part::DESKTOP_LAUNCHER]));
            out.attribute("data-action", "launcher");
            out.attribute("title", &texts.new_window);
            out.attribute("aria-label", &texts.new_window);
            out.attribute("aria-controls", &format!("{parent}-launcher"));
            out.markup(" aria-haspopup=\"menu\" aria-expanded=\"false\">");
            out.markup(LAUNCHER_ICON);
            out.markup("</button><div");
            out.attribute("class", &look.classes(&[Part::DESKTOP_MENU]));
            out.attribute("id", &format!("{parent}-launcher"));
            out.attribute("aria-label", &texts.new_window);
            out.markup(" role=\"menu\" data-launcher hidden><div");
            out.attribute("class", &look.classes(&[Part::DESKTOP_MENU_GROUP]));
            out.markup(" role=\"group\" data-group=\"kinds\"");
            out.attribute("aria-labelledby", &format!("{parent}-launcher-kinds"));
            out.markup("><div");
            out.attribute("class", &look.classes(&[Part::DESKTOP_MENU_GROUP_HEADING]));
            out.attribute("id", &format!("{parent}-launcher-kinds"));
            out.markup(">");
            out.text(&texts.new_window);
            out.markup("</div>");
            for (title, icon, kind) in &kinds {
                out.markup("<button type=\"button\"");
                out.attribute("class", &look.classes(&[Part::DESKTOP_MENU_ITEM]));
                out.attribute("data-kind", kind);
                out.markup(" role=\"menuitem\" tabindex=\"-1\"><span");
                out.attribute("class", &look.classes(&[Part::DESKTOP_TASK_ICON]));
                out.markup(" aria-hidden=\"true\">");
                if let Some(icon) = icon {
                    icon.write(out);
                }
                out.markup("</span><span");
                out.attribute("class", &look.classes(&[Part::DESKTOP_TASK_TITLE]));
                out.markup(">");
                out.text(title);
                out.markup("</span></button>");
            }
            out.markup("</div></div>");
        }
        out.markup("<div");
        out.attribute("class", &look.classes(&[Part::DESKTOP_TASKS]));
        out.markup(">");
        for (title, icon, key, window, section) in &tasks {
            out.markup("<button type=\"button\"");
            out.attribute("class", &look.classes(&[Part::DESKTOP_TASK]));
            out.attribute("data-window", key);
            out.attribute("aria-controls", section);
            out.attribute(
                "aria-pressed",
                if front.as_deref() == Some(key.as_str()) {
                    "true"
                } else {
                    "false"
                },
            );
            out.attribute("title", title);
            if window.minimized {
                out.markup(" data-minimized");
            }
            if window.closed || window.pane != shown {
                out.markup(" hidden");
            }
            out.markup("><span");
            out.attribute("class", &look.classes(&[Part::DESKTOP_TASK_ICON]));
            out.markup(" aria-hidden=\"true\">");
            if let Some(icon) = icon {
                icon.write(out);
            }
            out.markup("</span><span");
            out.attribute("class", &look.classes(&[Part::DESKTOP_TASK_TITLE]));
            out.markup(">");
            out.text(title);
            out.markup("</span></button>");
        }
        out.markup("</div>");
        if desktop.panes != Panes::Hidden {
            out.markup("<div");
            out.attribute("class", &look.classes(&[Part::DESKTOP_PANES]));
            out.attribute("aria-label", &texts.panes);
            out.markup(" role=\"group\">");
            for (pane, name) in &names {
                out.markup("<button type=\"button\"");
                out.attribute("class", &look.classes(&[Part::DESKTOP_PANE]));
                out.attribute("data-pane", pane);
                out.attribute("title", name);
                out.attribute("aria-pressed", if *pane == shown { "true" } else { "false" });
                if desktop.panes == Panes::Editable {
                    out.attribute(
                        "aria-keyshortcuts",
                        if pane == DEFAULT_PANE { "F2" } else { "F2 Delete" },
                    );
                }
                out.markup(">");
                out.text(name);
                out.markup("</button>");
            }
            if desktop.panes == Panes::Editable {
                let action = look.classes(&[Part::DESKTOP_PANE_ACTION]);
                button(out, &action, "add-pane", &texts.add, ADD_ICON);
                button(out, &action, "rename-pane", &texts.rename, RENAME_ICON);
                button(out, &action, "remove-pane", &texts.remove, REMOVE_ICON);
            }
            out.markup("</div>");
        }
        if desktop.tiling {
            out.markup("<div");
            out.attribute("class", &look.classes(&[Part::DESKTOP_TILING]));
            out.markup(" role=\"group\">");
            let tile = look.classes(&[Part::DESKTOP_TILE]);
            for ((layout, icon), label) in TILINGS.iter().zip(&texts.tiling) {
                out.markup("<button type=\"button\"");
                out.attribute("class", &tile);
                out.attribute("data-action", "tile");
                out.attribute("data-layout", layout);
                out.attribute("title", label);
                out.attribute("aria-label", label);
                out.markup(">");
                out.markup(icon);
                out.markup("</button>");
            }
            out.markup("</div>");
        }
        if desktop.expandable {
            out.markup("<button type=\"button\"");
            out.attribute("class", &look.classes(&[Part::DESKTOP_EXPAND]));
            out.attribute("data-action", "expand");
            out.attribute("title", &texts.expand);
            out.attribute("aria-label", &texts.expand);
            out.attribute("aria-pressed", if kept.expanded { "true" } else { "false" });
            out.markup(">");
            if kept.expanded {
                out.markup(EXPAND_HIDDEN_ICON);
                out.markup(COLLAPSE_ICON);
            } else {
                out.markup(EXPAND_ICON);
                out.markup(COLLAPSE_HIDDEN_ICON);
            }
            out.markup("</button>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }
}

/// The texts of the taskbar.
struct Texts {
    move_: String,
    menu: String,
    new_window: String,
    panes: String,
    add: String,
    rename: String,
    remove: String,
    tiling: [String; 4],
    expand: String,
}

/// A desktop, which a handler tells the browser about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopAt {
    desktop: Address,
}

impl DesktopAt {
    /// The desktop `desktop` names, by its path or its [`Handle`](bails::Handle) (#1524).
    pub fn new(desktop: impl Named) -> Self {
        Self {
            desktop: desktop.address(),
        }
    }

    /// Renders window `key` and the taskbar again, as the state gives the window another [title](Desktop::title).
    /// A key that is malformed fails the event.
    pub fn retitle(&self, cx: &mut EventContext<'_>, key: &str) {
        if let Err(error) = child_id(key) {
            return cx.fail(error);
        }
        cx.add_inside(self.desktop.clone(), key);
        cx.add_inside(self.desktop.clone(), TASKBAR);
    }

    /// Brings window `key` to the front in `desktop`, the state of this desktop, and in the browser: opened again when
    /// closed, restored when minimized, its pane shown. One call for both, so that the two agree (#1734).
    pub fn activate(&self, cx: &mut EventContext<'_>, desktop: &mut DesktopState, key: &str) {
        desktop.activate(key);
        let key = key.to_owned();
        cx.call_on(self.desktop.clone(), ACTIVATE_CALL, move |id| {
            vec![id.into(), key.as_str().into()]
        });
    }

    /// Closes window `key` in `desktop`, the state of this desktop, and in the browser, without asking: one the launcher
    /// opened leaves the page, one of the page's own is hidden. The window behind it comes to the front, and the taskbar
    /// is rendered again. [`Desktop::on_change`] does not run for it. One call for both, so that the two agree (#1734).
    pub fn close(&self, cx: &mut EventContext<'_>, desktop: &mut DesktopState, key: &str) {
        desktop.close(key);
        cx.add_inside(self.desktop.clone(), TASKBAR);
        let key = key.to_owned();
        cx.call_on(self.desktop.clone(), CLOSE_CALL, move |id| {
            vec![id.into(), key.as_str().into()]
        });
    }
}
