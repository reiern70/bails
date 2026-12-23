//! The way from the page of a table to that of another, whose crate it does not need: the application, which has them
//! all, keeps them by their routes in its extensions.

use std::collections::BTreeMap;
use std::sync::Arc;

use bails::{Error, ErrorKind, EventContext};

/// Sends the browser to a page, of a row by its key as text.
pub type Open = fn(&mut EventContext<'_>, String) -> bails::Result<()>;

/// The pages of the application, by their routes.
#[derive(Clone)]
pub struct Pages(Arc<BTreeMap<&'static str, Open>>);

impl Pages {
    /// The pages that the crates of the schemas have.
    pub fn new(crates: &[&[(&'static str, Open)]]) -> Self {
        Self(Arc::new(crates.iter().copied().flatten().copied().collect()))
    }
}

/// Sends the browser to the page at `route`, of the row whose key is `key`.
pub fn open(route: &str, key: &impl ToString, cx: &mut EventContext<'_>) {
    let page = cx.extension::<Pages>().and_then(|pages| pages.0.get(route).copied());
    let opened = match page {
        Some(open) => open(cx, key.to_string()),
        None => Err(Error::new(ErrorKind::NotFound, format!("no page at {route}"))),
    };
    if let Err(error) = opened {
        cx.fail(error);
    }
}
