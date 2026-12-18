//! Mounts a Bails application in [Poem](https://github.com/poem-web/poem) (#680).
//!
//! A [`bails::App`] answers every request it gets with a page, the answer to an event, one of its resources such as
//! the JavaScript client, or an error page. [`endpoint`] makes it a Poem endpoint, and [`RouteExt::bails`] mounts it in
//! a route at every path the route has nothing at, so the route's own paths come first and the application answers the
//! rest:
//!
//! ```no_run
//! use bails::App;
//! use bails_poem::RouteExt;
//! use poem::listener::{Listener, TcpListener};
//! use poem::{Route, Server, get, handler};
//!
//! #[handler]
//! fn health() -> &'static str {
//!     "ok"
//! }
//!
//! # async fn serve(app: App) -> std::io::Result<()> {
//! let route = Route::new().at("/health", get(health)).bails(app);
//! let acceptor = TcpListener::bind("127.0.0.1:3000").into_acceptor().await?;
//! Server::new_with_acceptor(bails_poem::watch(acceptor)).run(route).await
//! # }
//! ```
//!
//! An application under a [base path](bails::AppBuilder::base_path) (#199) is mounted beside the rest of the site
//! with [`RouteExt::bails_at_base_path`], which answers the base path and below it. The application sees each
//! request's whole path: `Route::nest` strips the base path, so it does not suit a Bails application.
//!
//! What this crate does as `bails-axum` does: each request that may send an event runs on a task of its own, with a
//! [`Detach`] (#176); Tokio's timer beats the pages' connections (#13) and bounds the waits for request bodies (#178);
//! the sweep of the sessions starts at the first request (#181); the peer goes to the application as a
//! [`PeerAddress`] (#272); a request over HTTPS is marked [`Tls`]; Hyper sends `100 Continue` only once the application
//! reads a body; a page's socket is upgraded with Poem's WebSockets once the application took it (#14). Stop the
//! application with [`App::stop`] once the server stopped.
//!
//! With Bails' own compression of Ajax answers on, Poem's `Compression` compresses them again: `Compression`
//! (feature `compression`) is Poem's, leaving them alone (#773).
//!
//! Poem does not cancel a request whose connection dropped: with its connections taken by [`watch`], an event past
//! [`detached_events`](bails::AppBuilder::detached_events) is cancelled with its connection, as in `bails-axum` (#760);
//! without it, it runs to its end.

#[cfg(feature = "compression")]
mod compression;
#[cfg(feature = "server")]
mod watch;

use std::io;
use std::pin::{Pin, pin};
use std::task::{Context, Poll, ready};

use bails::app::{Detach, PeerAddress};
use bails::https::Tls;
use bails::push::Timer;
use bails::socket::{Accepted, Close, Outgoing, SOCKET_PATH, Socket, Upgrades};
use bails::{App, Body};
use bytes::Bytes;
use futures_util::future::{Either, select};
use futures_util::{SinkExt, StreamExt};
use http::{Request, Response, StatusCode};
use http_body::{Body as _, Frame, SizeHint};
use http_body_util::combinators::BoxBody;
use poem::http::uri::Scheme;
use poem::web::websocket::{CloseCode, Message, WebSocket, WebSocketConfig, WebSocketStream};
#[cfg(not(feature = "server"))]
use poem::web::{LocalAddr, RemoteAddr};
use poem::{Addr, Endpoint, FromRequest, IntoResponse, Route};
use sync_wrapper::SyncWrapper;
#[cfg(not(feature = "server"))]
use tokio::sync::watch as signal;
use tokio::task::AbortHandle;
use tracing::{Instrument, Span};

#[cfg(feature = "compression")]
pub use compression::{Compression, CompressionUnlessEncoded};
#[cfg(feature = "server")]
use watch::closed;
#[cfg(feature = "server")]
pub use watch::{Watch, Watched, watch};

/// Mounts a Bails application in a route.
pub trait RouteExt {
    /// Answers every request the route has nothing at with `app`: its pages, their events, its resources, and its
    /// error pages, such as "not found" for a path it has no page at.
    fn bails(self, app: App) -> Self;

