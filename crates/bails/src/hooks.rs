//! Per-component lifecycle hooks (#766), as Wicket's `onInitialize`, `onRemove`, `onBeforeRender` and
//! `onAfterRender`, and a hook for a component that comes back after it was removed.
//!
//! A component is identified by its [path](crate::ComponentPath). After an event changed the page's state, the paths
//! of the tree the new state builds are compared with those of the tree the old state built:
//!
//! - a path that is gone was [removed](Presence::Removed): its hook runs on the component the old state built, with
//!   the old state, so what it needs must come from that state or from its path;
//! - a path that is new was [initialized](Presence::Initialized), or [readded](Presence::Readded) when it left the
//!   page before: a component that leaves and comes back is not initialized twice, unless 1,024 others left since
//!   (#1011), as each version keeps only the last ones that left.
//!
//! When a page is made, each of its components is initialized. A component that is only hidden is not removed, as in
//! Wicket. [`Component::rendering`] runs before and after each visible component renders.
//!
//! To find the components that hear their presence, each event walks the tree the old state built and the one the new
//! state builds, and a list builds its rows for each walk. The walks skip a component that says that neither it nor
//! one below it hears ([`Component::is_deaf`]), and build nothing below it (#842): a list whose rows are of
//! [deaf](Component::deaf) types, as labels, links, fields and the containers and template structs that hold only
//! such, decorated with no presence hooks, builds no row for them. A component of a type of one's own is walked until
//! its type says so.
//!
//! The rows a widget renders itself, such as those of a server-side grid, are not components. A widget that hears
//! their presence ([`Component::row_presence`], [`RowHooks`]) has each row at `<widget>:rows:<key>`, compared as the
//! paths are (#782). The page's data is loaded again after the event, so the rows are those the new version shows,
//! and each version keeps its rows' keys with the fields the widget keeps of them: a removed row's hook gets those,
//! since its data cannot be loaded again as it was.
//!
//! ```
//! use bails::hooks::HookContext;
//! use bails::{ComponentExt, Label};
//!
//! struct Chart {
//!     shown: bool,
//! }
//!
//! // The chart's script made an object for the element; it goes with the component.
//! let chart = Label::new(|_: &Chart| "chart").on_remove(|_: &Chart, cx: &mut HookContext<'_>| {
//!     let id = cx.path().markup_id();
//!     cx.call("chart.destroy", vec![id.into()]);
//! });
//! ```

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::ajax::Call;
use crate::handle::Handle;
use crate::markup::Markup;
use crate::path::ComponentPath;
use crate::{Child, Component, Keyed, Result};

/// What happened to a component's place in the page (#766).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// It is in the page for the first time, as the page is made or after an event, or it left so long ago that the
    /// page forgot it (#1011).
    Initialized,
    /// An event took it out of the page. It runs on the component the state before the event built, with that state.
    Removed,
    /// An event brought it back after an earlier one took it out.
    Readded,
}

/// Before or after a component renders (#766).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Before its head items and its render.
    Before,
    /// After its render.
    After,
}

/// What a [presence hook](Component::presence) can do: call the functions the page's scripts registered with the
/// client, once the Ajax answer is applied.
pub struct HookContext<'a> {
    path: &'a ComponentPath,
    ajax: bool,
    calls: &'a mut Vec<Call>,
}

impl<'a> HookContext<'a> {
    pub(crate) fn new(path: &'a ComponentPath, ajax: bool, calls: &'a mut Vec<Call>) -> Self {
        Self { path, ajax, calls }
    }

    /// The component's path.
    pub fn path(&self) -> &ComponentPath {
        self.path
    }

    /// Whether the request is an Ajax one, whose answer keeps the page: without it, the browser loads the page anew,
    /// and what its scripts made goes with the old one.
    pub fn is_ajax(&self) -> bool {
        self.ajax
    }

