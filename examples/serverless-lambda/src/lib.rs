//! A Bails application served by AWS Lambda through `lambda_http` (#683), behind API Gateway or a function URL: no
//! process lives past its requests, so what lasts between them travels with the browser, sealed in its cookies and its
//! pages. Answered whole, a page keeps to its events; with Lambda's response streaming (#753), a page's server-sent
//! events stay open until just before the invocation's deadline, and the browser opens them again.

use std::convert::Infallible;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime};

use bails::app::PeerAddress;
use bails::push::{PUSH_PATH, Timer};
use bails::socket::SOCKET_PATH;
use bails::state::{SealedStore, SealingKey};
use bails::{App, AppBuilder, SealedSessionStore};
use bytes::Bytes;
use http::{Response, StatusCode};
use http_body::Frame;
use http_body_util::BodyExt;
use lambda_http::request::RequestContext;
use lambda_http::{Body, Request, RequestExt};
use sha2::{Digest, Sha256};
use tower_service::Service;

/// Keeps `builder`'s page states and sessions in the browser, sealed under keys drawn from `secret`, and signs with
/// another: every instance of the function given the same secret reads what any other wrote, and none keeps anything.
pub fn stateless(builder: AppBuilder, secret: [u8; 32]) -> AppBuilder {
    let key = |purpose: &str| -> [u8; 32] {
        Sha256::new()
            .chain_update(purpose)
            .chain_update(secret)
            .finalize()
            .into()
    };
    builder
        .secret(key("bails signing"))
        .store(SealedStore::encrypted(vec![SealingKey::new(0, key("bails states"))]))
        .session_store(SealedSessionStore::encrypted(vec![SealingKey::new(
            0,
            key("bails sessions"),
        )]))
}

/// Serves `app` until Lambda stops the function.
///
/// # Errors
///
/// When the Lambda runtime API cannot be reached.
pub async fn serve(app: App) -> Result<(), lambda_http::Error> {
    let served = Served::new(app);
    lambda_http::run(lambda_http::service_fn(move |request| {
        let served = served.clone();
        async move { Ok::<_, std::convert::Infallible>(served.answer(request).await) }
    }))
    .await
}

/// Serves `app` until Lambda stops the function, streaming its answers: the function's URL or its API Gateway
/// integration must stream responses, and pushes made by one instance reach the pages another holds only through a
/// shared [`PushBus`](bails::push::PushBus), such as `bails-redis`' one.
///
/// # Errors
///
/// When the Lambda runtime API cannot be reached.
pub async fn serve_streaming(app: App) -> Result<(), lambda_http::Error> {
    let served = Served::new(app);
    lambda_http::run_with_streaming_response(lambda_http::service_fn(move |request| {
        let served = served.clone();
        async move { Ok::<_, Infallible>(served.stream(request).await) }
    }))
    .await
}

/// How long before the invocation's deadline a page's server-sent events end, for the browser to open them again
/// rather than see them cut.
pub const DEADLINE_MARGIN: Duration = Duration::from_secs(5);

/// A Bails application with what Lambda does not give it: Tokio's timer and the peer of each request.
#[derive(Clone, Debug)]
pub struct Served {
    app: App,
    timer: Timer,
}

impl Served {
    /// Gives `app` Tokio's timer. Its sessions are not swept: nothing runs between requests.
    pub fn new(app: App) -> Self {
        let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
        app.set_timer(timer.clone());
        Self { app, timer }
    }

    /// The application's answer to `request`, whole. A page's live connection, by server-sent events or a WebSocket,
    /// would outlive the invocation: it is refused, and the page keeps to its events.
    pub async fn answer(&self, mut request: Request) -> Response<Body> {
        if self.live(request.uri().path()).is_some() {
            return status(StatusCode::NOT_IMPLEMENTED);
        }
        let (parts, body) = self.call(&mut request).await.into_parts();
        let body = match body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(_) => return status(StatusCode::INTERNAL_SERVER_ERROR),
        };
        let body = if body.is_empty() {
            Body::Empty
        } else {
            match String::from_utf8(body.to_vec()) {
                Ok(text) => Body::Text(text),
                Err(binary) => Body::Binary(binary.into_bytes()),
            }
        };
        Response::from_parts(parts, body)
    }

    /// The application's answer to `request`, streamed as it comes: a page's server-sent events stay open until
    /// [`DEADLINE_MARGIN`] before the invocation's deadline. A page's socket would need API Gateway's WebSocket API,
    /// whose messages each come as an invocation of their own: it is refused, and the page keeps to its events.
    pub async fn stream(&self, mut request: Request) -> Response<Streamed> {
        let until = match self.live(request.uri().path()) {
            Some(Live::Socket) => return status(StatusCode::NOT_IMPLEMENTED).map(|_| Streamed::empty()),
            Some(Live::Events) => request
                .lambda_context_ref()
                .filter(|context| context.deadline > 0)
                .map(|context| context.deadline()),
            None => None,
        };
        let response = self.call(&mut request).await;
        response.map(|body| Streamed::new(body, until))
    }

    async fn call(&self, request: &mut Request) -> Response<bails::Body> {
        let peer = source_ip(request).unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        request.extensions_mut().insert(self.timer.clone());
        request.extensions_mut().insert(PeerAddress(SocketAddr::new(peer, 0)));
        let request = std::mem::take(request);
        let mut app = self.app.clone();
        match app.call(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        }
    }

    /// Which of a page's live connections `path` is, below the application's base path when it has one.
    fn live(&self, path: &str) -> Option<Live> {
        let path = match self.app.base_path() {
            Some(base) => path.strip_prefix(base)?,
            None => path,
        };
        match path {
            PUSH_PATH => Some(Live::Events),
            SOCKET_PATH => Some(Live::Socket),
            _ => None,
        }
    }
}

enum Live {
    Events,
    Socket,
}

/// A streamed answer: the application's body as it comes, ended at a time when one is given.
pub struct Streamed {
    body: Pin<Box<bails::Body>>,
    end: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl Streamed {
    fn new(body: bails::Body, until: Option<SystemTime>) -> Self {
        let end = until.map(|until| {
            let left = until
                .duration_since(SystemTime::now())
                .unwrap_or_default()
                .saturating_sub(DEADLINE_MARGIN);
            Box::pin(tokio::time::sleep(left))
        });
        Self {
            body: Box::pin(body),
            end,
        }
    }

    fn empty() -> Self {
        Self::new(bails::Body::empty(), None)
    }
}

impl http_body::Body for Streamed {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        if let Some(end) = &mut self.end
            && end.as_mut().poll(cx).is_ready()
        {
            return Poll::Ready(None);
        }
        self.body.as_mut().poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        self.body.size_hint()
    }
}

impl std::fmt::Debug for Streamed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Streamed")
            .field("end", &self.end.is_some())
            .finish_non_exhaustive()
    }
}

/// The address API Gateway saw the request come from.
fn source_ip(request: &Request) -> Option<IpAddr> {
    let ip = match request.request_context_ref()? {
        RequestContext::ApiGatewayV2(context) => context.http.source_ip.as_deref(),
        RequestContext::ApiGatewayV1(context) => context.identity.source_ip.as_deref(),
        _ => None,
    }?;
    ip.parse().ok()
}

fn status(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(Body::Empty);
    *response.status_mut() = status;
    response
}
