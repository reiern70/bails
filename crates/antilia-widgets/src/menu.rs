//! The menu (#113): a menu bar along the top of a page or down its side, its drop-downs and their submenus, nested as
//! deep as one likes, as Advanced Widgets' menu draws them (`@antilia/core`'s `Menu`): the keys move along the bar and
//! up and down the drop-downs, open and close them, Home and End go to the first and the last item and a letter to the
//! next item starting with it; the pointer opens them on a click, and, if the menu says so, as it rests on an item.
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
//!
//! struct Notes {
//!     saved: bool,
//!     admin: bool,
//! }
//!
//! let menu = Menu::new()
//!     .item(MenuItem::link("home", "/").icon(MenuIcon::class("icon-home")))
//!     .item(MenuItem::submenu(
//!         "file",
//!         [
//!             MenuItem::event("new", |notes: &mut Notes, cx| {
//!                 notes.saved = false;
//!                 cx.add("menu");
//!             }),
//!             MenuItem::event("save", |notes: &mut Notes, cx| {
//!                 notes.saved = true;
//!                 cx.add("menu");
//!             })
//!             .enabled_when(|notes: &Notes| !notes.saved),
//!             MenuItem::separator(),
//!             MenuItem::link("archive", "/archive"),
//!         ],
//!     ))
//!     .item(MenuItem::link("users", "/users").visible_when(|notes: &Notes| notes.admin));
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
//! # Updates
//!
//! The menu's element is the widget's (`data-bails-widget`): the browser draws the menu in it, and an Ajax update
//! leaves it as the browser shows it, with a drop-down open, until what the server writes of it changes, such as an
//! item shown or enabled by the state: then the update replaces it whole. A handler that changes what the menu shows
//! adds it, `cx.add("menu")`; one that adds nothing sends the browser to the page's new version, as a
//! [`Link`](bails::Link)'s does.
//!
//! # Without the client
//!
//! The menu is written by the server, so the bar shows as the page loads, and its links and events work without the
//! JavaScript client, which only the drop-downs need: their items stay hidden without it.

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

use crate::{Widget, assets};

/// The text of the bar's accessible name, which a page words its own way for one menu, `menu-antilia-menu-label`.
const LABEL_TEXT: &str = "antilia-menu-label";

/// The attribute that holds an item's key on its link.
pub const ITEM_ATTRIBUTE: &str = "data-menu-item";

/// The handler of an item's event, as [`Link`](bails::Link)'s.
type Handler<S> = dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync;

/// A flag of an item read from the page state.
type Flag<S> = Box<dyn Model<S, Value = bool>>;

/// The menu of Advanced Widgets: see the [module](self).
pub struct Menu<S> {
    items: Vec<MenuItem<S>>,
    /// The keys of the items, at any depth, each once.
    keys: BTreeSet<Cow<'static, str>>,
    orientation: Orientation,
    design: Design,
    inline: bool,
    open_on_hover: bool,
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
            .finish()
    }
}

/// An item of a [`Menu`]: see [the items](self#items).
pub struct MenuItem<S> {
    key: Cow<'static, str>,
    kind: Kind<S>,
    icon: Option<MenuIcon>,
    visible: Option<Flag<S>>,
    enabled: Option<Flag<S>>,
    current: Option<Flag<S>>,
}

