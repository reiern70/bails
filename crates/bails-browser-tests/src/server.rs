//! A server on a free port of `127.0.0.1` that logs every request with its answer, and holds the Ajax requests while
//! a test asks it to. A request whose body the browser broke off is logged and refused with 400, as the application
//! refuses it, without reaching it. It serves plain HTTP, or HTTPS with a certificate of its own, as a proxy that ends
//! TLS in front of the application would (#202).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use bails::ajax::AJAX_HEADER;
use bails::push::PUSH_PATH;
use bails::socket::SOCKET_PATH;
use bytes::Bytes;
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use tower_service::Service;

use crate::eventually;

/// A request the server got, and its answer once it has one.
#[derive(Clone, Debug)]
pub struct Exchange {
    /// The request's method.
    pub method: Method,
    /// The request's path, with its query.
    pub uri: String,
    /// The request's headers.
    pub headers: HeaderMap,
    /// The fields of the request's form body, in order.
    pub fields: Vec<(String, String)>,
    /// The request's body, as it came.
    pub body: Bytes,
    /// The status of the answer, once it is answered.
    pub status: Option<StatusCode>,
    /// The answer's headers, once it is answered.
    pub answered_headers: HeaderMap,
    /// The answer's body, when it is JSON.
    pub answer: Option<serde_json::Value>,
}

impl Exchange {
    /// Whether the JavaScript client sent it, with the header `Bails-Ajax`.
    pub fn is_ajax(&self) -> bool {
        self.headers.contains_key(AJAX_HEADER)
    }

    /// Whether the request is for `path`, one of Bails' own, at the site's root or below a base path (#199):
    /// `/_bails/push?…` and `/shop/_bails/push?…` are for `/_bails/push`.
    pub fn is_for(&self, path: &str) -> bool {
        self.uri.split('?').next().is_some_and(|own| own.ends_with(path))
    }

    /// The value of the body's field `name`; the first, when there are several.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    /// The event the request sends to a Bails page, the query's `e`, such as `increment.click`.
    pub fn event(&self) -> Option<String> {
        let (_, query) = self.uri.split_once('?')?;
        form_urlencoded::parse(query.as_bytes())
            .find(|(name, _)| name == "e")
            .map(|(_, value)| value.into_owned())
    }

    /// The answer's field `name`, as text, such as an Ajax answer's `state`.
    pub fn answered(&self, name: &str) -> Option<&str> {
        self.answer.as_ref()?.get(name)?.as_str()
    }
}

struct Shared {
    log: Mutex<Vec<Exchange>>,
    holding: AtomicBool,
    gate: Semaphore,
}

impl Shared {
    fn new() -> Self {
        Self {
            log: Mutex::default(),
            holding: AtomicBool::new(false),
            gate: Semaphore::new(0),
        }
    }

    fn log(&self) -> MutexGuard<'_, Vec<Exchange>> {
        self.log.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Serves an Axum router while it lives, logging the requests and holding the Ajax ones when asked.
pub struct Server {
    address: SocketAddr,
    scheme: &'static str,
    shared: Arc<Shared>,
    task: JoinHandle<()>,
}

impl Server {
    /// Serves `router` on a free port.
    ///
    /// # Panics
    ///
    /// When no port is free.
    pub async fn start(router: Router) -> Self {
        let shared = Arc::new(Shared::new());
        let router = logged(router, &shared);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = listener.local_addr().expect("the listener's address");
        let task = tokio::spawn(async move {
            axum::serve(listener, router).await.expect("the server serves");
        });
        Self {
            address,
            scheme: "http",
            shared,
            task,
        }
    }

