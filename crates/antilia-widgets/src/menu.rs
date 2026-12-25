//! The menu (#113, #229): a menu bar along the top of a page or down its side, its drop-downs and their submenus,
//! nested as deep as one likes. The server writes it whole, in the markup of Advanced Widgets' menu, whose style
//! sheets, themes and looks draw it as they are; the module `menu.js`, Advanced Widgets' `@antilia/rendered` with
//! Bails' adapter (#400), opens and places its submenus in the browser: the keys move along the bar and up and down
//! the drop-downs, open and close them, Home and End go to the first and the last item and a letter to the next item
//! starting with it; the pointer opens them on a click, and, if the menu says so, as it rests on an item.
//!
//! # Items
//!
//! The items are built in Rust, [`MenuItem`]s, each with a key: its label is the text of its key (#11), looked up as
//! the menu's texts are, `file = File` in the application's texts, or `menu-file = File` in the bundle of the page's
//! template, for this menu alone. An item is
//!
//! - a [link](MenuItem::link) to a page, `<a href="/notes/archive">`, which the browser follows;
//! - an [event](MenuItem::event), whose handler runs with the page state and the event's context: the item is the
//!   menu's child at `<menu>:<key>`, as `menu:save`, a link as [`Link`](bails::Link) is, whose click the client sends
//!   by Ajax and whose `href` sends it without the client (#131); a test clicks it so, `tester.click("menu:save")`;
//! - a [submenu](MenuItem::submenu) of more items, which opens as a drop-down from the bar, or beside its item in a
//!   submenu;
//! - or a [separator](MenuItem::separator) between items.
//!
//! An item has an [icon](MenuItem::icon) before its label, if it likes: a [`MenuIcon`], CSS classes of an icon font or
//! an SVG of the code's own.
//!
//! ```
//! use antilia_widgets::menu::{Menu, MenuIcon, MenuItem};
//! use bails::{ComponentExt, Handle};
//!
//! struct Notes {
//!     saved: bool,
//!     admin: bool,
//! }
//!
//! let bar = Handle::new();
//! let menu = Menu::new()
//!     .item(MenuItem::link("home", "/").icon(MenuIcon::class("icon-home")))
//!     .item(MenuItem::submenu(
//!         "file",
//!         [
//!             MenuItem::event("new", move |notes: &mut Notes, cx| {
//!                 notes.saved = false;
//!                 cx.add(&bar);
//!             }),
//!             MenuItem::event("save", move |notes: &mut Notes, cx| {
//!                 notes.saved = true;
//!                 cx.add(&bar);
//!             })
//!             .enabled_when(|notes: &Notes| !notes.saved),
//!             MenuItem::separator(),
//!             MenuItem::link("archive", "/archive"),
//!         ],
//!     ))
//!     .item(MenuItem::link("users", "/users").visible_when(|notes: &Notes| notes.admin))
//!     .handle(bar);
//! # let _ = menu;
//! ```
//!
//! # By the state
//!
//! Whether an item shows, whether the user may choose it and whether it is the current one are read from the page
//! state each time the menu renders: [`visible_when`](MenuItem::visible_when), as for the items a user's roles allow,
//! [`enabled_when`](MenuItem::enabled_when), and [`current_when`](MenuItem::current_when). A hidden item is left out,
//! and a submenu whose items are all hidden with its own item; the separators left at the start or the end of a list,
//! or next to each other, go with them. A disabled item shows, dimmed, and does nothing: it has no `href`. The event of
//! a hidden or disabled item, or of one inside a hidden or disabled submenu, is refused, as that of any hidden or
//! disabled component is. The menu disabled itself disables all of them. A link to the page shown is its current item,
//! unless it says otherwise.
//!
//! # In the browser
//!
//! The server writes the bar, a `menubar`, and each submenu, a `menu` next to its item, `hidden` until it opens, with
//! their roles and states: `aria-haspopup`, `aria-controls` and `aria-expanded` on the item of a submenu,
//! `aria-current="page"` and the look's classes of the current item on it, those of the items holding it on theirs,
//! and the one item of the bar that takes the focus with Tab: the current one, or the one holding it, else the first.
//! A menu whose submenus open in place ([`inline`](Menu::inline)) has those holding the current item open. The module
//! `menu.js`:
//!
//! - opens a submenu by a click on its item and closes it by another, and, for a menu that
//!   [opens on hover](Menu::open_on_hover), as the pointer rests on its item; those of submenus always do. An item
//!   chosen, a click outside the menu, the focus leaving it and Tab close the submenus that pop up;
//! - moves with the keys of the WAI-ARIA menu bar: the arrows of the bar's orientation along it, the others into a
//!   submenu at its first or its last item and up and down in it, across into the submenu beside an item and out of
//!   it, reversed from right to left; Home, End, a letter to the next item whose label starts with it, Escape to close
//!   a submenu, and Enter and Space to choose an item. A menu whose submenus open in place is walked as a tree;
//! - places a submenu that pops up below its item on a bar along the top, else beside it, on the side with room,
//!   inside the window as the page scrolls and the window changes size.
//!
//! It writes no markup of its own: it sets the attributes of the server's elements, and the position of the
//! submenus, and runs under the page's Content Security Policy (#183).
//!
//! # Updates
//!
//! The menu is updated as any component: an update of the menu, or of a component around it, writes it as the state
//! says. A handler that changes what the menu shows adds it, `cx.add(&bar)`; one that adds nothing sends the browser
//! to the page's new version, as a [`Link`](bails::Link)'s does. The module keeps across an update the submenus the
//! user opened or closed, and the item of the bar that takes the focus with Tab. An item's event the server refuses,
//! as that of an item it no longer shows, leaves the menu as the server rendered it, its drop-downs closed as for any
//! item chosen.
//!
//! # Without the client
//!
//! The menu is written by the server, so the bar shows as the page loads, with its current item, and its links and
//! events work without the JavaScript client. In a browser that runs no scripts every submenu shows in the flow, under
//! its item, but those of a disabled item (#313).
//!
//! # Looks
//!
//! The menu takes the classes of its look, [its own](Menu::look), else [the one around it](crate::Look::around), on
//! each of its parts, as Advanced Widgets' menu gives them: Bootstrap's `nav nav-pills` on the bar of
//! [`Design::Pills`], `nav-link` on its links, `dropdown-menu` on a submenu, `active` on the current item; daisyUI's
//! `menu bg-base-200 rounded-box` and `menu-active` (#301, #1203).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;
use std::future::ready;

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::asset::Asset;
use bails::html::HtmlWriter;
use bails::{
    BoxFuture, Child, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Head, Markup, Mode, Model,
    RenderContext, Result,
};
use serde::{Deserialize, Serialize};

