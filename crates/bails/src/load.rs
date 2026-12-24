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

use crate::{BoxFuture, Child, Component, ComponentPath, Error, ErrorKind, Markup, Model, PageContext, Result};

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
    /// Whether the walk only asks the lazy panels if their content is ready (#1588), and loads nothing.
    asks: bool,
    /// Whether the content of the lazy panel that renders lazily now is ready; `None` until one said so.
    ready: Option<bool>,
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

    /// Whether the content of the lazy panel that renders lazily now loads with it (#1588): `ready` says that it can,
    /// and the request is for the content, not only whether it is ready.
    pub(crate) fn takes_content(&mut self, ready: impl FnOnce(&PageContext<'_>) -> bool) -> bool {
        let ready = ready(self.cx);
        self.ready = Some(ready);
        ready && !self.asks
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
    /// The lazy panels at these paths, which only say whether their content is ready (#1588), and those on the way to
    /// them.
    Ready(&'p [ComponentPath]),
}

/// Where a component is as to the components whose loaders run.
struct Near<'p> {
    /// Whether it is at or below one of them.
    within: bool,
    /// Those below it.
    below: Vec<&'p ComponentPath>,
}

impl<'p> Near<'p> {
    /// Where the page's root is.
    fn root(focus: Focus<'p>) -> Self {
        let targets = match focus {
            Focus::Page => &[],
            Focus::Paths(paths) | Focus::Ready(paths) => paths,
            Focus::Lazy(path) => std::slice::from_ref(path),
        };
        Self {
            within: matches!(focus, Focus::Page) || targets.iter().any(ComponentPath::is_root),
            below: targets.iter().filter(|target| !target.is_root()).collect(),
        }
    }

    /// The ids of the children, of the component at `depth` this is about, that are targets or on the way to some, in
    /// the targets' order, and where each is.
    fn children(&self, depth: usize) -> (Vec<&'p str>, HashMap<&'p str, Near<'p>>) {
        let mut ids = Vec::new();
        let mut children = HashMap::new();
        for target in &self.below {
            let mut segments = target.segments().skip(depth);
            let Some(id) = segments.next() else { continue };
            let child = children.entry(id).or_insert_with(|| {
                ids.push(id);
                Near {
                    within: self.within,
                    below: Vec::new(),
                }
            });
            if segments.next().is_none() {
                child.within = true;
            } else {
                child.below.push(*target);
            }
        }
        (ids, children)
    }
}

/// Runs, concurrently, the loaders of the visible components in `focus` of the tree at `root`, after forgetting what
/// this request loaded before: the state may have changed since, and the data with it. Gives whether the content of the
/// lazy panel in focus is ready (#1588), `true` without one.
pub(crate) async fn run<S>(root: &dyn Component<S>, state: &S, cx: &PageContext<'_>, focus: Focus<'_>) -> Result<bool> {
    let mut waits = false;
    let pending = walk_all(root, state, cx, focus, &mut |_, ready| waits |= !ready)?;
    let mut values = Erased::new();
    for done in try_join_all(pending).await? {
        done(&mut values);
    }
    if let Some(scope) = crate::current::answered() {
        *scope.loaded().0.lock().unwrap_or_else(PoisonError::into_inner) = values;
    }
    Ok(!waits)
}

/// Those of `paths` that are visible lazy panels of the tree at `root` whose content is ready (#1588). It loads nothing.
pub(crate) fn ready<S>(
    root: &dyn Component<S>,
    state: &S,
    cx: &PageContext<'_>,
    paths: &[ComponentPath],
) -> Result<Vec<ComponentPath>> {
    let mut found = Vec::new();
    walk_all(root, state, cx, Focus::Ready(paths), &mut |path, ready| {
        if ready {
            found.push(path.clone());
        }
    })?;
    Ok(found)
}

/// Asks the visible components in `focus` of the tree at `root` for their loaders, and gives what they load, not begun.
/// `heard` gets whether the content of each lazy panel that renders lazily now is ready.
fn walk_all<'a, S>(
    root: &dyn Component<S>,
    state: &S,
    cx: &'a PageContext<'a>,
    focus: Focus<'_>,
    heard: &mut dyn FnMut(&ComponentPath, bool),
) -> Result<Vec<BoxFuture<'a, Result<Done>>>> {
    let mut loads = Loads {
        cx,
        asked: Erased::new(),
        pending: Vec::new(),
        lazily: false,
        stopped: false,
        asks: matches!(focus, Focus::Ready(_)),
        ready: None,
    };
    let lazy = match focus {
        Focus::Lazy(path) => std::slice::from_ref(path),
        Focus::Ready(paths) => paths,
        Focus::Page | Focus::Paths(_) => &[],
    };
    let near = Near::root(focus);
    walk(
        root,
        Markup::empty(),
        state,
        &ComponentPath::root(),
        (&near, lazy),
        &mut loads,
        heard,
    )?;
    Ok(loads.pending)
}