    /// Serves `router` over HTTPS on a free port, with a certificate for `127.0.0.1` made now, which the tests'
    /// browsers take, as they take any (#202). It ends TLS as a proxy in front of the application would, and says so
    /// with `X-Forwarded-Proto: https`; HTTP/1.1 only.
    ///
    /// # Panics
    ///
    /// When no port is free, or the certificate cannot be made.
    pub async fn start_https(router: Router) -> Self {
        let shared = Arc::new(Shared::new());
        let router = logged(router, &shared);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = listener.local_addr().expect("the listener's address");
        let acceptor = TlsAcceptor::from(Arc::new(tls_config()));
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let (acceptor, router) = (acceptor.clone(), router.clone());
                tokio::spawn(async move {
                    let Ok(stream) = acceptor.accept(stream).await else {
                        return;
                    };
                    let service = hyper::service::service_fn(move |request: hyper::Request<Incoming>| {
                        let mut request = request.map(axum::body::Body::new);
                        request
                            .headers_mut()
                            .insert("x-forwarded-proto", HeaderValue::from_static("https"));
                        router.clone().call(request)
                    });
                    // A connection the browser closes ends here; the test sees what it missed in the log.
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .with_upgrades()
                        .await;
                });
            }
        });
        Self {
            address,
            scheme: "https",
            shared,
            task,
        }
    }

    /// The URL of `path` on this server, such as `http://127.0.0.1:41234/counter`.
    pub fn url(&self, path: &str) -> String {
        format!("{}://{}{path}", self.scheme, self.address)
    }

    /// Holds the Ajax requests that come from now on, until [`release`](Self::release) lets them go one by one, or
    /// [`open`](Self::open) all of them.
    pub fn hold(&self) {
        self.shared.gate.forget_permits(usize::MAX);
        self.shared.holding.store(true, Ordering::SeqCst);
    }

    /// Lets the next `count` Ajax requests go: those that wait, then those to come.
    pub fn release(&self, count: usize) {
        self.shared.gate.add_permits(count);
    }

    /// Holds the Ajax requests no more, and lets those that wait go.
    pub fn open(&self) {
        self.shared.holding.store(false, Ordering::SeqCst);
        self.shared.gate.add_permits(Semaphore::MAX_PERMITS / 2);
    }

    /// Every request so far, in the order they came.
    pub fn exchanges(&self) -> Vec<Exchange> {
        self.shared.log().clone()
    }

    /// The Ajax requests so far, in the order they came.
    pub fn ajax(&self) -> Vec<Exchange> {
        self.exchanges().into_iter().filter(Exchange::is_ajax).collect()
    }

    /// Waits until `count` Ajax requests came, answered or not, and gives them all.
    ///
    /// # Panics
    ///
    /// When fewer come within [`PATIENCE`](crate::PATIENCE).
    pub async fn wait_for_ajax(&self, count: usize) -> Vec<Exchange> {
        self.wait(&format!("{count} Ajax requests"), |ajax| ajax.len() >= count)
            .await
    }

    /// Waits until `count` Ajax requests were answered, and gives them all.
    ///
    /// # Panics
    ///
    /// When fewer are within [`PATIENCE`](crate::PATIENCE).
    pub async fn wait_for_answers(&self, count: usize) -> Vec<Exchange> {
        self.wait(&format!("{count} Ajax answers"), |ajax| {
            ajax.iter().filter(|exchange| exchange.status.is_some()).count() >= count
        })
        .await
    }

    /// The requests for the pages' connections for what the server pushes (#13), in the order they came, below an
    /// application's base path too (#199).
    pub fn connections(&self) -> Vec<Exchange> {
        self.exchanges()
            .into_iter()
            .filter(|exchange| exchange.is_for(PUSH_PATH))
            .collect()
    }

    /// Waits until the server opened `count` connections for what it pushes (#13), and gives every request for one.
    ///
    /// # Panics
    ///
    /// When it opens fewer within [`PATIENCE`](crate::PATIENCE).
    pub async fn wait_for_connections(&self, count: usize) -> Vec<Exchange> {
        eventually(
            &format!("{count} connections"),
            || async {
                let connections = self.connections();
                let open = connections
                    .iter()
                    .filter(|exchange| exchange.status == Some(StatusCode::OK))
                    .count();
                (open >= count).then_some(connections)
            },
            || format!("the connections were {:#?}", self.connections()),
        )
        .await
    }

    /// The requests for the pages' WebSockets (#14), in the order they came, below an application's base path too
    /// (#199).
    pub fn sockets(&self) -> Vec<Exchange> {
        self.exchanges()
            .into_iter()
            .filter(|exchange| exchange.is_for(SOCKET_PATH))
            .collect()
    }

    /// Waits until the server upgraded `count` requests to WebSockets (#14), and gives every request for one.
    ///
    /// # Panics
    ///
    /// When it upgrades fewer within [`PATIENCE`](crate::PATIENCE).
    pub async fn wait_for_sockets(&self, count: usize) -> Vec<Exchange> {
        eventually(
            &format!("{count} sockets"),
            || async {
                let sockets = self.sockets();
                let open = sockets
                    .iter()
                    .filter(|exchange| exchange.status == Some(StatusCode::SWITCHING_PROTOCOLS))
                    .count();
                (open >= count).then_some(sockets)
            },
            || format!("the sockets were {:#?}", self.sockets()),
        )
        .await
    }

    async fn wait(&self, what: &str, done: impl Fn(&[Exchange]) -> bool) -> Vec<Exchange> {
        eventually(
            what,
            || async {
                let ajax = self.ajax();
                done(&ajax).then_some(ajax)
            },
            || format!("the Ajax requests were {:#?}", self.ajax()),
        )
        .await
    }
}