use crate::look::{Look, Part, WidgetLook};
use crate::{Icon, assets, modules};

/// The text of the bar's accessible name, which a page words its own way for one menu, `menu-antilia-menu-label`.
const LABEL_TEXT: &str = "antilia-menu-label";

/// The attribute that holds an item's key on its link.
pub const ITEM_ATTRIBUTE: &str = "data-menu-item";

/// The style sheet that shows the submenus in a browser that runs no scripts.
pub(crate) static NO_SCRIPT_CSS: Asset = Asset::new(
    "widgets/menu-no-script.css",
    "text/css; charset=utf-8",
    include_bytes!("menu.css"),
);

/// The attribute of the menu's element, which the module finds it by.
const HOST: &str = "data-antilia-menu";

/// The attribute of the element of a menu whose drop-downs open as the pointer rests on their items on the bar.
const HOVER: &str = "data-open-on-hover";

/// The handler of an item's event, as [`Link`](bails::Link)'s.
type Handler<S> = dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync;

/// A flag of an item read from the page state.
type Flag<S> = Box<dyn Model<S, Value = bool>>;

/// A text read from the page state.
type TextModel<S> = Box<dyn Model<S, Value = String>>;

/// The handler of the event of an item read from the state, with the item's id.
type StateHandler<S> = dyn Fn(&mut S, &str, &mut EventContext<'_>) + Send + Sync;

/// The longest id of an item read from the state, in bytes.
const MAX_STATE_ID: usize = 128;

/// The menu of Advanced Widgets: see the [module](self).
pub struct Menu<S> {
    items: Vec<MenuItem<S>>,
    /// The keys of the items, at any depth, each once.
    keys: BTreeSet<Cow<'static, str>>,
    orientation: Orientation,
    design: Design,
    inline: bool,
    open_on_hover: bool,
    look: WidgetLook<S>,
    label: Option<TextModel<S>>,
}

impl<S> Menu<S> {
    /// A menu without items, a bar along the top of the page, drawn as [`Design::Bar`].
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            keys: BTreeSet::new(),
            orientation: Orientation::Horizontal,
            design: Design::Bar,
            inline: false,
            open_on_hover: false,
            look: WidgetLook::default(),
            label: None,
        }
    }

    /// The same menu with `item` at the end of its bar.
    ///
    /// # Panics
    ///
    /// When the key of `item`, or of an item of its submenus, is one the menu has already.
    pub fn item(mut self, item: MenuItem<S>) -> Self {
        item.collect_keys(&mut self.keys);
        self.items.push(item);
        self
    }

    /// The same menu with `items` at the end of its bar: see [`item`](Self::item).
    pub fn items(self, items: impl IntoIterator<Item = MenuItem<S>>) -> Self {
        items.into_iter().fold(self, Self::item)
    }

    /// The same menu, laid out as `orientation` says.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The same menu, drawn in `design`.
    pub fn design(mut self, design: Design) -> Self {
        self.design = design;
        self
    }

    /// The same menu, whose submenus open in place, pushing the items after them down, as the side bar of an
    /// application does, instead of popping up beside their items: for a menu down the side
    /// ([`Orientation::Vertical`]); one along the top pops them up always. The submenus holding the current item start
    /// open.
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    /// The same menu, whose drop-downs open as the pointer rests on their items on the bar, not only on a click. Those
    /// of submenus always do.
    pub fn open_on_hover(mut self) -> Self {
        self.open_on_hover = true;
        self
    }

    /// The same menu, whose parts take the classes of the look `look` gives from the page's state. It takes [the look
    /// around it](Look::around) without it (#301): a [`LookExt::look`](crate::LookExt::look) of a component around
    /// it, else the application's ([`WidgetsExt::default_look`](crate::WidgetsExt::default_look)), else Antilia's.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }

    /// The same menu, whose bar's accessible name `label` gives from the page's state, in place of the text
    /// `antilia-menu-label`.
    pub fn label(mut self, label: impl Model<S, Value = String> + 'static) -> Self {
        self.label = Some(Box::new(label));
        self
    }
}

impl<S> Default for Menu<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> fmt::Debug for Menu<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Menu")
            .field("items", &self.items)
            .field("orientation", &self.orientation)
            .field("design", &self.design)
            .field("inline", &self.inline)
            .field("open_on_hover", &self.open_on_hover)
            .finish_non_exhaustive()
    }
}