/// What an item does.
enum Kind<S> {
    Link(Cow<'static, str>),
    Event(Box<Handler<S>>),
    Submenu(Vec<MenuItem<S>>),
    Separator,
}

impl<S> MenuItem<S> {
    fn new(key: Cow<'static, str>, kind: Kind<S>) -> Self {
        Self {
            key,
            kind,
            icon: None,
            visible: None,
            enabled: None,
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

    /// The same item, with `icon` before its label.
    pub fn icon(mut self, icon: MenuIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same item, shown only while `visible` gives `true`.
    pub fn visible_when(mut self, visible: impl Model<S, Value = bool> + 'static) -> Self {
        self.visible = Some(Box::new(visible));
        self
    }

    /// The same item, which the user may choose only while `enabled` gives `true`: else it shows, dimmed, and does
    /// nothing.
    pub fn enabled_when(mut self, enabled: impl Model<S, Value = bool> + 'static) -> Self {
        self.enabled = Some(Box::new(enabled));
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
        self.visible.as_ref().is_none_or(|visible| visible.get(state))
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.enabled.as_ref().is_none_or(|enabled| enabled.get(state))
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

    fn write(&self, out: &mut HtmlWriter) {
        out.markup("<span class=\"antilia-menu-icon\" aria-hidden=\"true\">");
        match &self.0 {
            IconKind::Class(classes) => {
                out.markup("<i");
                out.attribute("class", classes);
                out.markup("></i>");
            }
            IconKind::Svg(svg) => out.markup(svg),
        }
        out.markup("</span>");
    }

    /// What the menu's version holds of the icon.
    fn describe(&self) -> &str {
        match &self.0 {
            IconKind::Class(classes) => classes,
            IconKind::Svg(svg) => svg,
        }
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
}

impl Design {
    fn name(self) -> &'static str {
        match self {
            Design::Bar => "bar",
            Design::Pills => "pills",
            Design::Underline => "underline",
            Design::Sidebar => "sidebar",
        }
    }
}

/// The options of [`Menu`], as the browser side reads them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuOptions {
    /// Where the menu is.
    pub orientation: Orientation,
    /// How it is drawn.
    pub design: Design,
    /// Whether the submenus of a menu down the side open in place.
    pub inline: bool,
    /// Whether the drop-downs of the bar open as the pointer rests on their items.
    pub open_on_hover: bool,
    /// The accessible name of the bar, in the page's language.
    pub label: String,
}

/// The widget the menu's element is.
struct MenuWidget;

impl Widget for MenuWidget {
    const NAME: &'static str = "menu";
    type Options = MenuOptions;

    fn script() -> &'static Asset {
        &assets::MENU_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::MENU_CSS]
    }
}

/// An entry of a list the menu shows, as a render plans it before it writes it.
enum Entry<'a, S> {
    Separator,
    Item {
        item: &'a MenuItem<S>,
        /// The item and the items whose submenus hold it, outermost first.
        chain: Vec<&'a MenuItem<S>>,
        label: String,
        enabled: bool,
        current: bool,
        /// The entries of its submenu.
        entries: Vec<Entry<'a, S>>,
    },
}

impl<S> Menu<S> {
    /// The items of `items` the state shows: separators only between items shown, a submenu only with items shown.
    fn shown<'a>(items: &'a [MenuItem<S>], state: &S) -> Vec<&'a MenuItem<S>> {
        let mut shown: Vec<&MenuItem<S>> = Vec::with_capacity(items.len());
        for item in items.iter().filter(|item| item.is_visible(state)) {
            match &item.kind {
                Kind::Separator if shown.last().is_none_or(|last| matches!(last.kind, Kind::Separator)) => continue,
                Kind::Submenu(inner) if Self::shown(inner, state).is_empty() => continue,
                _ => shown.push(item),
            }
        }
        if shown.last().is_some_and(|last| matches!(last.kind, Kind::Separator)) {
            shown.pop();
        }
        shown
    }

    /// Plans the entries of a list, the bar's or a submenu's, inside the items of `outer`: their labels, whether they
    /// are enabled, in an `enabled` list, and current, on the page at `page`.
    fn plan<'a>(
        items: &'a [MenuItem<S>],
        outer: &[&'a MenuItem<S>],
        enabled: bool,
        page: &str,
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
            let current = match (&item.current, &item.kind) {
                (Some(current), _) => current.get(state),
                (None, Kind::Link(href)) => path_of(href) == page,
                _ => false,
            };
            let entries_of = match &item.kind {
                Kind::Submenu(inner) => Self::plan(inner, &chain, enabled, page, state, cx)?,
                _ => Vec::new(),
            };
            entries.push(Entry::Item {
                item,
                chain,
                label: cx.text(&item.key)?,
                enabled,
                current,
                entries: entries_of,
            });
        }
        Ok(entries)
    }

    /// What the server writes of `entries`, without the URLs of the events, which change with each version of the
    /// page: the hash of the menu's version.
    fn describe(entries: &[Entry<'_, S>], written: &mut String) {
        for entry in entries {
            let Entry::Item {
                item,
                label,
                enabled,
                current,
                entries,
                ..
            } = entry
            else {
                written.push_str("|\0");
                continue;
            };
            for part in [
                &*item.key,
                label,
                item.icon.as_ref().map_or("", MenuIcon::describe),
                if let Kind::Link(href) = &item.kind { href } else { "" },
                if *enabled { "enabled" } else { "disabled" },
                if *current { "current" } else { "" },
            ] {
                written.push_str(part);
                written.push('\0');
            }
            if !entries.is_empty() {
                written.push('[');
                Self::describe(entries, written);
                written.push(']');
            }
        }
    }

    /// Writes `entries`, the bar's or a submenu's, into the menu's element, whose markup is `markup` and `id` is `id`:
    /// the events as the menu's children, at `<menu>:<key>`.
    fn write(
        entries: &[Entry<'_, S>],
        bar: bool,
        id: &str,
        markup: &Markup,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let (item_class, link_class) = if bar {
            ("antilia-menu-item", "antilia-menu-link")
        } else {
            ("antilia-menu-submenu-item", "antilia-menu-submenu-link")
        };
        for entry in entries {
            let Entry::Item {
                item,
                chain,
                label,
                enabled,
                current,
                entries,
            } = entry
            else {
                cx.out().markup("<li class=\"antilia-menu-separator\"></li>");
                continue;
            };
            let drawn = Drawn {
                class: link_class,
                id: format!("{id}-item-{}", item.key),
                label,
                current: *current,
            };
            cx.out().markup("<li");
            cx.out().attribute("class", item_class);
            cx.out().markup(">");
            match &item.kind {
                Kind::Event(_) => {
                    let event = EventItem {
                        chain: chain.clone(),
                        drawn: Some(drawn),
                    };
                    cx.render_child(&item.key, &event, markup, state)?;
                }
                Kind::Link(href) => drawn.write(cx.out(), item, *enabled, enabled.then_some(Href::Page(href)), None),
                Kind::Submenu(_) => drawn.write(cx.out(), item, *enabled, None, None),
                Kind::Separator => {}
            }
            if let Kind::Submenu(_) = item.kind {
                cx.out().markup("<ul class=\"antilia-menu-submenu\"");
                cx.out().attribute("id", &format!("{id}-submenu-{}", item.key));
                cx.out().markup(" hidden>");
                Self::write(entries, false, id, markup, state, cx)?;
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
                Kind::Event(_) => visit(chain)?,
                Kind::Submenu(inner) => Self::each_event(inner, &chain, visit)?,
                Kind::Link(_) | Kind::Separator => {}
            }
        }
        Ok(())
    }
}

impl<S> Component<S> for Menu<S> {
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
        let id = menu_id(markup, cx.path());
        let page = path_of(cx.page_url()).to_owned();
        let entries = Self::plan(&self.items, &[], cx.is_enabled(), &page, state, cx)?;
        let mut written = String::new();
        Self::describe(&entries, &mut written);

        let options = MenuOptions {
            orientation: self.orientation,
            design: self.design,
            inline: self.inline,
            open_on_hover: self.open_on_hover,
            label: cx.text(LABEL_TEXT)?,
        };
        let mut classes = format!(
            "antilia-menu antilia-menu-{} antilia-menu-{}",
            self.orientation.name(),
            self.design.name()
        );
        if self.inline && self.orientation == Orientation::Vertical {
            classes.push_str(" antilia-menu-inline");
        }
        cx.append_attribute("class", &classes, " ");
        crate::mark_versioned::<MenuWidget>(cx, &options, &written)?;
        cx.open_tag(markup);
        cx.out().markup("<ul class=\"antilia-menu-list\">");
        Self::write(&entries, true, &id, markup, state, cx)?;
        cx.out().markup("</ul>");
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        let chain = Self::find(&self.items, id)?;
        matches!(chain.last()?.kind, Kind::Event(_))
            .then(|| Child::owned(Box::new(EventItem { chain, drawn: None }), markup))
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
            let key = item.key();
            visit(key, Child::owned(Box::new(EventItem { chain, drawn: None }), markup))
        })
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<MenuWidget>(head);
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

