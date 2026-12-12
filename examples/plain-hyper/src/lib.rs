//! A Bails application served by Hyper itself, without an adapter (#678): what `bails-axum` does for Axum, written
//! against `hyper` and `hyper-util` alone. The setup it needs is in Bails' crate documentation, under "Serving it
//! without an adapter".

use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;

use bails::app::{Detach, PeerAddress};
use bails::push::Timer;
use bails::socket::{Accepted, Close, Outgoing, SOCKET_PATH, Socket, Upgrades};
use bails::{App, Body};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use http::header::{CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, UPGRADE};
use http::{HeaderValue, Method, Request, Response, StatusCode, Version};
use hyper::service::service_fn;
use hyper::upgrade::OnUpgrade;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto;
use hyper_util::server::graceful::GracefulShutdown;
use tokio::net::TcpListener;
use tokio::task::AbortHandle;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use tower_service::Service;
use tracing::{Instrument, Span};

/// How long the connections still open when the server stops have to end.
const DRAIN: Duration = Duration::from_secs(10);

/// Serves `app` on `listener` over HTTP/1.1 and HTTP/2 until `shutdown` is ready, then waits a while for the open
/// connections to end and stops the application.
pub async fn serve(listener: TcpListener, app: App, shutdown: impl Future<Output = ()>) {
    let served = Served::new(app.clone());
    let graceful = GracefulShutdown::new();
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        let (stream, peer) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                // Out of file descriptors, or a connection reset before it was taken: the next may do.
                Err(error) => {
                    tracing::warn!(%error, "a connection was not accepted");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
            () = &mut shutdown => break,
        };
        let served = served.clone();
        let service = service_fn(move |request| {
            let served = served.clone();
            async move { Ok::<_, Infallible>(served.answer(peer, request).await) }
        });
        let builder = auto::Builder::new(TokioExecutor::new());
        let connection = builder.serve_connection_with_upgrades(TokioIo::new(stream), service);
        let connection = graceful.watch(connection.into_owned());
        tokio::spawn(async move {
            let _ = connection.await;
        });
    }
    drop(listener);
    let _ = tokio::time::timeout(DRAIN, graceful.shutdown()).await;
    app.stop().await;
}

/// A Bails application with what Hyper alone does not give it: Tokio's timer, the sweep of its sessions, the peer of
/// each request, its events on tasks of their own and its pages' WebSockets.
#[derive(Clone, Debug)]
pub struct Served {
    app: App,
    timer: Timer,
}

impl Served {
    /// Gives `app` Tokio's timer, for the heartbeats of its pages' connections (#13), the idle timeout of request
    /// bodies (#178) and the sweep of its sessions (#181), which starts on a task of its own. Call it within Tokio.
    pub fn new(app: App) -> Self {
        let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
        app.set_timer(timer.clone());
        if let Some(sweeping) = app.sweeping() {
            tokio::spawn(sweeping);
        }
        Self { app, timer }
    }

    /// The application's answer to `request`, which came from `peer`.
    pub async fn answer<B>(&self, peer: SocketAddr, mut request: Request<B>) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        request.extensions_mut().insert(self.timer.clone());
        // The peer, which an application in development mode checks (#272).
        request.extensions_mut().insert(PeerAddress(peer));
        if is_socket(&self.app, &request) {
            return upgrade(self.app.clone(), request).await;
        }
        if !sends_event(&request) {
            return call(self.app.clone(), request).await;
        }
        // An event runs on a task of its own, in the request's span, which the connection cancels until the application
        // detached it: then it runs to its end, also when the browser stops waiting for it (#176).
        let detach = Detach::new();
        request.extensions_mut().insert(detach.clone());
        let task = tokio::spawn(call(self.app.clone(), request).instrument(Span::current()));
        let guard = Attached {
            task: task.abort_handle(),
            detach,
        };
        let answer = task.await;
        drop(guard);
        answer.unwrap_or_else(|_| {
            // The application catches its panics itself (#156): the task ended as the runtime shuts down.
            let mut response = Response::new(Body::empty());
            *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
            response
        })
    }
}

async fn call<B>(mut app: App, request: Request<B>) -> Response<Body>
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    match app.call(request).await {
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

/// Whether `request` is for the socket of a page of `app`, below its base path when it has one (#199).
fn is_socket<B>(app: &App, request: &Request<B>) -> bool {
    let path = request.uri().path();
    match app.base_path() {
        Some(base) => path.strip_prefix(base) == Some(SOCKET_PATH),
        None => path == SOCKET_PATH,
    }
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

/// Answers a request for a page's socket: the application checks it, with [`Upgrades`] when it can be upgraded, and
/// once it takes it, the handshake is completed and its frames passed on, on a task of their own.
async fn upgrade<B>(app: App, mut request: Request<B>) -> Response<Body>
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let key = handshake_key(&request);
    let upgraded: Option<OnUpgrade> = key.as_ref().map(|_| hyper::upgrade::on(&mut request));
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
    let mut answer = Response::new(Body::empty());
    *answer.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
    let headers = answer.headers_mut();
    headers.insert(CONNECTION, HeaderValue::from_static("upgrade"));
    headers.insert(UPGRADE, HeaderValue::from_static("websocket"));
    let accept = derive_accept_key(key.as_bytes());
    headers.insert(SEC_WEBSOCKET_ACCEPT, HeaderValue::from_str(&accept).expect("base64"));
    // The application's headers that the handshake's own answer has none of, its security headers (#188), go on it.
    for name in response.headers().keys() {
        if !headers.contains_key(name) {
            for value in response.headers().get_all(name) {
                headers.append(name.clone(), value.clone());
            }
        }
    }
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