/// An item of a [`Menu`]: see [the items](self#items).
pub struct MenuItem<S> {
    key: Cow<'static, str>,
    kind: Kind<S>,
    icon: Option<MenuIcon>,
    tooltip: Option<Cow<'static, str>>,
    label: Option<TextModel<S>>,
    /// It shows while all of these say so (#1718).
    visible: Vec<Flag<S>>,
    /// The user may choose it while all of these say so (#1718).
    enabled: Vec<Flag<S>>,
    current: Option<Flag<S>>,
}

/// What an item does.
enum Kind<S> {
    Link(Cow<'static, str>),
    Event(Box<Handler<S>>),
    Submenu(Vec<MenuItem<S>>),
    Separator,
    /// The items the state lists, each sending the event with its id.
    FromState {
        items: Box<dyn Model<S, Value = Vec<StateItem>>>,
        handler: Box<StateHandler<S>>,
    },
}

/// An item of a menu read from the page state, as [`MenuItem::from_state`] lists them: a notebook, a recent document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateItem {
    id: String,
    label: String,
    current: bool,
}

impl StateItem {
    /// An item whose id is `id`, ASCII letters, digits, `-` and `_`, at most 128 bytes, and whose label, written
    /// escaped, is `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            current: false,
        }
    }

    /// The same item, the menu's current one.
    pub fn current(mut self) -> Self {
        self.current = true;
        self
    }

    /// The item's id.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// Whether `id` is the id of an item read from the state.
fn is_state_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_STATE_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

impl<S> MenuItem<S> {
    fn new(key: Cow<'static, str>, kind: Kind<S>) -> Self {
        Self {
            key,
            kind,
            icon: None,
            tooltip: None,
            label: None,
            visible: Vec::new(),
            enabled: Vec::new(),
            current: None,
        }
    }

    /// An item that links to `href`, a page of the application or any URL, which the browser follows.
    ///
    /// # Panics
    ///
    /// When `key` is not an item's key: an ASCII letter, then ASCII letters, digits and `-`.
    pub fn link(key: impl Into<Cow<'static, str>>, href: impl Into<Cow<'static, str>>) -> Self {
        Self::new(checked(key.into()), Kind::Link(href.into()))
    }

    /// An item that sends the menu's event `key` when it is chosen, which runs `handler` with the page state and the
    /// event's context, as a [`Link`](bails::Link)'s does.
    ///
    /// # Panics
    ///
    /// When `key` is not an item's key: an ASCII letter, then ASCII letters, digits and `-`.
    pub fn event<F>(key: impl Into<Cow<'static, str>>, handler: F) -> Self
    where
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Self::new(checked(key.into()), Kind::Event(Box::new(handler)))
    }

    /// An item that opens a submenu of `items`.
    ///
    /// # Panics
    ///
    /// When `key` is not an item's key: an ASCII letter, then ASCII letters, digits and `-`.
    pub fn submenu(key: impl Into<Cow<'static, str>>, items: impl IntoIterator<Item = MenuItem<S>>) -> Self {
        Self::new(checked(key.into()), Kind::Submenu(items.into_iter().collect()))
    }

    /// A line between the items before it and those after it.
    pub fn separator() -> Self {
        Self::new(Cow::Borrowed(""), Kind::Separator)
    }

    /// The items `items` lists from the page state each time the menu renders, in place of this one: each the menu's
    /// child at `<menu>:<key>_<id>`, which runs `handler` with the page state, its id and the event's context when it is
    /// chosen; the event of an item the state no longer lists is refused, as that of a hidden item.
    ///
    /// # Panics
    ///
    /// When `key` is not an item's key: an ASCII letter, then ASCII letters, digits and `-`.
    pub fn from_state<F>(
        key: impl Into<Cow<'static, str>>,
        items: impl Model<S, Value = Vec<StateItem>> + 'static,
        handler: F,
    ) -> Self
    where
        F: Fn(&mut S, &str, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Self::new(
            checked(key.into()),
            Kind::FromState {
                items: Box::new(items),
                handler: Box::new(handler),
            },
        )
    }

    /// The same item, with `icon` before its label: a [`MenuIcon`], or an [`Icon`], as `font_awesome::HOUSE`.
    pub fn icon(mut self, icon: impl Into<MenuIcon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// The same item, whose link has as its `title` the text of `key`, looked up as its label is.
    ///
    /// # Panics
    ///
    /// When `key` is not a text's key: an ASCII letter, then ASCII letters, digits and `-`.
    pub fn tooltip(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.tooltip = Some(checked(key.into()));
        self
    }

    /// The same item, whose label `label` gives from the page state, in place of the text of its key.
    pub fn label(mut self, label: impl Model<S, Value = String> + 'static) -> Self {
        self.label = Some(Box::new(label));
        self
    }

    /// The same item, shown only while `visible` gives `true`. With more than one, it is shown while all of them do.
    pub fn visible_when(mut self, visible: impl Model<S, Value = bool> + 'static) -> Self {
        self.visible.push(Box::new(visible));
        self
    }

    /// The same item, which the user may choose only while `enabled` gives `true`: else it shows, dimmed, and does
    /// nothing. With more than one, they may while all of them do.
    pub fn enabled_when(mut self, enabled: impl Model<S, Value = bool> + 'static) -> Self {
        self.enabled.push(Box::new(enabled));
        self
    }

    /// The same item, the menu's current one while `current` gives `true`, in place of a link to the page shown.
    pub fn current_when(mut self, current: impl Model<S, Value = bool> + 'static) -> Self {
        self.current = Some(Box::new(current));
        self
    }

    /// The item's key; empty for a separator.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn is_visible(&self, state: &S) -> bool {
        self.visible.iter().all(|visible| visible.get(state))
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.enabled.iter().all(|enabled| enabled.get(state))
    }

