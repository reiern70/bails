//! Mounts a Bails application in [Axum](https://github.com/tokio-rs/axum) (#7).
//!
//! A [`bails::App`] is a `tower` service that never fails, so Axum takes it as it is:
//! `Router::new().fallback_service(app)`, or `nest_service("/app", app)` below a prefix. (Axum 0.8 refuses
//! `nest_service("/", …)` at runtime: nesting at the root is what `fallback_service` is for.) This crate will add
//! serving the JavaScript client and other resources with long cache headers.
#![allow(unused_variables)] // Stubs of #1: #7 fills in the bodies.

use axum::Router;
use bails::App;

/// Mounts a Bails application in a router.
pub trait RouterExt {
    /// Answers every request the router has no route for with `app`, and serves its resources.
    fn bails(self, app: App) -> Self;
}

impl<S: Clone + Send + Sync + 'static> RouterExt for Router<S> {
    fn bails(self, app: App) -> Self {
        todo!("#7")
    }
}
