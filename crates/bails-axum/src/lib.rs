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
//! Compressed pages give away none of Bails' tokens, which each answer masks or draws anew (#210); what a page of the
//! application's writes of its own next to what it reflects is the application's to look after, as Bails'
//! `docs/hosting.md` says under "Compressing the answers".
//!
//! The application reads at most [its own limit](bails::AppBuilder::body_limit) of a request's body, 1 MiB by
//! default. Axum's [`DefaultBodyLimit`](axum::extract::DefaultBodyLimit) limits only Axum's extractors, so it does not
//! apply to the application.
//!
//! # Uploads
//!
//! A resource that streams its body ([`ResourceBody::streamed`](bails::ResourceBody::streamed), #178) reads it as it
//! comes, and asks for the next piece only once it took the last, so Hyper reads no more of the connection meanwhile.
//! The application waits at most its [idle timeout](bails::AppBuilder::body_idle_timeout) for each piece, with Tokio's
//! timer, which [`bails`](RouterExt::bails) gives it. A client that sends a byte now and then keeps its body open, so
//! bound the time a whole request may take with a timeout layer (`TimeoutLayer`), and the time its head may take with
//! the server's own read timeouts or the proxy in front of it.
//!
//! A request the application refuses before it reads its body, as one with a wrong request token or a `Content-Length`
//! past the resource's limit, is answered without its body ever being asked for: Hyper sends `100 Continue` to a client
//! that waits for it (`Expect: 100-continue`) only when the application reads the body.
//!
//! The application counts the bytes it is given and decodes none. Behind a layer that decompresses request bodies
//! (`RequestDecompressionLayer`), those are the decompressed bytes, which its limits bound as they come; a layer that
//! makes bodies larger must bound its own work.
//!
//! # Events
//!
//! Each request that may send an event to a page, a `POST` or a link's `GET` with its event in the query, runs on a
//! task of its own, in the request's tracing span, with a [`Detach`] in its extensions (#176). Until the application
//! detaches it, which it does once the page's render was checked and spent, a dropped connection cancels it, as any
//! request. After, when the browser stops waiting for it, as it does when the user sends a form again before its
//! answer came, the event runs to its end and its version is saved, so the second request finds it rather than waiting
//! for it in vain; a timeout layer answers such a request when its time is up, but its event still runs to its end. At
//! most [`detached_events`](bails::AppBuilder::detached_events) run so at once.
//!
//! # Under a base path
//!
//! An application served below a path of the site, `/admin`, next to other applications or the rest of the site, is
//! built with [`AppBuilder::base_path`](bails::AppBuilder::base_path) (#199): its pages are mounted at their paths
//! within it, `/` and `/customers/{id}`, and every URL Bails writes begins with `/admin`, its own below `/_bails/`
//! ([`bails::ajax::RESOURCES_PATH`]) too, `/admin/_bails/…`. Give it the requests for the base path and below it with
//! [`bails_at_base_path`](RouterExt::bails_at_base_path), which routes `/admin`, `/admin/` and `/admin/{*rest}` to it,
//! or as the router's fallback with [`bails`](RouterExt::bails); it answers any other request with `404 Not Found`:
//!
//! ```
//! use axum::Router;
//! use bails::App;
//! use bails_axum::RouterExt;
//!
//! /// `admin` and `shop` are built with `.base_path("/admin")` and `.base_path("/shop")`.
//! fn router(admin: App, shop: App) -> Router {
//!     Router::new()
//!         .bails_at_base_path(admin)
//!         .bails_at_base_path(shop)
//!         .fallback(|| async { "the rest of the site" })
//! }
//! ```
//!
//! The application must see a request's whole path, base path included: [`Router::nest`] and
//! [`Router::nest_service`] strip it from the path before the service sees it, so they suit, as a
//! proxy that strips it does, only an application that says so with
//! [`base_path_stripped`](bails::AppBuilder::base_path_stripped) (#330). Mounted with `route_service` by hand, the application gets no
//! [timer](bails::push::Timer) for the heartbeats of its pages' connections (#13) and the idle timeout of request
//! bodies (#178): mount [`with_timer`]`(app)` rather than `app`, as `bails_at_base_path` does.
//!
//! # Server push
//!
//! The connections through which pages get what the server pushes (#13) stay open: Axum serves them as it serves any
//! streamed body. [`bails`](RouterExt::bails) gives the application Tokio's timer, which sends their heartbeats and
//! checks their sessions now and then. Middleware that gathers a response's whole body before it sends it holds their
//! events back; `tower_http`'s compression leaves `text/event-stream` alone.
//!
//! # WebSockets
//!
//! An application that takes WebSockets ([`AppBuilder::websockets`](bails::AppBuilder::websockets), #14) gets the
//! upgrades of its pages' sockets from [`bails`](RouterExt::bails) and [`with_timer`]: the application checks each
//! request, and once it takes it, this crate completes the handshake with Axum's WebSockets and passes the frames
//! between the connection and the application's [`Socket`] on a task of its own, until either side closes. Frames
//! larger than the socket takes are refused before they are read whole. A socket opens over HTTP/1.1; a page that asks
//! for one over HTTP/2 is refused, and keeps to server-sent events. The answer to the handshake carries the
//! application's headers too, its [security headers](bails::headers) among them (#188).
//!
//! The events a page sends over its socket reach the application without the middleware in front of it: what a
//! layer puts into the extensions of the request that opened the socket, each event's request has too.
//!
//! # Development mode
//!
//! An application in [`Mode::Development`](bails::Mode::Development) answers only loopback, private and link-local
//! peers (#272), since its error pages show the details of what failed. It reads the peer from Axum's
//! [`ConnectInfo`], which [`bails`](RouterExt::bails) and [`with_timer`] pass on as a [`PeerAddress`], so serve the
//! router with `into_make_service_with_connect_info`:
//!
//! ```no_run
//! use std::net::SocketAddr;
//!
//! use axum::Router;
//! use bails::{App, Mode};
//! use bails_axum::RouterExt;
//!
//! # async fn serve() -> std::io::Result<()> {
//! let app = App::builder().mode(Mode::Development).build();
//! let router = Router::new().bails(app);
//! let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
//! axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
//! # }
//! ```
//!
//! Served without it, the application cannot tell where a request comes from: it answers, and logs a warning once.
//!
//! # The session beside the application
//!
//! The router's own routes read the application's session through [`SessionLayer`] and the extractor [`Session`]
//! (#1392). A route that changes something must check the request's origin itself: see
//! [`App::read_session`](bails::App::read_session).
//!
//! ```
//! use axum::Router;
//! use axum::routing::get;
//! use bails::{App, SessionRenewal};
//! use bails_axum::{RouterExt, Session, SessionLayer};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Visit {
//!     user: Option<String>,
//! }
//!
//! async fn me(session: Session<Visit>) -> String {
//!     session.user.clone().unwrap_or_default()
//! }
//!
//! fn router(app: App) -> Router {
//!     Router::new()
//!         .route("/api/me", get(me))
//!         .route_layer(SessionLayer::<Visit>::new(app.clone(), SessionRenewal::Leave))
//!         .bails(app)
//! }
//! ```
//!
//! # Start and stop
//!
//! An application with [session listeners](bails::lifecycle#sessions) (#181) has its sessions swept now and then,
//! so the listeners hear of the sessions that ended on their own: [`bails`](RouterExt::bails) and [`with_timer`] start
//! the sweep on a task of its own at the first request. Once the server answers no more requests, stop the
//! application with [`App::stop`]: its sweep ends, and its [application
//! listeners](bails::lifecycle::ApplicationListener) flush what they keep and close their pools, each within the
//! application's [`stop_timeout`](bails::AppBuilder::stop_timeout).
//!
//! ```no_run
//! use axum::Router;
//! use bails::App;
//! use bails_axum::RouterExt;
//!
//! /// Serves `app` until `shutdown`, such as `tokio::signal::ctrl_c()`, is ready.
//! async fn serve(app: App, shutdown: impl Future<Output = ()> + Send + 'static) -> std::io::Result<()> {
//!     let router = Router::new().bails(app.clone());
//!     let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
//!     axum::serve(listener, router).with_graceful_shutdown(shutdown).await?;
//!     // No more requests: the application stops.
//!     app.stop().await;
//!     Ok(())
//! }
//! ```

