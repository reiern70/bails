//! The popover (#402): a bubble pointing at its trigger, opened and closed by handlers.

use std::fmt;

use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::handle::Address;
use bails::{
    BoxFuture, Child, Children, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup, Mode, Model,
    Named, RenderContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::look::{Look, Part};
use crate::shared::Carrier;
use crate::{assets, modules};

/// The event a popover's element sends once the user closed it.
pub const CLOSE_EVENT: &str = "close";

/// The field of a close naming the opening it closes; a close of another is left alone.
pub const OPENING_FIELD: &str = "opening";

const HOST: &str = "data-antilia-popover";

const CLOSE_ICON: &str = "<svg viewBox=\"0 0 24 24\" width=\"12\" height=\"12\" aria-hidden=\"true\" \
    focusable=\"false\"><path d=\"M6 6l12 12 M18 6L6 18\" fill=\"none\" stroke=\"currentColor\" \
    stroke-width=\"2.5\" stroke-linecap=\"round\"></path></svg>";

/// What the page state keeps of a [`Popover`]: whether it is open, and the element it points at.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PopoverState {
    open: bool,
    opened: u32,
    trigger: String,
    /// What it points at when a handle names it, in place of the id.
    carrier: Option<Carrier>,
}

impl PopoverState {
    /// A popover open at the element of the id `trigger`, as a page starts with it; or, of a
    /// [`Handle`](bails::Handle), at that of the component that carries it nearest to the popover (#1377).
    pub fn opened_at(trigger: impl Named) -> Self {
        let (trigger, carrier) = match trigger.address() {
            Address::Path(id) => (id, None),
            Address::Handle(handle) => (String::new(), Some(Carrier::near_the_widget(handle))),
        };
        Self {
            open: true,
            opened: 1,
            trigger,
            carrier,
        }
    }

    /// Whether the popover is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The id of the element the popover points at, while it is open; `None` for one named by a
    /// [`Handle`](bails::Handle), which [`is_open_at`](Self::is_open_at) tells of.
    pub fn trigger(&self) -> Option<&str> {
        (self.open && self.carrier.is_none()).then_some(self.trigger.as_str())
    }

    /// Whether the popover is open, and `trigger`, as the component whose event runs names it, what it points at: for
    /// a button that opens it and closes it again.
    pub fn is_open_at(&self, cx: &EventContext<'_>, trigger: impl Named) -> bool {
        self.open
            && match trigger.address() {
                Address::Path(id) => self.carrier.is_none() && self.trigger == id,
                Address::Handle(handle) => self.carrier == Some(Carrier::near(handle, cx)),
            }
    }

    /// Opens the popover `popover`, named by its [`Handle`](bails::Handle) (#1377) or its path, pointing at the
    /// element of the id `trigger`, and adds it to the Ajax answer.
    ///
    /// A handle in place of the id, `open(cx, &help, &button)`, names the component whose element it points at: the one
    /// that carries it nearest to the component whose event runs, as the link of a row points at its own row. The
    /// popover does not show once that component, whose event opened it, is no longer in the page.
    pub fn open(&mut self, cx: &mut EventContext<'_>, popover: impl Named, trigger: impl Named) {
        self.open = true;
        self.opened = self.opened.wrapping_add(1);
        (self.trigger, self.carrier) = match trigger.address() {
            Address::Path(id) => (id, None),
            Address::Handle(handle) => (String::new(), Some(Carrier::near(handle, cx))),
        };
        cx.add_named(popover);
    }

    /// Closes the popover `popover`, named by its [`Handle`](bails::Handle) or its path, and adds it to the Ajax answer.
    pub fn close(&mut self, cx: &mut EventContext<'_>, popover: impl Named) {
        self.open = false;
        cx.add_named(popover);
    }

