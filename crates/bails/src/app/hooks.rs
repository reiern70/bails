//! The application's request listeners (#181) at their places in a request: see [`lifecycle`](crate::lifecycle).

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use http::request::Parts;
use http::{Method, Response, StatusCode};

use super::base::BasePath;
use super::routes::Route;
use super::{Exchange, Failure, Inner, describe, security};
use crate::current::Answering;
use crate::lifecycle::{FailureInfo, Mapped, RequestBegun, RequestInfo, Resolved, Tracked};
use crate::session::Asked;
use crate::{Body, Error, ErrorKind, Mode, Result};

impl Inner {
    /// Whether request listeners follow the application's requests.
    pub(super) fn listens(&self) -> bool {
        !self.request_listeners.is_empty()
    }

    /// Runs the listeners' `begun` on the request of `parts`, in order, up to the first that fails: the spans they
    /// gave for the rest of the request, and that one's error.
    pub(super) async fn begun(&self, parts: &mut Parts, socket: bool) -> (Vec<tracing::Span>, Result<()>) {
        let mut spans = Vec::new();
        for listener in &self.request_listeners {
            let mut begun = RequestBegun::new(parts, socket, &mut spans, self.base.as_ref().map(BasePath::as_str));
            if let Err(error) = listener.begun(&mut begun).await {
                return (spans, Err(error));
            }
        }
        (spans, Ok(()))
    }

    /// Runs the listeners' `resolved` for the request of `parts`, in order, up to the first that fails (#1469): its
    /// error.
    pub(super) fn resolved(&self, parts: &Parts, tracked: &Tracked) -> Result<()> {
        let request = RequestInfo::new(parts, &tracked.resolved, tracked.socket, &self.routes);
        self.request_listeners
            .iter()
            .try_for_each(|listener| listener.resolved(&request))
    }

    /// Runs the listeners' `completing` for the request of `exchange`, once, before what it did is written: the first
    /// error fails the request. Before them, the sign-in its handlers asked to keep or to forget (#1127).
    pub(crate) async fn completing(&self, exchange: &Exchange) -> Result<()> {
        let asked = exchange.session.lock().take_sign_in();
        match (asked, &self.sign_ins) {
            (Some(asked), Some(sign_ins)) => {
                sign_ins
                    .complete(&exchange.parts.headers, asked, exchange.session.sign_in())
                    .await?;
            }
            (Some(Asked::Stay(_)), None) => {
                return Err(Error::new(
                    ErrorKind::Internal,
                    "a handler keeps its user signed in, but the application has no `AppBuilder::sign_in_store`",
                ));
            }
            _ => {}
        }
        let Some(tracked) = &exchange.tracked else {
            return Ok(());
        };
        if tracked.completed.swap(true, Ordering::Relaxed) {
            return Ok(());
        }
        let request = RequestInfo::new(&exchange.parts, &tracked.resolved, tracked.socket, &self.routes);
        for listener in &self.request_listeners {
            listener.completing(&request).await?;
        }
        Ok(())
    }

