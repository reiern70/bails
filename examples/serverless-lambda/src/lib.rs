//! A Bails application served by AWS Lambda through `lambda_http` (#683), behind API Gateway or a function URL: no
//! process lives past its requests, so each request is answered whole, and what lasts between them travels with the
//! browser, sealed in its cookies and its pages.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use bails::app::PeerAddress;
use bails::push::{PUSH_PATH, Timer};
use bails::socket::SOCKET_PATH;
use bails::state::{SealedStore, SealingKey};
use bails::{App, AppBuilder, SealedSessionStore};
use http::{Response, StatusCode};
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
        if self.is_live(request.uri().path()) {
            return status(StatusCode::NOT_IMPLEMENTED);
        }
        let peer = source_ip(&request).unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        request.extensions_mut().insert(self.timer.clone());
        request.extensions_mut().insert(PeerAddress(SocketAddr::new(peer, 0)));
        let mut app = self.app.clone();
        let response = match app.call(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        };
        let (parts, body) = response.into_parts();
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

    /// Whether `path` is a page's server-sent events or socket, below the application's base path when it has one.
    fn is_live(&self, path: &str) -> bool {
        let path = match self.app.base_path() {
            Some(base) => match path.strip_prefix(base) {
                Some(rest) => rest,
                None => return false,
            },
            None => path,
        };
        path == PUSH_PATH || path == SOCKET_PATH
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