    /// The id of the element it points at, while it is open and the page has the element.
    ///
    /// What a page's state holds may name a component the page has no more, or a handle of an earlier version of the
    /// application: no error for a user, whose page would not show again.
    fn points_at(&self, cx: &RenderContext<'_>) -> Result<Option<String>> {
        if !self.open {
            return Ok(None);
        }
        let Some(carrier) = &self.carrier else {
            return Ok(Some(self.trigger.clone()));
        };
        if let Some(from) = &carrier.from
            && cx.element_id(from).is_none()
        {
            return Ok(None);
        }
        match carrier.path(cx) {
            Ok(path) => Ok(cx.element_id(&path)),
            Err(error) if cx.mode() == Mode::Production => {
                tracing::warn!("the popover at `{}` points at nothing: {error}", cx.path());
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}

/// Where a popover opens: a side of its trigger and the edge it starts at, or the side with the most room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[allow(missing_docs)]
pub enum PopoverPlacement {
    TopLeft,
    TopCenter,
    TopRight,
    RightTop,
    RightCenter,
    RightBottom,
    BottomRight,
    #[default]
    BottomCenter,
    BottomLeft,
    LeftBottom,
    LeftCenter,
    LeftTop,
    Auto,
}

impl PopoverPlacement {
    /// Every placement.
    pub const ALL: [PopoverPlacement; 13] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::RightTop,
        Self::RightCenter,
        Self::RightBottom,
        Self::BottomRight,
        Self::BottomCenter,
        Self::BottomLeft,
        Self::LeftBottom,
        Self::LeftCenter,
        Self::LeftTop,
        Self::Auto,
    ];

    /// Its name in the markup, `top-left`.
    pub fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::RightTop => "right-top",
            Self::RightCenter => "right-center",
            Self::RightBottom => "right-bottom",
            Self::BottomRight => "bottom-right",
            Self::BottomCenter => "bottom-center",
            Self::BottomLeft => "bottom-left",
            Self::LeftBottom => "left-bottom",
            Self::LeftCenter => "left-center",
            Self::LeftTop => "left-top",
            Self::Auto => "auto",
        }
    }
}

/// What a popover stands for, which colors it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs)]
pub enum PopoverVariant {
    #[default]
    Default,
    Info,
    Success,
    Warning,
    Error,
}

impl PopoverVariant {
    /// Every variant.
    pub const ALL: [PopoverVariant; 5] = [Self::Default, Self::Info, Self::Success, Self::Warning, Self::Error];

    fn part(self) -> Part {
        match self {
            Self::Default => Part::POPOVER_DEFAULT,
            Self::Info => Part::POPOVER_INFO,
            Self::Success => Part::POPOVER_SUCCESS,
            Self::Warning => Part::POPOVER_WARNING,
            Self::Error => Part::POPOVER_ERROR,
        }
    }
}

/// The design of a popover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs)]
pub enum PopoverDesign {
    #[default]
    Card,
    Solid,
    Outline,
    Glass,
    Inverse,
    Callout,
    Aurora,
    Comic,
    Neon,
}

impl PopoverDesign {
    /// Every design.
    pub const ALL: [PopoverDesign; 9] = [
        Self::Card,
        Self::Solid,
        Self::Outline,
        Self::Glass,
        Self::Inverse,
        Self::Callout,
        Self::Aurora,
        Self::Comic,
        Self::Neon,
    ];

    fn part(self) -> Part {
        match self {
            Self::Card => Part::POPOVER_CARD,
            Self::Solid => Part::POPOVER_SOLID,
            Self::Outline => Part::POPOVER_OUTLINE,
            Self::Glass => Part::POPOVER_GLASS,
            Self::Inverse => Part::POPOVER_INVERSE,
            Self::Callout => Part::POPOVER_CALLOUT,
            Self::Aurora => Part::POPOVER_AURORA,
            Self::Comic => Part::POPOVER_COMIC,
            Self::Neon => Part::POPOVER_NEON,
        }
    }
}

/// What a [`Popover`] says and how it looks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PopoverOptions {
    /// The title, in its header.
    pub title: Option<String>,
    /// The text of its body, before what the template's body renders.
    pub text: Option<String>,
    /// Where it opens.
    pub placement: PopoverPlacement,
    /// What it stands for.
    pub variant: PopoverVariant,
    /// Its design.
    pub design: PopoverDesign,
    /// Whether it has a close button.
    pub closable: bool,
    /// The widest it gets, a number and a unit of `px`, `%`, `rem`, `em`, `vw` or `ch`; 20rem without one.
    pub max_width: Option<String>,
}

impl Default for PopoverOptions {
    fn default() -> Self {
        Self {
            title: None,
            text: None,
            placement: PopoverPlacement::default(),
            variant: PopoverVariant::default(),
            design: PopoverDesign::default(),
            closable: true,
            max_width: None,
        }
    }
}

impl PopoverOptions {
    /// A closable card at the bottom of its trigger, saying nothing of its own.
    pub fn new() -> Self {
        Self::default()
    }

