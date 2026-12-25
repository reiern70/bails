//! Advanced Widgets' split panel (#115): two panes side by side, or one above the other, with a divider the user
//! drags, moves with the keys or double clicks back, and buttons on it that collapse a pane and restore it. Where the
//! divider is and which pane is collapsed are kept in the page state through a lens, sent by the module
//! `split-panel.js` once the user changed them, so a page loaded again shows them as the user left them.
//!
//! The panes are the template's children `first` and `second`, each in a pane the panel writes around it; a pane's
//! child may be a split panel again, as in an editor's layout:
//!
//! ```html
//! <div bails:id="layout"><div bails:id="first">Files</div><div bails:id="second">Editor</div></div>
//! ```
//!
//! The server writes the position, its limits and the texts as data attributes; the module sets the panes' sizes
//! through the CSSOM, never an inline style.

use std::fmt;
use std::future::ready;

use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::handle::Address;
use bails::{
    BoxFuture, Child, Children, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup, Named,
    RenderContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::look::{Look, Part};
use crate::{assets, modules};

/// The event the module sends once the user moved the divider or collapsed or restored a pane, with
/// [`POSITION_FIELD`] and [`COLLAPSED_FIELD`].
pub const SPLIT_EVENT: &str = "split";

/// The field of the position: `30%`, `250px`, or empty where the panel's own is.
pub const POSITION_FIELD: &str = "position";

/// The field of the collapsed pane: `first`, `second`, or empty.
pub const COLLAPSED_FIELD: &str = "collapsed";

/// The `bails:id` of the first pane's component, left or top.
pub const FIRST: &str = "first";

/// The `bails:id` of the second pane's component, right or bottom.
pub const SECOND: &str = "second";

/// The most pixels a size holds.
pub const MOST_PIXELS: u32 = 100_000;

const LABEL_TEXT: &str = "antilia-split-divider";
const RESTORE_TEXT: &str = "antilia-split-restore";

type Handler<S> = Box<dyn Fn(&mut S, SplitState, &mut EventContext<'_>) + Send + Sync>;

/// Side by side or one above the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitOrientation {
    /// The panes side by side, the divider standing between them.
    #[default]
    Horizontal,
    /// The panes one above the other, the divider lying between them.
    Vertical,
}

impl SplitOrientation {
    /// Its name in the markup.
    pub fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// A pane of a split panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitPane {
    /// The left or top pane.
    First,
    /// The right or bottom pane.
    Second,
}

impl SplitPane {
    /// Its name in the markup and the event.
    pub fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::First, Self::Second].into_iter().find(|pane| pane.name() == name)
    }
}

/// A size of a pane: a share of the room the divider leaves, or pixels, which the first pane keeps when the panel
/// grows or shrinks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitSize {
    /// Percent, from 0 to 100, in hundredths.
    Percent(f64),
    /// Pixels.
    Pixels(u32),
}

impl Default for SplitSize {
    fn default() -> Self {
        Self::Percent(50.0)
    }
}

impl fmt::Display for SplitSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Percent(percent) => write!(f, "{}%", (percent * 100.0).round() / 100.0),
            Self::Pixels(pixels) => write!(f, "{pixels}px"),
        }
    }
}

impl SplitSize {
    /// The size `text` writes, `30%`, `30.25%` or `250px`; `None` when it is none, or out of its range.
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > 12 {
            return None;
        }
        if let Some(number) = text.strip_suffix('%') {
            let percent: f64 = number
                .parse()
                .ok()
                .filter(|_| number.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.'))?;
            return (0.0..=100.0)
                .contains(&percent)
                .then(|| Self::Percent((percent * 100.0).round() / 100.0));
        }
        let number = text.strip_suffix("px")?;
        number
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| number.parse().ok())
            .flatten()
            .filter(|pixels| *pixels <= MOST_PIXELS)
            .map(Self::Pixels)
    }
}

/// What the user chose: where the divider is, `None` where the panel's own position is, and the pane collapsed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SplitState {
    /// The size of the first pane.
    pub position: Option<SplitSize>,
    /// The pane collapsed, if any.
    pub collapsed: Option<SplitPane>,
}