    /// Calls the function registered with the client under `name` with `args`, once the Ajax answer is applied, as
    /// [`EventContext::call`](crate::EventContext::call), without keeping the page: an answer that loads the page anew
    /// makes no call.
    pub fn call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.calls.push(Call {
            name: name.into(),
            args,
        });
    }
}

/// Hashed paths a version keeps: the last that left its page, so one that comes back is readded, not initialized, or
/// those of the components that hear their presence (#842). Kept as 8 bytes a path, [`Seen::MOST`] at most (#1011);
/// of those that left, the last to leave at the end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Seen(pub(crate) Vec<u64>);

impl Serialize for Seen {
    fn serialize<Z: serde::Serializer>(&self, serializer: Z) -> std::result::Result<Z::Ok, Z::Error> {
        let bytes: Vec<u8> = self.0.iter().flat_map(|hash| hash.to_be_bytes()).collect();
        serializer.serialize_bytes(&bytes)
    }
}

impl<'de> Deserialize<'de> for Seen {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Hashes;

        impl serde::de::Visitor<'_> for Hashes {
            type Value = Seen;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("hashes of 8 bytes each")
            }

            fn visit_bytes<E: serde::de::Error>(self, bytes: &[u8]) -> std::result::Result<Seen, E> {
                if !bytes.len().is_multiple_of(8) {
                    return Err(E::invalid_length(bytes.len(), &self));
                }
                let chunks = bytes.as_chunks::<8>().0;
                // A version written before the bound may hold more.
                let last = &chunks[chunks.len().saturating_sub(Seen::MOST)..];
                Ok(Seen(last.iter().map(|chunk| u64::from_be_bytes(*chunk)).collect()))
            }
        }

        deserializer.deserialize_bytes(Hashes)
    }
}

impl Seen {
    /// The most paths kept: 8 KiB of the page's state.
    const MOST: usize = 1024;

    /// Takes out those of `hashes` it holds, and returns them.
    fn take(&mut self, hashes: impl IntoIterator<Item = u64>) -> HashSet<u64> {
        let wanted: HashSet<u64> = hashes.into_iter().collect();
        self.0.extract_if(.., |hash| wanted.contains(hash)).collect()
    }

    /// Adds `hashes` as the last to leave, and forgets the first ones past the bound.
    fn leave(&mut self, hashes: &[u64]) {
        self.take(hashes.iter().copied());
        self.0.extend_from_slice(hashes);
        self.0.drain(..self.0.len().saturating_sub(Self::MOST));
    }
}

/// A hash of a path that every server computes alike (FNV-1a), as a rolling deploy needs.
pub(crate) fn hash(path: &str) -> u64 {
    path.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The hashed paths of the components `root` builds with `state` that hear their presence, hidden ones too: walked when
/// the version does not keep them (#842).
pub(crate) fn heard<S>(root: &dyn Component<S>, state: &S) -> Result<Vec<u64>> {
    Ok(present(root, state, false)?
        .paths
        .iter()
        .map(|path| hash(path))
        .collect())
}

/// What a version keeps of `paths`, those of the components that hear their presence (#842): their hashes, sorted, or
/// nothing when there are more than [`Seen::MOST`], which the next event finds by walking the tree again.
pub(crate) fn kept_heard<'p>(paths: impl ExactSizeIterator<Item = &'p str>) -> Option<Seen> {
    if paths.len() > Seen::MOST {
        return None;
    }
    let mut hashes: Vec<u64> = paths.map(hash).collect();
    hashes.sort_unstable();
    Some(Seen(hashes))
}

/// What the components of a page, `root` built with `state`, hold: the paths of those that hear their presence and,
/// with `rows`, the rows of those that hear their rows' presence, hidden ones too, in one walk (#842).
pub(crate) fn present<S>(root: &dyn Component<S>, state: &S, rows: bool) -> Result<Present> {
    let mut present = Present::default();
    let mut found = Vec::new();
    visit(root, Markup::empty(), state, &mut |path, component| {
        if component.hears_presence() {
            present.paths.insert(path.as_str().to_owned());
        }
        if let Some(hooks) = component.row_presence() {
            present.hears_rows = true;
            if rows {
                found.push(widget_rows(path, hooks, state)?);
            }
        }
        Ok(())
    })?;
    sort_widgets(&mut found);
    present.rows = Rows(found);
    Ok(present)
}