    /// With the title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// With the text.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// At the placement.
    pub fn placement(mut self, placement: PopoverPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Of the variant.
    pub fn variant(mut self, variant: PopoverVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Of the design.
    pub fn design(mut self, design: PopoverDesign) -> Self {
        self.design = design;
        self
    }

    /// With a close button or without.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// As wide as `width` at most.
    pub fn max_width(mut self, width: impl Into<String>) -> Self {
        self.max_width = Some(width.into());
        self
    }
}

/// Whether `id` is one a popover points at: a letter or `_`, then up to 255 letters, digits, `_`, `:`, `.` or `-`.
fn trigger_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 256
        && chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|each| each.is_ascii_alphanumeric() || matches!(each, '_' | ':' | '.' | '-'))
}

/// Whether `width` is a number of up to five digits, up to four decimals, and a unit of a popover.
fn length(width: &str) -> bool {
    let Some(unit) = ["px", "%", "rem", "em", "vw", "ch"]
        .into_iter()
        .find(|unit| width.ends_with(unit))
    else {
        return false;
    };
    let number = &width[..width.len() - unit.len()];
    let (whole, decimals) = number.split_once('.').map_or((number, None), |(w, d)| (w, Some(d)));
    let digits =
        |part: &str, most: usize| !part.is_empty() && part.len() <= most && part.bytes().all(|b| b.is_ascii_digit());
    digits(whole, 5) && decimals.is_none_or(|decimals| digits(decimals, 4))
}

type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// A popover pointing at its trigger, open while its [`PopoverState`] says so; what the template's body renders goes
/// into its body.
///
/// ```
/// use antilia_widgets::{Popover, PopoverOptions, PopoverState};
/// use bails::lens;
///
/// struct Page {
///     help: PopoverState,
/// }
///
/// let help: Popover<Page, _, _> =
///     Popover::new(lens!(Page => help), |_: &Page| PopoverOptions::new().title("Help").text("Your name"));
/// # let _ = help;
/// ```
pub struct Popover<S, L, M, C = ()> {
    state: L,
    options: M,
    on_close: Option<Handler<S>>,
    children: C,
}

impl<S, L, M> Popover<S, L, M> {
    /// A popover open while the [`PopoverState`] `state` points at says so, as `options` reads it from the page state.
    pub fn new(state: L, options: M) -> Self {
        Self {
            state,
            options,
            on_close: None,
            children: (),
        }
    }
}

impl<S, L, M, C> Popover<S, L, M, C> {
    /// The same popover with the components of its template's body.
    pub fn with_children<D>(self, children: D) -> Popover<S, L, M, D> {
        Popover {
            state: self.state,
            options: self.options,
            on_close: self.on_close,
            children,
        }
    }

    /// The same popover, running `handler` when the user closed it in the browser, once it is closed in the state.
    pub fn on_close(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }
}

impl<S, L, M, C> WithChildren for Popover<S, L, M, C> {
    type Children = C;
}

impl<S, L, M, C> Popover<S, L, M, C>
where
    L: Lens<S, Target = PopoverState>,
{
    fn is_open(&self, state: &S) -> bool {
        self.state.get(state).is_some_and(PopoverState::is_open)
    }
}

