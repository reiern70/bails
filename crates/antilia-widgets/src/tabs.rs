//! The tabs (#65, #229): a list of tabs above their panels, or beside them, and the panel of the tab chosen, with a
//! menu of all tabs for more tabs than fit. The server writes them in the markup of Advanced Widgets' tabs, whose style
//! sheets, themes and looks draw them as they are; the module of Advanced Widgets' `@antilia/rendered`,
//! `modules/tabs.js` with Bails' adapter, makes them work in the browser.
//!
//! # Panels
//!
//! The panels are the children of the tabs' element in the template, each a tab, in their order: its `bails:id` is the
//! tab's key, and its element is the panel, which holds the panel's components as any element does. The tabs write
//! their list of tabs before them.
//!
//! ```html
//! <div bails:id="tabs">
//!   <div bails:id="profile"><span bails:id="name">Ana</span></div>
//!   <div bails:id="billing">…</div>
//!   <div bails:id="history">…</div>
//! </div>
//! ```
//!
//! A tab's title is the text of its key (#11), looked up as the tabs' texts are: `profile = Profile` in the
//! application's texts, or `tabs-profile = Profile` in the bundle of the page's template, for these tabs alone. A tab
//! whose component is hidden ([`ComponentExt::visible_when`]) is left out, its
//! tab with its panel.
//!
//! [`ComponentExt::visible_when`]: bails::ComponentExt::visible_when
//!
//! # The tab chosen
//!
//! The tabs keep the key of the tab chosen in the page state, in a `String` they reach through a lens; when it names
//! no tab shown, the first one is chosen. Choosing a tab sends the tabs' event `select`, with the field `tab`, its key,
//! which changes the state and keeps the page: the panels are in the page already, and the browser shows the tab's.
//! So a page loaded again shows the same tab.
//!
//! The tab is in the page's URL too, in the query parameter the tabs are given, `?tab=billing`, once the page puts it
//! into the parameters of its state's URL ([`Page::params`](bails::Page::params)) and reads it in its
//! [`init`](bails::Page::init): a link to that URL, or a bookmark of it, opens the page at the tab. Each tab is a link
//! to the page at it, `<a href="/settings?tab=billing">`, which the browser follows without the JavaScript client; with
//! it, a click chooses the tab in place.
//!
//! ```
//! use bails::{Component, Container, Label, Page, PageContext, Result, lens};
//! use antilia_widgets::Tabs;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Tab {
//!     tab: Option<String>,
//! }
//!
//! #[derive(Serialize, Deserialize)]
//! struct Settings {
//!     tab: String,
//!     name: String,
//! }
//!
//! // <div bails:id="tabs"><div bails:id="profile"><span bails:id="name">Ana</span></div>
//! // <div bails:id="billing"></div></div>
//! # #[bails::template("tests/templates/tabs_doc.html")]
//! # struct SettingsView;
//!
//! struct SettingsPage;
//!
//! impl Page for SettingsPage {
//!     type Params = Tab;
//!     type State = Settings;
//!
//!     async fn init(params: Tab, _cx: &PageContext<'_>) -> Result<Settings> {
//!         Ok(Settings { tab: params.tab.unwrap_or_default(), name: "Ana".into() })
//!     }
//!
//!     fn params(settings: &Settings) -> Option<Tab> {
//!         Some(Tab { tab: Some(settings.tab.clone()) })
//!     }
//!
//!     fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
//!         Box::new(SettingsView {
//!             tabs: Tabs::new("tab", lens!(Settings => tab)).with_children(settings_view::Tabs {
//!                 profile: Container::new(settings_view::tabs::Profile {
//!                     name: Label::new(|settings: &Settings| settings.name.clone()),
//!                 }),
//!                 billing: Container::empty(),
//!             }),
//!         })
//!     }
//! }
//! ```
//!
//! # Lazy tabs
//!
//! [Lazy](Tabs::lazy) tabs render the panel of the tab chosen alone; the others' elements are there, empty, marked
//! `data-load`. When another tab is chosen, the answer of the event `select` renders its panel, by Ajax (#10), and
//! empties the one left, so the browser holds the panel of the tab chosen alone, as the server renders it: a form around
//! the tabs gets the fields of that panel, and the events of its components alone reach the server. A panel with much
//! to read, or rarely seen, is so read only when it is shown, each time it is.
//!
//! # In the browser
//!
//! Each tab is a link to the page at it, and so is each entry of the menu of all tabs, which the server writes after
//! the tabs, `hidden`. Without JavaScript, the links are followed, and the page loads at the tab. With it, the module
//! `tabs.js`:
//!
//! - shows the panel of a tab clicked at once, and sends the event `select`; a lazy tab's panel is `aria-busy` until
//!   the answer brings it. When the server refuses the tab (a tab it no longer shows, answered 404, or a page whose
//!   state expired, which loads again), the tab shown before is chosen again, its panel shown, and the focus, on the
//!   tab refused, goes back to it;
//! - moves between the tabs with the arrow keys of their orientation, and Home and End, choosing the tab the focus
//!   goes to, as the WAI-ARIA tabs pattern does with automatic activation;
//! - shows the button of the menu of all tabs while the tabs overflow their list, and opens the menu by it, with the
//!   arrow keys, Home and End inside it, Escape and a click outside it closing it; the entry chosen chooses its tab,
//!   which comes into view.
//!
//! It writes no markup of its own: it sets the attributes and classes of the server's elements, and the position of
//! the menu, and runs under the page's Content Security Policy (#183). Tabs that are disabled have no event: their
//! links are followed, as without JavaScript.
//!
//! The button's text, for screen readers and as its title, is the widget text `antilia-tabs-all`
//! ([`WidgetTextsExt`](crate::WidgetTextsExt)); in English when the application has none.
//!
//! # Updates
//!
//! The tabs are updated as any component: an update of the tabs, or of a component around them, writes them as the
//! state says, the tab chosen with them. A handler that changes what a panel shows adds the components inside it,
//! `cx.add("tabs:billing:paid")`, or the panel, `cx.add("tabs:billing")`, which are updated as anywhere else.
//!
//! # Looks
//!
//! The tabs and their menu take the classes of their look, [their own](Tabs::look), else [the one around
//! them](crate::Look::around): Bootstrap's `nav nav-tabs`, daisyUI's `tabs tabs-lift` on the list of tabs drawn as
//! tabs (#301).