    /// Adds the item's key, and those of its submenu's items, to `keys`.
    fn collect_keys(&self, keys: &mut BTreeSet<Cow<'static, str>>) {
        if let Kind::Separator = self.kind {
            return;
        }
        assert!(
            keys.insert(self.key.clone()),
            "the menu has an item `{}` already: each item's key is its own",
            self.key
        );
        if let Kind::Submenu(items) = &self.kind {
            for item in items {
                item.collect_keys(keys);
            }
        }
    }
}

impl<S> fmt::Debug for MenuItem<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = f.debug_struct("MenuItem");
        match &self.kind {
            Kind::Link(href) => debug.field("key", &self.key).field("link", href),
            Kind::Event(_) => debug.field("key", &self.key).field("event", &true),
            Kind::Submenu(items) => debug.field("key", &self.key).field("submenu", items),
            Kind::Separator => debug.field("separator", &true),
            Kind::FromState { .. } => debug.field("key", &self.key).field("from_state", &true),
        };
        debug.field("icon", &self.icon).finish_non_exhaustive()
    }
}

/// `key` when it is an item's key: an ASCII letter, then ASCII letters, digits and `-`, as the name of an event and the
/// key of a text are.
fn checked(key: Cow<'static, str>) -> Cow<'static, str> {
    let valid = key.bytes().next().is_some_and(|first| first.is_ascii_alphabetic())
        && key.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    assert!(
        valid,
        "`{key}` is no menu item's key: an ASCII letter, then ASCII letters, digits and `-`"
    );
    key
}

/// The icon of an item, before its label, in a `<span class="antilia-menu-icon" aria-hidden="true">`. Its markup comes
/// from the code alone, never from the page state or the request: the classes of an icon font are written escaped, as
/// any attribute, and an SVG must be a `&'static str`, written in the code or included from a file of the crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuIcon(IconKind);

#[derive(Clone, Debug, PartialEq, Eq)]
enum IconKind {
    Class(Cow<'static, str>),
    Svg(&'static str),
    Icon(Icon),
}

impl From<Icon> for MenuIcon {
    fn from(icon: Icon) -> Self {
        Self(IconKind::Icon(icon))
    }
}

impl MenuIcon {
    /// An icon of an icon font, an `<i>` with `classes`: `MenuIcon::class("fa-solid fa-floppy-disk")`.
    pub fn class(classes: impl Into<Cow<'static, str>>) -> Self {
        Self(IconKind::Class(classes.into()))
    }

    /// An icon drawn by `svg`, the markup of an `<svg>`, written into the page as it is:
    /// `MenuIcon::svg_trusted(include_str!("icons/save.svg"))`. Only a `&'static str`, so that nothing read at run
    /// time, such as the page state or the request, reaches it; the code answers for what it holds, as it does for its
    /// templates.
    pub fn svg_trusted(svg: &'static str) -> Self {
        Self(IconKind::Svg(svg))
    }

    fn write(&self, out: &mut HtmlWriter, look: &Look) {
        out.markup("<span");
        out.attribute("class", &look.classes(&[Part::MENU_ICON]));
        out.markup(" aria-hidden=\"true\">");
        match &self.0 {
            IconKind::Class(classes) => {
                out.markup("<i");
                out.attribute("class", classes);
                out.markup("></i>");
            }
            IconKind::Svg(svg) => out.markup(svg),
            IconKind::Icon(icon) => icon.write(out),
        }
        out.markup("</span>");
    }
}

/// Where the menu is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    /// A bar along the top of the page.
    #[default]
    Horizontal,
    /// Down the side of the page.
    Vertical,
}

/// How the menu is drawn, as Advanced Widgets' designs, each in both orientations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Design {
    /// A bar of the toolbar's color.
    #[default]
    Bar,
    /// Its items as rounded pills, the current one filled with the primary color.
    Pills,
    /// Plain items, the current one underlined.
    Underline,
    /// The side bar of an application, with an accent on the current item.
    Sidebar,
}

impl Orientation {
    fn name(self) -> &'static str {
        match self {
            Orientation::Horizontal => "horizontal",
            Orientation::Vertical => "vertical",
        }
    }

    /// The part of the menu's element in this orientation.
    fn part(self) -> Part {
        match self {
            Orientation::Horizontal => Part::MENU_HORIZONTAL,
            Orientation::Vertical => Part::MENU_VERTICAL,
        }
    }
}

impl Design {
    /// The part of the menu's element in this design.
    fn part(self) -> Part {
        match self {
            Design::Bar => Part::MENU_BAR,
            Design::Pills => Part::MENU_PILLS,
            Design::Underline => Part::MENU_UNDERLINE,
            Design::Sidebar => Part::MENU_SIDEBAR,
        }
    }

    /// The part of the bar's list in this design.
    fn list_part(self) -> Part {
        match self {
            Design::Bar => Part::MENU_LIST_BAR,
            Design::Pills => Part::MENU_LIST_PILLS,
            Design::Underline => Part::MENU_LIST_UNDERLINE,
            Design::Sidebar => Part::MENU_LIST_SIDEBAR,
        }
    }
}

