//! Behaviors (#1128): what a library adds to any component as one object, as Wicket's `Behavior`.

use std::borrow::Cow;

use crate::ajax::{AjaxAttributes, Timer};
use crate::component::{ChangeKind, no_such_resource};
use crate::configure::Configure;
use crate::hooks::HookContext;
use crate::push::Topic;
use crate::{Announcement, Answer, Event, EventContext, Head, Markup, Params, RenderContext, ResourceContext, Result};

/// What is added to any component with [`ComponentExt::with_behavior`](crate::ComponentExt::with_behavior) (#1128):
/// its head items, attributes of its element, events, hooks, announcements, pushes, timer and resources, as one object.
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
    /// Whether it acts in this state: otherwise none of its other methods runs with it, its events and resources are
    /// refused, and its pushes and ticks change nothing.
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

    /// How the client sends `event`, one of its [`events`](Self::events) that it answers, as
    /// [`ajax_attributes`](crate::ComponentExt::ajax_attributes), whose own for the event are set over these.
    fn ajax_attributes(&self, _event: &str) -> Option<AjaxAttributes> {
        None
    }

    /// Changes whether the component is visible and enabled, after its own
    /// [`on_configure`](crate::ComponentExt::on_configure).
    fn on_configure(&self, _state: &S, _configure: &mut Configure) {}

    /// Whether [`on_remove`](Self::on_remove) does something, for the page to look for the component after each event.
    fn hears_removal(&self) -> bool {
        false
    }

    /// Runs when an event took the component out of the page, with the state before the event, as
    /// [`on_remove`](crate::ComponentExt::on_remove): only when [`hears_removal`](Self::hears_removal) says `true`.
    fn on_remove(&self, _state: &S, _cx: &mut HookContext<'_>) {}

    /// Hears the announcements that reach the component, after its own handlers: calls [`Announcement::hear`] for each
    /// type it listens for, as [`Component::on_announcement`](crate::Component::on_announcement).
    ///
    /// ```
    /// use bails::behavior::Behavior;
    /// use bails::{Announcement, EventContext};
    ///
    /// struct Saved;
    ///
    /// /// Renders its component again when an order is saved.
    /// struct UpdatedOnSave;
    ///
    /// impl<S> Behavior<S> for UpdatedOnSave {
    ///     fn needs_markup_id(&self) -> bool {
    ///         true
    ///     }
    ///
    ///     fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
    ///         announcement.hear(|_: &Saved, _: &mut S, cx: &mut EventContext<'_>| {
    ///             cx.add_self();
    ///             Ok(())
    ///         });
    ///     }
    /// }
    /// ```
    fn on_announcement(&self, _announcement: &mut Announcement<'_, S>) {}

    /// The topics whose pushes [`on_push`](Self::on_push) answers, to which it subscribes the page. Asked once, as it
    /// is attached.
    fn topics(&self) -> Vec<Topic> {
        Vec::new()
    }

    /// Runs when a push fires one of its [`topics`](Self::topics), as the handler of
    /// [`on_topic`](crate::ComponentExt::on_topic), after the component's own and those of the behaviors before it.
    /// `data` comes back from the browser: take it as the user's input.
    fn on_push(&self, _topic: &Topic, _data: &serde_json::Value, _state: &mut S, _cx: &mut EventContext<'_>) {}

    /// The timer whose ticks [`on_timer`](Self::on_timer) answers, besides the component's own and the other
    /// behaviors'. Asked once, as it is attached.
    fn timer(&self) -> Option<Timer<S>> {
        None
    }

    /// Runs at each tick of its [`timer`](Self::timer), as the handler of [`on_timer`](crate::ComponentExt::on_timer).
    fn on_timer(&self, _state: &mut S, _cx: &mut EventContext<'_>) {}

    /// Answers requests for its resource `name`, at the URL [`Tag::resource_url`] gives, as
    /// [`Component::on_resource`](crate::Component::on_resource). The names are its own: neither the component's nor
    /// another behavior's clash with them.
    fn on_resource(&self, name: &str, _params: &Params, _state: &mut S, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Err(no_such_resource(name))
    }
}

/// The start tag a [`Behavior`] changes.
pub struct Tag<'a, 'r> {
    markup: &'a Markup,
    cx: &'a mut RenderContext<'r>,
    /// What the names of the behavior's resources start with.
    resources: &'a str,
}

impl<'a, 'r> Tag<'a, 'r> {
    pub(crate) fn new(markup: &'a Markup, cx: &'a mut RenderContext<'r>, resources: &'a str) -> Self {
        Self { markup, cx, resources }
    }

    /// The component's place in its template, with the element as the template has it.
    pub fn markup(&self) -> &Markup {
        self.markup
    }

    /// The context of the render, for a text or a URL.
    pub fn context(&self) -> &RenderContext<'r> {
        self.cx
    }

    /// The URL of the behavior's resource `name`, which [`Behavior::on_resource`] answers: ASCII letters, digits and `-`.
    pub fn resource_url(&self, name: &str) -> String {
        self.cx.resource_url(&format!("{}{name}", self.resources))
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
