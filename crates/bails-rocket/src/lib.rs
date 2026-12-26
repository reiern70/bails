//! Mounts a Bails application in [Rocket](https://rocket.rs) (#682).
//!
//! A [`bails::App`] answers every request it gets with a page, the answer to an event, one of its resources such as
//! the JavaScript client, or an error page. [`mount`] mounts it in a Rocket at its
//! [base path](bails::AppBuilder::base_path) (#199), or at the root when it has none, on routes of every method that
//! rank after the application's own, which come first:
//!
//! ```no_run
//! use bails::App;
//! use bails_rocket::Watched;
//! use rocket::listener::DefaultListener;
//!
//! #[rocket::get("/health")]
//! fn health() -> &'static str {
//!     "ok"
//! }
//!
//! # async fn serve(app: App) -> Result<(), rocket::Error> {
//! let rocket = rocket::build().mount("/", rocket::routes![health]);
//! let rocket = bails_rocket::mount(rocket, app.clone());
//! rocket.launch_with::<Watched<DefaultListener>>().await?;
//! app.stop().await;
//! # Ok(())
//! # }
//! ```
//!
//! Mounted at its base path, an application answers the base path and below it, beside the rest of the site; it sees
//! each request's whole path. [`routes`] gives the routes to mount elsewhere.
//!
//! What this crate does as `bails-axum` does: each request that may send an event runs on a task of its own, with a
//! [`Detach`] (#176); Tokio's timer beats the pages' connections (#13) and bounds the waits for request bodies (#178);
//! the sweep of the sessions starts at the first request (#181); the peer goes to the application as a
//! [`PeerAddress`] (#272); a request over TLS is marked [`Tls`]; a page's socket is upgraded with Rocket's own upgrade
//! once the application took it (#14). Stop the application with [`App::stop`] once Rocket stopped.
//!
//! Rocket drops the request headers whose value is not UTF-8. So [behind a proxy](bails::https::Https::behind_proxy) the
//! client's address and the forwarded host are read only when `X-Forwarded-For` and `X-Forwarded-Host` name them, never
//! from `Forwarded` alone ([`LossyHeaders`]): have the proxy set these two, and remove the browser's `Forwarded`.
//!
//! Rocket reads the start of a URL-encoded form's body before routing it, so it answers `Expect: 100-continue` itself
//! for those alone (#754): the application asks for every other body when it reads it. Only on a [`Watched`] listener
//! does the application's [idle timeout](bails::AppBuilder::body_idle_timeout) cover that start (#1670). And it runs each request to its
//! end once its connection closed, so an event past [`detached_events`](bails::AppBuilder::detached_events) would too:
//! on a [`Watched`] listener, a request stops with its connection unless the application detached it (#755).

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use bails::app::{Detach, PeerAddress};
use bails::https::{LossyHeaders, Tls};
use bails::push::Timer;
use bails::socket::{Accepted, Close, Outgoing, SOCKET_PATH, Socket, Upgrades};
use bails::{App, Body};
use bytes::{Bytes, BytesMut};
use futures_util::{SinkExt, StreamExt};
use http::header::{CONNECTION, CONTENT_LENGTH, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, UPGRADE};
use http::{HeaderMap, HeaderValue, StatusCode};
use http_body::{Body as _, Frame, SizeHint};
use rocket::data::{ByteUnit, Data, IoHandler, IoStream};
use rocket::http::{Method, Status};
use rocket::listener::Endpoint;
use rocket::route::{Handler, Outcome, Route};
use rocket::{Build, Request, Response, Rocket};
use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::frame::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use tracing::{Instrument, Span};

use idle::{IdleBodies, Reading};

pub use listener::{Watched, WatchedConnection};

mod idle;
mod listener;

/// The rank of the application's routes, `/` one before: after those Rocket gives a site's own routes, which come
/// first.
pub const RANK: isize = 100;

/// The most a request's body is read at once for the application.
const PIECE: usize = 16 * 1024;