/// An entry of a list the menu shows, as a render plans it before it writes it.
enum Entry<'a, S> {
    Separator,
    Item {
        item: &'a MenuItem<S>,
        /// The item's key; `<key>_<id>` for an item read from the state.
        key: String,
        /// The id of an item read from the state.
        id: Option<String>,
        /// The item and the items whose submenus hold it, outermost first.
        chain: Vec<&'a MenuItem<S>>,
        label: String,
        tooltip: Option<String>,
        enabled: bool,
        current: bool,
        /// Whether its submenu holds the current item, at any depth.
        parent: bool,
        /// The entries of its submenu.
        entries: Vec<Entry<'a, S>>,
    },
}

/// What a render of the menu writes into its lists, beside the entries.
struct Lists<'a> {
    /// The `id` of the menu's element.
    id: &'a str,
    /// The menu's look.
    look: &'a Look,
    /// Whether the bar lays its items along the top.
    horizontal: bool,
    /// Whether the submenus open in place.
    inline: bool,
    /// The key of the item of the bar that takes the focus with Tab.
    roving: &'a str,
}

impl<S> Menu<S> {
    /// The items of `items` the state shows: separators only between items shown, a submenu only with items shown.
    fn shown<'a>(items: &'a [MenuItem<S>], state: &S) -> Vec<&'a MenuItem<S>> {
        let mut shown: Vec<&MenuItem<S>> = Vec::with_capacity(items.len());
        for item in items.iter().filter(|item| item.is_visible(state)) {
            match &item.kind {
                Kind::Separator if shown.last().is_none_or(|last| matches!(last.kind, Kind::Separator)) => continue,
                Kind::Submenu(inner) if Self::shown(inner, state).is_empty() => continue,
                Kind::FromState { items, .. } if items.get(state).is_empty() => continue,
                _ => shown.push(item),
            }
        }
        if shown.last().is_some_and(|last| matches!(last.kind, Kind::Separator)) {
            shown.pop();
        }
        shown
    }

    /// Plans the entries of a list, the bar's or a submenu's, inside the items of `outer`: their labels, whether they
    /// are enabled, in an `enabled` list, and current, on the page being rendered.
    fn plan<'a>(
        items: &'a [MenuItem<S>],
        outer: &[&'a MenuItem<S>],
        enabled: bool,
        state: &S,
        cx: &RenderContext<'_>,
    ) -> Result<Vec<Entry<'a, S>>> {
        let mut entries = Vec::new();
        for item in Self::shown(items, state) {
            if let Kind::Separator = item.kind {
                entries.push(Entry::Separator);
                continue;
            }
            let mut chain = outer.to_vec();
            chain.push(item);
            let enabled = enabled && item.is_enabled(state);
            let tooltip = item.tooltip.as_deref().map(|key| cx.text(key)).transpose()?;
            if let Kind::FromState { items, .. } = &item.kind {
                let mut ids = BTreeSet::new();
                for listed in items.get(state) {
                    if !is_state_id(&listed.id) || !ids.insert(listed.id.clone()) {
                        return Err(Error::new(
                            ErrorKind::Internal,
                            format!(
                                "the menu's items `{}` list an id twice, or one not of ASCII letters, digits, `-` and \
                                 `_` up to {MAX_STATE_ID} bytes",
                                item.key
                            ),
                        ));
                    }
                    entries.push(Entry::Item {
                        item,
                        key: format!("{}_{}", item.key, listed.id),
                        id: Some(listed.id),
                        chain: chain.clone(),
                        label: listed.label,
                        tooltip: tooltip.clone(),
                        enabled,
                        current: listed.current,
                        parent: false,
                        entries: Vec::new(),
                    });
                }
                continue;
            }
            let current = match (&item.current, &item.kind) {
                (Some(current), _) => current.get(state),
                (None, Kind::Link(href)) => cx.is_page_path(href),
                _ => false,
            };
            let entries_of = match &item.kind {
                Kind::Submenu(inner) => Self::plan(inner, &chain, enabled, state, cx)?,
                _ => Vec::new(),
            };
            let parent = entries_of.iter().any(|entry| {
                matches!(
                    entry,
                    Entry::Item { current: true, .. } | Entry::Item { parent: true, .. }
                )
            });
            let label = match &item.label {
                Some(label) => label.get(state),
                None => cx.text(&item.key)?,
            };
            entries.push(Entry::Item {
                item,
                key: item.key.to_string(),
                id: None,
                chain,
                label,
                tooltip,
                enabled,
                current,
                parent,
                entries: entries_of,
            });
        }
        Ok(entries)
    }

    /// The key of the item of the bar that takes the focus with Tab: the current one, or the one whose submenu holds
    /// it, else the first.
    fn roving<'e>(entries: &'e [Entry<'_, S>]) -> &'e str {
        let mut items = entries.iter().filter_map(|entry| match entry {
            Entry::Item {
                key, current, parent, ..
            } => Some((key.as_str(), *current || *parent)),
            Entry::Separator => None,
        });
        let first = items.clone().next().map(|(key, _)| key);
        items
            .find(|(_, current)| *current)
            .map(|(key, _)| key)
            .or(first)
            .unwrap_or("")
    }

    /// Writes `entries`, the bar's (`bar`) or a submenu's, into the menu's element, whose markup is `markup`: the
    /// events as the menu's children, at `<menu>:<key>`.
    fn write(
        entries: &[Entry<'_, S>],
        bar: bool,
        lists: &Lists<'_>,
        markup: &Markup,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let look = lists.look;
        let (item_class, link_class) = if bar {
            (look.classes(&[Part::MENU_ITEM]), look.classes(&[Part::MENU_LINK]))
        } else {
            (
                look.classes(&[Part::MENU_SUBMENU_ITEM]),
                look.classes(&[Part::MENU_SUBMENU_LINK]),
            )
        };
        for entry in entries {
            let Entry::Item {
                item,
                key,
                id,
                chain,
                label,
                tooltip,
                enabled,
                current,
                parent,
                entries,
            } = entry
            else {
                // A line across a list down the page, and down a bar along it.
                let across = if bar && lists.horizontal {
                    "vertical"
                } else {
                    "horizontal"
                };
                cx.out().markup("<li");
                cx.out().attribute("class", &look.classes(&[Part::MENU_SEPARATOR]));
                cx.out().markup(" role=\"separator\"");
                cx.out().attribute("aria-orientation", across);
                cx.out().markup("></li>");
                continue;
            };
            let mut class = link_class.clone();
            for (on, part) in [(*current, Part::MENU_CURRENT), (*parent, Part::MENU_CURRENT_PARENT)] {
                if on {
                    class.push(' ');
                    class.push_str(&look.classes(&[part]));
                }
            }
            let submenu = matches!(item.kind, Kind::Submenu(_)).then(|| Submenu {
                id: format!("{}-submenu-{key}", lists.id),
                open: lists.inline && *parent && *enabled,
            });
            let drawn = Drawn {
                look,
                class,
                id: format!("{}-item-{key}", lists.id),
                key,
                label,
                tooltip: tooltip.as_deref(),
                current: *current,
                focusable: bar && key == lists.roving,
                submenu,
            };
            cx.out().markup("<li");
            cx.out().attribute("class", &item_class);
            cx.out().markup(" role=\"none\">");
            match &item.kind {
                Kind::Event(_) | Kind::FromState { .. } => {
                    let event = EventItem {
                        chain: chain.clone(),
                        id: id.clone(),
                        drawn: Some(&drawn),
                    };
                    cx.render_child(key, &event, markup, state)?;
                }
                Kind::Link(href) => drawn.write(cx.out(), item, *enabled, enabled.then_some(Href::Page(href)), None),
                Kind::Submenu(_) => drawn.write(cx.out(), item, *enabled, None, None),
                Kind::Separator => {}
            }
            if let Some(submenu) = &drawn.submenu {
                cx.out().markup("<ul");
                cx.out().attribute("class", &look.classes(&[Part::MENU_SUBMENU]));
                cx.out().attribute("id", &submenu.id);
                cx.out().markup(" role=\"menu\"");
                cx.out().attribute("aria-labelledby", &drawn.id);
                cx.out().markup(if submenu.open { ">" } else { " hidden>" });
                Self::write(entries, false, lists, markup, state, cx)?;
                cx.out().markup("</ul>");
            }
            cx.out().markup("</li>");
        }
        Ok(())
    }

    /// The item `key` and the items whose submenus hold it, outermost first, among `items`.
    fn find<'a>(items: &'a [MenuItem<S>], key: &str) -> Option<Vec<&'a MenuItem<S>>> {
        for item in items {
            if !matches!(item.kind, Kind::Separator) && item.key == key {
                return Some(vec![item]);
            }
            if let Kind::Submenu(inner) = &item.kind
                && let Some(mut found) = Self::find(inner, key)
            {
                found.insert(0, item);
                return Some(found);
            }
        }
        None
    }

    /// Calls `visit` with each item of `items` that sends an event, and the items whose submenus hold it.
    fn each_event<'a>(
        items: &'a [MenuItem<S>],
        outer: &[&'a MenuItem<S>],
        visit: &mut dyn FnMut(Vec<&'a MenuItem<S>>) -> Result<()>,
    ) -> Result<()> {
        for item in items {
            let mut chain = outer.to_vec();
            chain.push(item);
            match &item.kind {
                Kind::Event(_) | Kind::FromState { .. } => visit(chain)?,
                Kind::Submenu(inner) => Self::each_event(inner, &chain, visit)?,
                Kind::Link(_) | Kind::Separator => {}
            }
        }
        Ok(())
    }
}