/// `router`, logging its requests into `shared` and holding them when asked.
fn logged(router: Router, shared: &Arc<Shared>) -> Router {
    let shared = Arc::clone(shared);
    router.layer(from_fn(move |request: Request, next: Next| {
        log_and_hold(Arc::clone(&shared), request, next)
    }))
}

/// TLS with a certificate for `127.0.0.1` of its own, made now, and HTTP/1.1.
fn tls_config() -> ServerConfig {
    let certified = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).expect("a certificate");
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der()));
    // Ring's provider, without the post-quantum exchanges rustls now wants by default: the tests' TLS guards nothing.
    #[allow(deprecated)]
    let provider = tokio_rustls::rustls::crypto::ring::default_provider();
    let mut config = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("the provider's protocols")
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key)
        .expect("the certificate and its key");
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The most bytes of a request's body the application gets at once.
const PIECE: usize = 16 * 1024;

/// `body` in pieces, as a connection gives it.
fn pieces(mut body: Bytes) -> Body {
    if body.len() <= PIECE {
        return Body::from(body);
    }
    Body::from_stream(futures_util::stream::iter(std::iter::from_fn(move || {
        let piece = body.split_to(body.len().min(PIECE));
        (!piece.is_empty()).then_some(Ok::<_, std::convert::Infallible>(piece))
    })))
}

async fn log_and_hold(shared: Arc<Shared>, request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let read = to_bytes(body, usize::MAX).await;
    let exchange = Exchange {
        method: parts.method.clone(),
        uri: parts.uri.to_string(),
        headers: parts.headers.clone(),
        fields: read
            .as_deref()
            .map(|body| form_urlencoded::parse(body).into_owned().collect())
            .unwrap_or_default(),
        body: read.as_ref().map(Bytes::clone).unwrap_or_default(),
        status: read.is_err().then_some(StatusCode::BAD_REQUEST),
        answered_headers: HeaderMap::new(),
        answer: None,
    };
    let ajax = exchange.is_ajax();
    let index = {
        let mut log = shared.log();
        log.push(exchange);
        log.len() - 1
    };
    // A body the browser broke off, as a pause does to an upload's piece, is refused as the application refuses it,
    // not handed on whole and empty.
    let Ok(body) = read else {
        let mut refused = Response::new(Body::empty());
        *refused.status_mut() = StatusCode::BAD_REQUEST;
        return refused;
    };
    if ajax && shared.holding.load(Ordering::SeqCst) {
        shared.gate.acquire().await.expect("the gate is never closed").forget();
    }

    let response = next.run(Request::from_parts(parts, pieces(body))).await;

    let (parts, body) = response.into_parts();
    let events = parts
        .headers
        .get(CONTENT_TYPE)
        .is_some_and(|kind| kind.as_bytes().starts_with(b"text/event-stream"));
    if events {
        // A page's connection (#13) stays open: its events go on as they come.
        let mut log = shared.log();
        log[index].status = Some(parts.status);
        log[index].answered_headers = parts.headers.clone();
        return Response::from_parts(parts, body);
    }
    let read = to_bytes(body, usize::MAX).await;
    let body = read.as_ref().map(Bytes::clone).unwrap_or_default();
    let json = parts
        .headers
        .get(CONTENT_TYPE)
        .is_some_and(|kind| kind.as_bytes().starts_with(b"application/json"));
    {
        let mut log = shared.log();
        log[index].status = Some(parts.status);
        log[index].answered_headers = parts.headers.clone();
        log[index].answer = json.then(|| serde_json::from_slice(&body).ok()).flatten();
    }
    let body = match read {
        Ok(body) => Body::from(body),
        // An answer that breaks off does so for the browser too.
        Err(error) => Body::from_stream(futures_util::stream::once(async { Err::<Bytes, _>(error) })),
    };
    Response::from_parts(parts, body)
}