use std::borrow::Cow;
use std::future::ready;

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::form::FormPart;
use bails::html::HtmlWriter;
use bails::{
    Announcement, Answer, BoxFuture, Child, Children, Component, ComponentPath, Error, ErrorKind, Event, EventContext,
    Given, Head, Lens, Markup, Model, Params, RenderContext, ResourceContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::look::{Look, Part, WidgetLook};
use crate::modules;

/// The tabs' event that chooses a tab, with the fields [`TAB_FIELD`] and [`FROM_FIELD`].
pub const SELECT_EVENT: &str = "select";

/// The field of the [`SELECT_EVENT`] that holds the key of the tab chosen.
pub const TAB_FIELD: &str = "tab";

/// The field of the [`SELECT_EVENT`] that holds the key of the tab the browser showed before, whose panel lazy tabs
/// empty when the state names no tab shown, as before the first choice of a page whose state names none.
pub const FROM_FIELD: &str = "from";

/// The text of the button that opens the menu of all tabs.
const ALL_TABS_TEXT: &str = "antilia-tabs-all";

/// The attribute of the tabs' element, which the module starts.
const HOST: &str = "data-antilia-tabs";

/// The attribute of the menu of all tabs, whose value is the classes its current entry has in the tabs' look, which
/// the module moves to the entry of the tab chosen.
const CURRENT_CLASSES: &str = "data-current-classes";

/// The class of the menu of all tabs, and of its button, which no look changes.
const OVERFLOW: &str = "antilia-tabs-overflow";
const OVERFLOW_BUTTON: &str = "antilia-tabs-overflow-button";

/// The chevron of the button that opens the menu of all tabs, as Advanced Widgets draws it.
const CHEVRON: &str = "<svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" aria-hidden=\"true\" focusable=\"false\">\
    <path d=\"M6 9l6 6 6-6\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.5\" stroke-linecap=\"round\" \
    stroke-linejoin=\"round\"></path></svg>";

/// The tabs of Advanced Widgets: see the [module](self).
pub struct Tabs<S, C = ()> {
    param: Cow<'static, str>,
    chosen: Box<dyn Lens<S, Target = String>>,
    lazy: bool,
    orientation: Orientation,
    design: Design,
    look: WidgetLook<S>,
    children: C,
}

impl<S> Tabs<S> {
    /// Tabs that keep the key of the tab chosen where `chosen` points in the page state, and in the query parameter
    /// `param` of the page's URL, as `tab` in `?tab=billing`; along the top of their panels, each panel rendered.
    pub fn new(param: impl Into<Cow<'static, str>>, chosen: impl Lens<S, Target = String> + 'static) -> Self {
        Self {
            param: param.into(),
            chosen: Box::new(chosen),
            lazy: false,
            orientation: Orientation::Horizontal,
            design: Design::Tabs,
            look: WidgetLook::default(),
            children: (),
        }
    }
}

impl<S, C> Tabs<S, C> {
    /// The same tabs, whose panels are the components of `children`, as the `#[template]` macro writes them.
    pub fn with_children<D>(self, children: D) -> Tabs<S, D> {
        Tabs {
            param: self.param,
            chosen: self.chosen,
            lazy: self.lazy,
            orientation: self.orientation,
            design: self.design,
            look: self.look,
            children,
        }
    }

    /// The same tabs, which render the panel of the tab chosen alone, and the others' by Ajax when they are chosen:
    /// see [lazy tabs](self#lazy-tabs).
    pub fn lazy(mut self) -> Self {
        self.lazy = true;
        self
    }

    /// The same tabs, laid out as `orientation` says.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The same tabs, drawn in `design`.
    pub fn design(mut self, design: Design) -> Self {
        self.design = design;
        self
    }

    /// The same tabs, whose parts take the classes of the look `look` gives from the page's state, which the widgets
    /// in their panels take too. They take [the look around them](Look::around) without it (#301): a
    /// [`Styled`](crate::Styled) component's, else the application's
    /// ([`WidgetsExt::default_look`](crate::WidgetsExt::default_look)), else Antilia's.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }
}

impl<S, C> WithChildren for Tabs<S, C> {
    type Children = C;
}

/// Where the tabs are, by their panels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    /// Along the top.
    #[default]
    Horizontal,
    /// Down the left side.
    Vertical,
}

