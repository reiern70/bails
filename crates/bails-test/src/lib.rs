//! A headless tester for Bails applications, in the spirit of Wicket's `WicketTester` (#8).
//!
//! It will send requests through the same `tower` service as a server, in memory, keep cookies, redirects and the
//! state store between steps, and find components by their path through the `bails:path` attributes that
//! [`bails::Mode::Development`] keeps in the output.
#![allow(unused_variables)] // Stubs of #1: #8 fills in the bodies.

use bails::App;

/// Drives an application the way a browser does, in memory.
#[derive(Debug)]
pub struct Tester {
    _todo: (),
}

impl Tester {
    /// A tester for `app`, which should run in [`bails::Mode::Development`].
    pub fn new(app: App) -> Self {
        todo!("#8")
    }
}