mod session;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::task::{Context, Poll};

use axum::Router;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code};
use axum::extract::{ConnectInfo, FromRequestParts, Request};
use bails::app::{Detach, PeerAddress};
use bails::push::Timer;
use bails::socket::{Accepted, Close, Outgoing, SOCKET_PATH, Socket, Upgrades};
use bails::{App, Body};
use http::StatusCode;
use tokio::task::AbortHandle;
use tower_service::Service;
use tracing::{Instrument, Span};

pub use session::{ReadSessions, Session, SessionLayer, SessionRejection};

/// Mounts a Bails application in a router.
pub trait RouterExt {
    /// Answers every request the router has no route for with `app`: its pages, their events, its resources, and its
    /// error pages, such as "not found" for a path it has no page at.
    fn bails(self, app: App) -> Self;

    /// Answers the requests for `app`'s [base path](bails::AppBuilder::base_path) and below it with `app` (#199): its
    /// three routes, `/shop`, `/shop/` and `/shop/{*rest}`, the last of which matches no empty rest. The router's
    /// other routes and its fallback answer the rest of the site, other applications under base paths of their own
    /// among them. See [Under a base path](crate#under-a-base-path).
    ///
    /// # Panics
    ///
    /// When `app` has no base path, or its requests
    /// [come without it](bails::AppBuilder::base_path_stripped): [`bails`](Self::bails) serves it.
    fn bails_at_base_path(self, app: App) -> Self;
}