/// How the tabs are drawn, as Advanced Widgets' designs: the first six for tabs along the top, the last three for tabs
/// down the side, all in both orientations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Design {
    /// Tabs joined to the panel.
    #[default]
    Tabs,
    /// Rounded pills, the chosen one filled.
    Pills,
    /// Plain titles, the chosen one underlined.
    Underline,
    /// A segmented control, the chosen segment raised.
    Segmented,
    /// Folder tabs overlapping each other.
    Folder,
    /// Cards lifted from the page.
    Lifted,
    /// The side bar of an application, with an accent on the chosen entry.
    Sidebar,
    /// Numbered steps joined by a line.
    Steps,
    /// Cards with an arrow pointing at the panel.
    Cards,
}

impl Orientation {
    fn name(self) -> &'static str {
        match self {
            Orientation::Horizontal => "horizontal",
            Orientation::Vertical => "vertical",
        }
    }
}

impl Orientation {
    /// The part of the tabs' element in this orientation.
    fn part(self) -> Part {
        match self {
            Orientation::Horizontal => Part::TABS_HORIZONTAL,
            Orientation::Vertical => Part::TABS_VERTICAL,
        }
    }

    /// The part of the menu of all tabs in this orientation.
    fn menu_part(self) -> Part {
        match self {
            Orientation::Horizontal => Part::MENU_HORIZONTAL,
            Orientation::Vertical => Part::MENU_VERTICAL,
        }
    }
}

