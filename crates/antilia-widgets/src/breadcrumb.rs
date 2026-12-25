//! The breadcrumb (#117): the path to the page shown, a `<nav>` around an `<ol>` of crumbs, the first ones links back
//! up, the last the page itself. The server writes it whole, in the markup of Advanced Widgets' breadcrumb, whose style
//! sheet draws it with the separator chosen, a chevron, a slash or an arrow, in CSS alone.
//!
//! The crumbs are built in Rust, [`Crumb`]s, from the page state each time the breadcrumb renders: a page may build
//! them from its parameters, or keep them in its state, or in the session, as the user goes deeper. A crumb is
//!
//! - a [link](Crumb::link) to a page, `<a href="/files?path=docs">`, which the browser follows;
//! - an [event](Crumb::event), which runs the breadcrumb's [`on_crumb`](Breadcrumb::on_crumb) with its place in the
//!   trail: the crumb is the breadcrumb's child at `<breadcrumb>:<place>`, a link whose click the client sends by Ajax
//!   and whose `href` sends it without the client;
//! - or a [text](Crumb::text), leading nowhere.
//!
//! Its label is the text of its key, as the application's texts have it, or a text of its own,
//! [`labelled`](Crumb::labelled), such as the name of a folder. The last crumb is the page shown, `aria-current="page"`,
//! whatever it is. A crumb may have a [tooltip](Crumb::tooltip); one the user may not open, [`enabled`](Crumb::enabled)
//! with `false`, shows dimmed, `aria-disabled="true"`, and its event is refused.
//!
//! A long trail collapses, with [`max_items`](Breadcrumb::max_items): it shows its first crumb and its last
//! `max_items - 1`, those between hidden behind a button, «…», which the module `breadcrumb.js` makes show them in place,
//! giving the first of them the focus.

use std::borrow::Cow;
use std::fmt;
use std::future::ready;
use std::sync::Once;

use bails::component::Child;
use bails::head::HeadItem;
use bails::{
    Args, BoxFuture, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Head, Markup, Mode, Model,
    RenderContext, Result,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::icon::Icon;
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The text of the breadcrumb's accessible name, that of its `<nav>`.
pub const LABEL_TEXT: &str = "antilia-breadcrumb-label";

/// The text of the label of the button showing the crumbs hidden, `{ $count }` how many there are.
pub const MORE_TEXT: &str = "antilia-breadcrumb-more";

/// The attribute marking the crumbs a collapsed trail hides.
pub const COLLAPSED_ATTRIBUTE: &str = "data-antilia-collapsed";

/// The event of a crumb that runs the breadcrumb's [`on_crumb`](Breadcrumb::on_crumb).
pub const CLICK_EVENT: &str = "click";

const ELLIPSIS: &str = "…";

type Handler<S> = Box<dyn Fn(&mut S, usize, &mut EventContext<'_>) + Send + Sync>;

/// The separator drawn between the crumbs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Separator {
    /// ›
    #[default]
    Chevron,
    /// /
    Slash,
    /// →
    Arrow,
}

impl Separator {
    fn part(self) -> Part {
        match self {
            Self::Chevron => Part::BREADCRUMB_CHEVRON,
            Self::Slash => Part::BREADCRUMB_SLASH,
            Self::Arrow => Part::BREADCRUMB_ARROW,
        }
    }
}

/// The label or the tooltip of a crumb.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CrumbText {
    /// The text of a key of the application's texts.
    Key(Cow<'static, str>),
    /// A text of its own, written escaped.
    Text(String),
}

/// Where a crumb leads.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Page(String),
    Event,
    Nowhere,
}

/// A crumb of a [`Breadcrumb`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    label: CrumbText,
    target: Target,
    icon: Option<Icon>,
    tooltip: Option<CrumbText>,
    enabled: bool,
}

