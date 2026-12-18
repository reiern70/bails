//! Mounts a Bails application in [Salvo](https://salvo.rs) (#681).
//!
//! A [`bails::App`] answers every request it gets with a page, the answer to an event, one of its resources such as
//! the JavaScript client, or an error page. [`router`] makes it a Salvo router that answers every path; pushed after
//! the application's own routes, those come first and the Bails application answers the rest:
//!
//! ```no_run
//! use bails::App;
//! use salvo_core::prelude::*;
//!
//! #[handler]
//! async fn health() -> &'static str {
//!     "ok"
//! }
//!
//! # async fn serve(app: App) {
//! let routes = Router::new()
//!     .push(Router::with_path("health").get(health))
//!     .push(bails_salvo::router(app.clone()));
//! let acceptor = TcpListener::new("127.0.0.1:3000").bind().await;
//! Server::new(acceptor).serve(routes).await;
//! app.stop().await;
//! # }
//! ```
//!
//! An application under a [base path](bails::AppBuilder::base_path) (#199) is mounted beside the rest of the site
//! with [`at_base_path`], which answers the base path and below it. [`handler`] is the application as a Salvo
//! handler, for a router of one's own. The application sees each request's whole path.
//!
//! What this crate does as `bails-axum` does: each request that may send an event runs on a task of its own, with a
//! [`Detach`] (#176), which a dropped connection cancels until the application detached it; Tokio's timer beats the
//! pages' connections (#13) and bounds the waits for request bodies (#178); the sweep of the sessions starts at the
//! first request (#181); the peer goes to the application as a [`PeerAddress`] (#272); a request over a TLS listener
//! is marked [`Tls`]; a page's socket is upgraded once the application took it (#14). Stop the application with
//! [`App::stop`] once the server stopped.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use bails::app::{Detach, PeerAddress};
use bails::https::Tls;
use bails::push::Timer;
use bails::socket::{Accepted, Close, Outgoing, SOCKET_PATH, Socket, Upgrades};
use bails::{App, Body};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use http::header::{CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, UPGRADE};
use http::uri::Scheme;
use http::{HeaderMap, HeaderValue, Method, Request, Response as HttpResponse, StatusCode, Uri, Version};
use http_body::{Body as _, Frame};
use hyper::upgrade::OnUpgrade;
use hyper_util::rt::TokioIo;
use salvo_core::http::body::{BytesFrame, ReqBody, ResBody};
use salvo_core::{Depot, FlowCtrl, Handler, Router, async_trait};
use tokio::task::AbortHandle;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use tracing::{Instrument, Span};

/// `app` as a router of every path, for after the application's own routes: it answers every request they leave
/// with its pages, their events, its resources and its error pages.
pub fn router(app: App) -> Router {
    Router::with_path("{**}").goal(handler(app))
}

/// `app` at its [base path](bails::AppBuilder::base_path) and below it (#199): `/shop`, `/shop/` and `/shop/…`.
///
/// # Panics
///
/// When `app` has no base path, or its requests
/// [come without it](bails::AppBuilder::base_path_stripped): [`router`] serves it.
pub fn at_base_path(app: App) -> Router {
    let Some(base) = app.base_path().map(str::to_owned) else {
        panic!("the application has no base path: serve it with `router`");
    };
    assert!(
        !app.base_path_stripped(),
        "the application's requests come without its base path: serve it with `router`"
    );
    Router::with_path(base.trim_start_matches('/')).push(router(app))
}

/// `app` as a Salvo handler, which answers every request it gets.
pub fn handler(app: App) -> impl Handler {
    let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
    app.set_timer(timer.clone());
    Bailed { app, timer }
}

/// An application with Tokio's timer.
struct Bailed {
    app: App,
    timer: Timer,
}

#[async_trait]
impl Handler for Bailed {
    async fn handle(
        &self,
        request: &mut salvo_core::Request,
        _: &mut Depot,
        response: &mut salvo_core::Response,
        _: &mut FlowCtrl,
    ) {
        let head = request.method() == Method::HEAD;
        let answer = self.answer(request).await;
        respond(answer, head, response);
    }
}