impl Design {
    /// The part of the tabs' element in this design.
    fn part(self) -> Part {
        match self {
            Design::Tabs => Part::TABS_TABS,
            Design::Pills => Part::TABS_PILLS,
            Design::Underline => Part::TABS_UNDERLINE,
            Design::Segmented => Part::TABS_SEGMENTED,
            Design::Folder => Part::TABS_FOLDER,
            Design::Lifted => Part::TABS_LIFTED,
            Design::Sidebar => Part::TABS_SIDEBAR,
            Design::Steps => Part::TABS_STEPS,
            Design::Cards => Part::TABS_CARDS,
        }
    }

    /// The part of the list of tabs in this design, for the designs whose list a look draws.
    fn list_part(self) -> Option<Part> {
        match self {
            Design::Tabs => Some(Part::TABS_LIST_TABS),
            Design::Pills => Some(Part::TABS_LIST_PILLS),
            Design::Underline => Some(Part::TABS_LIST_UNDERLINE),
            _ => None,
        }
    }
}

/// A tab the tabs show: its key, its component and its panel's markup.
struct Tab<'a, S> {
    key: &'static str,
    component: &'a dyn Component<S>,
    markup: &'static Markup,
}

impl<S, C: Children<S>> Tabs<S, C> {
    /// The tabs shown, in the order of the markup.
    fn shown<'a>(&'a self, markup: &Markup, state: &S) -> Vec<Tab<'a, S>> {
        markup
            .children()
            .filter_map(|child| {
                let component = self.children.get(child.id())?;
                component.is_visible(state).then_some(Tab {
                    key: child.id(),
                    component,
                    markup: child,
                })
            })
            .collect()
    }

    /// The key of the tab chosen among `shown`: the state's, or else the first one's.
    fn chosen<'t>(&self, shown: &[Tab<'t, S>], state: &S) -> Option<&'static str> {
        let kept = self.chosen.get(state);
        shown
            .iter()
            .find(|tab| kept.is_some_and(|kept| kept.as_str() == tab.key))
            .or_else(|| shown.first())
            .map(|tab| tab.key)
    }

    /// The panel of `id`, as the tabs render it.
    fn panel<'a>(&'a self, tabs: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let shown = self.shown(tabs, state);
        let chosen = self.chosen(&shown, state);
        let tab = shown.into_iter().find(|tab| tab.key == id)?;
        let selected = chosen == Some(tab.key);
        let panel = Panel {
            inner: tab.component,
            key: tab.key,
            tabs,
            selected,
            rendered: selected || !self.lazy,
        };
        Some(Child::owned(Box::new(panel), tab.markup))
    }
}

impl<S, C: Children<S>> Component<S> for Tabs<S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() || cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "Tabs need an element of their own with a body, at {}",
                    markup.location()
                ),
            ));
        }
        let look = self.look.get(state, cx);
        let id = tabs_id(markup, cx.path());
        let shown = self.shown(markup, state);
        let chosen = self.chosen(&shown, state);
        let mut written = Vec::with_capacity(shown.len());
        for tab in &shown {
            written.push(Written {
                key: tab.key,
                title: cx.text(tab.key)?,
                href: with_query(cx.page_url(), &self.param, tab.key),
                panel: panel_id(tab.markup, cx.path(), tab.key)?,
                selected: chosen == Some(tab.key),
            });
        }
        let all = cx.text(ALL_TABS_TEXT)?;

        cx.append_attribute(
            "class",
            &look.classes(&[Part::TABS, self.orientation.part(), self.design.part()]),
            " ",
        );
        cx.set_flag(HOST);
        if cx.is_enabled() {
            let url = cx.event_url(SELECT_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{SELECT_EVENT}"), &url);
        }
        cx.open_tag(markup);
        let list = Tabbed {
            id: &id,
            look: &look,
            orientation: self.orientation,
            design: self.design,
            tabs: &written,
            all: &all,
        };
        list.write(cx.out());
        cx.out().markup("<div");
        cx.out().attribute("class", &look.classes(&[Part::TABS_PANELS]));
        cx.out().markup(">");
        for tab in &shown {
            if let Some(panel) = self.panel(markup, state, tab.key) {
                cx.render_child(tab.key, panel.component(), tab.markup, state)?;
            }
        }
        cx.out().markup("</div>");
        cx.close_tag(markup);
        Ok(())
    }

    /// The ids of its tabs and panels are made of its own (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.panel(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for tab in self.shown(markup, state) {
            if let Some(panel) = self.panel(markup, state, tab.key) {
                visit(tab.key, panel)?;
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
        Box::pin(ready(self.select(event, state, cx)))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::TABS_JS.url());
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::TABS_CSS] {
            head.style(style.url());
        }
        Ok(())
    }

    /// Gives the widgets in their panels their own look, if they have one (#301).
    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.look.provide(state, given);
    }
}

