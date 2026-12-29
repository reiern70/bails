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

use crate::lifecycle::{ComponentInfo, Configuring};
use crate::{Component, ComponentPath};

/// A component's visible and enabled, as [`Component::configure`] may change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Configure {
    visible: bool,
    enabled: bool,
    /// Whether the access rule or a listener of the application hid or disabled it.
    pub(crate) refused: bool,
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
        refused: false,
    };
    component.configure(state, &mut configure);
    if let Some(scope) = &scope {
        restrict(scope, component.type_name(), path, &mut configure);
    }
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

/// Has the application's configure listeners (#1589) hide or disable the component of type `component` at `path`.
fn restrict(scope: &crate::current::Scope, component: &'static str, path: &str, configure: &mut Configure) {
    let listeners = scope.configure_listeners();
    if listeners.is_empty() {
        return;
    }
    let before = *configure;
    let path = ComponentPath::walked(path);
    let info = ComponentInfo::new(&path, component, scope.mode());
    for named in listeners {
        named.listener.configuring(&info, &mut Configuring::new(configure));
    }
    configure.refused |= (before.visible && !configure.visible) || (before.enabled && !configure.enabled);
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

thread_local! {
    /// The components the framework is asking for their children on this thread, the innermost last: the address of
    /// each one's markup, and its path.
    static ASKING: RefCell<Vec<(usize, String)>> = const { RefCell::new(Vec::new()) };
}

/// Takes the entry [`mark`] pushed off again, also when the question panics.
pub(crate) struct Asked;

impl Drop for Asked {
    fn drop(&mut self) {
        let _ = ASKING.try_with(|asking| asking.borrow_mut().pop());
    }
}

/// Marks the component at `path`, whose markup is `markup`, as asked for its children while the guard lives.
pub(crate) fn mark(markup: &crate::Markup, path: &str) -> Option<Asked> {
    let key = std::ptr::from_ref(markup) as usize;
    let pushed = ASKING
        .try_with(|asking| asking.borrow_mut().push((key, path.to_owned())))
        .is_ok();
    pushed.then(|| Asked)
}

/// Runs `ask`, in which the framework asks the component at `path`, whose markup is `markup`, for its children, so that
/// the component reads its path there with [`path_of`] (#818).
pub(crate) fn asking<R>(markup: &crate::Markup, path: &str, ask: impl FnOnce() -> R) -> R {
    let _asked = mark(markup, path);
    ask()
}

/// The path of the component whose markup is `markup`, while the framework asks it for its children: in
/// [`Component::child`] and [`Component::for_each_child`], where a widget that reads its children's answers with
/// [`of`] finds the paths they have below it. `None` when it is asked by something else, as by a widget of its own
/// children, or outside a question (#818).
///
/// ```
/// use bails::configure;
/// use bails::{Child, Component, Markup, RenderContext, Result};
///
/// /// Its child `note`, while the child's configure step shows it.
/// struct Note<C> {
///     note: C,
/// }
///
/// impl<S, C: Component<S>> Component<S> for Note<C> {
///     fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
///         Ok(())
///     }
///
///     fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
///         let shown = match configure::path_of(markup) {
///             Some(at) => configure::of(&self.note, at.child("note").ok()?.as_str(), state).is_visible(),
///             // Asked without a path: the framework configures the child it reaches.
///             None => true,
///         };
///         let note = markup.find("note")?;
///         (id == "note" && shown).then(|| Child::borrowed(&self.note, note))
///     }
/// }
///
/// // Outside the framework's questions there is no path to read.
/// assert_eq!(configure::path_of(Markup::empty()), None);
/// ```
pub fn path_of(markup: &crate::Markup) -> Option<crate::ComponentPath> {
    let key = std::ptr::from_ref(markup) as usize;
    ASKING
        .try_with(|asking| {
            asking
                .borrow()
                .iter()
                .rev()
                .find(|(at, _)| *at == key)
                .and_then(|(_, path)| crate::ComponentPath::parse(path).ok())
        })
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::{asking, path_of};
    use crate::{ComponentPath, Markup};

    #[test]
    fn a_component_asked_for_its_children_reads_its_path_the_innermost_question_first() {
        let outer = Markup::empty();
        let inner = Markup::root(&[], "inner");
        assert_eq!(path_of(outer), None);
        asking(outer, "shop", || {
            assert_eq!(path_of(outer), Some(ComponentPath::parse("shop").unwrap()));
            assert_eq!(path_of(&inner), None, "another component's markup has no path");
            asking(&inner, "shop:cart", || {
                assert_eq!(path_of(&inner), Some(ComponentPath::parse("shop:cart").unwrap()));
                assert_eq!(path_of(outer), Some(ComponentPath::parse("shop").unwrap()));
            });
            asking(outer, "shop:again", || {
                assert_eq!(path_of(outer), Some(ComponentPath::parse("shop:again").unwrap()));
            });
            assert_eq!(path_of(outer), Some(ComponentPath::parse("shop").unwrap()));
            assert_eq!(path_of(&inner), None);
        });
        assert_eq!(path_of(outer), None);
    }

    #[test]
    fn a_question_that_panics_leaves_no_path_behind() {
        let markup = Markup::empty();
        let result = std::panic::catch_unwind(|| asking(markup, "shop", || panic!("the child panics")));
        assert!(result.is_err());
        assert_eq!(path_of(markup), None);
    }
}
