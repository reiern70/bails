//! Advanced Widgets' resizable elements (#417): any component resized by its edge or its corner, its size kept in the
//! page state through a lens.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use bails::form::FormPart;
use bails::markup::ElementKind;
use bails::{
    Announcement, Answer, BoxFuture, Child, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup,
    Model, Params, RenderContext, ResourceContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::{assets, modules};

/// The event the module sends with the size the user gave, in the fields `width` and `height`.
pub const RESIZE_EVENT: &str = "resize";

/// The most pixels a size the browser sends holds.
pub const MOST_PIXELS: u32 = 10_000;

/// The smallest size of a dimension without one of its own, in pixels.
const LEAST_PIXELS: u32 = 32;

/// The attribute a resizable element's module finds it by, of its [`ResizeAxis`].
const AXIS_ATTRIBUTE: &str = "data-antilia-resizable";

/// What a resizable element's border box measures once the user resized it; `None` where the page's CSS sizes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResizableSize {
    /// The width in pixels.
    pub width: Option<u32>,
    /// The height in pixels.
    pub height: Option<u32>,
}

impl ResizableSize {
    /// A width and a height.
    pub fn of(width: u32, height: u32) -> Self {
        Self {
            width: Some(width),
            height: Some(height),
        }
    }

    /// A height alone.
    pub fn height(height: u32) -> Self {
        Self {
            width: None,
            height: Some(height),
        }
    }

    /// A width alone.
    pub fn width(width: u32) -> Self {
        Self {
            width: Some(width),
            height: None,
        }
    }
}

/// The edge, or the corner, the user drags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResizeAxis {
    /// The bottom edge: the height.
    #[default]
    Vertical,
    /// The right edge: the width.
    Horizontal,
    /// The bottom right corner: both.
    Both,
}

impl ResizeAxis {
    /// Its name in the markup.
    pub fn name(self) -> &'static str {
        match self {
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
            Self::Both => "both",
        }
    }

    pub(crate) fn resizes_width(self) -> bool {
        self != Self::Vertical
    }

    pub(crate) fn resizes_height(self) -> bool {
        self != Self::Horizontal
    }
}

/// The smallest and the largest size of a dimension, in pixels.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Bounds {
    pub(crate) min: Option<u32>,
    pub(crate) max: Option<u32>,
}

impl Bounds {
    fn clamp(self, pixels: u32) -> u32 {
        let pixels = self.max.map_or(pixels, |max| pixels.min(max));
        pixels.max(self.min.unwrap_or(LEAST_PIXELS))
    }
}

type Flag<S> = Box<dyn Model<S, Value = bool>>;

type ResizeHandler<S> = Arc<dyn Fn(&mut S, ResizableSize, &mut EventContext<'_>) + Send + Sync>;

/// A component whose element the user resizes, by its bottom edge, its right edge or its bottom right corner.
///
/// ```
/// use antilia_widgets::{Resizable, ResizableSize, ResizeAxis};
/// use bails::Container;
///
/// #[derive(Default)]
/// struct Notes {
///     note: ResizableSize,
/// }
///
/// let note = Resizable::new(Container::empty(), ResizeAxis::Vertical, bails::lens!(Notes => note))
///     .min_height(80)
///     .max_height(480);
/// # let _ = note;
/// ```
pub struct Resizable<S, C, L> {
    inner: C,
    size: L,
    axis: ResizeAxis,
    width: Bounds,
    height: Bounds,
    step: Option<u32>,
    label: Cow<'static, str>,
    resizable: Option<Flag<S>>,
    on_resize: Option<ResizeHandler<S>>,
}

impl<S, C: Component<S>, L: Lens<S, Target = ResizableSize>> Resizable<S, C, L> {
    /// `inner` resized along `axis`, its size in the page state where `size` reaches.
    pub fn new(inner: C, axis: ResizeAxis, size: L) -> Self {
        Self {
            inner,
            size,
            axis,
            width: Bounds::default(),
            height: Bounds::default(),
            step: None,
            label: Cow::Borrowed("antilia-resizable-handle"),
            resizable: None,
            on_resize: None,
        }
    }
}

impl<S, C, L> Resizable<S, C, L> {
    /// The smallest width, 32 pixels by default.
    pub fn min_width(mut self, pixels: u32) -> Self {
        self.width.min = Some(pixels.min(MOST_PIXELS));
        self
    }

    /// The largest width.
    pub fn max_width(mut self, pixels: u32) -> Self {
        self.width.max = Some(pixels.min(MOST_PIXELS));
        self
    }

    /// The smallest height, 32 pixels by default.
    pub fn min_height(mut self, pixels: u32) -> Self {
        self.height.min = Some(pixels.min(MOST_PIXELS));
        self
    }

    /// The largest height.
    pub fn max_height(mut self, pixels: u32) -> Self {
        self.height.max = Some(pixels.min(MOST_PIXELS));
        self
    }

    /// The pixels an arrow key resizes by, 10 by default; five times as many with Shift.
    pub fn step(mut self, pixels: u32) -> Self {
        self.step = Some(pixels.clamp(1, MOST_PIXELS));
        self
    }

    /// Lets the user resize the element only while `resizable` gives `true`: else it keeps its size and has no handle,
    /// and its content stays enabled.
    pub fn resizable_when(mut self, resizable: impl Model<S, Value = bool> + 'static) -> Self {
        self.resizable = Some(Box::new(resizable));
        self
    }

    fn is_resizable(&self, state: &S) -> bool {
        self.resizable.as_ref().is_none_or(|resizable| resizable.get(state))
    }

    /// The key of the handle's label among the page's texts, `antilia-resizable-handle` by default.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = key.into();
        self
    }

    /// Runs `handler` once the size the user gave is in the page state.
    pub fn on_resize(
        mut self,
        handler: impl Fn(&mut S, ResizableSize, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_resize = Some(Arc::new(handler));
        self
    }

    fn resize(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()>
    where
        L: Lens<S, Target = ResizableSize>,
    {
        if !self.is_resizable(state) {
            return Err(Error::new(ErrorKind::Forbidden, "the element is not resizable now"));
        }
        let size = sent(cx, self.axis, self.width, self.height)?;
        let kept = self
            .size
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the size of the resizable element is not there"))?;
        *kept = size;
        cx.keep_page();
        if let Some(handler) = &self.on_resize {
            handler(state, size, cx);
        }
        Ok(())
    }
}

/// The size an event sends, within the bounds, `None` for a dimension `axis` does not resize; an error of kind
/// [`BadRequest`](ErrorKind::BadRequest) for one that is no number of pixels.
pub(crate) fn sent(cx: &EventContext<'_>, axis: ResizeAxis, width: Bounds, height: Bounds) -> Result<ResizableSize> {
    let pixels = |name: &str, resized: bool, bounds: Bounds| -> Result<Option<u32>> {
        let value = cx.param::<String>(name)?.unwrap_or_default();
        if !resized || value.is_empty() {
            return Ok(None);
        }
        value
            .parse::<u32>()
            .ok()
            .filter(|pixels| (1..=MOST_PIXELS).contains(pixels))
            .map(|pixels| Some(bounds.clamp(pixels)))
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::BadRequest,
                    format!("a resizable element has no {name} `{value}`"),
                )
            })
    };
    Ok(ResizableSize {
        width: pixels("width", axis.resizes_width(), width)?,
        height: pixels("height", axis.resizes_height(), height)?,
    })
}