/// Two panes and the divider between them, their [`SplitState`] the one its lens reaches.
pub struct SplitPanel<S, L, C = ()> {
    state: L,
    orientation: SplitOrientation,
    position: SplitSize,
    min: Option<SplitSize>,
    max: Option<SplitSize>,
    min_second: Option<SplitSize>,
    step: Option<SplitSize>,
    resizable: bool,
    collapsible: bool,
    stack_below: Option<u32>,
    on_split: Option<Handler<S>>,
    children: C,
}

impl<S, L> SplitPanel<S, L> {
    /// Panes side by side, half each, the divider moving, as the [`SplitState`] `state` reaches says.
    pub fn new(state: L) -> Self {
        Self {
            state,
            orientation: SplitOrientation::Horizontal,
            position: SplitSize::default(),
            min: None,
            max: None,
            min_second: None,
            step: None,
            resizable: true,
            collapsible: false,
            stack_below: None,
            on_split: None,
            children: (),
        }
    }
}

impl<S, L, C> SplitPanel<S, L, C> {
    /// The same panel with the components of its template, among them [`FIRST`] and [`SECOND`].
    pub fn with_children<D>(self, children: D) -> SplitPanel<S, L, D> {
        SplitPanel {
            state: self.state,
            orientation: self.orientation,
            position: self.position,
            min: self.min,
            max: self.max,
            min_second: self.min_second,
            step: self.step,
            resizable: self.resizable,
            collapsible: self.collapsible,
            stack_below: self.stack_below,
            on_split: self.on_split,
            children,
        }
    }

