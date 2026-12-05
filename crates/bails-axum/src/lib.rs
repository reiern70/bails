//! Mounts a Bails application in [Axum](https://github.com/tokio-rs/axum) (#7).
//!
//! A [`bails::App`] is a `tower` service that never fails: it answers every request it gets with a page, the answer to
//! an event, one of its resources such as the JavaScript client, or an error page. [`RouterExt::bails`] makes it the
//! router's fallback, so the router's own routes come first and the application answers the rest:
//!
//! ```no_run
//! use axum::Router;
//! use axum::routing::get;
//! use bails::App;
//! use bails_axum::RouterExt;
//!
//! # async fn serve(app: App) -> std::io::Result<()> {
//! let router = Router::new().route("/health", get(|| async { "ok" })).bails(app);
//! let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
//! axum::serve(listener, router).await
//! # }
//! ```
//!
//! # Middleware
//!
//! Tower middleware wraps the application as it wraps any route. Add it with [`Router::layer`] after
//! [`bails`](RouterExt::bails): `layer` wraps the fallback that is already there, while
//! [`Router::route_layer`] wraps only the routes, not the application. This crate's tests check tracing
//! (`tower_http::trace::TraceLayer`), compression (`CompressionLayer`), timeouts (`TimeoutLayer`) and body limits
//! (`RequestBodyLimitLayer`, which a too large body meets with `413 Payload Too Large`, however it is sent).
//!
//! The application reads at most [its own limit](bails::AppBuilder::body_limit) of a request's body, 1 MiB by
//! default. Axum's [`DefaultBodyLimit`](axum::extract::DefaultBodyLimit) limits only Axum's extractors, so it does not
//! apply to the application.
//!
//! # Under a prefix
//!
//! Bails writes the URLs of its links, forms and redirects from the paths its pages are mounted at, so the application
//! must see a request's whole path. To serve it under a prefix, mount its pages there, such as `/admin` and
//! `/admin/customers/{id}`, and give it the requests below the prefix: as the router's fallback with `bails`, or,
//! when the fallback is taken, with [`Router::route_service`]. Its own resources, such as the JavaScript client, stay
//! at the site's root, below `/_bails/` ([`bails::ajax::RESOURCES_PATH`]), so it gets those requests too:
//!
//! ```
//! use axum::Router;
//! use bails::App;
//!
//! /// `app` has its pages at `/admin` and below.
//! fn router(app: App) -> Router {
//!     Router::new()
//!         .route_service("/admin", app.clone())
//!         .route_service("/admin/{*rest}", app.clone())
//!         .route_service("/_bails/{*rest}", app)
//!         .fallback(|| async { "the rest of the site" })
//! }
//! ```
//!
//! [`Router::nest`] and [`Router::nest_service`] strip the prefix from the path before the service sees it, so they
//! do not suit a Bails application. Mounted with `route_service`, the application gets no [timer](bails::push::Timer)
//! for the heartbeats of its pages' connections (#13): mount [`with_timer`]`(app)` rather than `app`.
//!
//! # Server push
//!
//! The connections through which pages get what the server pushes (#13) stay open: Axum serves them as it serves any
//! streamed body. [`bails`](RouterExt::bails) gives the application Tokio's timer, which sends their heartbeats and
//! checks their sessions now and then. Middleware that gathers a response's whole body before it sends it holds their
//! events back; `tower_http`'s compression leaves `text/event-stream` alone.

use std::convert::Infallible;
use std::task::{Context, Poll};

use axum::Router;
use axum::extract::Request;
use bails::push::Timer;
use bails::{App, Body};
use tower_service::Service;

/// Mounts a Bails application in a router.
pub trait RouterExt {
    /// Answers every request the router has no route for with `app`: its pages, their events, its resources, and its
    /// error pages, such as "not found" for a path it has no page at.
    fn bails(self, app: App) -> Self;
}

impl<S: Clone + Send + Sync + 'static> RouterExt for Router<S> {
    fn bails(self, app: App) -> Self {
        self.fallback_service(with_timer(app))
    }
}

/// `app`, with Tokio's [timer](Timer) in the extensions of each request it gets, for the heartbeats of its pages'
/// connections (#13): for mounting it with [`Router::route_service`]. [`bails`](RouterExt::bails) does this itself.
pub fn with_timer(app: App) -> WithTimer {
    WithTimer {
        app,
        timer: Timer::new(|duration| Box::pin(tokio::time::sleep(duration))),
    }
}

/// A Bails application that gives Tokio's timer to each request it gets: made by [`with_timer`].
#[derive(Clone, Debug)]
pub struct WithTimer {
    app: App,
    timer: Timer,
}

impl Service<Request> for WithTimer {
    type Response = http::Response<Body>;
    type Error = Infallible;
    type Future = <App as Service<Request>>::Future;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        <App as Service<Request>>::poll_ready(&mut self.app, cx)
    }

    fn call(&mut self, mut request: Request) -> Self::Future {
        request.extensions_mut().insert(self.timer.clone());
        self.app.call(request)
    }
}
