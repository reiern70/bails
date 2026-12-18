//! Mounts a Bails application in [actix-web](https://actix.rs) (#679).
//!
//! A [`bails::App`] answers every request it gets with a page, the answer to an event, one of its resources such as
//! the JavaScript client, or an error page. [`service`] makes it an actix-web service: the application's
//! `default_service`, so its own routes come first and the Bails application answers the rest:
//!
//! ```no_run
//! use actix_web::{HttpServer, web};
//! use bails::App;
//!
//! # async fn serve(app: App) -> std::io::Result<()> {
//! HttpServer::new(move || {
//!     actix_web::App::new()
//!         .route("/health", web::get().to(|| async { "ok" }))
//!         .default_service(bails_actix::service(app.clone()))
//! })
//! .on_connect(bails_actix::on_connect)
//! .bind("127.0.0.1:3000")?
//! .run()
//! .await
//! # }
//! ```
//!
//! An application under a [base path](bails::AppBuilder::base_path) (#199) is mounted beside the rest of the site
//! with [`at_base_path`], which answers the base path and below it. The application sees each request's whole path,
//! as actix-web's scopes leave it.
//!
//! What this crate does as `bails-axum` does: each request that may send an event runs on a task of its own, with a
//! [`Detach`] (#176); Tokio's timer beats the pages' connections (#13) and bounds the waits for request bodies (#178);
//! the sweep of the sessions starts at the first request (#181); the peer goes to the application as a
//! [`PeerAddress`] (#272); a request over a TLS listener is marked [`Tls`]; a page's socket is upgraded with
//! `actix-ws` once the application took it (#14). Stop the application with [`App::stop`] once the server stopped.
//!
//! actix-web does not cancel a request whose connection dropped: with [`on_connect`] on the server, an event past
//! [`detached_events`](bails::AppBuilder::detached_events) is cancelled with its TCP connection, as in `bails-axum`
//! (#747), also over a TLS listener with the feature of its acceptor (#827); without it, it runs to its end.
//!
//! Nor does actix-web's `HttpServer` wait for the application to answer `Expect: 100-continue`: it sends
//! `100 Continue` before the application sees the request, so a client that waits for it sends the body of a request
//! the application then refuses unread, such as one without its token or whose `Content-Length` is past the
//! resource's limit. A server built with actix-http's [`HttpService`](actix_http::HttpService) sends it only once
//! the body is read, as Hyper does, with the pair of services [`continue_on_read`] makes of the site (#746):
//!
//! ```no_run
//! use actix_http::HttpService;
//! use actix_service::map_config;
//! use actix_web::dev::{AppConfig, Extensions, Server};
//! use bails::App;
//! use tokio::net::TcpStream;
//!
//! # async fn serve(app: App) -> std::io::Result<()> {
//! Server::build()
//!     .bind("bails", "127.0.0.1:3000", move || {
//!         let site = actix_web::App::new().default_service(bails_actix::service(app.clone()));
//!         let (expect, service) = bails_actix::continue_on_read(map_config(site, |_| AppConfig::default()));
//!         HttpService::build()
//!             .on_connect_ext(|io: &TcpStream, data: &mut Extensions| bails_actix::on_connect(io, data))
//!             .expect(expect)
//!             .finish(service)
//!             .tcp()
//!     })?
//!     .run()
//!     .await
//! # }
//! ```

use std::any::Any;
use std::convert::Infallible;
use std::io;
use std::marker::PhantomData;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use actix_web::body::{BodySize, BoxBody, MessageBody};
use actix_web::dev::{Extensions, Service, ServiceFactory};
use actix_web::http::header::{HeaderName as ActixName, HeaderValue as ActixValue};
use actix_web::http::{StatusCode as ActixStatus, Version as ActixVersion};
use actix_web::{HttpMessage, HttpRequest, HttpResponse, Resource, Route, web};
use actix_ws::{AggregatedMessage, CloseCode, CloseReason, ProtocolError, Session};
use bails::app::{Detach, PeerAddress};
use bails::https::Tls;
use bails::push::Timer;
use bails::socket::{Accepted, Close, Outgoing, SOCKET_PATH, Socket, Upgrades};
use bails::{App, Body};
use bytes::Bytes;
use futures_util::future::{Either, select};
use futures_util::{Stream, StreamExt};
use http::{Request, Response, StatusCode};
use http_body::{Body as _, Frame, SizeHint};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tracing::{Instrument, Span};