impl<S> Component<S> for Menu<S> {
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

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() || cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a Menu needs an element of its own with a body, at {}",
                    markup.location()
                ),
            ));
        }
        let look = self.look.get(state, cx);
        self.look.mark(state, cx);
        let id = menu_id(markup, cx.path());
        let entries = Self::plan(&self.items, &[], cx.is_enabled(), state, cx)?;
        let label = match &self.label {
            Some(label) => label.get(state),
            None => cx.text(LABEL_TEXT)?,
        };
        // A menu along the top pops its submenus up always.
        let inline = self.inline && self.orientation == Orientation::Vertical;

        let mut parts = vec![Part::MENU, self.orientation.part(), self.design.part()];
        if inline {
            parts.push(Part::MENU_INLINE);
        }
        cx.append_attribute("class", &look.classes(&parts), " ");
        cx.set_flag(HOST);
        if self.open_on_hover && !inline {
            cx.set_flag(HOVER);
        }
        cx.open_tag(markup);
        cx.out().markup("<ul");
        cx.out()
            .attribute("class", &look.classes(&[Part::MENU_LIST, self.design.list_part()]));
        cx.out().markup(" role=\"menubar\"");
        cx.out().attribute("aria-orientation", self.orientation.name());
        if !label.is_empty() {
            cx.out().attribute("aria-label", &label);
        }
        cx.out().markup(">");
        let lists = Lists {
            id: &id,
            look: &look,
            horizontal: self.orientation == Orientation::Horizontal,
            inline,
            roving: Self::roving(&entries),
        };
        Self::write(&entries, true, &lists, markup, state, cx)?;
        cx.out().markup("</ul>");
        cx.close_tag(markup);
        Ok(())
    }

    /// The ids of its items are made of its own (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        if let Some((key, listed)) = id.split_once('_') {
            let chain = Self::find(&self.items, key)?;
            return (matches!(chain.last()?.kind, Kind::FromState { .. }) && is_state_id(listed)).then(|| {
                let id = Some(listed.to_owned());
                Child::owned(Box::new(EventItem { chain, id, drawn: None }), markup)
            });
        }
        let chain = Self::find(&self.items, id)?;
        matches!(chain.last()?.kind, Kind::Event(_)).then(|| {
            Child::owned(
                Box::new(EventItem {
                    chain,
                    id: None,
                    drawn: None,
                }),
                markup,
            )
        })
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        Self::each_event(&self.items, &[], &mut |chain| {
            let item = chain.last().expect("the item is in its chain");
            if !chain.iter().all(|item| item.is_visible(state)) {
                return Ok(());
            }
            if let Kind::FromState { items, .. } = &item.kind {
                for listed in items.get(state).into_iter().filter(|listed| is_state_id(&listed.id)) {
                    let key = format!("{}_{}", item.key, listed.id);
                    let event = EventItem {
                        chain: chain.clone(),
                        id: Some(listed.id),
                        drawn: None,
                    };
                    visit(&key, Child::owned(Box::new(event), markup))?;
                }
                return Ok(());
            }
            let key = item.key();
            visit(
                key,
                Child::owned(
                    Box::new(EventItem {
                        chain,
                        id: None,
                        drawn: None,
                    }),
                    markup,
                ),
            )
        })
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        head.script(modules::MENU_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::MENU_CSS,
            &NO_SCRIPT_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }
}