impl Crumb {
    /// A crumb labelled by the text of `key` that links to `href`, a page of the application: a path from its root,
    /// `/files?path=docs`, or a query or a fragment of the page shown; any other address fails the breadcrumb's render.
    pub fn link(key: impl Into<Cow<'static, str>>, href: impl Into<String>) -> Self {
        Self::new(key.into(), Target::Page(href.into()))
    }

    /// A crumb labelled by the text of `key` that runs the breadcrumb's [`on_crumb`](Breadcrumb::on_crumb).
    pub fn event(key: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key.into(), Target::Event)
    }

    /// A crumb labelled by the text of `key` that leads nowhere.
    pub fn text(key: impl Into<Cow<'static, str>>) -> Self {
        Self::new(key.into(), Target::Nowhere)
    }

    fn new(key: Cow<'static, str>, target: Target) -> Self {
        Self {
            label: CrumbText::Key(key),
            target,
            icon: None,
            tooltip: None,
            enabled: true,
        }
    }

    /// The same crumb, labelled by `label` itself rather than by the text of its key.
    pub fn labelled(mut self, label: impl Into<String>) -> Self {
        self.label = CrumbText::Text(label.into());
        self
    }

    /// The same crumb, with `icon` before its label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same crumb, whose `title` is the text of `key`.
    pub fn tooltip(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.tooltip = Some(CrumbText::Key(key.into()));
        self
    }

    /// The same crumb, whose `title` is `tooltip` itself rather than the text of a key.
    pub fn tooltip_text(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(CrumbText::Text(tooltip.into()));
        self
    }

    /// The same crumb, which the user may open only when `enabled`: else its link shows dimmed and leads nowhere, and
    /// its event is refused. A [text](Crumb::text) and the last crumb, no links, show as they are.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn is_event(&self) -> bool {
        self.target == Target::Event
    }
}

/// Whether `href` leads to a page of the application: a path from its root, or a query or a fragment of the page.
fn same_origin(href: &str) -> bool {
    let path = href.starts_with('/') && !href.starts_with("//") && !href.starts_with("/\\");
    (path || href.starts_with('?') || href.starts_with('#')) && !href.chars().any(char::is_control)
}

/// The crumbs a trail of `count` hides when it shows `max_items` at most: those after the first, up to the last
/// `max_items - 1`; `None` when every crumb shows.
pub fn collapsed_crumbs(count: usize, max_items: usize) -> Option<std::ops::Range<usize>> {
    if max_items == 0 {
        return None;
    }
    let max_items = max_items.max(2);
    (count > max_items).then(|| 1..count - (max_items - 1))
}

/// The path to the page shown: its crumbs as `crumbs` reads them from the page state.
pub struct Breadcrumb<S, M> {
    crumbs: M,
    separator: Separator,
    max_items: usize,
    structured_data: bool,
    on_crumb: Option<Handler<S>>,
}

impl<S, M> Breadcrumb<S, M> {
    /// A breadcrumb of the crumbs `crumbs` gives, a [`Model`] of the page state, every one shown, separated by a
    /// chevron.
    pub fn new(crumbs: M) -> Self {
        Self {
            crumbs,
            separator: Separator::Chevron,
            max_items: 0,
            structured_data: false,
            on_crumb: None,
        }
    }

    /// The same breadcrumb, with `separator` between its crumbs.
    pub fn separator(mut self, separator: Separator) -> Self {
        self.separator = separator;
        self
    }

    /// The same breadcrumb, showing `max_items` crumbs at most, 2 at least; every crumb with 0.
    pub fn max_items(mut self, max_items: usize) -> Self {
        self.max_items = max_items;
        self
    }

    /// The same breadcrumb, whose trail the page's head has as a schema.org `BreadcrumbList`, for search engines
    /// (#1530): every crumb, those hidden included, but those before the last that lead to no page. The addresses take
    /// the application's [public origin](bails::AppBuilder::public_origin): without one, nothing is added.
    pub fn structured_data(mut self) -> Self {
        self.structured_data = true;
        self
    }