/// What [`present`] found in a page.
#[derive(Default)]
pub(crate) struct Present {
    /// The paths of the components that hear their presence.
    pub(crate) paths: BTreeSet<String>,
    /// Whether a component hears its rows' presence (#782).
    pub(crate) hears_rows: bool,
    /// The rows of the components that hear their rows' presence, when asked for.
    pub(crate) rows: Rows,
}

/// Sorts the widgets with their rows by path; as [`sort_rows`], compiled once for every page (#1256).
fn sort_widgets(widgets: &mut [(String, Vec<KeptRow>)]) {
    widgets.sort_by(|one, other| one.0.cmp(&other.0));
}

/// Sorts a widget's rows by key.
fn sort_rows(rows: &mut [KeptRow]) {
    rows.sort_by(|one, other| one.key.cmp(&other.key));
}

/// The rows the widget at `path` shows with `state`, sorted by key (#782).
fn widget_rows<S>(path: &ComponentPath, hooks: &dyn RowPresence<S>, state: &S) -> Result<(String, Vec<KeptRow>)> {
    let mut kept: Vec<KeptRow> = Vec::new();
    hooks.each_row(state, &mut |key, fields| {
        if !ComponentPath::is_valid_segment(key) {
            // The error the row's path gives.
            row_path(path, key)?;
        }
        kept.push(KeptRow {
            key: key.to_owned(),
            fields,
        });
        Ok(())
    })?;
    sort_rows(&mut kept);
    if let Some(twice) = kept.windows(2).find(|pair| pair[0].key == pair[1].key) {
        return Err(crate::Error::new(
            crate::ErrorKind::Internal,
            format!("the key `{}` of a row at {path} comes twice", twice[0].key),
        ));
    }
    Ok((path.as_str().to_owned(), kept))
}

/// The path of the row of key `key` of the widget at `widget` (#782).
fn row_path(widget: &ComponentPath, key: &str) -> Result<ComponentPath> {
    widget
        .child(ROWS_SEGMENT)
        .and_then(|rows| rows.child(key))
        .map_err(|error| {
            crate::Error::internal(
                format!("the key `{key}` of a row at {widget} is no path segment"),
                error,
            )
        })
}

/// The paths of the components of `root`, built with `state`, that carry `handle` (#1373), in their order.
/// The tree is walked, [deaf](Component::is_deaf) components too, but for the
/// [handleless](Component::is_handleless) ones (#1747).
pub(crate) fn carriers_of<S>(root: &dyn Component<S>, state: &S, handle: Handle) -> Result<Vec<ComponentPath>> {
    carriers_within(root, Markup::empty(), &ComponentPath::root(), state, handle)
}

/// The paths of `component`, at `path` with the element `markup`, and of those inside it, that carry `handle` (#1375).
pub(crate) fn carriers_within<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    path: &ComponentPath,
    state: &S,
    handle: Handle,
) -> Result<Vec<ComponentPath>> {
    let mut found = Vec::new();
    find_carriers(component, markup, state, &mut path.clone(), handle, false, &mut found)?;
    Ok(found)
}

/// As [`carriers_of`], those that components hold back while they are closed too, as those in a closed dialog (#1714).
pub(crate) fn closed_carriers_of<S>(root: &dyn Component<S>, state: &S, handle: Handle) -> Result<Vec<ComponentPath>> {
    let mut found = Vec::new();
    let mut path = ComponentPath::root();
    find_carriers(root, Markup::empty(), state, &mut path, handle, true, &mut found)?;
    Ok(found)
}