    /// Answers the requests for `app`'s [base path](bails::AppBuilder::base_path) and below it with `app` (#199):
    /// `/shop`, `/shop/` and `/shop/…`. The route's other paths answer the rest of the site, other applications under
    /// base paths of their own among them.
    ///
    /// # Panics
    ///
    /// When `app` has no base path, or its requests
    /// [come without it](bails::AppBuilder::base_path_stripped): [`bails`](Self::bails) serves it.
    fn bails_at_base_path(self, app: App) -> Self;
}

impl RouteExt for Route {
    fn bails(self, app: App) -> Self {
        self.at("/*bails_rest", endpoint(app))
    }

    fn bails_at_base_path(self, app: App) -> Self {
        let Some(base) = app.base_path().map(str::to_owned) else {
            panic!("the application has no base path: serve it with `bails`");
        };
        assert!(
            !app.base_path_stripped(),
            "the application's requests come without its base path: serve it with `bails`"
        );
        self.nest_no_strip(base, endpoint(app))
    }
}

/// `app` as a Poem endpoint, with Tokio's timer: it answers every request it gets, for serving it alone or mounting it
/// by hand. [`RouteExt`] mounts it in a route.
pub fn endpoint(app: App) -> Bails {
    let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
    app.set_timer(timer.clone());
    Bails { app, timer }
}

/// A Bails application as a Poem endpoint: made by [`endpoint`].
#[derive(Clone, Debug)]
pub struct Bails {
    app: App,
    timer: Timer,
}

impl Endpoint for Bails {
    type Output = poem::Response;

    async fn call(&self, request: poem::Request) -> poem::Result<poem::Response> {
        // The sweep of the application's sessions, for its session listeners (#181), starts with its first request.
        if let Some(sweeping) = self.app.sweeping() {
            tokio::spawn(sweeping);
        }
        let socket = is_socket(&self.app, request.uri().path());
        let upgrade = if socket {
            WebSocket::from_request_without_body(&request).await.ok()
        } else {
            None
        };
        let peer = match request.remote_addr().0 {
            Addr::SocketAddr(peer) => Some(peer),
            _ => None,
        };
        let closed = closed(request.local_addr(), request.remote_addr());
        let tls = request.scheme() == &Scheme::HTTPS;
        let mut converted = Request::<Incoming>::from(request);
        let extensions = converted.extensions_mut();
        extensions.insert(self.timer.clone());
        if let Some(peer) = peer {
            extensions.insert(PeerAddress(peer));
        }
        if tls {
            extensions.insert(Tls);
        }
        let mut app = self.app.clone();
        if socket {
            return Ok(answer_socket(app, converted, upgrade).await);
        }
        if !sends_event(&converted) {
            return Ok(respond(call(&mut app, converted).await));
        }
        // An event runs on a task of its own, in the request's span, which a dropped connection cancels until the
        // application detached it: then it runs to its end, and the next request finds the version it makes (#176).
        let detach = Detach::new();
        converted.extensions_mut().insert(detach.clone());
        let task = tokio::spawn(async move { call(&mut app, converted).await }.instrument(Span::current()));
        let guard = Attached {
            task: task.abort_handle(),
            detach,
        };
        let answer = match closed {
            Some(mut closed) => match select(task, pin!(closed.wait_for(|closed| *closed))).await {
                Either::Left((answer, _)) => answer,
                Either::Right(_) => {
                    drop(guard);
                    return Ok(StatusCode::SERVICE_UNAVAILABLE.into_response());
                }
            },
            None => task.await,
        };
        drop(guard);
        Ok(match answer {
            Ok(response) => respond(response),
            // The application catches its panics itself (#156): the task ended as the runtime shuts down.
            Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        })
    }
}