impl<S: Clone + Send + Sync + 'static> RouterExt for Router<S> {
    fn bails(self, app: App) -> Self {
        self.fallback_service(with_timer(app))
    }

    fn bails_at_base_path(self, app: App) -> Self {
        let Some(base) = app.base_path().map(str::to_owned) else {
            panic!("the application has no base path: serve it with `bails`");
        };
        assert!(
            !app.base_path_stripped(),
            "the application's requests come without its base path: serve it with `bails`"
        );
        let served = with_timer(app);
        self.route_service(&base, served.clone())
            .route_service(&format!("{base}/"), served.clone())
            .route_service(&format!("{base}/{{*rest}}"), served)
    }
}

/// `app`, with Tokio's [timer](Timer) in the extensions of each request it gets, for the heartbeats of its pages'
/// connections (#13) and the idle timeout of request bodies (#178): for mounting it with [`Router::route_service`].
/// [`bails`](RouterExt::bails) does this itself.
pub fn with_timer(app: App) -> WithTimer {
    let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
    app.set_timer(timer.clone());
    WithTimer { app, timer }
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
        // The sweep of the application's sessions, for its session listeners (#181), starts with its first request.
        if let Some(sweeping) = self.app.sweeping() {
            tokio::spawn(sweeping);
        }
        request.extensions_mut().insert(self.timer.clone());
        // The peer, which an application in development mode checks (#272).
        if let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<SocketAddr>>().copied() {
            request.extensions_mut().insert(PeerAddress(peer));
        }
        if is_socket(&self.app, &request) {
            let app = self.app.clone();
            return Box::pin(async move { Ok(upgrade(app, request).await) });
        }
        if !sends_event(&request) {
            return self.app.call(request);
        }
        // An event runs on a task of its own, in the request's span, which the connection cancels until the application
        // detached it: then it runs to its end, also when the browser stops waiting for it, as it does when the user
        // clicks again, and the second request finds the version it makes (#176).
        let detach = Detach::new();
        request.extensions_mut().insert(detach.clone());
        let task = tokio::spawn(self.app.call(request).instrument(Span::current()));
        let guard = Attached {
            task: task.abort_handle(),
            detach,
        };
        Box::pin(async move {
            let answer = task.await;
            drop(guard);
            Ok(match answer {
                Ok(Ok(response)) => response,
                Ok(Err(never)) => match never {},
                // The application catches its panics itself (#156): the task ended as the runtime shuts down.
                Err(_) => {
                    let mut response = http::Response::new(Body::empty());
                    *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
                    response
                }
            })
        })
    }
}