    /// The same breadcrumb, running `handler` with the place in the trail of the [event crumb](Crumb::event) clicked.
    pub fn on_crumb(mut self, handler: impl Fn(&mut S, usize, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_crumb = Some(Box::new(handler));
        self
    }
}

impl<S, M> Breadcrumb<S, M>
where
    M: Model<S, Value = Vec<Crumb>>,
{
    /// The place of the event crumb `id` names, one that is not the last.
    fn event_crumb(&self, state: &S, id: &str) -> Option<usize> {
        let place: usize = id.parse().ok().filter(|_| !id.starts_with('+') && id == id.trim())?;
        let crumbs = self.crumbs.get(state);
        (place + 1 < crumbs.len() && crumbs[place].is_event()).then_some(place)
    }
}

/// The address of `href` in the page at `page`, a path from the application's root.
fn address<'a>(page: &str, href: &'a str) -> Cow<'a, str> {
    let kept = match href.as_bytes().first() {
        Some(b'?') => page.split(['?', '#']).next(),
        Some(b'#') => page.split('#').next(),
        _ => return Cow::Borrowed(href),
    };
    Cow::Owned(format!("{}{href}", kept.unwrap_or_default()))
}

/// Adds the trail to the page's head as a schema.org `BreadcrumbList`.
fn add_structured_data(crumbs: &[Crumb], labels: &[String], cx: &mut RenderContext<'_>) -> Result<()> {
    static NO_ORIGIN: Once = Once::new();

    if cx.page_context().is_none() {
        return Ok(());
    }
    if cx.public_url("/").is_none() {
        NO_ORIGIN.call_once(|| {
            tracing::warn!("a breadcrumb's structured data needs the application's `public_origin`: it is left out");
        });
        return Ok(());
    }
    let enabled = cx.is_enabled();
    let mut items: Vec<Value> = Vec::with_capacity(crumbs.len());
    for (place, (crumb, label)) in crumbs.iter().zip(labels).enumerate() {
        let url = match &crumb.target {
            Target::Page(href) if enabled && crumb.enabled => cx.public_url(&address(cx.page_url(), href)),
            _ => None,
        };
        if url.is_none() && place + 1 < crumbs.len() {
            continue;
        }
        let mut item = json!({ "@type": "ListItem", "position": items.len() + 1, "name": label });
        if let Some(url) = url {
            item["item"] = url.into();
        }
        items.push(item);
    }
    if items.is_empty() {
        return Ok(());
    }
    let list = json!({ "@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": items });
    let name = format!("breadcrumb:{}", cx.path());
    cx.page_head(HeadItem::json("application/ld+json", name, &list)?);
    Ok(())
}

fn written(text: &CrumbText, cx: &RenderContext<'_>) -> Result<String> {
    match text {
        CrumbText::Key(key) => cx.text(key),
        CrumbText::Text(text) => Ok(text.clone()),
    }
}