/// `app` as an actix-web service, for `default_service`: it answers every request the application has no route
/// for with its pages, their events, its resources and its error pages.
pub fn service(app: App) -> Route {
    let bailed = Bailed::new(app);
    web::to(move |request: HttpRequest, payload: web::Payload| bailed.clone().answer(request, payload))
}

/// `app` at its [base path](bails::AppBuilder::base_path) and below it (#199): `/shop`, `/shop/` and `/shop/…`.
///
/// # Panics
///
/// When `app` has no base path, or its requests
/// [come without it](bails::AppBuilder::base_path_stripped): [`service`] serves it.
pub fn at_base_path(app: App) -> Resource {
    let Some(base) = app.base_path().map(str::to_owned) else {
        panic!("the application has no base path: serve it with `service`");
    };
    assert!(
        !app.base_path_stripped(),
        "the application's requests come without its base path: serve it with `service`"
    );
    web::resource([base.clone(), format!("{base}/{{rest:.*}}")]).default_service(service(app))
}

/// An application with Tokio's timer.
#[derive(Clone)]
struct Bailed {
    app: App,
    timer: Timer,
}

impl Bailed {
    fn new(app: App) -> Self {
        let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
        app.set_timer(timer.clone());
        Self { app, timer }
    }

    async fn answer(mut self, request: HttpRequest, payload: web::Payload) -> HttpResponse {
        // The sweep of the application's sessions, for its session listeners (#181), starts with its first request.
        if let Some(sweeping) = self.app.sweeping() {
            tokio::spawn(sweeping);
        }
        let socket = is_socket(&self.app, request.path());
        let (body, payload) = if socket {
            (Incoming::Empty, Some(payload))
        } else {
            (Incoming::stream(&request, payload.into_inner()), None)
        };
        let Some(mut converted) = convert(&request, body) else {
            return HttpResponse::BadRequest().finish();
        };
        let extensions = converted.extensions_mut();
        extensions.insert(self.timer.clone());
        if let Some(peer) = request.peer_addr() {
            extensions.insert(PeerAddress(peer));
        }
        if request.app_config().secure() {
            extensions.insert(Tls);
        }
        if let Some(payload) = payload {
            return upgrade(self.app, &request, converted, payload).await;
        }
        if !sends_event(&converted) {
            return respond(call(&mut self.app, converted).await);
        }
        // An event runs on a task of its own, in the request's span, which a dropped connection cancels until the
        // application detached it: then it runs to its end, and the next request finds the version it makes (#176).
        let detach = Detach::new();
        converted.extensions_mut().insert(detach.clone());
        let task = tokio::spawn(tower_call(self.app, converted).instrument(Span::current()));
        let guard = Attached {
            task: task.abort_handle(),
            detach,
        };
        let answer = match request.conn_data::<Watched>() {
            Some(watched) => match select(task, pin!(watched.closed())).await {
                Either::Left((answer, _)) => answer,
                Either::Right(((), _)) => {
                    drop(guard);
                    return HttpResponse::ServiceUnavailable().finish();
                }
            },
            None => task.await,
        };
        drop(guard);
        match answer {
            Ok(response) => respond(response),
            // The application catches its panics itself (#156): the task ended as the runtime shuts down.
            Err(_) => HttpResponse::ServiceUnavailable().finish(),
        }
    }
}

async fn tower_call(mut app: App, request: Request<Incoming>) -> Response<Body> {
    call(&mut app, request).await
}

async fn call<B>(app: &mut App, request: Request<B>) -> Response<Body>
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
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

/// Watches each TCP connection for its client closing it, for [`HttpServer::on_connect`](actix_web::HttpServer::on_connect):
/// an event the application did not detach is then cancelled, as actix-web does not cancel it (#747). A connection
/// over a TLS listener is watched with the feature of its acceptor, `rustls-0_23` or `openssl` (#827).
pub fn on_connect(connection: &dyn Any, data: &mut Extensions) {
    if let Some(stream) = tcp_stream(connection)
        && let Ok(copy) = duplicate(stream)
    {
        data.insert(Watched(copy));
    }
}

