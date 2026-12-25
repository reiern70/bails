//! Advanced Widgets' scroll bars (#329): any component scrolling in slim bars of its own, in the colors of the theme,
//! drawn over its edges by the module of `@antilia/rendered`, and scrolled by an event's handler.
//!
//! The component's element keeps scrolling natively, with the wheel, the keys, touch and assistive technology; the
//! thumb can be dragged and a click on the track pages towards it. The element needs a height, or a width, and an
//! `overflow` of `auto` or `scroll`; the module puts it into a `div.antilia-scrollbar` holding the bars. The lists of
//! the drop-downs, the auto-completes and the palettes, a dialog's body its template puts into a
//! `div.antilia-scrollbar`, the bodies of a height of the data tables and the tree grids of a height have them already.

use std::borrow::Cow;
use std::fmt;

use bails::form::FormPart;
use bails::markup::ElementKind;
use bails::{
    Announcement, Answer, BoxFuture, Child, Component, Error, ErrorKind, Event, EventContext, Head, Markup, NamedRef,
    Params, RenderContext, ResourceContext, Result, WithChildren,
};
use serde_json::{Map, Value, json};

use crate::{assets, modules};

/// The attribute of an element given scroll bars, of its [`ScrollbarAxis`].
pub const SCROLLBAR_ATTRIBUTE: &str = "data-antilia-scrollbar";

/// The attribute of the CSS selector of a header at the top of the element, which the vertical bar runs below.
pub const HEADER_ATTRIBUTE: &str = "data-antilia-scrollbar-header";

/// The function of the module an answer calls to scroll an element: `antilia-scrollbar({ id, to, top, left, element,
/// smooth })`.
pub const SCROLL_CALL: &str = "antilia-scrollbar";

/// The longest CSS selector the module takes.
pub const MOST_SELECTOR: usize = 500;

/// The directions the bars are drawn for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarAxis {
    /// Those along which the CSS of the element lets it scroll.
    #[default]
    Auto,
    /// Horizontally only.
    X,
    /// Vertically only.
    Y,
    /// Both ways.
    Both,
}

impl ScrollbarAxis {
    /// Its name in the markup.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "",
            Self::X => "x",
            Self::Y => "y",
            Self::Both => "both",
        }
    }
}

/// Where [`scroll`] scrolls an element to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScrollTo {
    /// Its start.
    Top,
    /// Its end.
    Bottom,
    /// The pixels from its top and from its left; an axis left out stays where it is.
    Position {
        /// From the top.
        top: Option<u32>,
        /// From the left.
        left: Option<u32>,
    },
    /// An element inside it, by a CSS selector relative to it, such as `:scope > p:nth-child(3)`, which then starts at
    /// its top, below its header, and comes into view sideways.
    Element(Cow<'static, str>),
}

/// A component scrolling in the scroll bars of Advanced Widgets.
///
/// ```
/// use antilia_widgets::{Scrollbar, ScrollbarAxis};
/// use bails::Container;
///
/// let notes = Scrollbar::new(Container::empty())
///     .axis(ScrollbarAxis::Y)
///     .header(":scope > table > thead");
/// # let _ = notes;
/// ```
pub struct Scrollbar<C> {
    inner: C,
    axis: ScrollbarAxis,
    header: Option<Cow<'static, str>>,
}

impl<C> Scrollbar<C> {
    /// `inner` in bars along the axes its CSS lets it scroll along.
    pub fn new(inner: C) -> Self {
        Self {
            inner,
            axis: ScrollbarAxis::Auto,
            header: None,
        }
    }

    /// The same component, in bars along `axis`.
    pub fn axis(mut self, axis: ScrollbarAxis) -> Self {
        self.axis = axis;
        self
    }

    /// The same component, whose vertical bar runs below the element of `selector`, relative to the component's, that
    /// stays at its top while the rest scrolls, such as the sticky head of a table: `:scope > table > thead`.
    pub fn header(mut self, selector: impl Into<Cow<'static, str>>) -> Self {
        self.header = Some(selector.into());
        self
    }
}

/// Fails for a selector the module would not take: empty, or longer than [`MOST_SELECTOR`].
fn checked(selector: &str, what: &str) -> Result<()> {
    if selector.trim().is_empty() || selector.len() > MOST_SELECTOR {
        return Err(Error::new(
            ErrorKind::Internal,
            format!("the {what} of a scroll bar is a CSS selector of 1 to {MOST_SELECTOR} bytes: {selector:?}"),
        ));
    }
    Ok(())
}