/// `rocket` with `app` mounted at its [base path](bails::AppBuilder::base_path), or at the root when it has none or its
/// requests [come without it](bails::AppBuilder::base_path_stripped).
pub fn mount(rocket: Rocket<Build>, app: App) -> Rocket<Build> {
    let base = app
        .base_path()
        .filter(|_| !app.base_path_stripped())
        .unwrap_or("/")
        .to_owned();
    let idle = IdleBodies(app.body_idle_timeout());
    rocket.attach(idle).mount(&base, routes(app))
}

/// `app`'s routes, `/` and `/<path..>` for every method, from [`RANK`] `- 1`: it answers every request they get
/// with its pages, their events, its resources and its error pages.
pub fn routes(app: App) -> Vec<Route> {
    let bailed = Bailed::new(app);
    [
        Method::Get,
        Method::Head,
        Method::Post,
        Method::Put,
        Method::Delete,
        Method::Patch,
        Method::Options,
        Method::Trace,
        Method::Connect,
    ]
    .into_iter()
    .flat_map(|method| {
        // `/<path..>` misses the base path itself once mounted below the root; a rank apart, they do not collide.
        [(RANK - 1, "/"), (RANK, "/<path..>")].map(|(rank, path)| {
            let mut route = Route::ranked(rank, method, path, bailed.clone());
            route.name = Some("bails".into());
            route
        })
    })
    .collect()
}

/// An application with Tokio's timer.
#[derive(Clone)]
struct Bailed {
    app: App,
    timer: Timer,
}

#[rocket::async_trait]
impl Handler for Bailed {
    async fn handle<'r>(&self, request: &'r Request<'_>, data: Data<'r>) -> Outcome<'r> {
        Outcome::Success(self.clone().answer(request, data).await)
    }
}

impl Bailed {
    fn new(app: App) -> Self {
        let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
        app.set_timer(timer.clone());
        Self { app, timer }
    }

    async fn answer<'r>(mut self, request: &'r Request<'_>, data: Data<'r>) -> Response<'r> {
        // The sweep of the application's sessions, for its session listeners (#181), starts with its first request.
        if let Some(sweeping) = self.app.sweeping() {
            tokio::spawn(sweeping);
        }
        let socket = is_socket(&self.app, request.uri().path().as_str());
        let length = request
            .headers()
            .get_one("Content-Length")
            .and_then(|length| length.parse().ok());
        let (body, pump) = if socket || length == Some(0) {
            (Incoming::Empty, None)
        } else if listener::reading(request, |reading| *reading == Reading::Stalled) == Some(true) {
            (Incoming::Stalled, None)
        } else {
            let (demand, asked) = mpsc::channel(1);
            let (sent, pieces) = mpsc::channel(1);
            let body = Incoming::Streamed {
                demand,
                pieces,
                asked: false,
                length,
            };
            (body, Some(pump(data, asked, sent)))
        };
        let Some(mut converted) = convert(request, body) else {
            return Response::build().status(Status::BadRequest).finalize();
        };
        let extensions = converted.extensions_mut();
        extensions.insert(self.timer.clone());
        // Rocket dropped the headers whose value is no UTF-8 before it routed the request.
        extensions.insert(LossyHeaders);
        if let Some(peer) = request.remote().and_then(Endpoint::socket_addr) {
            extensions.insert(PeerAddress(peer));
        }
        if request.remote().is_some_and(Endpoint::is_tls) {
            extensions.insert(Tls);
        }
        if socket {
            return upgrade(self.app, converted).await;
        }
        let closed = listener::closed(request);
        if !sends_event(&converted) {
            return tokio::select! {
                biased;
                answer = beside(call(&mut self.app, converted), pump) => respond(answer),
                () = closed => Response::build().status(Status::ServiceUnavailable).finalize(),
            };
        }
        // An event runs on a task of its own, in the request's span, which a dropped request cancels until the
        // application detached it: then it runs to its end, and the next request finds the version it makes (#176).
        let detach = Detach::new();
        converted.extensions_mut().insert(detach.clone());
        let task = tokio::spawn(tower_call(self.app, converted).instrument(Span::current()));
        let guard = Attached {
            task: task.abort_handle(),
            detach,
        };
        let answer = tokio::select! {
            biased;
            answer = beside(task, pump) => Some(answer),
            () = closed => None,
        };
        drop(guard);
        match answer {
            Some(Ok(response)) => respond(response),
            // The application catches its panics itself (#156): the task ended as the runtime shuts down, or its
            // connection closed (#755).
            _ => Response::build().status(Status::ServiceUnavailable).finalize(),
        }
    }
}

