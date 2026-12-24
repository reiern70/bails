//! What the widgets share: a lens for the components of one, a component named by its handle, and whether a child is
//! visible.

use std::sync::Arc;

use bails::handle::Address;
use bails::{Component, ComponentPath, Error, ErrorKind, EventContext, Handle, Lens, RenderContext, Result};
use serde::{Deserialize, Serialize};

/// A component a handler named by its handle, kept until the widget that asks for it renders (#1377).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Carrier {
    handle: Handle,
    /// The component whose event named it, which the one meant is the nearest to; `None` for the widget itself.
    pub(crate) from: Option<ComponentPath>,
}

impl Carrier {
    /// The component that carries `handle` nearest to the widget.
    pub(crate) fn near_the_widget(handle: Handle) -> Self {
        Self { handle, from: None }
    }

    /// The component that carries `handle` nearest to the one whose event runs.
    pub(crate) fn near(handle: Handle, cx: &EventContext<'_>) -> Self {
        Self {
            handle,
            from: Some(cx.path().clone()),
        }
    }

    /// Its path in the page, as the widget renders.
    pub(crate) fn path(&self, cx: &RenderContext<'_>) -> Result<ComponentPath> {
        match &self.from {
            Some(from) => cx.path_near(&self.handle, from),
            None => cx.path_of(&self.handle),
        }
    }
}

/// Refuses a `key` that is not the id of one child, as one that holds a path's separator.
pub(crate) fn child_id(key: &str) -> Result<()> {
    ComponentPath::root()
        .child(key)
        .map(drop)
        .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))
}

/// A lens that the components of a widget share.
pub(crate) struct Shared<L>(pub(crate) Arc<L>);

impl<L> Clone for Shared<L> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S, L: Lens<S>> Lens<S> for Shared<L> {
    type Target = L::Target;

    fn get<'s>(&self, state: &'s S) -> Option<&'s L::Target> {
        self.0.get(state)
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut L::Target> {
        self.0.get_mut(state)
    }

    fn place(&self, state: &S) -> Option<String> {
        self.0.place(state)
    }
}

/// A handler that renders `component` again.
pub(crate) fn adding<S: 'static>(component: Address) -> impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static {
    move |_, cx| cx.add(component.clone())
}

/// Whether `component`, the child `id` of a component, is visible: as configured below that component's path `at`, when
/// it is known.
pub(crate) fn visible<S>(component: &dyn Component<S>, at: Option<&ComponentPath>, id: &str, state: &S) -> bool {
    match at.and_then(|at| at.child(id).ok()) {
        Some(path) => bails::configure::of(component, path.as_str(), state).is_visible(),
        None => component.is_visible(state),
    }
}