/// The paths of the components of `root`, built with `state`, that carry `handle` nearest to `sender` (#1747): those
/// [`Handle::nearest`] takes among [`carriers_of`], none when nothing carries it. They are looked for from `sender`
/// outwards, so that a row that carries it is found without the other rows of its list.
pub(crate) fn nearest_carriers<S>(
    root: &dyn Component<S>,
    state: &S,
    handle: Handle,
    sender: &ComponentPath,
) -> Result<Vec<ComponentPath>> {
    let toward: Vec<&str> = sender.segments().collect();
    let mut found = Vec::new();
    let mut path = ComponentPath::root();
    find_nearest(root, Markup::empty(), state, &mut path, &toward, handle, &mut found)?;
    Ok(found)
}

/// Adds to `found` the paths of `component`, at `path`, and of those inside it, that carry `handle` nearest to the
/// component at `toward` below it: those inside its child on the way there, or else all the others.
fn find_nearest<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &mut ComponentPath,
    toward: &[&str],
    handle: Handle,
    found: &mut Vec<ComponentPath>,
) -> Result<()> {
    if component.is_handleless() {
        return Ok(());
    }
    let Some((next, rest)) = toward.split_first() else {
        return find_carriers(component, markup, state, path, handle, false, found);
    };
    let child = crate::configure::asking(markup, path.as_str(), || component.child(markup, state, next));
    let searched = child.is_some();
    if let Some(child) = child {
        within(path, next, |path| {
            find_nearest(child.component(), child.markup(), state, path, rest, handle, found)
        })?;
        if !found.is_empty() {
            return Ok(());
        }
    }
    if component.carries(handle) {
        found.push(path.clone());
    }
    let _asked = crate::configure::mark(markup, path.as_str());
    component.for_each_child(markup, state, &mut |id, child| {
        if searched && id == *next {
            return Ok(());
        }
        within(path, id, |path| {
            find_carriers(child.component(), child.markup(), state, path, handle, false, found)
        })
    })
}

/// Runs `f` with `path` at its child `id`, and brings it back.
fn within(path: &mut ComponentPath, id: &str, f: impl FnOnce(&mut ComponentPath) -> Result<()>) -> Result<()> {
    let len = path.as_str().len();
    path.push(id)
        .map_err(|error| crate::Error::internal("a child's id makes no path", error))?;
    let walked = f(path);
    path.truncate(len);
    walked
}

/// Adds to `found` the paths of `component`, at `path`, and of those inside it, that carry `handle`; with `closed`, of
/// those it holds back while it is closed too.
fn find_carriers<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &mut ComponentPath,
    handle: Handle,
    closed: bool,
    found: &mut Vec<ComponentPath>,
) -> Result<()> {
    if component.is_handleless() {
        return Ok(());
    }
    if component.carries(handle) {
        found.push(path.clone());
    }
    let _asked = crate::configure::mark(markup, path.as_str());
    let mut visit = |id: &str, child: Child<'_, S>| {
        within(path, id, |path| {
            find_carriers(child.component(), child.markup(), state, path, handle, closed, found)
        })
    };
    component.for_each_child(markup, state, &mut visit)?;
    if closed {
        component.for_each_closed_child(markup, state, &mut visit)?;
    }
    Ok(())
}

/// Calls `f` with `component`, the root, then with each component below it, outer ones first, each at its path, but
/// those [deaf](Component::is_deaf) and what is below them (#842).
fn visit<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    f: &mut dyn FnMut(&ComponentPath, &dyn Component<S>) -> Result<()>,
) -> Result<()> {
    walk(component, markup, state, &mut ComponentPath::root(), f)
}

/// Calls `f` with `component`, at `path`, then with each component below it: `path` goes down to each and back up, one
/// path for the whole walk (#842). A [deaf](Component::is_deaf) component is skipped, and nothing below it built.
fn walk<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &mut ComponentPath,
    f: &mut dyn FnMut(&ComponentPath, &dyn Component<S>) -> Result<()>,
) -> Result<()> {
    if component.is_deaf() {
        return Ok(());
    }
    f(path, component)?;
    let _asked = crate::configure::mark(markup, path.as_str());
    component.for_each_child(markup, state, &mut |id, child| {
        let len = path.as_str().len();
        path.push(id)
            .map_err(|error| crate::Error::internal("a child's id makes no path", error))?;
        let walked = walk(child.component(), child.markup(), state, path, f);
        path.truncate(len);
        walked
    })
}