/// Where an item's link goes.
enum Href<'a> {
    /// A page, or any URL.
    Page(&'a str),
    /// The menu's event: the link's `href`, which sends it without the client, and the client's URL.
    Event { link: String, event: String },
}

/// The submenu of an item, as its link names it.
struct Submenu {
    id: String,
    /// Whether it is written open: in a menu whose submenus open in place, one holding the current item.
    open: bool,
}

/// How an item's link is drawn.
struct Drawn<'a> {
    /// The menu's look.
    look: &'a Look,
    /// The look's classes of a link of the bar or of a submenu, with those of the current item and of the items whose
    /// submenus hold it.
    class: String,
    id: String,
    key: &'a str,
    label: &'a str,
    tooltip: Option<&'a str>,
    current: bool,
    /// Whether it is the one item of the bar that takes the focus with Tab once the module runs.
    focusable: bool,
    submenu: Option<Submenu>,
}

impl Drawn<'_> {
    /// Writes the link of `item`, `enabled` or not, which goes to `href`, or nowhere, disabled or opening a submenu;
    /// `path` is the component's path the tester finds it by, in [`Mode::Development`].
    fn write<S>(
        &self,
        out: &mut HtmlWriter,
        item: &MenuItem<S>,
        enabled: bool,
        href: Option<Href<'_>>,
        path: Option<&str>,
    ) {
        out.markup("<a");
        out.attribute("class", &self.class);
        out.attribute("id", &self.id);
        out.attribute(ITEM_ATTRIBUTE, self.key);
        if let Some(tooltip) = self.tooltip {
            out.attribute("title", tooltip);
        }
        if let Some(path) = path {
            out.attribute("bails:path", path);
        }
        let followed = href.is_some();
        match href {
            Some(Href::Page(href)) => out.attribute("href", href),
            Some(Href::Event { link, event }) => {
                out.attribute("href", &link);
                // In a page the link's URL holds the event's, which the client takes from it (#140).
                let own = if link == event { event.as_str() } else { "" };
                out.attribute(&format!("{EVENT_ATTRIBUTE_PREFIX}click"), own);
            }
            None => {}
        }
        out.markup(" role=\"menuitem\"");
        // A link that goes somewhere keeps its place in the order of Tab until the module takes it out (#1094).
        if self.focusable {
            out.markup(" tabindex=\"0\"");
        } else if !followed {
            out.markup(" tabindex=\"-1\"");
        }
        if self.current {
            out.attribute("aria-current", "page");
        }
        if !enabled {
            out.attribute("aria-disabled", "true");
        }
        if let Some(submenu) = &self.submenu {
            out.markup(" aria-haspopup=\"menu\"");
            out.attribute("aria-controls", &submenu.id);
            out.attribute("aria-expanded", if submenu.open { "true" } else { "false" });
        }
        out.markup(">");
        if let Some(icon) = &item.icon {
            icon.write(out, self.look);
        }
        out.markup("<span");
        out.attribute("class", &self.look.classes(&[Part::MENU_LABEL]));
        out.markup(">");
        out.text(self.label);
        out.markup("</span></a>");
    }
}

/// An item that sends an event, the menu's child at `<menu>:<key>`: a link, as [`Link`](bails::Link) is, which runs
/// the item's handler on a click; hidden or disabled with the item or the items whose submenus hold it.
struct EventItem<'a, 'b, S> {
    chain: Vec<&'a MenuItem<S>>,
    /// The id of an item read from the state.
    id: Option<String>,
    /// How its link is drawn; `None` for the child an event goes to.
    drawn: Option<&'b Drawn<'b>>,
}

