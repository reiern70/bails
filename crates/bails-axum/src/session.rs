//! The application's session for the router's own routes (#1392).

use std::convert::Infallible;
use std::fmt;
use std::marker::PhantomData;
use std::ops::Deref;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::extract::{FromRequestParts, OptionalFromRequestParts, Request};
use axum::response::{IntoResponse, Response};
use bails::{App, BoxFuture, SessionData, SessionRenewal};
use http::StatusCode;
use http::header::SET_COOKIE;
use http::request::Parts;
use tower_layer::Layer;
use tower_service::Service;

/// Reads the application's session for each request of the routes it wraps, and puts it into the request's extensions
/// as a [`Session`], when there is one.
///
/// It refuses no request: the extractor does, or the route itself.
pub struct SessionLayer<S> {
    app: App,
    renewal: SessionRenewal,
    data: PhantomData<fn() -> S>,
}

impl<S: SessionData> SessionLayer<S> {
    /// Reads the sessions of `app`, whose [session data](bails::AppBuilder::session) is `S`; `renewal` says whether
    /// that keeps them from their idle timeout.
    pub fn new(app: App, renewal: SessionRenewal) -> Self {
        Self {
            app,
            renewal,
            data: PhantomData,
        }
    }
}

impl<S> Clone for SessionLayer<S> {
    fn clone(&self) -> Self {
        Self {
            app: self.app.clone(),
            renewal: self.renewal,
            data: PhantomData,
        }
    }
}

impl<S> fmt::Debug for SessionLayer<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionLayer")
            .field("renewal", &self.renewal)
            .finish_non_exhaustive()
    }
}

impl<S, T> Layer<T> for SessionLayer<S> {
    type Service = ReadSessions<S, T>;

    fn layer(&self, inner: T) -> Self::Service {
        ReadSessions {
            layer: self.clone(),
            inner,
        }
    }
}

/// A service whose requests have the application's session: made by [`SessionLayer`].
pub struct ReadSessions<S, T> {
    layer: SessionLayer<S>,
    inner: T,
}

impl<S, T: Clone> Clone for ReadSessions<S, T> {
    fn clone(&self) -> Self {
        Self {
            layer: self.layer.clone(),
            inner: self.inner.clone(),
        }
    }
}

impl<S, T: fmt::Debug> fmt::Debug for ReadSessions<S, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadSessions")
            .field("layer", &self.layer)
            .field("inner", &self.inner)
            .finish()
    }
}

impl<S, T> Service<Request> for ReadSessions<S, T>
where
    S: SessionData,
    T: Service<Request, Error = Infallible> + Clone + Send + 'static,
    T::Response: IntoResponse,
    T::Future: Send,
{
    type Response = Response;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response, Infallible>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut request: Request) -> Self::Future {
        // The clone may not be ready: the service that was polled answers.
        let next = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, next);
        let SessionLayer { app, renewal, .. } = self.layer.clone();
        Box::pin(async move {
            // What a layer further out put there is of another application, or older.
            request.extensions_mut().remove::<Session<S>>();
            let mut cookie = None;
            let mut failed = false;
            match app.read_session::<S>(request.headers(), renewal).await {
                Ok(Some(read)) => {
                    cookie = read.renewal_cookie().cloned();
                    request.extensions_mut().insert(Session(Arc::new(read.into_data())));
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::error!("the session of a route beside the application was not read: {error}");
                    failed = true;
                }
            }
            request.extensions_mut().insert(Outcome::<S> {
                failed,
                data: PhantomData,
            });
            let mut response = inner.call(request).await?.into_response();
            if let Some(cookie) = cookie {
                response.headers_mut().append(SET_COOKIE, cookie);
            }
            Ok(response)
        })
    }
}

/// What came of reading the request's session, for the extractor to tell a request without one from a failure.
struct Outcome<S> {
    failed: bool,
    data: PhantomData<fn() -> S>,
}

impl<S> Clone for Outcome<S> {
    fn clone(&self) -> Self {
        Self {
            failed: self.failed,
            data: PhantomData,
        }
    }
}

/// The data of the application's session, read only, which [`SessionLayer`] read: an extractor.
///
/// It refuses a request without a session, and as `Option<Session<S>>` it takes one. A session is not a sign-in: what
/// its data says of the user is the application's to check.
pub struct Session<S>(Arc<S>);

impl<S> Clone for Session<S> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S> Deref for Session<S> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.0
    }
}

impl<S: fmt::Debug> fmt::Debug for Session<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Why [`Session`] refused a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SessionRejection {
    /// The request has no session that lives: `401 Unauthorized`.
    NoSession,
    /// The session was not read, as its store failed: `503 Service Unavailable`.
    Unavailable,
    /// The route has no [`SessionLayer`]: `500 Internal Server Error`.
    NoLayer,
}

impl fmt::Display for SessionRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSession => "the request has no session",
            Self::Unavailable => "the session was not read",
            Self::NoLayer => "the route has no `SessionLayer`",
        })
    }
}

impl std::error::Error for SessionRejection {}

impl IntoResponse for SessionRejection {
    fn into_response(self) -> Response {
        match self {
            Self::NoSession => StatusCode::UNAUTHORIZED,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::NoLayer => {
                tracing::error!("a route asks for the application's session without a `SessionLayer`");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
        .into_response()
    }
}

/// The session of the request, `None` when it has none.
fn session<S: SessionData>(parts: &Parts) -> Result<Option<Session<S>>, SessionRejection> {
    match parts.extensions.get::<Outcome<S>>() {
        Some(outcome) if outcome.failed => Err(SessionRejection::Unavailable),
        Some(_) => Ok(parts.extensions.get::<Session<S>>().cloned()),
        None => Err(SessionRejection::NoLayer),
    }
}

impl<S: SessionData, T: Sync> FromRequestParts<T> for Session<S> {
    type Rejection = SessionRejection;

    async fn from_request_parts(parts: &mut Parts, _state: &T) -> Result<Self, SessionRejection> {
        session(parts)?.ok_or(SessionRejection::NoSession)
    }
}

impl<S: SessionData, T: Sync> OptionalFromRequestParts<T> for Session<S> {
    type Rejection = SessionRejection;

    async fn from_request_parts(parts: &mut Parts, _state: &T) -> Result<Option<Self>, SessionRejection> {
        session(parts)
    }
}