    /// The same panel, side by side or one above the other.
    pub fn orientation(mut self, orientation: SplitOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The same panel, its first pane of `position` until the user moves the divider, and after a double click on it.
    pub fn position(mut self, position: SplitSize) -> Self {
        self.position = position;
        self
    }

    /// The same panel, its first pane `min` at least.
    pub fn min(mut self, min: SplitSize) -> Self {
        self.min = Some(min);
        self
    }

    /// The same panel, its first pane `max` at most.
    pub fn max(mut self, max: SplitSize) -> Self {
        self.max = Some(max);
        self
    }

    /// The same panel, its second pane `min` at least.
    pub fn min_second(mut self, min: SplitSize) -> Self {
        self.min_second = Some(min);
        self
    }

    /// The same panel, its divider moved by `step` with an arrow key; 5% when not set.
    pub fn step(mut self, step: SplitSize) -> Self {
        self.step = Some(step);
        self
    }

    /// The same panel, whose divider the user moves or not.
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// The same panel, with buttons on its divider that collapse a pane and restore it, or not.
    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    /// The same panel, its panes side by side going one above the other while it is narrower than `pixels`.
    pub fn stack_below(mut self, pixels: u32) -> Self {
        self.stack_below = Some(pixels);
        self
    }

    /// The same panel, running `handler` with what the user chose once it is in the state.
    pub fn on_split(
        mut self,
        handler: impl Fn(&mut S, SplitState, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_split = Some(Box::new(handler));
        self
    }

    fn texts(&self, cx: &RenderContext<'_>) -> Result<Vec<(&'static str, String)>> {
        let (first, second) = match self.orientation {
            SplitOrientation::Horizontal => ("antilia-split-collapse-left", "antilia-split-collapse-right"),
            SplitOrientation::Vertical => ("antilia-split-collapse-top", "antilia-split-collapse-bottom"),
        };
        Ok(vec![
            ("data-antilia-collapse-first", cx.text(first)?),
            ("data-antilia-collapse-second", cx.text(second)?),
            ("data-antilia-restore", cx.text(RESTORE_TEXT)?),
            ("data-antilia-stacked-first", cx.text("antilia-split-collapse-top")?),
            ("data-antilia-stacked-second", cx.text("antilia-split-collapse-bottom")?),
        ])
    }
}

impl<S, L, C> WithChildren for SplitPanel<S, L, C> {
    type Children = C;
}

impl<S, L, C> Component<S> for SplitPanel<S, L, C>
where
    S: Send + Sync,
    L: Lens<S, Target = SplitState>,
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
        let Some(id) = cx.markup_id(markup).filter(|_| markup.element().is_some()) else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a SplitPanel needs an element of its own, at {}", markup.location()),
            ));
        };
        let panes = [FIRST, SECOND].map(|pane| (markup.find(pane), self.children.get(pane)));
        let [(Some(first_markup), Some(first)), (Some(second_markup), Some(second))] = panes else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a SplitPanel needs the components `{FIRST}` and `{SECOND}` in its template, at {}",
                    markup.location()
                ),
            ));
        };
        let kept = self.state.get(state).copied().unwrap_or_default();
        let position = kept.position.unwrap_or(self.position);
        let resizable = self.resizable && cx.is_enabled();
        let look = Look::around(cx);
        let mut classes = look.classes(&[Part::SPLIT]);
        classes.push_str(" antilia-split-");
        classes.push_str(self.orientation.name());
        if matches!(position, SplitSize::Pixels(_)) {
            classes.push_str(" antilia-split-pixels");
        }
        if !resizable {
            classes.push_str(" antilia-split-fixed");
        }
        if let Some(pane) = kept.collapsed.filter(|_| self.collapsible) {
            classes.push_str(" antilia-split-collapsed-");
            classes.push_str(pane.name());
        }
        cx.append_attribute("class", &classes, " ");
        cx.set_attribute("data-antilia-split", self.orientation.name());
        cx.set_attribute("data-antilia-position", &position.to_string());
        cx.set_attribute("data-antilia-initial", &self.position.to_string());
        for (name, size) in [
            ("data-antilia-min", self.min),
            ("data-antilia-max", self.max),
            ("data-antilia-min-second", self.min_second),
            ("data-antilia-step", self.step),
        ] {
            if let Some(size) = size {
                cx.set_attribute(name, &size.to_string());
            }
        }
        if let Some(pixels) = self.stack_below {
            cx.set_attribute("data-antilia-stack-below", &pixels.to_string());
        }
        if self.collapsible {
            let collapsed = kept.collapsed.map_or("", SplitPane::name);
            cx.set_attribute("data-antilia-collapsed", collapsed);
            for (name, text) in self.texts(cx)? {
                cx.set_attribute(name, &text);
            }
        }
        if resizable || (self.collapsible && cx.is_enabled()) {
            cx.default_ajax_attributes(SPLIT_EVENT, bails::ajax::AjaxAttributes::new().no_veil());
            let url = cx.event_url(SPLIT_EVENT);
            cx.set_attribute(format!("{}{SPLIT_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        let label = cx.text(LABEL_TEXT)?;
        let cx_enabled = cx.is_enabled();
        cx.open_tag(markup);
        cx.out().markup("<div");
        cx.out().attribute("id", &format!("{id}-first"));
        cx.out()
            .attribute("class", &look.classes(&[Part::SPLIT_PANE, Part::SPLIT_FIRST]));
        cx.out().markup(">");
        cx.render_child(FIRST, first, first_markup, state)?;
        let out = cx.out();
        out.markup("</div><div");
        out.attribute("class", &look.classes(&[Part::SPLIT_DIVIDER]));
        out.markup(" role=\"separator\"");
        out.attribute(
            "aria-orientation",
            match self.orientation {
                SplitOrientation::Horizontal => "vertical",
                SplitOrientation::Vertical => "horizontal",
            },
        );
        out.attribute("aria-label", &label);
        out.attribute("aria-controls", &format!("{id}-first"));
        let collapsible = self.collapsible && cx_enabled;
        if resizable || collapsible {
            out.markup(" tabindex=\"0\"");
        }
        if resizable {
            if let SplitSize::Percent(percent) = position {
                out.attribute("aria-valuenow", &format!("{}", percent.round()));
            }
            out.markup(" aria-valuemin=\"0\" aria-valuemax=\"100\"");
        } else {
            out.markup(" aria-disabled=\"true\"");
        }
        out.markup(">");
        // For the pointer alone, as Advanced Widgets' are: the keyboard collapses and restores with Enter.
        if collapsible && resizable {
            for pane in [SplitPane::First, SplitPane::Second] {
                out.markup("<span");
                let mut class = look.classes(&[Part::SPLIT_COLLAPSE]);
                class.push_str(" antilia-split-collapse-");
                class.push_str(pane.name());
                out.attribute("class", &class);
                out.markup(" aria-hidden=\"true\"></span>");
            }
        }
        out.markup("</div><div");
        out.attribute("id", &format!("{id}-second"));
        out.attribute("class", &look.classes(&[Part::SPLIT_PANE, Part::SPLIT_SECOND]));
        out.markup(">");
        cx.render_child(SECOND, second, second_markup, state)?;
        cx.out().markup("</div>");
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = if event.name() == SPLIT_EVENT && (self.resizable || self.collapsible) {
            self.split(state, cx)
        } else {
            Err(Error::new(
                ErrorKind::NotFound,
                format!("this SplitPanel takes no `{}` events", event.name()),
            ))
        };
        Box::pin(ready(result))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::SPLIT_PANEL_JS.url());
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::SPLIT_PANEL_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}

/// A split panel, which a handler tells the browser about when it collapses a pane itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitPanelAt {
    panel: Address,
}