/// Asks for the module and the style sheets of the scroll bars.
pub(crate) fn styles(head: &mut Head<'_>) {
    head.script(modules::SCROLLBAR_JS.url());
    for style in [&assets::THEMES_CSS, &assets::SCROLLBAR_CSS] {
        head.style(style.url());
    }
}

/// Scrolls `component`, given scroll bars and named by its path or its [`Handle`](bails::Handle) (#1377), as `to` says,
/// smoothly or at once, once the Ajax answer of the event is applied: also when the event renders the component again.
///
/// # Errors
///
/// For an element's selector the module would not take: empty, or longer than [`MOST_SELECTOR`].
pub fn scroll(
    cx: &mut EventContext<'_>,
    component: &(impl NamedRef + ?Sized),
    to: ScrollTo,
    smooth: bool,
) -> Result<()> {
    let mut sent = Map::new();
    match to {
        ScrollTo::Top => {
            sent.insert("to".to_owned(), json!("top"));
        }
        ScrollTo::Bottom => {
            sent.insert("to".to_owned(), json!("bottom"));
        }
        ScrollTo::Position { top, left } => {
            if let Some(top) = top {
                sent.insert("top".to_owned(), json!(top));
            }
            if let Some(left) = left {
                sent.insert("left".to_owned(), json!(left));
            }
        }
        ScrollTo::Element(selector) => {
            checked(&selector, "element")?;
            sent.insert("element".to_owned(), json!(selector));
        }
    }
    if smooth {
        sent.insert("smooth".to_owned(), json!(true));
    }
    cx.call_on_named(component.to_address(), SCROLL_CALL, move |id| {
        let mut sent = sent.clone();
        sent.insert("id".to_owned(), json!(id));
        vec![Value::Object(sent)]
    });
    Ok(())
}

impl<S, C> Component<S> for Scrollbar<C>
where
    S: Send + Sync,
    C: Component<S>,
{
    fn deaf() -> bool {
        <C as Component<S>>::deaf()
    }

    fn is_deaf(&self) -> bool {
        self.inner.is_deaf()
    }

    fn loadless() -> bool {
        <C as Component<S>>::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.inner.is_loadless()
    }

    fn handleless() -> bool {
        <C as Component<S>>::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.inner.is_handleless()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.inner.carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner.timers()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let own = markup
            .element()
            .is_some_and(|element| markup.has_tag() && element.kind() != ElementKind::Void);
        if !own || cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a Scrollbar needs an element of its own that scrolls",
                    markup.location()
                ),
            ));
        }
        cx.set_attribute(SCROLLBAR_ATTRIBUTE, self.axis.name());
        if let Some(header) = &self.header {
            checked(header, "header")?;
            cx.set_attribute(HEADER_ATTRIBUTE, header);
        }
        self.inner.render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.inner.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.inner.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.inner.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<bails::form::MessageText> {
        self.inner.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, S>> {
        self.inner.form_submitter(event)
    }

    fn loaders(&self, state: &S, loads: &mut bails::load::Loads<'_>) {
        self.inner.loaders(state, loads);
    }

    fn configure(&self, state: &S, configure: &mut bails::configure::Configure) {
        self.inner.configure(state, configure);
    }

    fn hears_presence(&self) -> bool {
        self.inner.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<S>> {
        self.inner.row_presence()
    }

    fn presence(&self, state: &S, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        self.inner.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: bails::hooks::Stage, cx: &mut bails::RenderContext<'_>) {
        self.inner.rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.inner.placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.inner.is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.inner.child(markup, state, id)
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        self.inner.find_children(markup, state, ids)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.inner.child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_closed_child(markup, state, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.inner.on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.inner.on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.inner.on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.inner.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.inner.head(state, head)?;
        styles(head);
        Ok(())
    }

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn feedback_panel(&self) -> Option<&bails::form::FeedbackPanel> {
        self.inner.feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.inner.provide(state, given);
    }
}

impl<C: WithChildren> WithChildren for Scrollbar<C> {
    type Children = C::Children;
}

impl<C> fmt::Debug for Scrollbar<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scrollbar")
            .field("axis", &self.axis)
            .field("header", &self.header)
            .finish_non_exhaustive()
    }
}
