//! The tabs (#65): a list of tabs above their panels, or beside them, and the panel of the tab chosen, as Advanced
//! Widgets' tabs draw them (`@antilia/core`'s `Tabs`), with the menu of all tabs for more tabs than fit
//! (`TabsOverflowMenu`).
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
//! # Updates
//!
//! The tabs' element is the widget's (`data-bails-widget`): the browser draws the tabs in it. An update of the tabs, or
//! of a component around them, replaces them whole when what the server writes of them changes, as the tab chosen or
//! the titles, and leaves them as the browser shows them otherwise. A handler that changes what a panel shows adds the
//! components inside it, `cx.add("tabs:billing:paid")`, or the panel, `cx.add("tabs:billing")`, which are updated as
//! anywhere else.

use std::borrow::Cow;
use std::future::ready;

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::asset::Asset;
use bails::form::FormPart;
use bails::{
    Announcement, Answer, BoxFuture, Child, Children, Component, ComponentPath, Error, ErrorKind, Event, EventContext,
    Head, Lens, Markup, Params, RenderContext, ResourceContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::{Widget, assets};

/// The tabs' event that chooses a tab, with the fields [`TAB_FIELD`] and [`FROM_FIELD`].
pub const SELECT_EVENT: &str = "select";

/// The field of the [`SELECT_EVENT`] that holds the key of the tab chosen.
pub const TAB_FIELD: &str = "tab";

/// The field of the [`SELECT_EVENT`] that holds the key of the tab the browser showed before, whose panel lazy tabs
/// empty when the state names no tab shown, as before the first choice of a page whose state names none.
pub const FROM_FIELD: &str = "from";

/// The text of the button that opens the menu of all tabs.
const ALL_TABS_TEXT: &str = "antilia-tabs-all";

/// The tabs of Advanced Widgets: see the [module](self).
pub struct Tabs<S, C = ()> {
    param: Cow<'static, str>,
    chosen: Box<dyn Lens<S, Target = String>>,
    lazy: bool,
    orientation: Orientation,
    design: Design,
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

impl Design {
    fn name(self) -> &'static str {
        match self {
            Design::Tabs => "tabs",
            Design::Pills => "pills",
            Design::Underline => "underline",
            Design::Segmented => "segmented",
            Design::Folder => "folder",
            Design::Lifted => "lifted",
            Design::Sidebar => "sidebar",
            Design::Steps => "steps",
            Design::Cards => "cards",
        }
    }
}

/// The options of [`Tabs`], as the browser side reads them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabsOptions {
    /// The key of the tab chosen.
    pub selected: String,
    /// Where the tabs are.
    pub orientation: Orientation,
    /// How they are drawn.
    pub design: Design,
    /// The accessible name and title of the button that opens the menu of all tabs, in the page's language.
    pub all: String,
}

/// The widget the tabs' element is.
struct TabsWidget;

impl Widget for TabsWidget {
    const NAME: &'static str = "tabs";
    type Options = TabsOptions;

    fn script() -> &'static Asset {
        &assets::TABS_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::TABS_CSS]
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
        let id = tabs_id(markup, cx.path());
        let shown = self.shown(markup, state);
        let chosen = self.chosen(&shown, state);
        let mut titles = Vec::with_capacity(shown.len());
        for tab in &shown {
            titles.push(cx.text(tab.key)?);
        }
        let options = TabsOptions {
            selected: chosen.unwrap_or_default().to_owned(),
            orientation: self.orientation,
            design: self.design,
            all: cx.text(ALL_TABS_TEXT)?,
        };
        // What the server writes of the tabs besides their options: their keys, titles and lazy panels.
        let mut written = String::new();
        for (tab, title) in shown.iter().zip(&titles) {
            written.push_str(tab.key);
            written.push('\0');
            written.push_str(title);
            written.push('\0');
        }
        written.push_str(if self.lazy { "lazy" } else { "eager" });

        let page_url = cx.page_url().to_owned();
        let mut controls = Vec::with_capacity(shown.len());
        for tab in &shown {
            controls.push(panel_id(tab.markup, cx.path(), tab.key)?);
        }
        let classes = format!(
            "antilia-tabs antilia-tabs-{} antilia-tabs-{}",
            self.orientation.name(),
            self.design.name()
        );
        cx.append_attribute("class", &classes, " ");
        if cx.is_enabled() {
            let url = cx.event_url(SELECT_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{SELECT_EVENT}"), &url);
        }
        crate::mark_versioned::<TabsWidget>(cx, &options, &written)?;
        cx.open_tag(markup);

        let out = cx.out();
        out.markup("<div class=\"antilia-tabs-list\" role=\"tablist\"");
        out.attribute("aria-orientation", self.orientation.name());
        out.markup(">");
        for ((tab, title), panel) in shown.iter().zip(&titles).zip(&controls) {
            let selected = chosen == Some(tab.key);
            out.markup("<div class=\"antilia-tab\" role=\"presentation\"");
            out.attribute("data-tab", tab.key);
            if selected {
                out.markup(" data-selected");
            }
            out.markup("><a class=\"antilia-tab-button\" role=\"tab\"");
            out.attribute("id", &button_id(&id, tab.key));
            out.attribute("href", &with_query(&page_url, &self.param, tab.key));
            out.attribute("aria-selected", if selected { "true" } else { "false" });
            out.attribute("aria-controls", panel);
            out.attribute("tabindex", if selected { "0" } else { "-1" });
            out.markup("><span class=\"antilia-tab-title\">");
            out.text(title);
            out.markup("</span></a></div>");
        }
        cx.out().markup("</div><div class=\"antilia-tabs-panels\">");
        for tab in &shown {
            if let Some(panel) = self.panel(markup, state, tab.key) {
                cx.render_child(tab.key, panel.component(), tab.markup, state)?;
            }
        }
        cx.out().markup("</div>");
        cx.close_tag(markup);
        Ok(())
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
        crate::head::<TabsWidget>(head);
        Ok(())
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
        cx.append_attribute("class", "antilia-tabs-panel", " ");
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

    #[test]
    fn the_options_are_written_as_the_browser_side_reads_them() {
        let options = TabsOptions {
            selected: "billing".into(),
            orientation: Orientation::Vertical,
            design: Design::Pills,
            all: "All tabs".into(),
        };

        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"selected":"billing","orientation":"vertical","design":"pills","all":"All tabs"}"#
        );
    }
}
