//! What the widgets share: a lens for the components of one, a component named by its handle, whether a child is
//! visible, and the warning or the error about a name that means nothing.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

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
    move |_, cx| cx.add_named(component.clone())
}

/// Whether `component`, the child `id` of a component, is visible: as configured below that component's path `at`, when
/// it is known.
pub(crate) fn visible<S>(component: &dyn Component<S>, at: Option<&ComponentPath>, id: &str, state: &S) -> bool {
    match at.and_then(|at| at.child(id).ok()) {
        Some(path) => bails::configure::of(component, path.as_str(), state).is_visible(),
        None => component.is_visible(state),
    }
}

/// A name warned about: where, by which call, and the name.
type Warned = (&'static str, &'static str, String);

/// The most names [`warn_unknown`] warns about: they may be made as the application runs.
const MOST_WARNED: usize = 256;

/// Logs that `call` of the widget whose HTML is at `location` names `name`, which `problem` says is nothing of it: a
/// typo, or a name changed in one place alone (#1707). Each is logged once, not at each request.
pub(crate) fn warn_unknown(location: &'static str, call: &'static str, name: &str, problem: &str) {
    static WARNED: Mutex<Option<HashSet<Warned>>> = Mutex::new(None);
    let mut warned = WARNED.lock().unwrap_or_else(PoisonError::into_inner);
    let warned = warned.get_or_insert_default();
    if warned.len() < MOST_WARNED && warned.insert((location, call, name.to_owned())) {
        tracing::warn!("`{call}` names `{name}`, but {problem}, at {location}");
    }
}

/// The error of a `call` of the widget whose HTML is at `location` that names `name`, which `problem` says is nothing of
/// it, where the page would otherwise do what the call forbids: run without a check, a question or a refusal (#1732).
pub(crate) fn unknown_name(location: &'static str, call: &str, name: &str, problem: &str) -> Error {
    Error::new(
        ErrorKind::Internal,
        format!("`{call}` names `{name}`, but {problem}, at {location}"),
    )
}