    /// Runs the listeners' `failed` for the request of `exchange`, which failed with `failure`, whose details are
    /// `details`, and, when `map`, gives the answer of the first `map_failure` that gives one. Nothing without
    /// listeners.
    pub(super) fn failed(
        &self,
        exchange: &Exchange,
        failure: &Failure,
        details: &str,
        map: bool,
    ) -> Option<Response<Body>> {
        let tracked = exchange.tracked.as_ref()?;
        tracked.failure.store(failure.status.as_u16(), Ordering::Relaxed);
        tracked.panicked.fetch_or(failure.panic, Ordering::Relaxed);
        let info = FailureInfo {
            kind: failure.error.kind(),
            status: failure.status,
            details: (self.mode == Mode::Development).then_some(details),
            panic: failure.panic,
        };
        let request = RequestInfo::new(&exchange.parts, &tracked.resolved, tracked.socket, &self.routes);
        for listener in &self.request_listeners {
            listener.failed(&request, &info);
        }
        if !map {
            return None;
        }
        let mapped = self
            .request_listeners
            .iter()
            .find_map(|listener| listener.map_failure(&request, &info))?;
        let answered = match mapped {
            Mapped::Redirect(url) => self.redirect(exchange, &url),
            Mapped::Intercept(url) => {
                // The session keeps where the browser was going, whatever the failure (#270).
                if let Some(destination) = refused_destination(exchange, &tracked.resolved, &url) {
                    exchange
                        .session
                        .lock()
                        .remember(destination, true, exchange.base_path.as_ref());
                }
                self.redirect(exchange, &url)
            }
            Mapped::Answer(answer) => answer.into_response(&exchange.parts, self.routes.sites()),
        };
        match answered {
            Ok(response) => Some(response),
            Err(error) => {
                tracing::error!(
                    "a request listener mapped a failure to an answer that cannot be made, so the error's is: {}",
                    describe(&error)
                );
                None
            }
        }
    }

    /// Runs the listeners' `ended` for the request of `parts`, answered with `status`.
    pub(super) async fn ended(&self, parts: &Parts, tracked: &Tracked, status: StatusCode) {
        let request = RequestInfo::new(parts, &tracked.resolved, tracked.socket, &self.routes);
        let end = tracked.end(status);
        for listener in &self.request_listeners {
            listener.ended(&request, &end).await;
        }
    }
}

/// Where the browser of the request of `exchange`, which was refused and is sent to `intercept`, was going (#270): the
/// URL of the page it asked for, by `GET` or `HEAD`, or of the page its event was sent to, without Bails' own
/// parameters; nothing for a resource, a download, nothing mounted, a page asked with another method or a prefetch,
/// and nothing when it is the intercept's own page.
pub(super) fn refused_destination(exchange: &Exchange, resolved: &Resolved, intercept: &str) -> Option<String> {
    let page = match resolved {
        Resolved::Page { .. } => matches!(exchange.parts.method, Method::GET | Method::HEAD),
        Resolved::Event { .. } => true,
        _ => false,
    };
    if !page || exchange.resource || security::is_prefetch(&exchange.parts) {
        return None;
    }
    security::destination(&exchange.asked_url(), intercept)
}

/// What a request for the page or resource at `route`, which reaches what `answering` names, is for; `route` is none
/// when nothing is mounted at its path.
pub(super) fn resolve(route: Option<&Route>, answering: Option<&Answering>) -> Resolved {
    let (Some(route), Some(answering)) = (route, answering) else {
        return Resolved::NotFound;
    };
    let pattern = Arc::clone(route.shared_pattern());
    if route.is_resource() {
        return Resolved::Resource {
            resource: route.name(),
            route: pattern,
        };
    }
    match (&answering.component, &answering.event, &answering.resource) {
        (Some(component), Some(event), _) => Resolved::Event {
            page: route.name(),
            route: pattern,
            component: component.clone(),
            event: event.clone(),
        },
        (Some(component), None, Some(resource)) => Resolved::ComponentResource {
            page: route.name(),
            route: pattern,
            component: component.clone(),
            resource: resource.clone(),
        },
        _ => Resolved::Page {
            page: route.name(),
            route: pattern,
        },
    }
}

/// Runs `future` in `spans`, which the request listeners gave (#181): each entered around each of its polls, the first
/// outermost, and left in turn.
pub(super) async fn in_spans<F: Future>(spans: Vec<tracing::Span>, future: F) -> F::Output {
    if spans.is_empty() {
        return future.await;
    }
    let mut future = pin!(future);
    poll_fn(|cx| {
        let mut entered: Vec<_> = spans.iter().map(tracing::Span::enter).collect();
        let polled = future.as_mut().poll(cx);
        while entered.pop().is_some() {}
        polled
    })
    .await
}
