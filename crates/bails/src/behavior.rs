//! Behaviors (#1128): what a library adds to any component as one object, as Wicket's `Behavior`.

use std::borrow::Cow;

use crate::component::ChangeKind;
use crate::{Event, EventContext, Head, Markup, RenderContext, Result};

/// What is added to any component with [`ComponentExt::with_behavior`](crate::ComponentExt::with_behavior) (#1128):
/// its head items, attributes of its element, events and hooks, as one object.
///
/// ```
/// use bails::behavior::{Behavior, Tag};
/// use bails::{ComponentExt, Head, Label, Result};
///
/// /// A tooltip its script shows.
/// struct Tooltip(&'static str);
///
/// impl<S> Behavior<S> for Tooltip {
///     fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
///         head.script("/tooltip.js");
///         Ok(())
///     }
///
///     fn tag(&self, _state: &S, tag: &mut Tag<'_, '_>) -> Result<()> {
///         tag.set("data-tooltip", self.0);
///         Ok(())
///     }
/// }
///
/// let total = Label::new(|total: &u32| *total).with_behavior(Tooltip("Without taxes"));
/// ```
///
/// Several behaviors of a component run in the order they were attached.
pub trait Behavior<S>: Send + Sync {
    /// Whether it acts in this state: otherwise none of its other methods runs, and its events are refused.
    fn is_enabled(&self, _state: &S) -> bool {
        true
    }

    /// Asks for the head items it needs, after the component's, as [`Component::head`](crate::Component::head).
    fn head(&self, _state: &S, _head: &mut Head<'_>) -> Result<()> {
        Ok(())
    }

    /// Changes the attributes of the component's element, over what the component and the behaviors before it wrote.
    fn tag(&self, _state: &S, _tag: &mut Tag<'_, '_>) -> Result<()> {
        Ok(())
    }

    /// Runs before each render of the component while it is visible.
    fn before_render(&self, _state: &S, _cx: &mut RenderContext<'_>) {}

    /// Runs after each render of the component while it is visible.
    fn after_render(&self, _state: &S, _cx: &mut RenderContext<'_>) {}

    /// Whether the component's element writes its markup id, as with
    /// [`with_markup_id`](crate::ComponentExt::with_markup_id), for the behavior's script to find it.
    fn needs_markup_id(&self) -> bool {
        false
    }

    /// The events its element sends by Ajax to [`on_event`](Self::on_event), separated by spaces: `"click keyup"`.
    /// Asked once, as it is attached. An event the component answers with [`on`](crate::ComponentExt::on) goes there
    /// alone, and one of two behaviors goes to the first that is enabled.
    fn events(&self) -> Cow<'static, str> {
        Cow::Borrowed("")
    }

    /// Answers one of its [`events`](Self::events), as the handler of [`on`](crate::ComponentExt::on) does.
    fn on_event(&self, _event: &Event, _state: &mut S, _cx: &mut EventContext<'_>) {}
}

/// The start tag a [`Behavior`] changes.
pub struct Tag<'a, 'r> {
    markup: &'a Markup,
    cx: &'a mut RenderContext<'r>,
}

impl<'a, 'r> Tag<'a, 'r> {
    pub(crate) fn new(markup: &'a Markup, cx: &'a mut RenderContext<'r>) -> Self {
        Self { markup, cx }
    }

    /// The component's place in its template, with the element as the template has it.
    pub fn markup(&self) -> &Markup {
        self.markup
    }

    /// The context of the render, for a text or a URL.
    pub fn context(&self) -> &RenderContext<'r> {
        self.cx
    }

    /// Sets the attribute `name` to `value`, escaped.
    pub fn set(&mut self, name: impl Into<Cow<'static, str>>, value: &str) -> &mut Self {
        self.change(name.into(), ChangeKind::Set(Some(RenderContext::escape(value))))
    }

    /// Sets the attribute `name` without a value.
    pub fn set_flag(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.change(name.into(), ChangeKind::Set(None))
    }

    /// Appends `value`, escaped, to the attribute `name`, after `separator`.
    pub fn append(&mut self, name: impl Into<Cow<'static, str>>, value: &str, separator: &'static str) -> &mut Self {
        self.change(name.into(), ChangeKind::Append(RenderContext::escape(value), separator))
    }

    /// Removes the attribute `name`.
    pub fn remove(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.change(name.into(), ChangeKind::Remove)
    }

    fn change(&mut self, name: Cow<'static, str>, kind: ChangeKind) -> &mut Self {
        self.cx.change(name, kind, true);
        self
    }
}