async fn tower_call(mut app: App, request: http::Request<Incoming>) -> http::Response<Body> {
    call(&mut app, request).await
}

async fn call<B>(app: &mut App, request: http::Request<B>) -> http::Response<Body>
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    match tower_service::Service::call(app, request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

/// `answer`, while `pump` passes the request's body to it, as long as it reads it.
async fn beside<T>(answer: impl Future<Output = T>, pump: Option<impl Future<Output = ()>>) -> T {
    let Some(pump) = pump else {
        return answer.await;
    };
    tokio::pin!(answer, pump);
    let mut pumping = true;
    loop {
        tokio::select! {
            biased;
            answered = &mut answer => return answered,
            () = &mut pump, if pumping => pumping = false,
        }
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

/// `request` with `body`, as the application takes it; `None` when a part of it does not convert.
fn convert(request: &Request<'_>, body: Incoming) -> Option<http::Request<Incoming>> {
    let mut converted = http::Request::builder()
        .method(http::Method::from_bytes(request.method().as_str().as_bytes()).ok()?)
        .uri(request.uri().to_string())
        .body(body)
        .ok()?;
    let headers = converted.headers_mut();
    for header in request.headers().iter() {
        headers.append(
            http::HeaderName::from_bytes(header.name().as_str().as_bytes()).ok()?,
            HeaderValue::from_str(header.value()).ok()?,
        );
    }
    Some(converted)
}

/// The application's answer as Rocket's.
fn respond<'r>(response: http::Response<Body>) -> Response<'r> {
    let (parts, body) = response.into_parts();
    let mut answer = Response::new();
    answer.set_status(Status::new(parts.status.as_u16()));
    adjoin(&mut answer, &parts.headers);
    if let Some(length) = body.size_hint().exact()
        && !parts.headers.contains_key(CONTENT_LENGTH)
    {
        answer.set_raw_header("Content-Length", length.to_string());
    }
    answer.set_streamed_body(Sent {
        body,
        piece: Bytes::new(),
    });
    answer
}

/// Adjoins `headers` to `answer`'s, those whose value is text.
fn adjoin(answer: &mut Response<'_>, headers: &HeaderMap) {
    for (name, value) in headers {
        if let Ok(value) = std::str::from_utf8(value.as_bytes()) {
            answer.adjoin_raw_header(name.as_str().to_owned(), value.to_owned());
        }
    }
}

/// Whether `path` is that of the socket of a page of `app`: [`SOCKET_PATH`], below its base path when it has one.
fn is_socket(app: &App, path: &str) -> bool {
    app.path_within(path) == Some(SOCKET_PATH)
}

/// Whether `request` may send an event: a `POST`, or a link's `GET` with its event in the query (`e=…`).
fn sends_event<B>(request: &http::Request<B>) -> bool {
    request.method() == http::Method::POST
        || request
            .uri()
            .query()
            .is_some_and(|query| query.split('&').any(|pair| pair.starts_with("e=")))
}

/// Reads `data` a piece at a time, each once the application asked for it, and sends it on.
async fn pump(data: Data<'_>, mut asked: mpsc::Receiver<()>, sent: mpsc::Sender<io::Result<Bytes>>) {
    let mut stream = data.open(ByteUnit::max_value());
    while asked.recv().await.is_some() {
        let mut piece = BytesMut::with_capacity(PIECE);
        let piece = match stream.read_buf(&mut piece).await {
            Ok(0) => return,
            Ok(_) => Ok(piece.freeze()),
            Err(failed) => Err(failed),
        };
        let failed = piece.is_err();
        if sent.send(piece).await.is_err() || failed {
            return;
        }
    }
}

/// A request's body as the application reads it: Rocket's data, which borrows from the request, read beside the
/// application by [`pump`].
enum Incoming {
    Empty,
    /// Its start did not come in time (#1670).
    Stalled,
    Streamed {
        demand: mpsc::Sender<()>,
        pieces: mpsc::Receiver<io::Result<Bytes>>,
        asked: bool,
        length: Option<u64>,
    },
}

impl http_body::Body for Incoming {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let (demand, pieces, asked) = match self.get_mut() {
            Self::Empty => return Poll::Ready(None),
            Self::Stalled => return Poll::Ready(Some(Err(listener::stalled_error()))),
            Self::Streamed {
                demand, pieces, asked, ..
            } => (demand, pieces, asked),
        };
        if !*asked {
            let _ = demand.try_send(());
            *asked = true;
        }
        let piece = ready!(pieces.poll_recv(cx));
        *asked = false;
        Poll::Ready(piece.map(|piece| piece.map(Frame::data)))
    }

    fn is_end_stream(&self) -> bool {
        matches!(self, Self::Empty)
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            Self::Empty => SizeHint::with_exact(0),
            Self::Streamed {
                length: Some(length), ..
            } => SizeHint::with_exact(*length),
            Self::Stalled | Self::Streamed { .. } => SizeHint::default(),
        }
    }
}

/// The application's body as Rocket reads it.
struct Sent {
    body: Body,
    piece: Bytes,
}

impl AsyncRead for Sent {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        while this.piece.is_empty() {
            match ready!(Pin::new(&mut this.body).poll_frame(cx)) {
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        this.piece = data;
                    }
                }
                Some(Err(never)) => match never {},
                None => return Poll::Ready(Ok(())),
            }
        }
        let length = buf.remaining().min(this.piece.len());
        buf.put_slice(&this.piece.split_to(length));
        Poll::Ready(Ok(()))
    }
}