impl<S, M> Component<S> for Breadcrumb<S, M>
where
    S: Send + Sync,
    M: Model<S, Value = Vec<Crumb>>,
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

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(element) = markup.element() else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a Breadcrumb needs an element of its own, at {}", markup.location()),
            ));
        };
        let crumbs = self.crumbs.get(state);
        if let Some(Target::Page(href)) = crumbs.iter().map(|crumb| &crumb.target).find(|target| match target {
            Target::Page(href) => !same_origin(href),
            _ => false,
        }) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a crumb links to `{href}`, no page of the application, at {}",
                    markup.location()
                ),
            ));
        }
        let look = Look::around(cx);
        let collapsed = collapsed_crumbs(crumbs.len(), self.max_items);
        let enabled = cx.is_enabled();
        let labels = crumbs
            .iter()
            .map(|crumb| written(&crumb.label, cx))
            .collect::<Result<Vec<_>>>()?;
        if self.structured_data {
            add_structured_data(&crumbs, &labels, cx)?;
        }
        let tooltips = crumbs
            .iter()
            .map(|crumb| crumb.tooltip.as_ref().map(|tooltip| written(tooltip, cx)).transpose())
            .collect::<Result<Vec<_>>>()?;
        let more = match &collapsed {
            Some(range) => Some(cx.text_with(MORE_TEXT, &Args::new().with("count", range.len() as i64))?),
            None => None,
        };
        let development = cx.mode() == Mode::Development;
        let links: Vec<Option<(String, String, Option<String>)>> = crumbs
            .iter()
            .enumerate()
            .map(|(place, crumb)| {
                (enabled && crumb.enabled && crumb.is_event() && place + 1 < crumbs.len()).then(|| {
                    let path = cx
                        .path()
                        .child(&place.to_string())
                        .unwrap_or_else(|_| ComponentPath::root());
                    (
                        cx.link_url_at(&path, CLICK_EVENT),
                        cx.event_url_at(&path, CLICK_EVENT),
                        development.then(|| path.as_str().to_owned()),
                    )
                })
            })
            .collect();
        cx.append_attribute("class", &look.classes(&[Part::BREADCRUMB, self.separator.part()]), " ");
        // A name the template gives as a text is among the element's messages, not its attributes (#1062).
        let named = ["aria-label", "aria-labelledby"].iter().any(|name| {
            element.attribute(name).is_some() || element.messages().iter().any(|message| message.name() == *name)
        });
        if !named {
            let label = cx.text(LABEL_TEXT)?;
            cx.set_attribute("aria-label", &label);
        }
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<ol");
        out.attribute("class", &look.classes(&[Part::BREADCRUMB_LIST]));
        out.markup(">");
        for (place, crumb) in crumbs.iter().enumerate() {
            let last = place + 1 == crumbs.len();
            if let (Some(range), Some(more)) = (&collapsed, &more)
                && place == range.start
            {
                out.markup("<li");
                out.attribute("class", &look.classes(&[Part::BREADCRUMB_ITEM, Part::BREADCRUMB_MORE]));
                out.markup("><button type=\"button\"");
                out.attribute("class", &look.classes(&[Part::BREADCRUMB_MORE_BUTTON]));
                out.attribute("aria-label", more);
                out.attribute("title", more);
                out.markup(">");
                out.text(ELLIPSIS);
                out.markup("</button></li>");
            }
            let item: &[Part] = if last {
                &[Part::BREADCRUMB_ITEM, Part::BREADCRUMB_CURRENT]
            } else {
                &[Part::BREADCRUMB_ITEM]
            };
            out.markup("<li");
            out.attribute("class", &look.classes(item));
            if collapsed.as_ref().is_some_and(|range| range.contains(&place)) {
                out.attribute(COLLAPSED_ATTRIBUTE, "");
                out.markup(" hidden=\"\"");
            }
            out.markup(">");
            let (link, part) = match &crumb.target {
                _ if last => (false, Part::BREADCRUMB_PAGE),
                Target::Nowhere => (false, Part::BREADCRUMB_TEXT),
                Target::Page(_) | Target::Event => (true, Part::BREADCRUMB_LINK),
            };
            out.markup(if link { "<a" } else { "<span" });
            out.attribute("class", &look.classes(&[part]));
            if let Some(tooltip) = &tooltips[place] {
                out.attribute("title", tooltip);
            }
            match (&crumb.target, &links[place]) {
                _ if last => out.markup(" aria-current=\"page\""),
                (Target::Nowhere, _) => {}
                (Target::Page(href), _) if enabled && crumb.enabled => out.attribute("href", href),
                (Target::Event, Some((link, event, path))) => {
                    if let Some(path) = path {
                        out.attribute("bails:path", path);
                    }
                    out.attribute("href", link);
                    // In a page the link's URL holds the event's, which the client takes from it (#140).
                    let own = if link == event { event.as_str() } else { "" };
                    out.attribute(&format!("{}{CLICK_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), own);
                }
                _ => out.markup(" role=\"link\" aria-disabled=\"true\""),
            }
            out.markup(">");
            if let Some(icon) = &crumb.icon {
                out.markup("<span");
                out.attribute("class", &look.classes(&[Part::BREADCRUMB_ICON]));
                out.markup(" aria-hidden=\"true\">");
                icon.write(out);
                out.markup("</span>");
            }
            out.markup("<span");
            out.attribute("class", &look.classes(&[Part::BREADCRUMB_LABEL]));
            out.markup(">");
            out.text(&labels[place]);
            out.markup("</span>");
            out.markup(if link { "</a>" } else { "</span>" });
            out.markup("</li>");
        }
        out.markup("</ol>");
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let place = self.event_crumb(state, id)?;
        let handler = self.on_crumb.as_ref()?;
        let enabled = self.crumbs.get(state)[place].enabled;
        Some(Child::owned(
            Box::new(EventCrumb {
                place,
                enabled,
                handler,
            }),
            markup,
        ))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let Some(handler) = &self.on_crumb else {
            return Ok(());
        };
        let crumbs = self.crumbs.get(state);
        for (place, crumb) in crumbs.iter().enumerate() {
            if crumb.is_event() && place + 1 < crumbs.len() {
                visit(
                    &place.to_string(),
                    Child::owned(
                        Box::new(EventCrumb {
                            place,
                            enabled: crumb.enabled,
                            handler,
                        }),
                        markup,
                    ),
                )?;
            }
        }
        Ok(())
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        if self.max_items > 0 && collapsed_crumbs(self.crumbs.get(state).len(), self.max_items).is_some() {
            head.script(modules::BREADCRUMB_JS.url());
        }
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::BREADCRUMB_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S, M> fmt::Debug for Breadcrumb<S, M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Breadcrumb")
            .field("separator", &self.separator)
            .field("max_items", &self.max_items)
            .field("structured_data", &self.structured_data)
            .finish_non_exhaustive()
    }
}

