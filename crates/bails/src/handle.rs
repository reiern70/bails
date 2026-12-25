//! A [`Handle`] names a component by what it is rather than by its path (#1373): a handler
//! [adds](crate::EventContext::add) or [focuses](crate::EventContext::focus) the component that carries it, wherever
//! the component is in the tree. [`Handle`] says [when a path is right](Handle#when-a-path-is-right) instead.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::panic::Location;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::path::ComponentPath;
use crate::{Error, ErrorKind, Result};

/// A reference to a component that does not depend on its path, as Wicket's `target.add(component)` takes the object.
///
/// Make one, give it to the component with [`ComponentExt::handle`](crate::ComponentExt::handle), which also has the
/// component write its markup id, and give `&handle` to the handler:
///
/// ```no_run
/// # use bails::{ComponentExt, Handle, Label, Link};
/// # #[derive(Default)] struct Counter { clicks: u32 }
/// let count = Handle::new();
/// let clicks = Label::new(|counter: &Counter| counter.clicks.to_string()).handle(count);
/// let more = Link::new(move |counter: &mut Counter, cx| {
///     counter.clicks += 1;
///     cx.add(&count);
/// });
/// ```
///
/// A handle is told apart by the place in the code [`new`](Self::new) is called at, so it is the same each time the
/// tree is built. A panel used twice, or the rows of a list, therefore have the same handle: of the components that
/// carry it, those nearest to the component whose event runs are meant, the ones sharing the longest start of its path.
/// So a row's link reaches its own row. Two calls of `new` on different lines give two handles; calls of one helper
/// that makes a handle give the same one, unless the helper is `#[track_caller]`.
///
/// An update of a component inside a closed dialog is left out when the answer updates the dialog as well, as it is by
/// the component's path (#1714); when it does not, the event fails.
///
/// What is outside the function that builds the page, such as its `init` or a test, shares a handle declared as a
/// constant (#1376), each constant its own:
///
/// ```
/// use bails::Handle;
///
/// pub const SAVE: Handle = Handle::new();
/// pub const CANCEL: Handle = Handle::new();
///
/// assert_eq!(SAVE, SAVE);
/// assert_ne!(SAVE, CANCEL);
/// ```
///
/// A page's state may keep one, as that of a popover keeps what it points at: it is serialized as a number made from
/// the place, so a version of the application that has the place elsewhere finds no component by it.
///
/// # When a path is right
///
/// The calls of a handler that name a component take a handle, and each has a twin that takes a path, as
/// [`add_path`](crate::EventContext::add_path) of [`add`](crate::EventContext::add) (#1784). The compiler checks no
/// path, so a twin is only for a place that has nothing else:
///
/// - **The parts of a widget**, which its own handlers name. Every copy of the widget would carry the same handles, so
///   where one copy is inside another, two parts can be equally near to the component whose event runs, and both would
///   be updated. [`add_self`](crate::EventContext::add_self), [`add_child`](crate::EventContext::add_child) and
///   [`add_beside`](crate::EventContext::add_beside) name one part of one copy, and so does a path made from the running
///   component's own, with [`around`](crate::EventContext::around).
/// - **A path that is data**: one a caller gives, or the page's state keeps.
///
/// A row of a list, or a part of a ready-made widget, needs no path from the page's root: it is named below the handle
/// of the list or the widget, `cx.add_inside(&orders, "rows:12")`
/// ([`add_inside`](crate::EventContext::add_inside)).
#[derive(Clone, Copy)]
pub struct Handle {
    /// The place, as a number: what tells it from the others.
    key: u64,
    /// The place, to tell the developer; `None` in a handle read from a page's state.
    place: Option<&'static Location<'static>>,
}

/// The number of `place`: an FNV-1a hash of its file, line and column.
const fn key_of(place: &Location<'static>) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut key: u64 = 0xcbf2_9ce4_8422_2325;
    let file = place.file().as_bytes();
    let mut at = 0;
    while at < file.len() {
        key = (key ^ file[at] as u64).wrapping_mul(PRIME);
        at += 1;
    }
    let mut position = ((place.line() as u64) << 32) | place.column() as u64;
    let mut bytes = 0;
    while bytes < 8 {
        key = (key ^ (position & 0xff)).wrapping_mul(PRIME);
        position >>= 8;
        bytes += 1;
    }
    key
}