/// The key of a WebSocket handshake that can be upgraded: a `GET` that asks for version 13.
fn handshake_key<B>(request: &http::Request<B>) -> Option<HeaderValue> {
    let headers = request.headers();
    let has = |name, token: &str| {
        headers.get_all(name).iter().any(|value| {
            value
                .to_str()
                .is_ok_and(|value| value.split(',').any(|item| item.trim().eq_ignore_ascii_case(token)))
        })
    };
    (request.method() == http::Method::GET
        && has(CONNECTION, "upgrade")
        && has(UPGRADE, "websocket")
        && headers
            .get(SEC_WEBSOCKET_VERSION)
            .is_some_and(|version| version == "13"))
    .then(|| headers.get(SEC_WEBSOCKET_KEY).cloned())
    .flatten()
}

/// Answers a request for a page's socket: the application checks it, with [`Upgrades`] when it can be upgraded, and
/// once it takes it, Rocket upgrades the connection and its frames are passed on.
async fn upgrade<'r>(mut app: App, mut request: http::Request<Incoming>) -> Response<'r> {
    let key = handshake_key(&request);
    if key.is_some() {
        request.extensions_mut().insert(Upgrades);
    }
    let response = call(&mut app, request).await;
    let socket = (response.status() == StatusCode::SWITCHING_PROTOCOLS)
        .then(|| response.extensions().get::<Accepted>().and_then(Accepted::take))
        .flatten();
    let (Some(key), Some(socket)) = (key, socket) else {
        return respond(response);
    };
    // Rocket sets the status, `Connection` and `Upgrade` of the handshake's answer.
    let mut answer = Response::new();
    answer.set_raw_header("Sec-WebSocket-Accept", derive_accept_key(key.as_bytes()));
    // The application's headers that the handshake's own answer has none of, its security headers (#188), go on it.
    let mut headers = response.headers().clone();
    for own in [CONNECTION, UPGRADE] {
        headers.remove(own);
    }
    adjoin(&mut answer, &headers);
    let limit = socket.max_frame();
    let config = WebSocketConfig::default()
        .max_message_size(Some(limit))
        .max_frame_size(Some(limit));
    answer.add_upgrade("websocket", Passed { socket, config });
    answer
}

/// The frames of an upgraded connection, passed to and from a page's socket.
struct Passed {
    socket: Socket,
    config: WebSocketConfig,
}

#[rocket::async_trait]
impl IoHandler for Passed {
    async fn io(self: Box<Self>, io: IoStream) -> io::Result<()> {
        let Self { socket, config } = *self;
        let connection = WebSocketStream::from_raw_socket(io, Role::Server, Some(config)).await;
        pass(connection, socket).await;
        Ok(())
    }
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