/// The TCP stream under `connection`, plain or behind a TLS acceptor of the features turned on.
fn tcp_stream(connection: &dyn Any) -> Option<&tokio::net::TcpStream> {
    if let Some(stream) = connection.downcast_ref::<tokio::net::TcpStream>() {
        return Some(stream);
    }
    #[cfg(feature = "rustls-0_23")]
    if let Some(stream) = connection.downcast_ref::<actix_tls::accept::rustls_0_23::TlsStream<tokio::net::TcpStream>>()
    {
        return Some(stream.get_ref().0);
    }
    #[cfg(feature = "openssl")]
    if let Some(stream) = connection.downcast_ref::<actix_tls::accept::openssl::TlsStream<tokio::net::TcpStream>>() {
        return Some(stream.get_ref());
    }
    None
}

/// A copy of a connection's socket, which only peeks at it.
struct Watched(std::net::TcpStream);

impl Watched {
    /// Ends once the client closed or reset the connection.
    async fn closed(&self) {
        let Some(stream) = self
            .0
            .try_clone()
            .and_then(|copy| {
                copy.set_nonblocking(true)?;
                tokio::net::TcpStream::from_std(copy)
            })
            .ok()
        else {
            return std::future::pending().await;
        };
        let mut byte = [0; 1];
        loop {
            match stream.peek(&mut byte).await {
                Ok(0) | Err(_) => return,
                // A next request waits for actix-web to read it.
                Ok(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    }
}

#[cfg(unix)]
fn duplicate(stream: &tokio::net::TcpStream) -> io::Result<std::net::TcpStream> {
    use std::os::fd::AsFd;
    Ok(stream.as_fd().try_clone_to_owned()?.into())
}

#[cfg(windows)]
fn duplicate(stream: &tokio::net::TcpStream) -> io::Result<std::net::TcpStream> {
    use std::os::windows::io::AsSocket;
    Ok(stream.as_socket().try_clone_to_owned()?.into())
}

#[cfg(not(any(unix, windows)))]
fn duplicate(_stream: &tokio::net::TcpStream) -> io::Result<std::net::TcpStream> {
    Err(io::ErrorKind::Unsupported.into())
}

/// `service` as the two services of a server built with actix-http's [`HttpService`](actix_http::HttpService), which
/// send `100 Continue` to a client that waits for it (`Expect: 100-continue`) only once `service` reads the request's
/// body, as Hyper does (#746): a request the application refuses unread, such as one without its token or whose
/// `Content-Length` is past the resource's limit, is answered without its body ever being sent. The site's own routes
/// are answered the same way.
///
/// The first is the server's [expect service](actix_http::HttpServiceBuilder::expect): it starts each request that
/// waits for `100 Continue`, and answers it when `service` answers before it reads the body. The second is the
/// server's service: it answers the other requests, and finishes those the first let through. `service` is actix-web's
/// application with actix-http's configuration, as `actix_service::map_config` makes it, and `B` the body of its
/// answers; the crate's documentation shows the whole server.
pub fn continue_on_read<S, B>(service: S) -> (Expect<S, B>, Continued<S>)
where
    S: ServiceFactory<actix_http::Request, Config = ()>,
{
    let shared = Rc::new(Shared {
        factory: service,
        made: tokio::sync::OnceCell::new(),
    });
    (
        Expect {
            shared: shared.clone(),
            body: PhantomData,
        },
        Continued { shared },
    )
}

/// The factory the expect service and the service share, and the service it made for both.
struct Shared<S: ServiceFactory<actix_http::Request>> {
    factory: S,
    made: tokio::sync::OnceCell<Rc<S::Service>>,
}

impl<S> Shared<S>
where
    S: ServiceFactory<actix_http::Request, Config = ()>,
{
    async fn service(&self) -> Result<Rc<S::Service>, S::InitError> {
        self.made
            .get_or_try_init(|| async { self.factory.new_service(()).await.map(Rc::new) })
            .await
            .cloned()
    }
}

/// The expect service of [`continue_on_read`]: it starts each request that waits for `100 Continue`, which it lets
/// through once the request's body is read, or answers when it is answered first.
pub struct Expect<S: ServiceFactory<actix_http::Request>, B> {
    shared: Rc<Shared<S>>,
    body: PhantomData<fn() -> B>,
}

impl<S, B> ServiceFactory<actix_http::Request> for Expect<S, B>
where
    S: ServiceFactory<actix_http::Request, Config = ()> + 'static,
    S::Service: 'static,
    <S::Service as Service<actix_http::Request>>::Future: 'static,
    S::Response: Into<actix_http::Response<B>> + 'static,
    S::Error: Into<actix_http::Response<BoxBody>> + 'static,
    B: MessageBody + 'static,
{
    type Response = actix_http::Request;
    type Error = actix_http::Response<BoxBody>;
    type Config = ();
    type Service = Expecting<S::Service, B>;
    type InitError = S::InitError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Service, S::InitError>>>>;

    fn new_service(&self, (): ()) -> Self::Future {
        let shared = self.shared.clone();
        Box::pin(async move {
            Ok(Expecting {
                service: shared.service().await?,
                body: PhantomData,
            })
        })
    }
}

/// The service [`Expect`] makes.
pub struct Expecting<T, B> {
    service: Rc<T>,
    body: PhantomData<fn() -> B>,
}

impl<T, B> Service<actix_http::Request> for Expecting<T, B>
where
    T: Service<actix_http::Request> + 'static,
    T::Future: 'static,
    T::Response: Into<actix_http::Response<B>> + 'static,
    T::Error: Into<actix_http::Response<BoxBody>> + 'static,
    B: MessageBody + 'static,
{
    type Response = actix_http::Request;
    type Error = actix_http::Response<BoxBody>;
    type Future = Pin<Box<dyn Future<Output = Result<actix_http::Request, actix_http::Response<BoxBody>>>>>;

    fn poll_ready(&self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.service.poll_ready(cx).map_err(Into::into)
    }

    fn call(&self, mut request: actix_http::Request) -> Self::Future {
        let payload = request.take_payload();
        if matches!(payload, actix_http::Payload::None) {
            *request.payload() = payload;
            return Box::pin(std::future::ready(Ok(request)));
        }
        let (asked, waits) = tokio::sync::oneshot::channel();
        *request.payload() = actix_http::Payload::Stream {
            payload: Box::pin(Asked {
                payload,
                asked: Some(asked),
            }),
        };
        let answer: Answering<T> = Box::pin(self.service.call(request));
        Box::pin(async move {
            let answer = match select(answer, waits).await {
                Either::Left((answer, _)) => answer,
                // The body is read: the dispatcher sends `100 Continue`, and the service takes the request over.
                Either::Right((Ok(()), answer)) => {
                    let request = actix_http::Request::new();
                    request.extensions_mut().insert(Started::<T>(answer));
                    return Ok(request);
                }
                // The body was dropped unread.
                Either::Right((Err(_), answer)) => answer.await,
            };
            Err(match answer {
                Ok(response) => response.into().map_into_boxed_body(),
                Err(error) => error.into(),
            })
        })
    }
}

/// The answer a service gives a request.
type Answering<T> = Pin<
    Box<
        dyn Future<
            Output = Result<<T as Service<actix_http::Request>>::Response, <T as Service<actix_http::Request>>::Error>,
        >,
    >,
>;

/// The answer to a request [`Expecting`] let through, which [`Continuing`] awaits.
struct Started<T: Service<actix_http::Request>>(Answering<T>);

/// A request's body, which says when it is first read.
struct Asked {
    payload: actix_http::Payload,
    asked: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Stream for Asked {
    type Item = Result<Bytes, actix_http::error::PayloadError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if let Some(asked) = self.asked.take() {
            let _ = asked.send(());
        }
        Pin::new(&mut self.payload).poll_next(cx)
    }
}

/// The service of [`continue_on_read`]: it answers each request, and finishes those [`Expect`] let through.
pub struct Continued<S: ServiceFactory<actix_http::Request>> {
    shared: Rc<Shared<S>>,
}

impl<S> ServiceFactory<actix_http::Request> for Continued<S>
where
    S: ServiceFactory<actix_http::Request, Config = ()> + 'static,
    S::Service: 'static,
    <S::Service as Service<actix_http::Request>>::Future: 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Config = ();
    type Service = Continuing<S::Service>;
    type InitError = S::InitError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Service, S::InitError>>>>;

    fn new_service(&self, (): ()) -> Self::Future {
        let shared = self.shared.clone();
        Box::pin(async move {
            Ok(Continuing {
                service: shared.service().await?,
            })
        })
    }
}

/// The service [`Continued`] makes.
pub struct Continuing<T> {
    service: Rc<T>,
}

impl<T> Service<actix_http::Request> for Continuing<T>
where
    T: Service<actix_http::Request> + 'static,
    T::Future: 'static,
{
    type Response = T::Response;
    type Error = T::Error;
    type Future = Either<T::Future, Answering<T>>;

    fn poll_ready(&self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.service.poll_ready(cx)
    }

    fn call(&self, request: actix_http::Request) -> Self::Future {
        let started = request.extensions_mut().remove::<Started<T>>();
        match started {
            Some(Started(answer)) => Either::Right(answer),
            None => Either::Left(self.service.call(request)),
        }
    }
}

/// `request` with `body`, as the application takes it; `None` when a part of it does not convert.
fn convert(request: &HttpRequest, body: Incoming) -> Option<Request<Incoming>> {
    let version = match request.version() {
        ActixVersion::HTTP_09 => http::Version::HTTP_09,
        ActixVersion::HTTP_10 => http::Version::HTTP_10,
        ActixVersion::HTTP_2 => http::Version::HTTP_2,
        ActixVersion::HTTP_3 => http::Version::HTTP_3,
        _ => http::Version::HTTP_11,
    };
    let mut converted = Request::builder()
        .method(http::Method::from_bytes(request.method().as_str().as_bytes()).ok()?)
        .uri(request.uri().to_string())
        .version(version)
        .body(body)
        .ok()?;
    let headers = converted.headers_mut();
    for (name, value) in request.headers() {
        headers.append(
            http::HeaderName::from_bytes(name.as_str().as_bytes()).ok()?,
            http::HeaderValue::from_bytes(value.as_bytes()).ok()?,
        );
    }
    Some(converted)
}

/// The application's answer as actix-web's.
fn respond(response: Response<Body>) -> HttpResponse {
    let (parts, body) = response.into_parts();
    let status = ActixStatus::from_u16(parts.status.as_u16()).unwrap_or(ActixStatus::INTERNAL_SERVER_ERROR);
    let mut answer = HttpResponse::with_body(status, Sent(body)).map_into_boxed_body();
    append(&mut answer, &parts.headers, false);
    answer
}

/// Appends `headers` to `answer`'s, only those it has none of when `missing`.
fn append(answer: &mut HttpResponse, headers: &http::HeaderMap, missing: bool) {
    for (name, value) in headers {
        let (Ok(name), Ok(value)) = (
            ActixName::from_bytes(name.as_str().as_bytes()),
            ActixValue::from_bytes(value.as_bytes()),
        ) else {
            continue;
        };
        if missing && answer.headers().contains_key(&name) {
            continue;
        }
        answer.headers_mut().append(name, value);
    }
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

/// A request's body as the application reads it: actix-web's payload, which lives on the worker's thread, read there
/// a piece at a time, each once the application asked for it.
enum Incoming {
    Empty,
    Streamed {
        demand: mpsc::Sender<()>,
        pieces: mpsc::Receiver<io::Result<Bytes>>,
        asked: bool,
        length: Option<u64>,
    },
}

impl Incoming {
    fn stream(request: &HttpRequest, mut payload: actix_web::dev::Payload) -> Self {
        let length = request
            .headers()
            .get(actix_web::http::header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok()?.parse().ok());
        if length == Some(0) {
            return Self::Empty;
        }
        let (demand, mut asked) = mpsc::channel(1);
        let (sent, pieces) = mpsc::channel(1);
        actix_web::rt::spawn(async move {
            while asked.recv().await.is_some() {
                let Some(piece) = payload.next().await else {
                    return;
                };
                if sent.send(piece.map_err(io::Error::other)).await.is_err() {
                    return;
                }
            }
        });
        Self::Streamed {
            demand,
            pieces,
            asked: false,
            length,
        }
    }
}

impl http_body::Body for Incoming {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let Self::Streamed {
            demand, pieces, asked, ..
        } = self.get_mut()
        else {
            return Poll::Ready(None);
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
            Self::Streamed { .. } => SizeHint::default(),
        }
    }
}

/// The application's body as actix-web sends it.
struct Sent(Body);

impl MessageBody for Sent {
    type Error = Infallible;

    fn size(&self) -> BodySize {
        match self.0.size_hint().exact() {
            Some(length) => BodySize::Sized(length),
            None => BodySize::Stream,
        }
    }

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Bytes, Infallible>>> {
        loop {
            match ready!(Pin::new(&mut self.0).poll_frame(cx)) {
                Some(Ok(frame)) => match frame.into_data() {
                    Ok(data) if !data.is_empty() => return Poll::Ready(Some(Ok(data))),
                    _ => {}
                },
                Some(Err(never)) => match never {},
                None => return Poll::Ready(None),
            }
        }
    }
}

/// Answers a request for a page's socket: the application checks it, with [`Upgrades`] when actix-web can upgrade
/// it, and once it takes it, the handshake is completed and its frames passed on.
async fn upgrade(
    mut app: App,
    request: &HttpRequest,
    mut converted: Request<Incoming>,
    payload: web::Payload,
) -> HttpResponse {
    let upgrades = actix_http::ws::verify_handshake(request.head()).is_ok();
    if upgrades {
        converted.extensions_mut().insert(Upgrades);
    }
    let response = call(&mut app, converted).await;
    let socket = (response.status() == StatusCode::SWITCHING_PROTOCOLS)
        .then(|| response.extensions().get::<Accepted>().and_then(Accepted::take))
        .flatten();
    let (true, Some(socket)) = (upgrades, socket) else {
        return respond(response);
    };
    let Ok((mut handshake, session, messages)) = actix_ws::handle(request, payload) else {
        return HttpResponse::BadRequest().finish();
    };
    // The application's headers that the handshake's own answer has none of, its security headers (#188), go on it.
    append(&mut handshake, response.headers(), true);
    let limit = socket.max_frame();
    let messages = messages
        .max_frame_size(limit)
        .aggregate_continuations()
        .max_continuation_size(limit);
    actix_web::rt::spawn(pass(session, messages, socket));
    handshake
}

/// Passes the frames between the connection and `socket` until either closes.
async fn pass(mut session: Session, mut messages: actix_ws::AggregatedMessageStream, mut socket: Socket) {
    let close = |close: Close| {
        Some(CloseReason {
            code: CloseCode::from(close.code),
            description: Some(close.reason.to_owned()),
        })
    };
    loop {
        tokio::select! {
            received = messages.recv() => match received {
                Some(Ok(AggregatedMessage::Text(text))) => {
                    if let Err(refused) = socket.receive(&text) {
                        let _ = session.close(close(refused)).await;
                        return;
                    }
                }
                Some(Ok(AggregatedMessage::Binary(_))) => {
                    let _ = session.close(close(Close::UNSUPPORTED)).await;
                    return;
                }
                Some(Ok(AggregatedMessage::Ping(bytes))) => {
                    if session.pong(&bytes).await.is_err() {
                        return;
                    }
                }
                Some(Ok(AggregatedMessage::Pong(_))) => {}
                Some(Err(ProtocolError::Overflow)) => {
                    let _ = session.close(close(Close::TOO_BIG)).await;
                    return;
                }
                Some(Ok(AggregatedMessage::Close(_))) => {
                    let _ = session.close(None).await;
                    return;
                }
                Some(Err(_)) | None => return,
            },
            outgoing = socket.next() => {
                let sent = match outgoing {
                    Some(Outgoing::Text(text)) => session.text(text).await,
                    Some(Outgoing::Ping) => session.ping(b"").await,
                    None => {
                        let _ = session.close(Some(CloseCode::Normal.into())).await;
                        return;
                    }
                };
                if sent.is_err() {
                    return;
                }
            }
        }
    }
}
