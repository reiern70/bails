//! The application as a `tower` service over the `http` crate's types, so the core depends on no particular server
//! (#6). `bails-axum` mounts it in Axum (#7), and `bails-test` drives it in memory (#8).
#![allow(unused_variables)] // Stubs of #1: #6 fills in the bodies.

use std::convert::Infallible;
use std::task::{Context, Poll};

use bytes::Bytes;
use http::{Request, Response};
use tower_service::Service;

use crate::{Body, BoxError, BoxFuture, Mode, Page, StateStore};

/// A Bails application: its pages, its state store and its mode, served as a `tower::Service`.
///
/// It answers every request it gets: pages, events, its own resources such as the JavaScript client, and its error
/// pages. It never fails as a service: errors become error pages. Clones are cheap and share everything, as servers
/// need.
#[derive(Clone, Debug)]
pub struct App {
    _todo: (),
}

impl App {
    /// Starts building an application.
    pub fn builder() -> AppBuilder {
        todo!("#6")
    }
}

/// Builds an [`App`].
#[derive(Debug, Default)]
pub struct AppBuilder {
    _todo: (),
}

impl AppBuilder {
    /// Mounts page `P` at `path`, such as `/customers/{id}`; the `{…}` segments and the query become
    /// [`P::Params`](Page::Params).
    pub fn mount<P: Page>(self, path: &str) -> Self {
        todo!("#6")
    }

    /// Keeps the pages' states in `store`. By default they are kept in memory (#5).
    pub fn store(self, store: impl StateStore + 'static) -> Self {
        todo!("#6")
    }

    /// Runs in `mode`; [`Mode::Production`] by default.
    pub fn mode(self, mode: Mode) -> Self {
        todo!("#6")
    }

    /// The application.
    ///
    /// # Panics
    ///
    /// When two pages are mounted at the same path, or a path is malformed: mistakes of the code, found at startup.
    pub fn build(self) -> App {
        todo!("#6")
    }
}

impl<B> Service<Request<B>> for App
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<BoxError>,
{
    type Response = Response<Body>;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response<Body>, Infallible>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        todo!("#6")
    }
}