/// Runs `presence` on the components of `root`, built with `state`, for which `wanted` gives one.
fn run<S>(
    root: &dyn Component<S>,
    state: &S,
    wanted: &dyn Fn(&str) -> Option<Presence>,
    ajax: bool,
    calls: &mut Vec<Call>,
) -> Result<()> {
    visit(root, Markup::empty(), state, &mut |path, component| {
        if !component.hears_presence() {
            return Ok(());
        }
        if let Some(presence) = wanted(path.as_str()) {
            component.presence(state, presence, &mut HookContext::new(path, ajax, calls));
        }
        Ok(())
    })
}

/// Runs the hooks of `rows`, by the path of their widget, on the widgets of `root`, built with `state` (#782): what
/// is left are the rows whose widget `root` lacks.
fn run_rows<S>(
    root: &dyn Component<S>,
    state: &S,
    mut rows: BTreeMap<String, Vec<(KeptRow, Presence)>>,
    ajax: bool,
    calls: &mut Vec<Call>,
) -> Result<BTreeMap<String, Vec<(KeptRow, Presence)>>> {
    if rows.is_empty() {
        return Ok(rows);
    }
    visit(root, Markup::empty(), state, &mut |path, component| {
        let Some(hooks) = component.row_presence() else {
            return Ok(());
        };
        for (row, presence) in rows.remove(path.as_str()).unwrap_or_default() {
            let at = row_path(path, &row.key)?;
            hooks.presence(state, &row, presence, &mut HookContext::new(&at, ajax, calls));
        }
        Ok(())
    })?;
    Ok(rows)
}

/// Initializes every component of a page just made, `root` built with `state`, and every row its widgets show: what
/// its version keeps.
pub(crate) fn made<S>(root: &dyn Component<S>, state: &S, calls: &mut Vec<Call>) -> Result<Kept> {
    // One walk initializes the components and finds their paths and rows (#842); the rows' hooks need one more when a
    // widget hears them.
    let mut found = Vec::new();
    let mut heard = Vec::new();
    visit(root, Markup::empty(), state, &mut |path, component| {
        if component.hears_presence() {
            heard.push(path.as_str().to_owned());
            component.presence(state, Presence::Initialized, &mut HookContext::new(path, false, calls));
        }
        if let Some(hooks) = component.row_presence() {
            found.push(widget_rows(path, hooks, state)?);
        }
        Ok(())
    })?;
    sort_widgets(&mut found);
    let mut kept = Kept {
        paths: Seen::default(),
        rows: Rows(found),
        heard: kept_heard(heard.iter().map(String::as_str)),
    };
    let changed = RowsChanged::between(&Rows::default(), &kept.rows);
    changed.add(root, state, &mut kept.paths, false, calls)?;
    Ok(kept)
}

/// What an event changed in a page's components: those `before`, hashed paths, held that `now` lacks, and the others
/// `now` holds.
pub(crate) struct Changed {
    removed: HashSet<u64>,
    added: BTreeSet<String>,
}

impl Changed {
    pub(crate) fn between(before: &[u64], now: &BTreeSet<String>) -> Self {
        let had: HashSet<u64> = before.iter().copied().collect();
        let has: HashSet<u64> = now.iter().map(|path| hash(path)).collect();
        Self {
            removed: had.difference(&has).copied().collect(),
            added: now.iter().filter(|path| !had.contains(&hash(path))).cloned().collect(),
        }
    }

    /// Whether a component left, so the old tree is built to run its hook.
    pub(crate) fn removes(&self) -> bool {
        !self.removed.is_empty()
    }

