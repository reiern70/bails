//! Loadable models (#769): data a component loads for the request it renders in, as Wicket's
//! `LoadableDetachableModel`.
//!
//! ```
//! use bails::load::{Load, Loader};
//! use bails::{ComponentExt, Label, PageContext, Result};
//!
//! struct Shown {
//!     customer: u64,
//! }
//!
//! #[derive(Clone)]
//! struct OrderCount;
//!
//! impl Loader<Shown> for OrderCount {
//!     type Key = u64;
//!     type Value = usize;
//!
//!     fn key(&self, shown: &Shown) -> u64 {
//!         shown.customer
//!     }
//!
//!     async fn load(&self, customer: &u64, _cx: &PageContext<'_>) -> Result<usize> {
//!         Ok(*customer as usize * 2)
//!     }
//! }
//!
//! // Loaded only when the label renders, once a request however many components read it.
//! let count = Label::new(Load::new(OrderCount, |count: &usize| *count)).loads(OrderCount);
//! ```

use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::hash::Hash;
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::future::try_join_all;

use crate::{BoxFuture, Component, ComponentPath, Error, ErrorKind, Markup, Model, PageContext, Result};

/// Loads a value for a request from a key the state `S` gives; never stored.
pub trait Loader<S: ?Sized>: Clone + Send + Sync + 'static {
    /// What the value hangs on: two components whose keys are equal share one load.
    type Key: Hash + Eq + Clone + Send + Sync + 'static;

    /// What it loads.
    type Value: Send + Sync + 'static;

    /// The key for `state`.
    fn key(&self, state: &S) -> Self::Key;

    /// Loads the value for `key`.
    fn load(&self, key: &Self::Key, cx: &PageContext<'_>) -> impl Future<Output = Result<Self::Value>> + Send;
}

/// A model reading what `loader` loaded for this request; the default when it loaded nothing, as outside a request or
/// in a component that did not declare it with [`ComponentExt::loads`](crate::ComponentExt::loads).
pub struct Load<L, F> {
    loader: L,
    read: F,
}

impl<L, F> Load<L, F> {
    /// Reads what `loader` loaded with `read`.
    pub fn new(loader: L, read: F) -> Self {
        Self { loader, read }
    }
}

impl<S: ?Sized, L, F, T> Model<S> for Load<L, F>
where
    L: Loader<S>,
    F: Fn(&L::Value) -> T + Send + Sync,
    T: Default,
{
    type Value = T;

    fn get(&self, state: &S) -> T {
        loaded::<S, L>(&self.loader.key(state)).map_or_else(T::default, |value| (self.read)(&value))
    }
}

/// What `L` loaded for `key` in this request.
fn loaded<S: ?Sized, L: Loader<S>>(key: &L::Key) -> Option<Arc<L::Value>> {
    let scope = crate::current::answered()?;
    let values = scope.loaded().0.lock().unwrap_or_else(PoisonError::into_inner);
    values
        .get(&slot::<S, L>())?
        .downcast_ref::<Values<L::Key, L::Value>>()?
        .get(key)
        .cloned()
}

type Values<K, V> = HashMap<K, Arc<V>>;

/// The slot of `L`'s values among a request's.
fn slot<S: ?Sized, L: Loader<S>>() -> TypeId {
    TypeId::of::<(L, Values<L::Key, L::Value>)>()
}

type Erased = HashMap<TypeId, Box<dyn Any + Send + Sync>>;

/// A request's loaded values, by loader and key; dropped with the request.
#[derive(Default)]
pub(crate) struct Loaded(Mutex<Erased>);

/// Puts a loaded value into the request's values.
type Done = Box<dyn FnOnce(&mut Erased) + Send>;

/// What the components that will render load, declared in [`Component::loaders`] before the render.
pub struct Loads<'a> {
    cx: &'a PageContext<'a>,
    asked: Erased,
    pending: Vec<BoxFuture<'a, Result<Done>>>,
    lazily: bool,
    stopped: bool,
}

impl<'a> Loads<'a> {
    /// Loads what `loader` loads for `state`, unless another component asked for the same key.
    pub fn load<S: ?Sized, L: Loader<S>>(&mut self, loader: &L, state: &S) {
        let key = loader.key(state);
        let asked = self
            .asked
            .entry(slot::<S, L>())
            .or_insert_with(|| Box::new(HashSet::<L::Key>::new()));
        let Some(asked) = asked.downcast_mut::<HashSet<L::Key>>() else {
            return;
        };
        if !asked.insert(key.clone()) {
            return;
        }
        let loader = loader.clone();
        let cx = self.cx;
        self.pending.push(Box::pin(async move {
            let value = Arc::new(loader.load(&key, cx).await?);
            let done: Done = Box::new(move |values: &mut Erased| {
                if let Some(values) = values
                    .entry(slot::<S, L>())
                    .or_insert_with(|| Box::new(Values::<L::Key, L::Value>::new()))
                    .downcast_mut::<Values<L::Key, L::Value>>()
                {
                    values.insert(key, value);
                }
            });
            Ok(done)
        }));
    }