impl Bailed {
    async fn answer(&self, request: &mut salvo_core::Request) -> HttpResponse<Body> {
        // The sweep of the application's sessions, for its session listeners (#181), starts with its first request.
        if let Some(sweeping) = self.app.sweeping() {
            tokio::spawn(sweeping);
        }
        let Some(mut converted) = convert(request) else {
            return status(StatusCode::BAD_REQUEST);
        };
        let extensions = converted.extensions_mut();
        extensions.insert(self.timer.clone());
        if let Some(peer) = request.remote_addr().clone().into_std() {
            extensions.insert(PeerAddress(peer));
        }
        if *request.scheme() == Scheme::HTTPS {
            extensions.insert(Tls);
        }
        if is_socket(&self.app, converted.uri().path()) {
            return upgrade(self.app.clone(), converted).await;
        }
        if !sends_event(&converted) {
            return call(self.app.clone(), converted).await;
        }
        // An event runs on a task of its own, in the request's span, which a dropped connection cancels until the
        // application detached it: then it runs to its end, and the next request finds the version it makes (#176).
        let detach = Detach::new();
        converted.extensions_mut().insert(detach.clone());
        let task = tokio::spawn(call(self.app.clone(), converted).instrument(Span::current()));
        let guard = Attached {
            task: task.abort_handle(),
            detach,
        };
        let answer = task.await;
        drop(guard);
        // The application catches its panics itself (#156): the task ended as the runtime shuts down.
        answer.unwrap_or_else(|_| status(StatusCode::SERVICE_UNAVAILABLE))
    }
}