/// How an item's link is drawn.
struct Drawn<'a> {
    /// `antilia-menu-link` on the bar, `antilia-menu-submenu-link` in a submenu.
    class: &'static str,
    id: String,
    label: &'a str,
    current: bool,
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
        out.attribute("class", self.class);
        out.attribute("id", &self.id);
        out.attribute(ITEM_ATTRIBUTE, &item.key);
        if let Some(path) = path {
            out.attribute("bails:path", path);
        }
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
        if !enabled {
            out.attribute("aria-disabled", "true");
        }
        if let Kind::Submenu(_) = item.kind {
            out.attribute("aria-expanded", "false");
        }
        if self.current {
            out.attribute("aria-current", "page");
        }
        out.markup(">");
        if let Some(icon) = &item.icon {
            icon.write(out);
        }
        out.markup("<span class=\"antilia-menu-label\">");
        out.text(self.label);
        out.markup("</span></a>");
    }
}

/// An item that sends an event, the menu's child at `<menu>:<key>`: a link, as [`Link`](bails::Link) is, which runs
/// the item's handler on a click; hidden or disabled with the item or the items whose submenus hold it.
struct EventItem<'a, S> {
    chain: Vec<&'a MenuItem<S>>,
    /// How its link is drawn; `None` for the child an event goes to.
    drawn: Option<Drawn<'a>>,
}

impl<S> Component<S> for EventItem<'_, S> {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let (Some(drawn), Some(item)) = (&self.drawn, self.chain.last()) else {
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
        self.chain.iter().all(|item| item.is_visible(state))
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

/// The path of `url`, without its query and its fragment.
fn path_of(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_are_written_as_the_browser_side_reads_them() {
        let options = MenuOptions {
            orientation: Orientation::Vertical,
            design: Design::Sidebar,
            inline: true,
            open_on_hover: false,
            label: "Sections".into(),
        };

        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"orientation":"vertical","design":"sidebar","inline":true,"openOnHover":false,"label":"Sections"}"#
        );
    }

    #[test]
    fn the_path_of_a_url_leaves_out_its_query_and_its_fragment() {
        assert_eq!(path_of("/notes?s=1&e=menu.save"), "/notes");
        assert_eq!(path_of("/notes#top"), "/notes");
        assert_eq!(path_of("/"), "/");
        assert_eq!(path_of(""), "");
    }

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