    /// Runs the removed components' hooks, on `old`, built with `state`, the state before the event.
    pub(crate) fn remove<S>(&self, old: &dyn Component<S>, state: &S, ajax: bool, calls: &mut Vec<Call>) -> Result<()> {
        if self.removed.is_empty() {
            return Ok(());
        }
        let wanted = |path: &str| self.removed.contains(&hash(path)).then_some(Presence::Removed);
        run(old, state, &wanted, ajax, calls)
    }

    /// Runs the hooks of the components added, on `root`, built with `state`, the state after the event: those
    /// `seen` held are readded and taken out of it, the others initialized.
    pub(crate) fn add<S>(
        &self,
        root: &dyn Component<S>,
        state: &S,
        seen: &mut Seen,
        ajax: bool,
        calls: &mut Vec<Call>,
    ) -> Result<()> {
        if self.added.is_empty() {
            return Ok(());
        }
        let back = seen.take(self.added.iter().map(|path| hash(path)));
        let wanted = |path: &str| {
            self.added.contains(path).then(|| {
                if back.contains(&hash(path)) {
                    Presence::Readded
                } else {
                    Presence::Initialized
                }
            })
        };
        run(root, state, &wanted, ajax, calls)
    }

    /// Adds the components removed to `seen`, after [`add`](Self::add), so that they push out none that comes back.
    pub(crate) fn leave(&self, seen: &mut Seen) {
        let mut left: Vec<u64> = self.removed.iter().copied().collect();
        left.sort_unstable();
        seen.leave(&left);
    }
}

/// The segment between a widget's path and the keys of its rows (#782).
pub const ROWS_SEGMENT: &str = "rows";

/// What a component that renders rows of its own tells of them, to hear their presence (#782): each row is identified
/// by its key, at `<component>:rows:<key>`. See [`RowHooks`], which widgets build it with.
pub trait RowPresence<S> {
    /// Calls `row` with the key of each row it shows with `state`, and the fields kept of it for its hooks. A key
    /// must be a path segment: ASCII letters, digits, `_` and `-`.
    fn each_row(&self, state: &S, row: &mut EachRow<'_>) -> Result<()>;

    /// The row was initialized, removed or readded. A removed row's hook runs with the state after the event, unless
    /// the component itself left; [`HookContext::path`] is the row's.
    fn presence(&self, state: &S, row: &KeptRow, presence: Presence, cx: &mut HookContext<'_>);
}

/// A row as a version keeps it (#782): its key and the fields its widget keeps of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptRow {
    key: String,
    fields: Vec<(String, String)>,
}

impl KeptRow {
    #[cfg(test)]
    pub(crate) fn new(key: impl Into<String>, fields: Vec<(String, String)>) -> Self {
        Self {
            key: key.into(),
            fields,
        }
    }

    /// The row's key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The kept field `name`.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    /// The kept fields, by name.
    pub fn fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.fields.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }
}

/// What [`RowPresence::each_row`] calls with each row's key and kept fields.
pub type EachRow<'a> = dyn FnMut(&str, Vec<(String, String)>) -> Result<()> + 'a;

/// What [`RowHooks::keep`] keeps of a row.
type FieldsFn<R> = dyn Fn(&R) -> Vec<(String, String)> + Send + Sync;