impl Handle {
    /// The handle of the place in the code this is called at.
    #[track_caller]
    #[allow(
        clippy::new_without_default,
        reason = "a default would not say where the handle is made"
    )]
    pub const fn new() -> Self {
        let place = Location::caller();
        Self {
            key: key_of(place),
            place: Some(place),
        }
    }

    /// The name the handle has in the markup in [`Mode::Development`](crate::Mode::Development), which the tester finds
    /// its component by (#1376).
    #[doc(hidden)]
    pub fn name(self) -> String {
        format!("{:016x}", self.key)
    }

    /// The path among `carriers`, the components that carry this handle, nearest to `sender`.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when there is none, or more than one.
    pub(crate) fn one(self, carriers: &[ComponentPath], sender: &ComponentPath) -> Result<ComponentPath> {
        let nearest = self.nearest(carriers, sender)?;
        match nearest.as_slice() {
            [path] => Ok(path.clone()),
            _ => Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{} components that carry {self:?} are as near to `{sender}`, where only one can be meant",
                    nearest.len(),
                ),
            )),
        }
    }

    /// The paths among `carriers`, the components that carry this handle, nearest to `sender`.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when there is none.
    pub(crate) fn nearest(self, carriers: &[ComponentPath], sender: &ComponentPath) -> Result<Vec<ComponentPath>> {
        let shared = |path: &ComponentPath| {
            path.segments()
                .zip(sender.segments())
                .take_while(|(one, other)| one == other)
                .count()
        };
        let Some(most) = carriers.iter().map(shared).max() else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("no component on the page carries {self:?}: give it to one with `.handle(…)`"),
            ));
        };
        Ok(carriers.iter().filter(|path| shared(path) == most).cloned().collect())
    }
}

impl PartialEq for Handle {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Handle {}

impl Hash for Handle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

/// `the handle made at src/page.rs:12:21`.
impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.place {
            Some(place) => write!(f, "the handle made at {place}"),
            None => write!(f, "a handle of the page's state"),
        }
    }
}

impl Serialize for Handle {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.key.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Handle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let key = u64::deserialize(deserializer)?;
        Ok(Self { key, place: None })
    }
}

/// What names a component: a path, such as `form:name`, or a [`Handle`]. Implemented for every
/// `AsRef<str>`, such as `&str`, `String` and [`ComponentPath`], and for `&Handle`.
pub trait Named: sealed::Sealed {
    #[doc(hidden)]
    fn address(self) -> Address;
}

mod sealed {
    pub trait Sealed {}
}

/// A [`Named`] component, read.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Path(String),
    Handle(Handle),
}

impl Address {
    /// The path, when it is one.
    pub(crate) fn path(&self) -> Option<&str> {
        match self {
            Self::Path(path) => Some(path),
            Self::Handle(_) => None,
        }
    }

    /// The handle, when it is one.
    pub(crate) fn handle(&self) -> Option<Handle> {
        match self {
            Self::Path(_) => None,
            Self::Handle(handle) => Some(*handle),
        }
    }
}

impl<T: AsRef<str> + ?Sized> sealed::Sealed for T {}

impl<T: AsRef<str>> Named for T {
    fn address(self) -> Address {
        Address::Path(self.as_ref().to_owned())
    }
}

impl sealed::Sealed for Address {}

impl Named for Address {
    fn address(self) -> Address {
        self
    }
}

impl sealed::Sealed for &Handle {}

impl Named for &Handle {
    fn address(self) -> Address {
        Address::Handle(*self)
    }
}

impl sealed::Sealed for Handle {}

/// What a reference names a component by, where a function took a `&str` before it took a [`Handle`] (#1376): a path,
/// `"form:name"`, or a handle, `&SAVE`. Implemented for every `AsRef<str>`, and for [`Handle`].
pub trait NamedRef: sealed::Sealed {
    #[doc(hidden)]
    fn to_address(&self) -> Address;
}

impl<T: AsRef<str> + ?Sized> NamedRef for T {
    fn to_address(&self) -> Address {
        Address::Path(self.as_ref().to_owned())
    }
}

impl NamedRef for Address {
    fn to_address(&self) -> Address {
        self.clone()
    }
}

impl NamedRef for Handle {
    fn to_address(&self) -> Address {
        Address::Handle(*self)
    }
}

#[cfg(test)]
mod tests {
    use super::Handle;

    const ONE: Handle = Handle::new();
    const OTHER: Handle = Handle::new();

    #[test]
    fn a_handle_is_the_place_it_is_made_at() {
        let made = || Handle::new();
        assert_eq!(made(), made());
        assert_ne!(made(), Handle::new());
        assert_eq!(ONE, ONE);
        assert_ne!(ONE, OTHER);
        assert_ne!(ONE.name(), OTHER.name());
        assert!(format!("{ONE:?}").contains("handle.rs:"), "{ONE:?}");
    }

    #[test]
    fn a_handle_kept_in_a_state_is_the_same_one() {
        let kept = serde_json::to_string(&ONE).unwrap();
        let read: Handle = serde_json::from_str(&kept).unwrap();
        assert_eq!(read, ONE);
        assert_ne!(read, OTHER);
        let kept = postcard::to_allocvec(&ONE).unwrap();
        assert_eq!(postcard::from_bytes::<Handle>(&kept).unwrap(), ONE);
    }
}