    /// Whether the component renders lazily now: the request is the one of its [`LazyPanel`](crate::LazyPanel).
    pub fn lazily(&self) -> bool {
        self.lazily
    }

    /// Leaves the component's children out: they do not render now.
    pub fn skip_children(&mut self) {
        self.stopped = true;
    }
}

/// The components whose loaders run.
#[derive(Clone, Copy)]
pub(crate) enum Focus<'p> {
    /// Every one the page shows.
    Page,
    /// Those at or below these paths, and those on the way to them.
    Paths(&'p [ComponentPath]),
    /// Those at or below a lazy panel, which renders lazily now, and those on the way to it.
    Lazy(&'p ComponentPath),
}

impl Focus<'_> {
    fn targets(&self) -> &[ComponentPath] {
        match self {
            Focus::Page => &[],
            Focus::Paths(paths) => paths,
            Focus::Lazy(path) => std::slice::from_ref(*path),
        }
    }

    /// Whether `path` is at or below a target, and whether it is on the way to one.
    fn reaches(&self, path: &ComponentPath) -> (bool, bool) {
        if let Focus::Page = self {
            return (true, false);
        }
        let targets = self.targets();
        let within = targets.iter().any(|target| path.is_within(target));
        let on_way = targets.iter().any(|target| target != path && target.is_within(path));
        (within, on_way)
    }
}

/// Runs, concurrently, the loaders of the visible components in `focus` of the tree at `root`, after forgetting what
/// this request loaded before: the state may have changed since, and the data with it.
pub(crate) async fn run<S>(root: &dyn Component<S>, state: &S, cx: &PageContext<'_>, focus: Focus<'_>) -> Result<()> {
    let mut loads = Loads {
        cx,
        asked: Erased::new(),
        pending: Vec::new(),
        lazily: false,
        stopped: false,
    };
    walk(root, Markup::empty(), state, &ComponentPath::root(), focus, &mut loads)?;
    let Loads { pending, .. } = loads;
    let mut values = Erased::new();
    for done in try_join_all(pending).await? {
        done(&mut values);
    }
    if let Some(scope) = crate::current::answered() {
        *scope.loaded().0.lock().unwrap_or_else(PoisonError::into_inner) = values;
    }
    Ok(())
}

fn walk<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &ComponentPath,
    focus: Focus<'_>,
    loads: &mut Loads<'_>,
) -> Result<()> {
    let (within, on_way) = focus.reaches(path);
    if !(within || on_way) || !crate::configure::visible(component, path.as_str(), state) {
        return Ok(());
    }
    if within {
        loads.lazily = matches!(focus, Focus::Lazy(lazy) if lazy == path);
        loads.stopped = false;
        component.loaders(state, loads);
        if loads.stopped && !on_way {
            return Ok(());
        }
    }
    if !within && reach(component, markup, state, path, focus, loads)? {
        return Ok(());
    }
    crate::configure::asking(markup, path.as_str(), || {
        component.for_each_child(markup, state, &mut |id, child| {
            if !crate::component::shown(component, path.as_str(), markup, child.markup(), state) {
                return Ok(());
            }
            let path = path
                .child(id)
                .map_err(|error| Error::new(ErrorKind::Internal, format!("below `{path}`: {error}")))?;
            walk(child.component(), child.markup(), state, &path, focus, loads)
        })
    })
}

/// Walks from `component`, on the way to the targets of `focus`, down to each with [`Component::child`], which builds
/// only the components on the way (#851): a list builds the target's row, not all its rows. Whether it could; when
/// `component` answers no child for an id, its children are walked one by one, as before.
fn reach<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &ComponentPath,
    focus: Focus<'_>,
    loads: &mut Loads<'_>,
) -> Result<bool> {
    let mut ids: Vec<&str> = Vec::new();
    for target in focus.targets() {
        if let Some(id) = target.segments().nth(path.depth())
            && target.is_within(path)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    let mut children = Vec::with_capacity(ids.len());
    for id in ids {
        match crate::configure::asking(markup, path.as_str(), || component.child(markup, state, id)) {
            Some(child) => children.push((id, child)),
            None => return Ok(false),
        }
    }
    for (id, child) in children {
        if !crate::component::shown(component, path.as_str(), markup, child.markup(), state) {
            continue;
        }
        let path = path
            .child(id)
            .map_err(|error| Error::new(ErrorKind::Internal, format!("below `{path}`: {error}")))?;
        walk(child.component(), child.markup(), state, &path, focus, loads)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_within_its_target_or_on_the_way_to_it() {
        let target = ComponentPath::parse("form:name").unwrap();
        let targets = [target.clone()];
        let focus = Focus::Paths(&targets);
        assert_eq!(focus.reaches(&ComponentPath::root()), (false, true));
        assert_eq!(focus.reaches(&ComponentPath::parse("form").unwrap()), (false, true));
        assert_eq!(focus.reaches(&target), (true, false));
        assert_eq!(
            focus.reaches(&ComponentPath::parse("form:name:x").unwrap()),
            (true, false)
        );
        assert_eq!(focus.reaches(&ComponentPath::parse("other").unwrap()), (false, false));
        assert_eq!(Focus::Page.reaches(&target), (true, false));
    }
}