/// What [`RowHooks`] runs.
type RowFn<S> = dyn Fn(&S, &KeptRow, &mut HookContext<'_>) + Send + Sync;

/// The presence hooks of the rows of type `R` of a widget (#782), with what it keeps of each: a widget holds one and
/// answers [`Component::row_presence`] with it while it has hooks.
pub struct RowHooks<S, R> {
    fields: Option<Box<FieldsFn<R>>>,
    hooks: Vec<(Presence, Box<RowFn<S>>)>,
}

impl<S, R> Default for RowHooks<S, R> {
    fn default() -> Self {
        Self {
            fields: None,
            hooks: Vec::new(),
        }
    }
}

impl<S, R: Keyed> RowHooks<S, R> {
    /// Keeps `fields` of each row with the version, for the hooks of a row that leaves: its key and few short values.
    pub fn keep(mut self, fields: impl Fn(&R) -> Vec<(String, String)> + Send + Sync + 'static) -> Self {
        self.fields = Some(Box::new(fields));
        self
    }

    /// Runs `hook` when a row is initialized, after those given before.
    pub fn on_initialize(self, hook: impl Fn(&S, &KeptRow, &mut HookContext<'_>) + Send + Sync + 'static) -> Self {
        self.on(Presence::Initialized, hook)
    }

    /// Runs `hook` when a row is removed, after those given before.
    pub fn on_remove(self, hook: impl Fn(&S, &KeptRow, &mut HookContext<'_>) + Send + Sync + 'static) -> Self {
        self.on(Presence::Removed, hook)
    }

    /// Runs `hook` when a row is readded, after those given before.
    pub fn on_readded(self, hook: impl Fn(&S, &KeptRow, &mut HookContext<'_>) + Send + Sync + 'static) -> Self {
        self.on(Presence::Readded, hook)
    }

    /// Runs `hook` for `presence`.
    pub fn on(
        mut self,
        presence: Presence,
        hook: impl Fn(&S, &KeptRow, &mut HookContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.hooks.push((presence, Box::new(hook)));
        self
    }

    /// Whether it has hooks.
    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }

    /// Calls `row` with each of `rows`, as [`RowPresence::each_row`] does.
    pub fn each_row<'r>(&self, rows: impl IntoIterator<Item = &'r R>, row: &mut EachRow<'_>) -> Result<()>
    where
        R: 'r,
    {
        for one in rows {
            let fields = self.fields.as_ref().map(|fields| fields(one)).unwrap_or_default();
            row(&one.key().to_string(), fields)?;
        }
        Ok(())
    }

    /// Runs its hooks for `presence`, as [`RowPresence::presence`] does.
    pub fn presence(&self, state: &S, row: &KeptRow, presence: Presence, cx: &mut HookContext<'_>) {
        for (when, hook) in &self.hooks {
            if *when == presence {
                hook(state, row, cx);
            }
        }
    }
}

/// The rows the widgets of a page show, by the paths of the widgets, each widget's sorted by key (#782).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Rows(pub(crate) Vec<(String, Vec<KeptRow>)>);

impl Rows {
    /// Each row's widget, path and row.
    fn each(&self) -> impl Iterator<Item = (&str, String, &KeptRow)> {
        self.0.iter().flat_map(|(widget, rows)| {
            rows.iter()
                .map(move |row| (widget.as_str(), format!("{widget}:{ROWS_SEGMENT}:{}", row.key), row))
        })
    }
}

/// What a version keeps of its page's components (#766) and rows (#782).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    /// The hashed paths that left the page last, those of rows too.
    pub(crate) paths: Seen,
    /// The rows the version shows.
    pub(crate) rows: Rows,
    /// The hashed paths of the components that hear their presence in the version, so an event need not walk the tree
    /// before it to find them (#842); nothing when the version's format keeps none, or there are too many.
    pub(crate) heard: Option<Seen>,
}

impl Kept {
    /// What a version of a format before 6 keeps: no paths of those that hear (#842).
    pub(crate) fn before_heard(paths: Seen, rows: Rows) -> Self {
        Self {
            paths,
            rows,
            heard: None,
        }
    }
}

/// What an event changed in the rows of a page's widgets (#782).
pub(crate) struct RowsChanged {
    removed: BTreeMap<String, Vec<(KeptRow, Presence)>>,
    added: Vec<(String, String, KeptRow)>,
    /// The hashed paths of those removed, which [`remove`](Self::remove) leaves here.
    left: Vec<u64>,
}

impl RowsChanged {
    pub(crate) fn between(before: &Rows, now: &Rows) -> Self {
        let paths = |rows: &Rows| rows.each().map(|(_, path, _)| path).collect::<BTreeSet<_>>();
        let (had, has) = (paths(before), paths(now));
        let mut removed: BTreeMap<String, Vec<(KeptRow, Presence)>> = BTreeMap::new();
        let mut left = Vec::new();
        for (widget, path, row) in before.each() {
            if !has.contains(&path) {
                left.push(hash(&path));
                removed
                    .entry(widget.to_owned())
                    .or_default()
                    .push((row.clone(), Presence::Removed));
            }
        }
        let added = now
            .each()
            .filter(|(_, path, _)| !had.contains(path))
            .map(|(widget, path, row)| (widget.to_owned(), path, row.clone()))
            .collect();
        Self { removed, added, left }
    }

    /// Runs the removed rows' hooks on the widgets of `root`, built with `state`: those whose widget `root` lacks are
    /// left, for the tree before the event.
    pub(crate) fn remove<S>(
        &mut self,
        root: &dyn Component<S>,
        state: &S,
        ajax: bool,
        calls: &mut Vec<Call>,
    ) -> Result<()> {
        self.removed = run_rows(root, state, std::mem::take(&mut self.removed), ajax, calls)?;
        Ok(())
    }

    /// Whether removed rows are left whose widget the tree after the event lacks.
    pub(crate) fn removes(&self) -> bool {
        !self.removed.is_empty()
    }

    /// Runs the added rows' hooks on `root`, built with `state`: those `seen` held are readded and taken out
    /// of it, the others initialized.
    pub(crate) fn add<S>(
        &self,
        root: &dyn Component<S>,
        state: &S,
        seen: &mut Seen,
        ajax: bool,
        calls: &mut Vec<Call>,
    ) -> Result<()> {
        let back = seen.take(self.added.iter().map(|(_, path, _)| hash(path)));
        let mut wanted: BTreeMap<String, Vec<(KeptRow, Presence)>> = BTreeMap::new();
        for (widget, path, row) in &self.added {
            let presence = if back.contains(&hash(path)) {
                Presence::Readded
            } else {
                Presence::Initialized
            };
            wanted.entry(widget.clone()).or_default().push((row.clone(), presence));
        }
        run_rows(root, state, wanted, ajax, calls)?;
        Ok(())
    }

    /// Adds the rows removed to `seen`, after [`add`](Self::add), so that they push out none that comes back.
    pub(crate) fn leave(&self, seen: &mut Seen) {
        seen.leave(&self.left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_the_same_everywhere() {
        assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn seen_keeps_the_last_to_leave_without_duplicates() {
        let mut seen = Seen::default();
        seen.leave(&[5, 1, 3]);
        seen.leave(&[5]);
        assert_eq!(seen.0, vec![1, 3, 5]);
        assert_eq!(seen.take([3, 4]), HashSet::from([3]));
        assert_eq!(seen.0, vec![1, 5]);
    }

    #[test]
    fn seen_forgets_the_first_to_leave_past_its_bound() {
        let most = Seen::MOST as u64;
        let mut seen = Seen::default();
        for hash in 0..most + 10 {
            seen.leave(&[hash]);
        }
        assert_eq!(seen.0, (10..most + 10).collect::<Vec<_>>());
    }

    #[test]
    fn a_version_written_before_the_bound_is_read_within_it() {
        let most = Seen::MOST as u64;
        let bytes = postcard::to_allocvec(&Seen((0..most * 3).collect())).unwrap();
        let seen = postcard::from_bytes::<Seen>(&bytes).unwrap();
        assert_eq!(seen.0, (most * 2..most * 3).collect::<Vec<_>>());
    }

    #[test]
    fn seen_takes_eight_bytes_a_path() {
        let seen = Seen(vec![1, u64::MAX]);
        let bytes = postcard::to_allocvec(&seen).unwrap();
        assert_eq!(bytes.len(), 17);
        assert_eq!(postcard::from_bytes::<Seen>(&bytes).unwrap(), seen);
    }
}