async fn call<B>(mut app: App, request: Request<B>) -> HttpResponse<Body>
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    match tower_service::Service::call(&mut app, request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

fn status(status: StatusCode) -> HttpResponse<Body> {
    let mut response = HttpResponse::new(Body::empty());
    *response.status_mut() = status;
    response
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

/// `request` as the application takes it, with its body and extensions, and its target in origin form as Hyper
/// gives it, which Salvo made absolute; `None` when it does not convert.
fn convert(request: &mut salvo_core::Request) -> Option<Request<ReqBody>> {
    let target = request.uri().path_and_query().map_or("/", |target| target.as_str());
    let mut converted = Request::builder()
        .method(request.method().clone())
        .uri(target.parse::<Uri>().ok()?)
        .version(request.version())
        .body(request.take_body())
        .ok()?;
    *converted.headers_mut() = request.headers().clone();
    *converted.extensions_mut() = std::mem::take(request.extensions_mut());
    Some(converted)
}

/// Puts the application's answer into Salvo's `response`, with no body for a `HEAD` request.
fn respond(answer: HttpResponse<Body>, head: bool, response: &mut salvo_core::Response) {
    let (parts, body) = answer.into_parts();
    response.status_code(parts.status);
    append(response.headers_mut(), &parts.headers, false);
    response.body = if head { ResBody::None } else { sent(body) };
}

/// `body` as Salvo sends it: a body of known length as its bytes, which Salvo's hoops such as compression can read,
/// and one that comes as it is written as a stream. A body, even an empty one, keeps Salvo's catcher from writing
/// its own error page over the application's.
fn sent(mut body: Body) -> ResBody {
    let mut pieces = VecDeque::new();
    if body.size_hint().exact().is_some() {
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            match Pin::new(&mut body).poll_frame(&mut cx) {
                Poll::Ready(Some(Ok(frame))) => {
                    if let Ok(data) = frame.into_data() {
                        pieces.push_back(data);
                    }
                }
                Poll::Ready(None) => return ResBody::Chunks(pieces),
                Poll::Ready(Some(Err(never))) => match never {},
                Poll::Pending => break,
            }
        }
    }
    let rest = futures_util::stream::poll_fn(move |cx| Pin::new(&mut body).poll_frame(cx));
    let written = futures_util::stream::iter(pieces.into_iter().map(|piece| Ok(Frame::data(piece)))).chain(rest);
    ResBody::stream(written.map(|frame: Result<Frame<Bytes>, Infallible>| frame.map(BytesFrame)))
}

/// Appends `headers` to `answer`, only those it has none of when `missing`.
fn append(answer: &mut HeaderMap, headers: &HeaderMap, missing: bool) {
    for name in headers.keys() {
        if missing && answer.contains_key(name) {
            continue;
        }
        for value in headers.get_all(name) {
            answer.append(name.clone(), value.clone());
        }
    }
}

/// Whether `path` is that of the socket of a page of `app`: [`SOCKET_PATH`], below its base path when it has one.
fn is_socket(app: &App, path: &str) -> bool {
    app.path_within(path) == Some(SOCKET_PATH)
}

/// Whether `request` may send an event: a `POST`, or a link's `GET` with its event in the query (`e=…`).
fn sends_event<B>(request: &Request<B>) -> bool {
    request.method() == Method::POST
        || request
            .uri()
            .query()
            .is_some_and(|query| query.split('&').any(|pair| pair.starts_with("e=")))
}

/// The key of a WebSocket handshake that can be upgraded: a `GET` over HTTP/1.1 that asks for version 13.
fn handshake_key<B>(request: &Request<B>) -> Option<HeaderValue> {
    let headers = request.headers();
    let has = |name, token: &str| {
        headers.get_all(name).iter().any(|value| {
            value
                .to_str()
                .is_ok_and(|value| value.split(',').any(|item| item.trim().eq_ignore_ascii_case(token)))
        })
    };
    (request.method() == Method::GET
        && request.version() == Version::HTTP_11
        && has(CONNECTION, "upgrade")
        && has(UPGRADE, "websocket")
        && headers
            .get(SEC_WEBSOCKET_VERSION)
            .is_some_and(|version| version == "13"))
    .then(|| headers.get(SEC_WEBSOCKET_KEY).cloned())
    .flatten()
}

/// Answers a request for a page's socket: the application checks it, with [`Upgrades`] when Hyper can upgrade it,
/// and once it takes it, the handshake is completed and its frames passed on, on a task of their own.
async fn upgrade(app: App, mut request: Request<ReqBody>) -> HttpResponse<Body> {
    let upgraded = request.extensions_mut().remove::<OnUpgrade>();
    let key = upgraded.as_ref().and_then(|_| handshake_key(&request));
    if key.is_some() {
        request.extensions_mut().insert(Upgrades);
    }
    let response = call(app, request).await;
    let socket = (response.status() == StatusCode::SWITCHING_PROTOCOLS)
        .then(|| response.extensions().get::<Accepted>().and_then(Accepted::take))
        .flatten();
    let (Some(key), Some(upgraded), Some(socket)) = (key, upgraded, socket) else {
        return response;
    };
    let limit = socket.max_frame();
    let config = WebSocketConfig::default()
        .max_message_size(Some(limit))
        .max_frame_size(Some(limit));
    tokio::spawn(async move {
        if let Ok(upgraded) = upgraded.await {
            let connection = WebSocketStream::from_raw_socket(TokioIo::new(upgraded), Role::Server, Some(config)).await;
            pass(connection, socket).await;
        }
    });
    let mut answer = status(StatusCode::SWITCHING_PROTOCOLS);
    let headers = answer.headers_mut();
    headers.insert(CONNECTION, HeaderValue::from_static("upgrade"));
    headers.insert(UPGRADE, HeaderValue::from_static("websocket"));
    let accept = derive_accept_key(key.as_bytes());
    headers.insert(SEC_WEBSOCKET_ACCEPT, HeaderValue::from_str(&accept).expect("base64"));
    // The application's headers that the handshake's own answer has none of, its security headers (#188), go on it.
    append(headers, response.headers(), true);
    answer
}

/// Passes the frames between `connection` and `socket` until either closes.
async fn pass<S>(mut connection: WebSocketStream<S>, mut socket: Socket)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let close = |close: Close| {
        Message::Close(Some(CloseFrame {
            code: close.code.into(),
            reason: Utf8Bytes::from_static(close.reason),
        }))
    };
    loop {
        tokio::select! {
            received = connection.next() => match received {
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
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
            },
            outgoing = socket.next() => {
                let message = match outgoing {
                    Some(Outgoing::Text(text)) => Message::Text(text.into()),
                    Some(Outgoing::Ping) => Message::Ping(Bytes::new()),
                    None => {
                        let _ = connection
                            .send(Message::Close(Some(CloseFrame {
                                code: 1000.into(),
                                reason: Utf8Bytes::from_static(""),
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