impl SplitPanelAt {
    /// The panel `panel` names, by its path, `cases:notes:split`, or its [`Handle`](bails::Handle) (#1533). Named by
    /// its path, its element carries no `id` of the template's.
    pub fn new(panel: impl Named) -> Self {
        Self { panel: panel.address() }
    }

    /// Has the browser collapse `pane`, or restore both with `None`, without writing the panel again, so that the panes
    /// keep what the user did in them. The handler puts the same into the panel's [`SplitState`], and
    /// [`SplitPanel::on_split`], which hears what the user did, does not run.
    pub fn collapse(&self, cx: &mut EventContext<'_>, pane: Option<SplitPane>) {
        cx.call_on_named(self.panel.clone(), "antilia.split.collapse", move |id| {
            vec![serde_json::json!({ "id": id, "pane": pane.map(SplitPane::name) })]
        });
    }
}

impl<S, L, C> SplitPanel<S, L, C>
where
    L: Lens<S, Target = SplitState>,
{
    /// Takes what the browser sent into the state: a position only if the divider moves, a pane collapsed only if
    /// the panel collapses.
    fn split(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let refused = |what: &str, value: &str| {
            Error::new(
                ErrorKind::BadRequest,
                format!("a split panel takes no {what} `{value}`"),
            )
        };
        let position = cx.param::<String>(POSITION_FIELD)?.unwrap_or_default();
        let position = match position.as_str() {
            "" => None,
            text => Some(SplitSize::parse(text).ok_or_else(|| refused(POSITION_FIELD, text))?),
        };
        let collapsed = cx.param::<String>(COLLAPSED_FIELD)?.unwrap_or_default();
        let collapsed = match collapsed.as_str() {
            "" => None,
            name => Some(SplitPane::named(name).ok_or_else(|| refused(COLLAPSED_FIELD, name))?),
        };
        let kept = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the split panel is not there"))?;
        let mut chosen = *kept;
        if self.resizable {
            chosen.position = position;
        }
        if self.collapsible {
            chosen.collapsed = collapsed;
        }
        cx.keep_page();
        if chosen != *kept {
            *kept = chosen;
            if let Some(handler) = &self.on_split {
                handler(state, chosen, cx);
            }
        }
        Ok(())
    }
}

impl<S, L, C> fmt::Debug for SplitPanel<S, L, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitPanel")
            .field("orientation", &self.orientation)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_percent_or_pixels_within_its_range() {
        assert_eq!(SplitSize::parse("30%"), Some(SplitSize::Percent(30.0)));
        assert_eq!(SplitSize::parse("30.256%"), Some(SplitSize::Percent(30.26)));
        assert_eq!(SplitSize::parse("250px"), Some(SplitSize::Pixels(250)));
        for wrong in [
            "", "%", "101%", "-1%", "1e2%", "NaN%", "inf%", "250", "-5px", "1.5px", "100001px", "30 %",
        ] {
            assert_eq!(SplitSize::parse(wrong), None, "{wrong}");
        }
        assert_eq!(SplitSize::Percent(30.26).to_string(), "30.26%");
        assert_eq!(SplitSize::Percent(50.0).to_string(), "50%");
        assert_eq!(SplitSize::Pixels(250).to_string(), "250px");
    }
}