async fn call(app: &mut App, request: Request<Incoming>) -> Response<Body> {
    match tower_service::Service::call(app, request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

/// Cancels the task of a request whose answer is no longer awaited, unless the application detached it (#176).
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

/// The signal of the client closing the connection of a request, when [`watch`] took it.
#[cfg(not(feature = "server"))]
fn closed(_local: &LocalAddr, _remote: &RemoteAddr) -> Option<signal::Receiver<bool>> {
    None
}

/// Whether `path` is that of the socket of a page of `app`: [`SOCKET_PATH`], below its base path when it has one.
fn is_socket(app: &App, path: &str) -> bool {
    app.path_within(path) == Some(SOCKET_PATH)
}

/// Whether `request` may send an event: a `POST`, or a link's `GET` with its event in the query (`e=…`).
fn sends_event<B>(request: &Request<B>) -> bool {
    request.method() == http::Method::POST
        || request
            .uri()
            .query()
            .is_some_and(|query| query.split('&').any(|pair| pair.starts_with("e=")))
}

/// A request's body as the application reads it: Poem's, which Hyper reads only once it is asked for.
type Incoming = BoxBody<Bytes, io::Error>;

/// The application's answer as Poem's, its body's length kept, which Poem's own conversion loses.
fn respond(response: Response<Body>) -> poem::Response {
    let (parts, body) = response.into_parts();
    let body = Sent {
        hint: body.size_hint(),
        ended: body.is_end_stream(),
        body: SyncWrapper::new(body),
    };
    let mut answer = poem::Response::builder()
        .status(parts.status)
        .version(parts.version)
        .body(poem::Body::from(BoxBody::new(body)));
    *answer.headers_mut() = parts.headers;
    *answer.extensions_mut() = parts.extensions;
    answer
}

/// The application's body as Poem sends it, which takes only bodies that are `Sync`: its size as it was at first.
struct Sent {
    body: SyncWrapper<Body>,
    hint: SizeHint,
    ended: bool,
}

impl http_body::Body for Sent {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let polled = ready!(Pin::new(self.body.get_mut()).poll_frame(cx));
        if polled.is_none() {
            self.ended = true;
        }
        Poll::Ready(polled.map(|frame| match frame {
            Ok(frame) => Ok(frame),
            Err(never) => match never {},
        }))
    }

    fn is_end_stream(&self) -> bool {
        self.ended
    }

    fn size_hint(&self) -> SizeHint {
        self.hint
    }
}

/// Answers a request for a page's socket: the application checks it, with [`Upgrades`] when Poem can upgrade it, and
/// once it takes it, the handshake is completed and its frames passed on.
async fn answer_socket(mut app: App, mut request: Request<Incoming>, upgrade: Option<WebSocket>) -> poem::Response {
    if upgrade.is_some() {
        request.extensions_mut().insert(Upgrades);
    }
    let response = call(&mut app, request).await;
    let socket = (response.status() == StatusCode::SWITCHING_PROTOCOLS)
        .then(|| response.extensions().get::<Accepted>().and_then(Accepted::take))
        .flatten();
    let (Some(upgrade), Some(socket)) = (upgrade, socket) else {
        return respond(response);
    };
    let limit = socket.max_frame();
    let config = WebSocketConfig::default()
        .max_message_size(Some(limit))
        .max_frame_size(Some(limit));
    // Poem takes only a callback that is `Sync`, which the socket is not.
    let socket = SyncWrapper::new(socket);
    let mut handshake = upgrade
        .config(config)
        .on_upgrade(move |connection| pass(connection, socket.into_inner()))
        .into_response();
    // The application's headers that the handshake's own answer has none of, its security headers (#188), go on it.
    for name in response.headers().keys() {
        if !handshake.headers().contains_key(name) {
            for value in response.headers().get_all(name) {
                handshake.headers_mut().append(name.clone(), value.clone());
            }
        }
    }
    handshake
}

/// Passes the frames between `connection` and `socket` until either closes.
async fn pass(mut connection: WebSocketStream, mut socket: Socket) {
    let close = |close: Close| Message::Close(Some((CloseCode::from(close.code), close.reason.to_owned())));
    loop {
        tokio::select! {
            received = connection.next() => match received {
                Some(Ok(Message::Text(text))) => {
                    if let Err(refused) = socket.receive(&text) {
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
                    Some(Outgoing::Text(text)) => Message::Text(text),
                    Some(Outgoing::Ping) => Message::Ping(Vec::new()),
                    None => {
                        let _ = connection.send(Message::Close(Some((CloseCode::Normal, String::new())))).await;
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