/// A tab as the list of tabs writes it.
struct Written {
    key: &'static str,
    title: String,
    /// The link to the page at the tab.
    href: String,
    /// The `id` of its panel.
    panel: String,
    selected: bool,
}

/// The list of tabs, with the menu of all tabs at its end.
struct Tabbed<'a> {
    /// The `id` of the tabs' element.
    id: &'a str,
    look: &'a Look,
    orientation: Orientation,
    design: Design,
    tabs: &'a [Written],
    /// The text of the button that opens the menu.
    all: &'a str,
}

impl Tabbed<'_> {
    /// Writes the list of tabs in the markup Advanced Widgets' style sheets draw, its parts with the classes of the
    /// look: those the look gives the tabs' list, menu and current entry, as Advanced Widgets' tabs give them.
    fn write(&self, out: &mut HtmlWriter) {
        let antilia = Look::ANTILIA;
        let mut list = vec![Part::TABS_LIST];
        list.extend(self.design.list_part());
        out.markup("<div");
        out.attribute("class", &self.look.classes(&list));
        out.markup(" role=\"tablist\"");
        out.attribute("aria-orientation", self.orientation.name());
        out.markup(">");
        for tab in self.tabs {
            out.markup("<div");
            out.attribute("class", &antilia.classes(&[Part::TAB]));
            out.markup(" role=\"presentation\"");
            out.attribute("data-tab", tab.key);
            if tab.selected {
                out.markup(" data-selected");
            }
            out.markup("><a");
            out.attribute("class", &antilia.classes(&[Part::TAB_BUTTON]));
            out.markup(" role=\"tab\"");
            out.attribute("id", &button_id(self.id, tab.key));
            out.attribute("href", &tab.href);
            out.attribute("aria-selected", if tab.selected { "true" } else { "false" });
            out.attribute("aria-controls", &tab.panel);
            out.attribute("tabindex", if tab.selected { "0" } else { "-1" });
            out.markup("><span");
            out.attribute("class", &antilia.classes(&[Part::TAB_TITLE]));
            out.markup(">");
            out.text(&tab.title);
            out.markup("</span></a></div>");
        }
        self.write_menu(out);
        out.markup("</div>");
    }

    /// Writes the menu of all tabs, hidden until the module shows it: a menu bar of one button, whose menu has an
    /// entry for each tab, a link to the page at it as the tab's own.
    fn write_menu(&self, out: &mut HtmlWriter) {
        let antilia = Look::ANTILIA;
        let menu = format!("{}-all", self.id);
        let button = format!("{menu}-button");
        let entries = format!("{menu}-menu");
        let current = self.look.classes(&[Part::MENU_CURRENT]);
        out.markup("<div");
        out.attribute(
            "class",
            &format!(
                "{OVERFLOW} {}",
                self.look
                    .classes(&[Part::MENU, self.orientation.menu_part(), Part::MENU_BAR])
            ),
        );
        out.attribute("id", &menu);
        out.attribute(CURRENT_CLASSES, &current);
        out.markup(" hidden><ul");
        out.attribute("class", &self.look.classes(&[Part::MENU_LIST, Part::MENU_LIST_BAR]));
        out.markup(" role=\"menubar\"");
        out.attribute("aria-orientation", self.orientation.name());
        out.markup("><li");
        out.attribute("class", &antilia.classes(&[Part::MENU_ITEM]));
        out.markup(" role=\"none\"><button type=\"button\"");
        out.attribute(
            "class",
            &format!(
                "{} {OVERFLOW_BUTTON} {}",
                antilia.classes(&[Part::MENU_LINK]),
                self.look.classes(&[Part::MENU_CURRENT_PARENT])
            ),
        );
        out.attribute("title", self.all);
        out.attribute("aria-label", self.all);
        out.markup(" role=\"menuitem\" tabindex=\"0\"");
        out.attribute("id", &button);
        out.markup(" aria-haspopup=\"menu\"");
        out.attribute("aria-controls", &entries);
        out.markup(" aria-expanded=\"false\">");
        out.markup(CHEVRON);
        out.markup("</button><ul");
        out.attribute("class", &antilia.classes(&[Part::MENU_SUBMENU]));
        out.attribute("id", &entries);
        out.markup(" role=\"menu\"");
        out.attribute("aria-labelledby", &button);
        out.markup(" hidden>");
        for tab in self.tabs {
            out.markup("<li");
            out.attribute("class", &antilia.classes(&[Part::MENU_SUBMENU_ITEM]));
            out.markup(" role=\"none\"><a");
            let link = antilia.classes(&[Part::MENU_SUBMENU_LINK]);
            if tab.selected {
                out.attribute("class", &format!("{link} {current}"));
            } else {
                out.attribute("class", &link);
            }
            out.attribute("href", &tab.href);
            out.attribute("data-tab", tab.key);
            if tab.selected {
                out.markup(" aria-current=\"true\"");
            }
            out.markup(" role=\"menuitem\" tabindex=\"-1\"><span");
            out.attribute("class", &antilia.classes(&[Part::MENU_LABEL]));
            out.markup(">");
            out.text(&tab.title);
            out.markup("</span></a></li>");
        }
        out.markup("</ul></li></ul></div>");
    }
}