/// Writes what makes the next element resizable along `axis`: its classes, its bounds, its size and its handle's
/// label, and the URL its size goes to while it is `resizable` and `cx` is enabled.
pub(crate) fn mark_resizable(
    cx: &mut RenderContext<'_>,
    axis: ResizeAxis,
    width: Bounds,
    height: Bounds,
    size: ResizableSize,
    label: &str,
    resizable: bool,
) {
    cx.append_attribute(
        "class",
        &format!("antilia-resizable antilia-resizable-{}", axis.name()),
        " ",
    );
    cx.set_attribute(AXIS_ATTRIBUTE, axis.name());
    cx.set_attribute("data-antilia-handle-label", label);
    if axis.resizes_width() {
        pixels(cx, "data-antilia-min-width", width.min);
        pixels(cx, "data-antilia-max-width", width.max);
        pixels(cx, "data-antilia-width", size.width);
    }
    if axis.resizes_height() {
        pixels(cx, "data-antilia-min-height", height.min);
        pixels(cx, "data-antilia-max-height", height.max);
        pixels(cx, "data-antilia-height", size.height);
    }
    if resizable && cx.is_enabled() {
        cx.default_ajax_attributes(RESIZE_EVENT, bails::ajax::AjaxAttributes::new().no_veil());
        let url = cx.event_url(RESIZE_EVENT);
        cx.set_attribute(format!("{}{RESIZE_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
    } else {
        cx.append_attribute("class", "antilia-resizable-disabled", " ");
    }
}

impl<S, C: WithChildren, L> WithChildren for Resizable<S, C, L> {
    type Children = C::Children;
}

fn pixels(cx: &mut RenderContext<'_>, name: &'static str, value: Option<u32>) {
    if let Some(value) = value {
        cx.set_attribute(name, &value.to_string());
    }
}

impl<S, C, L> Component<S> for Resizable<S, C, L>
where
    S: Send + Sync,
    C: Component<S>,
    L: Lens<S, Target = ResizableSize>,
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
                    "{}: a Resizable needs an element of its own that holds its handle",
                    markup.location()
                ),
            ));
        }
        let size = self.size.get(state).copied().unwrap_or_default();
        let label = cx.text(&self.label)?;
        let resizable = self.is_resizable(state);
        mark_resizable(cx, self.axis, self.width, self.height, size, &label, resizable);
        pixels(cx, "data-antilia-step", self.step);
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
        if event.name() == RESIZE_EVENT {
            return Box::pin(std::future::ready(self.resize(state, cx)));
        }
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
        head.script(modules::RESIZABLE_JS.url());
        for style in [&assets::THEMES_CSS, &assets::RESIZABLE_CSS] {
            head.style(style.url());
        }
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

impl<S, C, L> fmt::Debug for Resizable<S, C, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resizable")
            .field("axis", &self.axis)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("step", &self.step)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}
