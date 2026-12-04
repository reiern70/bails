//! Components and the per-request tree (#3), rendered from the templates of #2.
//!
//! A page's tree is built from its state for one request ([`Page::build`](crate::Page::build)) and dropped after it.
//! A component holds no reference to the state and no pointer to its parent: it reads the state through models and
//! lenses (#4) when it renders, and its handler changes the state when an event comes. Its
//! [`ComponentPath`] is known while the tree is walked: in [`RenderContext::path`] while rendering, and in
//! [`EventContext::path`](crate::EventContext::path) while handling an event.
//!
//! Each component renders into the [`Markup`] of its `bails:id` in a template: its element, as the template wrote it,
//! and what the element holds. So a component can also be rendered alone, for an Ajax update (#10): the walk that
//! finds it by path ([`Component::child`]) also finds its markup.
#![allow(unused_variables)] // Stubs of #1: #2 and #3 fill in the bodies.

use std::marker::PhantomData;

use crate::{BoxFuture, ComponentPath, Error, ErrorKind, Event, EventContext, HtmlWriter, Mode, Result};

/// A piece of a page that renders HTML and may answer events.
///
/// `S` is the state of the page the component belongs to (#5). Only [`render`](Self::render) has no default: a leaf
/// without events implements just that. Components with children implement [`child`](Self::child) and
/// [`for_each_child`](Self::for_each_child), so the tree can be walked by path (events, Ajax updates) and as a whole
/// (forms, feedback).
pub trait Component<S>: Send + Sync {
    /// Writes the component's HTML into `cx`: the element of its `markup`, with the changes of its attribute
    /// behaviors, and its body.
    ///
    /// Parents call it through [`RenderContext::render_child`], which keeps the path and skips invisible components.
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()>;

    /// Whether the component is shown. An invisible component renders nothing (or a placeholder, when Ajax may show
    /// it later), and neither it nor its children get events.
    fn is_visible(&self, state: &S) -> bool {
        true
    }

    /// Whether the component takes events. A disabled component still renders, marked as disabled, but neither it
    /// nor its children get events.
    fn is_enabled(&self, state: &S) -> bool {
        true
    }

    /// The child with the given `bails:id` (or list key), with the markup it renders into, or `None` when there is
    /// no such child. `markup` is this component's own.
    ///
    /// A child may be built for the call, such as a list's row, so it comes by value or by reference. It does not
    /// borrow the state, so a handler can change the state while the child is held.
    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        None
    }

    /// Calls `visit` with each child and its id, in the order of the markup, and stops at the first error.
    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        Ok(())
    }

    /// Handles an event sent to this component: a link's click (#3, #6), a form's submit (#9), an Ajax behavior's
    /// event (#10). The handler may change the state; `cx` holds what it can do besides.
    ///
    /// The caller has checked that the component and its ancestors are visible and enabled. The default answers
    /// that the component takes no events.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let error = Error::new(
            ErrorKind::NotFound,
            format!("the component takes no `{}` events", event.name()),
        );
        Box::pin(std::future::ready(Err(error)))
    }
}

/// A child component, with the markup it renders into; see [`Component::child`].
pub struct Child<'a, S> {
    component: ChildComponent<'a, S>,
    markup: &'a Markup,
}

enum ChildComponent<'a, S> {
    Borrowed(&'a dyn Component<S>),
    Owned(Box<dyn Component<S> + 'a>),
}

impl<'a, S> Child<'a, S> {
    /// A child the parent holds.
    pub fn borrowed(component: &'a dyn Component<S>, markup: &'a Markup) -> Self {
        Self {
            component: ChildComponent::Borrowed(component),
            markup,
        }
    }

    /// A child built for the call, such as a list's row.
    pub fn owned(component: Box<dyn Component<S> + 'a>, markup: &'a Markup) -> Self {
        Self {
            component: ChildComponent::Owned(component),
            markup,
        }
    }

    /// The component.
    pub fn component(&self) -> &dyn Component<S> {
        match &self.component {
            ChildComponent::Borrowed(component) => *component,
            ChildComponent::Owned(component) => component.as_ref(),
        }
    }

    /// The markup the component renders into.
    pub fn markup(&self) -> &'a Markup {
        self.markup
    }
}

/// The part of a template that belongs to one `bails:id`: its element, as the template wrote it, and what the
/// element holds, static chunks and the markup of nested ids. The template macro (#2) writes it at compile time.
#[derive(Debug)]
pub struct Markup {
    _todo: (),
}

impl Markup {
    /// Markup with no element and nothing in it: what a page's root component gets, since it renders its own
    /// template.
    pub fn empty() -> &'static Markup {
        todo!("#2")
    }
}

/// Builds the URL that sends an event to a component. The request layer (#6) provides it, since the URLs are its
/// business; tests of components can provide their own.
pub trait EventUrls: Send + Sync {
    /// The URL that sends `event` (`click`, `submit`, `change`) to the component at `path`.
    fn event_url(&self, path: &ComponentPath, event: &str) -> String;
}

/// What a component renders into: the [`HtmlWriter`], the path of the component being rendered, the [`Mode`], and
/// the URLs of events.
///
/// Later issues add what they need, each through a pull request of its own: feedback messages and raw input (#9),
/// texts and the locale (#11).
pub struct RenderContext<'r> {
    _todo: PhantomData<&'r ()>,
}

impl<'r> RenderContext<'r> {
    /// A context that renders the component at `path`: the root for a whole page, or one component for an Ajax
    /// update (#10).
    pub fn new(path: ComponentPath, mode: Mode, urls: &'r dyn EventUrls) -> Self {
        todo!("#3")
    }

    /// The path of the component being rendered.
    pub fn path(&self) -> &ComponentPath {
        todo!("#3")
    }

    /// How the application runs: whether `bails:` attributes stay in the output.
    pub fn mode(&self) -> Mode {
        todo!("#3")
    }

    /// Where the HTML goes.
    pub fn out(&mut self) -> &mut HtmlWriter {
        todo!("#3")
    }

    /// The URL that sends `event` to the component being rendered.
    pub fn event_url(&self, event: &str) -> String {
        todo!("#3")
    }

    /// Renders the child `id` into its `markup`: goes down to its path, renders it if it is visible (or a placeholder,
    /// when Ajax may show it later), and comes back up.
    pub fn render_child<S>(
        &mut self,
        id: &str,
        component: &dyn Component<S>,
        markup: &Markup,
        state: &S,
    ) -> Result<()> {
        todo!("#3")
    }

    /// The HTML written.
    pub fn finish(self) -> String {
        todo!("#3")
    }
}