/// Cancels the task of a request whose answer is no longer awaited, as when its connection dropped, unless the
/// application detached it (#176).
struct Attached {
    task: AbortHandle,
    detach: Detach,
}

impl Drop for Attached {
    fn drop(&mut self) {
        if !self.detach.is_detached() {
            self.task.abort();
        }
    }
}

/// Whether `request` is for the socket of a page of `app`: [`SOCKET_PATH`], below the application's base path when it
/// has one (#199), `/shop/_bails/socket`.
fn is_socket(app: &App, request: &Request) -> bool {
    app.path_within(request.uri().path()) == Some(SOCKET_PATH)
}

/// Whether `request` may send an event: a `POST`, or a link's `GET` with its event in the query (`e=…`).
fn sends_event(request: &Request) -> bool {
    request.method() == http::Method::POST
        || request
            .uri()
            .query()
            .is_some_and(|query| query.split('&').any(|pair| pair.starts_with("e=")))
}

/// Answers a request for a page's socket: the application checks it, with [`Upgrades`] when Axum can upgrade it, and
/// once it takes it, the handshake is completed and its frames passed on.
async fn upgrade(mut app: App, request: Request) -> http::Response<Body> {
    let (mut parts, body) = request.into_parts();
    let upgrade = WebSocketUpgrade::from_request_parts(&mut parts, &()).await;
    if upgrade.is_ok() {
        parts.extensions.insert(Upgrades);
    }
    let response = match app.call(Request::from_parts(parts, body)).await {
        Ok(response) => response,
        Err(never) => match never {},
    };
    let socket = (response.status() == StatusCode::SWITCHING_PROTOCOLS)
        .then(|| response.extensions().get::<Accepted>().and_then(Accepted::take))
        .flatten();
    let (Ok(upgrade), Some(socket)) = (upgrade, socket) else {
        return response;
    };
    let limit = socket.max_frame();
    let (mut parts, _) = upgrade
        .max_message_size(limit)
        .max_frame_size(limit)
        .on_upgrade(move |connection| pass(connection, socket))
        .into_parts();
    // The application's headers that the handshake's own answer has none of, its security headers (#188), go on it.
    for name in response.headers().keys() {
        if !parts.headers.contains_key(name) {
            for value in response.headers().get_all(name) {
                parts.headers.append(name.clone(), value.clone());
            }
        }
    }
    http::Response::from_parts(parts, Body::empty())
}

/// Passes the frames between `connection` and `socket` until either closes.
async fn pass(mut connection: WebSocket, mut socket: Socket) {
    let close = |close: Close| {
        Message::Close(Some(CloseFrame {
            code: close.code,
            reason: close.reason.into(),
        }))
    };
    loop {
        tokio::select! {
            received = connection.recv() => match received {
                Some(Ok(Message::Text(text))) => {
                    if let Err(refused) = socket.receive(text.as_str()) {
                        let _ = connection.send(close(refused)).await;
                        return;
                    }
                }
                Some(Ok(Message::Binary(_))) => {
                    let _ = connection.send(close(Close::UNSUPPORTED)).await;
                    return;
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
            },
            outgoing = socket.next() => {
                let message = match outgoing {
                    Some(Outgoing::Text(text)) => Message::Text(text.into()),
                    Some(Outgoing::Ping) => Message::Ping(Default::default()),
                    None => {
                        let _ = connection
                            .send(Message::Close(Some(CloseFrame {
                                code: close_code::NORMAL,
                                reason: "".into(),
                            })))
                            .await;
                        return;
                    }
                };
                if connection.send(message).await.is_err() {
                    return;
                }
            }
        }
    }
}