impl<S, C: Children<S>> Tabs<S, C> {
    /// Whether the tabs show tab `key`: they have it, and it is visible.
    fn shows(&self, key: &str, state: &S) -> bool {
        self.children
            .get(key)
            .is_some_and(|component| component.is_visible(state))
    }

    /// Handles the event `select`: see the [module](self).
    fn select(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if event.name() != SELECT_EVENT {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the tabs take no `{}` events", event.name()),
            ));
        }
        cx.keep_page();
        let fields = event.form();
        let key = fields
            .get(TAB_FIELD)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tabs' event names no tab"))?;
        if !self.shows(key, state) {
            return Err(Error::new(ErrorKind::NotFound, format!("the tabs show no tab `{key}`")));
        }
        // The tab shown before: the state's, or else the one the browser says, which the first render chose.
        let before = self
            .chosen
            .get(state)
            .map(String::as_str)
            .filter(|kept| self.shows(kept, state))
            .or_else(|| fields.get(FROM_FIELD).filter(|from| self.shows(from, state)))
            .map(str::to_owned);
        let chosen = self
            .chosen
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the lens of the tab chosen points at nothing"))?;
        key.clone_into(chosen);
        if self.lazy && before.as_deref() != Some(key) {
            cx.add(format!("{}{}{key}", cx.path(), ComponentPath::SEPARATOR));
            if let Some(before) = before {
                cx.add(format!("{}{}{before}", cx.path(), ComponentPath::SEPARATOR));
            }
        }
        Ok(())
    }
}

/// A tab's panel: its component, whose element gets the panel's attributes, rendered unless it is a lazy tab not
/// chosen, which renders its element alone.
struct Panel<'a, S> {
    inner: &'a dyn Component<S>,
    key: &'static str,
    /// The tabs' markup, for their `id`.
    tabs: &'a Markup,
    selected: bool,
    rendered: bool,
}