impl<S> Component<S> for EventItem<'_, '_, S> {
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

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let (Some(drawn), Some(item)) = (self.drawn, self.chain.last()) else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a menu's item renders only with its menu, at {}", markup.location()),
            ));
        };
        let enabled = cx.is_enabled();
        let href = enabled.then(|| Href::Event {
            link: cx.link_url("click"),
            event: cx.event_url("click"),
        });
        let path = (cx.mode() == Mode::Development).then(|| cx.path().as_str().to_owned());
        drawn.write(cx.out(), item, enabled, href, path.as_deref());
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        let listed = match (self.chain.last().map(|item| &item.kind), &self.id) {
            (Some(Kind::FromState { items, .. }), Some(id)) => items.get(state).iter().any(|listed| listed.id == *id),
            _ => true,
        };
        listed && self.chain.iter().all(|item| item.is_visible(state))
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.chain.iter().all(|item| item.is_enabled(state))
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = match self.chain.last().map(|item| &item.kind) {
            Some(Kind::Event(handler)) if event.name() == "click" => {
                handler(state, cx);
                Ok(())
            }
            Some(Kind::FromState { handler, .. }) if event.name() == "click" && self.id.is_some() => {
                handler(state, self.id.as_deref().unwrap_or_default(), cx);
                Ok(())
            }
            _ => Err(Error::new(
                ErrorKind::NotFound,
                format!("a menu's item takes no `{}` events", event.name()),
            )),
        };
        Box::pin(ready(result))
    }
}

/// The `id` of the menu's element: the template's, or else the markup id of its path.
fn menu_id(markup: &Markup, path: &ComponentPath) -> String {
    markup
        .element()
        .and_then(|element| element.attribute("id"))
        .map_or_else(|| path.markup_id(), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "is no menu item's key")]
    fn a_key_is_a_letter_then_letters_digits_and_dashes() {
        let _ = MenuItem::<()>::link("2nd", "/");
    }

    #[test]
    #[should_panic(expected = "has an item `save` already")]
    fn each_item_has_a_key_of_its_own() {
        let _ = Menu::<()>::new()
            .item(MenuItem::event("save", |_: &mut (), _| {}))
            .item(MenuItem::submenu("file", [MenuItem::link("save", "/save")]));
    }

    /// Whether the menu's child `key` is visible and enabled in `state`; `None` when the menu has no such child.
    fn child(menu: &Menu<(bool, bool)>, key: &str, state: (bool, bool)) -> Option<(bool, bool)> {
        let child = menu.child(Markup::empty(), &state, key)?;
        Some((
            child.component().is_visible(&state),
            child.component().is_enabled(&state),
        ))
    }

    /// A second rule does not take the place of the first (#1718).
    #[test]
    fn an_item_is_shown_and_enabled_while_all_its_rules_say_so() {
        let menu = Menu::new()
            .item(
                MenuItem::event("shown", |_: &mut (bool, bool), _| {})
                    .visible_when(|state: &(bool, bool)| state.0)
                    .visible_when(|state: &(bool, bool)| state.1),
            )
            .item(
                MenuItem::event("enabled", |_: &mut (bool, bool), _| {})
                    .enabled_when(|state: &(bool, bool)| state.0)
                    .enabled_when(|state: &(bool, bool)| state.1),
            );
        for state in [(false, false), (false, true), (true, false), (true, true)] {
            let all = state.0 && state.1;
            assert_eq!(child(&menu, "shown", state), Some((all, true)), "{state:?}");
            assert_eq!(child(&menu, "enabled", state), Some((true, all)), "{state:?}");
        }
    }

    #[test]
    fn the_events_are_children_hidden_and_disabled_with_their_submenus() {
        // The state: whether the administration shows, and whether its submenu is enabled.
        let menu = Menu::new()
            .item(MenuItem::link("home", "/"))
            .item(MenuItem::event("help", |_: &mut (bool, bool), _| {}))
            .item(
                MenuItem::submenu(
                    "admin",
                    [MenuItem::submenu(
                        "users",
                        [MenuItem::event("purge", |_: &mut (bool, bool), _| {})],
                    )],
                )
                .visible_when(|state: &(bool, bool)| state.0)
                .enabled_when(|state: &(bool, bool)| state.1),
            );

        assert_eq!(child(&menu, "help", (false, false)), Some((true, true)));
        assert_eq!(child(&menu, "purge", (true, true)), Some((true, true)));
        assert_eq!(child(&menu, "purge", (false, true)), Some((false, true)));
        assert_eq!(child(&menu, "purge", (true, false)), Some((true, false)));
        assert_eq!(child(&menu, "home", (true, true)), None, "a link is no child");
        assert_eq!(child(&menu, "users", (true, true)), None, "nor is a submenu");
        assert_eq!(child(&menu, "nowhere", (true, true)), None);

        let mut visited = Vec::new();
        for state in [(true, true), (false, true)] {
            menu.for_each_child(Markup::empty(), &state, &mut |key, _| {
                visited.push(key.to_owned());
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(visited, ["help", "purge", "help"], "the events shown");
    }

    #[test]
    fn separators_only_between_items_shown_and_submenus_only_with_items_shown() {
        let items = vec![
            MenuItem::separator(),
            MenuItem::link("a", "/a"),
            MenuItem::separator(),
            MenuItem::separator(),
            MenuItem::link("b", "/b").visible_when(|shown: &bool| *shown),
            MenuItem::separator(),
            MenuItem::submenu("c", [MenuItem::link("d", "/d").visible_when(|shown: &bool| *shown)]),
            MenuItem::separator(),
        ];
        let keys = |state: bool| -> Vec<&str> {
            Menu::shown(&items, &state)
                .into_iter()
                .map(|item| if item.key.is_empty() { "|" } else { item.key() })
                .collect()
        };

        assert_eq!(keys(true), ["a", "|", "b", "|", "c"]);
        assert_eq!(keys(false), ["a"]);
    }
}