/// Asks `component`, at `path`, and those inside it for their loaders: `near` says where it is as to the components
/// whose loaders run, `lazy` are the lazy panels that render lazily now, and `heard` gets whether the content
/// of each is ready.
fn walk<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &ComponentPath,
    (near, lazy): (&Near<'_>, &[ComponentPath]),
    loads: &mut Loads<'_>,
    heard: &mut dyn FnMut(&ComponentPath, bool),
) -> Result<()> {
    if component.is_loadless() {
        return Ok(());
    }
    let on_way = !near.below.is_empty();
    if !(near.within || on_way) || !crate::configure::visible(component, path.as_str(), state) {
        return Ok(());
    }
    if near.within {
        loads.lazily = lazy.contains(path);
        loads.stopped = false;
        loads.ready = None;
        component.loaders(state, loads);
        if let Some(ready) = loads.ready.take() {
            heard(path, ready);
        }
        if loads.stopped && !on_way {
            return Ok(());
        }
    }
    let (ids, children) = near.children(path.depth());
    let elsewhere = Near {
        within: near.within,
        below: Vec::new(),
    };
    let mut visit = |id: &str, child: &Child<'_, S>| {
        if !crate::component::shown(component, path.as_str(), markup, child.markup(), state) {
            return Ok(());
        }
        let path = path
            .child(id)
            .map_err(|error| Error::new(ErrorKind::Internal, format!("below `{path}`: {error}")))?;
        let near = children.get(id).unwrap_or(&elsewhere);
        walk(
            child.component(),
            child.markup(),
            state,
            &path,
            (near, lazy),
            loads,
            heard,
        )
    };
    if !near.within {
        // On the way to the targets, it builds only the children on the way (#851), all at once (#1012): a list builds
        // the targets' rows, not all its rows. When it answers no child for an id, its children are walked one by one.
        let found = crate::configure::asking(markup, path.as_str(), || component.find_children(markup, state, &ids));
        if let Some(found) = found.into_iter().collect::<Option<Vec<_>>>() {
            return ids.iter().zip(&found).try_for_each(|(id, child)| visit(id, child));
        }
    }
    crate::configure::asking(markup, path.as_str(), || {
        component.for_each_child(markup, state, &mut |id, child| visit(id, &child))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_within_its_target_or_on_the_way_to_it() {
        let targets = ["form:name", "list", "form:note"].map(|path| ComponentPath::parse(path).unwrap());

        let root = Near::root(Focus::Paths(&targets));
        assert!(!root.within);
        let (ids, children) = root.children(0);
        assert_eq!(ids, ["form", "list"]);
        assert!(children["list"].within && children["list"].below.is_empty());
        let form = &children["form"];
        assert!(!form.within);
        assert_eq!(form.below, [&targets[0], &targets[2]]);
        let (ids, children) = form.children(1);
        assert_eq!(ids, ["name", "note"]);
        assert!(children.values().all(|child| child.within && child.below.is_empty()));

        assert!(Near::root(Focus::Page).within);
    }
}
