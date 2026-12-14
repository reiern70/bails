//! Per-component lifecycle hooks (#766), as Wicket's `onInitialize`, `onRemove`, `onBeforeRender` and
//! `onAfterRender`, and a hook for a component that comes back after it was removed.
//!
//! A component is identified by its [path](crate::ComponentPath). After an event changed the page's state, the paths
//! of the tree the new state builds are compared with those of the tree the old state built:
//!
//! - a path that is gone was [removed](Presence::Removed): its hook runs on the component the old state built, with
//!   the old state, so what it needs must come from that state or from its path;
//! - a path that is new was [initialized](Presence::Initialized), or [readded](Presence::Readded) when the page held
//!   it in an earlier version: a component that leaves and comes back is not initialized twice.
//!
//! When a page is made, each of its components is initialized. A component that is only hidden is not removed, as in
//! Wicket. [`Component::rendering`] runs before and after each visible component renders.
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

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ajax::Call;
use crate::markup::Markup;
use crate::path::ComponentPath;
use crate::{Component, Result};

/// What happened to a component's place in the page (#766).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// It is in the page for the first time: as the page is made, or after an event.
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

/// The paths a page held in any of its versions so far, hashed, which a version keeps: a path that comes back is
/// readded, not initialized. Kept as 8 bytes a path, sorted.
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
                let mut hashes: Vec<u64> = bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|chunk| u64::from_be_bytes(*chunk))
                    .collect();
                hashes.sort_unstable();
                hashes.dedup();
                Ok(Seen(hashes))
            }
        }

        deserializer.deserialize_bytes(Hashes)
    }
}

impl Seen {
    fn holds(&self, hash: u64) -> bool {
        self.0.binary_search(&hash).is_ok()
    }

    fn add(&mut self, hash: u64) {
        if let Err(at) = self.0.binary_search(&hash) {
            self.0.insert(at, hash);
        }
    }
}

/// A hash of a path that every server computes alike (FNV-1a), as a rolling deploy needs.
fn hash(path: &str) -> u64 {
    path.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The paths of the components `root` builds with `state` that hear their presence, hidden ones too.
pub(crate) fn paths<S>(root: &dyn Component<S>, state: &S) -> Result<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    visit(
        root,
        Markup::empty(),
        state,
        &ComponentPath::root(),
        &mut |path, component| {
            if component.hears_presence() {
                found.insert(path.as_str().to_owned());
            }
        },
    )?;
    Ok(found)
}

/// Calls `f` with `component`, at `path`, then with each component below it, outer ones first.
fn visit<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &ComponentPath,
    f: &mut dyn FnMut(&ComponentPath, &dyn Component<S>),
) -> Result<()> {
    f(path, component);
    component.for_each_child(markup, state, &mut |id, child| {
        let path = path
            .child(id)
            .map_err(|error| crate::Error::internal("a child's id makes no path", error))?;
        visit(child.component(), child.markup(), state, &path, f)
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
    visit(
        root,
        Markup::empty(),
        state,
        &ComponentPath::root(),
        &mut |path, component| {
            if !component.hears_presence() {
                return;
            }
            if let Some(presence) = wanted(path.as_str()) {
                component.presence(state, presence, &mut HookContext::new(path, ajax, calls));
            }
        },
    )
}

/// Initializes every component of a page just made, `root` built with `state`: what it saw.
pub(crate) fn made<S>(root: &dyn Component<S>, state: &S, calls: &mut Vec<Call>) -> Result<Seen> {
    let mut seen = Seen::default();
    for path in paths(root, state)? {
        seen.add(hash(&path));
    }
    run(root, state, &|_| Some(Presence::Initialized), false, calls)?;
    Ok(seen)
}

/// What an event changed in a page's components: those `before` held that `now` lacks, and the others `now` holds.
pub(crate) struct Changed {
    removed: BTreeSet<String>,
    added: BTreeSet<String>,
}

impl Changed {
    pub(crate) fn between(before: &BTreeSet<String>, now: &BTreeSet<String>) -> Self {
        Self {
            removed: before.difference(now).cloned().collect(),
            added: now.difference(before).cloned().collect(),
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
        let wanted = |path: &str| self.removed.contains(path).then_some(Presence::Removed);
        run(old, state, &wanted, ajax, calls)
    }

    /// Runs the hooks of the components added, on `root`, built with `state`, the state after the event, and adds them
    /// to `seen`: those `seen` held are readded, the others initialized.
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
        let wanted = |path: &str| {
            self.added.contains(path).then(|| {
                if seen.holds(hash(path)) {
                    Presence::Readded
                } else {
                    Presence::Initialized
                }
            })
        };
        run(root, state, &wanted, ajax, calls)?;
        for path in &self.added {
            seen.add(hash(path));
        }
        Ok(())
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
    fn seen_stays_sorted_without_duplicates() {
        let mut seen = Seen::default();
        for hash in [5, 1, 5, 3] {
            seen.add(hash);
        }
        assert_eq!(seen.0, vec![1, 3, 5]);
        assert!(seen.holds(3) && !seen.holds(2));
    }

    #[test]
    fn seen_takes_eight_bytes_a_path() {
        let seen = Seen(vec![1, u64::MAX]);
        let bytes = postcard::to_allocvec(&seen).unwrap();
        assert_eq!(bytes.len(), 17);
        assert_eq!(postcard::from_bytes::<Seen>(&bytes).unwrap(), seen);
    }
}