/// An event crumb, the breadcrumb's child at `<breadcrumb>:<place>`, whose click runs the breadcrumb's handler.
struct EventCrumb<'a, S> {
    place: usize,
    enabled: bool,
    handler: &'a Handler<S>,
}

impl<S> Component<S> for EventCrumb<'_, S> {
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

    fn render(&self, markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Err(Error::new(
            ErrorKind::Internal,
            format!(
                "a breadcrumb's crumb renders only with its breadcrumb, at {}",
                markup.location()
            ),
        ))
    }

    fn is_enabled(&self, _state: &S) -> bool {
        self.enabled
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = if event.name() == CLICK_EVENT {
            (self.handler)(state, self.place, cx);
            Ok(())
        } else {
            Err(Error::new(
                ErrorKind::NotFound,
                format!("a breadcrumb's crumb takes no `{}` events", event.name()),
            ))
        };
        Box::pin(ready(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crumb_links_to_a_page_of_the_application_only() {
        for href in ["/", "/files?path=docs", "?path=docs", "#top"] {
            assert!(same_origin(href), "{href}");
        }
        for href in [
            "https://example.com/",
            "//example.com/",
            "/\\example.com",
            "javascript:alert(1)",
            "files",
            "/a\nb",
            "",
        ] {
            assert!(!same_origin(href), "{href}");
        }
    }

    #[test]
    fn the_address_of_a_query_or_a_fragment_is_in_the_page_shown() {
        assert_eq!(address("/shop?path=a", "/files?path=docs"), "/files?path=docs");
        assert_eq!(address("/shop?path=a", "?path=docs"), "/shop?path=docs");
        assert_eq!(address("/shop?path=a", "#top"), "/shop?path=a#top");
    }

    #[test]
    fn a_long_trail_hides_the_crumbs_after_the_first_up_to_the_last_ones() {
        assert_eq!(collapsed_crumbs(6, 0), None);
        assert_eq!(collapsed_crumbs(6, 6), None);
        assert_eq!(collapsed_crumbs(6, 4), Some(1..3));
        assert_eq!(collapsed_crumbs(6, 1), Some(1..5));
        assert_eq!(collapsed_crumbs(6, 2), Some(1..5));
        assert_eq!(collapsed_crumbs(2, 2), None);
    }
}
