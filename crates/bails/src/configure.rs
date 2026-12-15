//! The configure step (#765): each component's visible and enabled worked out once per request tree, then read.
//!
//! ```
//! use bails::configure::Configure;
//! use bails::{ComponentExt, Label};
//!
//! struct Cart {
//!     items: Vec<String>,
//!     locked: bool,
//! }
//!
//! // Runs once for the label in each tree a request builds, however many times it is asked.
//! let total = Label::new(|cart: &Cart| cart.items.len()).on_configure(|cart: &Cart, configure: &mut Configure| {
//!     configure.set_visible(!cart.items.is_empty());
//!     configure.set_enabled(!cart.locked);
//! });
//! ```

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::Component;

/// A component's visible and enabled, as [`Component::configure`] may change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Configure {
    visible: bool,
    enabled: bool,
}

impl Configure {
    /// Visible so far.
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Enabled so far.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Shows or hides it.
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// Enables or disables it.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}

/// A request's configure answers, by component path and type: a stand-in rendered at a path before the real one
/// keeps its own.
#[derive(Default)]
pub(crate) struct Configured(Mutex<Local>);

/// Configure answers by component path and type.
pub(crate) type Local = HashMap<(String, &'static str), Configure>;

impl Configured {
    pub(crate) fn forget(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

/// Forgets the current request's answers: the state or the tree changed, as a handler that asks [`of`] again after it
/// changes the state tells.
pub fn forget() {
    if let Some(scope) = crate::current::answered() {
        scope.configured().forget();
    }
}

/// The configure answer of `component` at `path`: kept per request tree, worked out anew outside a request.
pub(crate) fn configured<S>(component: &(impl Component<S> + ?Sized), path: &str, state: &S) -> Configure {
    configured_in(None, component, path, state)
}

/// [`configured`], kept in `local` outside a request, as for a render of its own.
pub(crate) fn configured_in<S>(
    local: Option<&RefCell<Local>>,
    component: &(impl Component<S> + ?Sized),
    path: &str,
    state: &S,
) -> Configure {
    let scope = crate::current::answered();
    let kept = match &scope {
        Some(scope) => scope
            .configured()
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(path.to_owned(), component.type_name()))
            .copied(),
        None => local.and_then(|local| local.borrow().get(&(path.to_owned(), component.type_name())).copied()),
    };
    if let Some(kept) = kept {
        return kept;
    }
    let mut configure = Configure {
        visible: component.is_visible(state),
        enabled: component.is_enabled(state),
    };
    component.configure(state, &mut configure);
    match (scope, local) {
        (Some(scope), _) => {
            scope
                .configured()
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert((path.to_owned(), component.type_name()), configure);
        }
        (None, Some(local)) => {
            local
                .borrow_mut()
                .insert((path.to_owned(), component.type_name()), configure);
        }
        (None, None) => {}
    }
    configure
}

/// The configure answer of `component`, the child of a widget at `path`, for a widget that asks of its own children.
pub fn of<S>(component: &(impl Component<S> + ?Sized), path: &str, state: &S) -> Configure {
    configured(component, path, state)
}

/// Whether `component`, at `path`, is visible.
pub(crate) fn visible<S>(component: &(impl Component<S> + ?Sized), path: &str, state: &S) -> bool {
    configured(component, path, state).visible
}

/// Whether `component`, at `path`, is visible and enabled.
pub(crate) fn usable<S>(component: &(impl Component<S> + ?Sized), path: &str, state: &S) -> bool {
    let configure = configured(component, path, state);
    configure.visible && configure.enabled
}
