//! A [`Handle`] names a component by what it is rather than by its path (#1373): a handler
//! [adds](crate::EventContext::add) or [focuses](crate::EventContext::focus) the component that carries it, wherever
//! the component is in the tree.

use std::panic::Location;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Handle(&'static Location<'static>);

impl Handle {
    /// The handle of the place in the code this is called at.
    #[track_caller]
    #[allow(
        clippy::new_without_default,
        reason = "a default would not say where the handle is made"
    )]
    pub const fn new() -> Self {
        Self(Location::caller())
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
                format!(
                    "no component on the page carries the handle made at {}: give it to one with `.handle(…)`",
                    self.0
                ),
            ));
        };
        Ok(carriers.iter().filter(|path| shared(path) == most).cloned().collect())
    }
}

/// What a handler names a component by: a path, such as `form:name`, or a [`Handle`]. Implemented for every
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
pub enum Address {
    Path(String),
    Handle(Handle),
}

impl<T: AsRef<str>> sealed::Sealed for T {}

impl<T: AsRef<str>> Named for T {
    fn address(self) -> Address {
        Address::Path(self.as_ref().to_owned())
    }
}

impl sealed::Sealed for &Handle {}

impl Named for &Handle {
    fn address(self) -> Address {
        Address::Handle(*self)
    }
}