impl<S, L, M, C> Component<S> for Popover<S, L, M, C>
where
    S: Send + Sync,
    L: Lens<S, Target = PopoverState>,
    M: Model<S, Value = PopoverOptions>,
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() {
            let name = markup.element().map_or("", |element| element.name());
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a Popover needs an element with a body, but <{name}> at {} has none",
                    markup.location()
                ),
            ));
        }
        let popover = self.state.get(state).cloned().unwrap_or_default();
        let trigger = popover.points_at(cx)?.filter(|id| trigger_id(id));
        let options = self.options.get(state);
        if let Some(width) = options.max_width.as_deref().filter(|width| !length(width)) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a Popover is no wider than a length, not `{width}`",
                    markup.location()
                ),
            ));
        }
        cx.set_attribute(HOST, &popover.opened.to_string());
        if options.placement != PopoverPlacement::BottomCenter {
            cx.set_attribute("data-placement", options.placement.name());
        }
        if let Some(width) = &options.max_width {
            cx.set_attribute("data-max-width", width);
        }
        if cx.is_enabled() {
            let url = cx.event_url(CLOSE_EVENT);
            cx.set_attribute(format!("{}{CLOSE_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        let title_id = options
            .title
            .as_ref()
            .filter(|title| !title.is_empty())
            .and_then(|_| cx.markup_id(markup))
            .map(|id| format!("{id}-title"));
        let label = cx.text("antilia-popover-close").unwrap_or_else(|_| "Close".to_owned());
        cx.open_tag(markup);
        if let Some(trigger) = &trigger {
            let look = Look::around(cx);
            let out = cx.out();
            out.markup("<div");
            out.attribute(
                "class",
                &look.classes(&[Part::POPOVER, options.variant.part(), options.design.part()]),
            );
            out.attribute("data-trigger", trigger);
            out.markup(" role=\"dialog\" tabindex=\"-1\" popover=\"manual\"");
            if let Some(id) = &title_id {
                out.attribute("aria-labelledby", id);
            }
            out.markup("><div");
            out.attribute("class", &look.classes(&[Part::POPOVER_ARROW]));
            out.markup("></div>");
            if title_id.is_some() || options.closable {
                out.markup("<div");
                out.attribute("class", &look.classes(&[Part::POPOVER_HEADER]));
                out.markup(">");
                if let (Some(id), Some(title)) = (&title_id, &options.title) {
                    out.markup("<div");
                    out.attribute("id", id);
                    out.attribute("class", &look.classes(&[Part::POPOVER_TITLE]));
                    out.markup(">");
                    out.text(title);
                    out.markup("</div>");
                }
                if options.closable {
                    out.markup("<button type=\"button\"");
                    out.attribute("class", &look.classes(&[Part::POPOVER_CLOSE]));
                    out.attribute("title", &label);
                    out.attribute("aria-label", &label);
                    out.markup(">");
                    out.markup(CLOSE_ICON);
                    out.markup("</button>");
                }
                out.markup("</div>");
            }
            out.markup("<div");
            out.attribute("class", &look.classes(&[Part::POPOVER_BODY]));
            out.markup(">");
            if let Some(text) = &options.text {
                out.text(text);
            }
            cx.render_body(markup, &self.children, state)?;
            cx.out().markup("</div></div>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    /// Opening and closing the popover renders it again.
    fn has_markup_id(&self) -> bool {
        true
    }

    /// The components of the popover's body, while it is open.
    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if !self.is_open(state) {
            return None;
        }
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if !self.is_open(state) {
            return Ok(());
        }
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if self.is_open(state) {
            return Ok(());
        }
        for_each_child_of(markup, &self.children, visit)
    }

    /// The user closed the popover in the browser: it closes, and its handler runs.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = if event.name() != CLOSE_EVENT {
            Err(Error::new(
                ErrorKind::NotFound,
                format!("a Popover takes no `{}` events", event.name()),
            ))
        } else {
            cx.param::<u32>(OPENING_FIELD).and_then(|opening| {
                let opening = opening.ok_or_else(|| {
                    Error::new(
                        ErrorKind::BadRequest,
                        format!("a Popover's close names no `{OPENING_FIELD}`"),
                    )
                })?;
                let open = |popover: &&mut PopoverState| popover.is_open() && opening == popover.opened;
                match self.state.get_mut(state).filter(open) {
                    Some(popover) => {
                        let path = cx.path().to_string();
                        popover.close(cx, path);
                        if let Some(handler) = &self.on_close {
                            handler(state, cx);
                        }
                    }
                    None => cx.keep_page(),
                }
                Ok(())
            })
        };
        Box::pin(std::future::ready(result))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::POPOVER_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::POPOVER_CSS,
            &assets::SERVER_POPOVER_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S, L, M, C> fmt::Debug for Popover<S, L, M, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Popover").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::{length, trigger_id};

    #[test]
    fn a_trigger_id_is_a_name_of_the_markup() {
        assert!(trigger_id("status-button") && trigger_id("_a:b.c") && trigger_id(&"a".repeat(256)));
        assert!(!trigger_id("") && !trigger_id("1a") && !trigger_id("a b") && !trigger_id(&"a".repeat(257)));
    }

    #[test]
    fn a_width_is_a_number_and_a_unit() {
        assert!(length("16rem") && length("12.5em") && length("100%") && length("99999.9999px"));
        assert!(!length("rem") && !length("1px;color:red") && !length("1.px") && !length("123456px") && !length("2pt"));
    }
}