impl<S> Component<S> for Panel<'_, S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let tabs = cx.path().parent().unwrap_or_else(ComponentPath::root);
        let button = button_id(&tabs_id(self.tabs, &tabs), self.key);
        let classes = Look::around(cx).classes(&[Part::TABS_PANEL]);
        cx.append_attribute("class", &classes, " ");
        cx.set_attribute("data-tab", self.key);
        cx.set_attribute("role", "tabpanel");
        cx.set_attribute("aria-labelledby", &button);
        if !self.selected {
            cx.set_flag("hidden");
        }
        if self.rendered {
            return self.inner.render(markup, state, cx);
        }
        cx.set_flag("data-load");
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        self.inner.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.inner.is_enabled(state)
    }

    fn placeholder(&self) -> bool {
        self.inner.placeholder()
    }

    /// Its tab's `aria-controls` points at it, and it loads by Ajax when its tab is first chosen (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if self.rendered {
            self.inner.child(markup, state, id)
        } else {
            None
        }
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if self.rendered {
            self.inner.for_each_child(markup, state, visit)
        } else {
            Ok(())
        }
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if self.rendered {
            self.inner.on_event(event, state, cx)
        } else {
            Box::pin(ready(Err(not_rendered(self.key))))
        }
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        if self.rendered {
            self.inner.on_resource(name, params, state, cx)
        } else {
            Box::pin(ready(Err(not_rendered(self.key))))
        }
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.inner.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        if self.rendered {
            self.inner.head(state, head)
        } else {
            Ok(())
        }
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        if self.rendered { self.inner.form_part() } else { None }
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        if self.rendered {
            self.inner.provide(state, given);
        }
    }

    /// The panel of a tab not chosen hears nothing (#185).
    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        if self.rendered {
            self.inner.on_announcement(announcement);
        }
    }
}

fn not_rendered(key: &str) -> Error {
    Error::new(
        ErrorKind::NotFound,
        format!("the panel of the tab `{key}` is not rendered while another tab is chosen"),
    )
}

/// The `id` of the tabs' element: the template's, or else the markup id of their path.
fn tabs_id(markup: &Markup, path: &ComponentPath) -> String {
    markup
        .element()
        .and_then(|element| element.attribute("id"))
        .map_or_else(|| path.markup_id(), str::to_owned)
}

/// The `id` of the tab `key`'s link, as `@antilia/core`'s tabs give it: `<tabs' id>-tab-<key>`.
fn button_id(tabs: &str, key: &str) -> String {
    format!("{tabs}-tab-{key}")
}

/// The `id` of the panel of tab `key`, whose markup is `markup`, of the tabs at `tabs`.
fn panel_id(markup: &Markup, tabs: &ComponentPath, key: &str) -> Result<String> {
    if let Some(id) = markup.element().and_then(|element| element.attribute("id")) {
        return Ok(id.to_owned());
    }
    tabs.child(key)
        .map(|path| path.markup_id())
        .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))
}

/// `url` with its query parameter `name` set to `value`, in place of the values it had: the link to the page at a tab.
/// The name and the value are ASCII letters, digits, `_` and `-`, which need no encoding.
fn with_query(url: &str, name: &str, value: &str) -> String {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let mut pairs: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && pair.split_once('=').map_or(*pair, |(own, _)| own) != name)
        .collect();
    let set = format!("{name}={value}");
    pairs.push(&set);
    format!("{path}?{}", pairs.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_s_link_sets_its_parameter_and_keeps_the_others() {
        assert_eq!(with_query("", "tab", "billing"), "?tab=billing");
        assert_eq!(with_query("/settings", "tab", "billing"), "/settings?tab=billing");
        assert_eq!(
            with_query("/settings?tab=profile&q=a%20b", "tab", "billing"),
            "/settings?q=a%20b&tab=billing"
        );
        assert_eq!(
            with_query("/settings?tabs=1&tab&tab=x", "tab", "history"),
            "/settings?tabs=1&tab=history"
        );
    }
}
