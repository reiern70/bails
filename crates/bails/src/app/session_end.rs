//! The page the browsers showing a session's pages go to once it ended on its own (#577).

use std::sync::Arc;
use std::time::Duration;

use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use serde::Serialize;

use super::base::{self, BasePath};
use super::{Inner, push, security, sites};
use crate::Body;
use crate::lifecycle::{SessionEnd, SessionEvent, SessionListener};
use crate::push::{Push, Pusher};
use crate::session::now_millis;

/// The page, and what the pages are told of it.
pub(crate) struct SessionEndPage {
    /// The page's path, below the base path.
    pub(crate) url: Arc<str>,
    /// The content of the pages' [`EXPIRY_META`](crate::session::EXPIRY_META): the idle timeout, in seconds.
    pub(crate) meta: String,
}

impl SessionEndPage {
    pub(crate) fn new(page: &str, base: Option<&BasePath>, idle: Duration) -> Self {
        Self {
            url: base::join(base, page).into(),
            meta: idle.as_secs().max(1).to_string(),
        }
    }
}

/// What is wrong with `page` as the page a session's browsers go to: it must be a path of the application's.
pub(crate) fn unfit(page: &str) -> Option<String> {
    if !page.starts_with('/') {
        return Some("it is not a path of the application's, `/…`".to_owned());
    }
    if page.len() > sites::MAX_URL_LENGTH {
        return Some(format!("it is longer than {} bytes", sites::MAX_URL_LENGTH));
    }
    if page.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Some("it holds spaces or control characters".to_owned());
    }
    sites::unfit(page)
}

/// Pushes the page to the pages of a session that ended on its own, on every server.
pub(crate) struct SessionEndPush {
    pub(crate) pusher: Pusher,
    pub(crate) url: Arc<str>,
}

impl SessionListener for SessionEndPush {
    fn ended(&self, session: &SessionEvent<'_>, end: SessionEnd) {
        if matches!(end, SessionEnd::Expired | SessionEnd::Evicted) {
            self.pusher
                .send(session.key().clone(), Push::redirect(self.url.to_string()));
        }
    }
}

/// The answer of [`SESSION_PATH`](crate::session::SESSION_PATH).
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Checked<'a> {
    /// The seconds the session has left, rounded up, unless a request renews it.
    Left(u64),
    /// Where the page goes, as its session ended.
    Redirect(&'a str),
}

impl Inner {
    /// Answers [`SESSION_PATH`](crate::session::SESSION_PATH) without renewing the session: where the page goes when the
    /// session its cookie names ended, or the seconds it has left.
    pub(crate) async fn session_check(&self, parts: &Parts) -> Response<Body> {
        let Some(page) = &self.session_end else {
            return push::plain(StatusCode::NOT_FOUND, "Not Found");
        };
        if parts.method != Method::GET {
            let mut response = push::plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response.headers_mut().insert(ALLOW, HeaderValue::from_static("GET"));
            return response;
        }
        if !security::is_same_origin(parts, &self.origins) {
            return push::plain(StatusCode::FORBIDDEN, "Forbidden");
        }
        let (mut session, opened) = self.sessions.open(&parts.headers).await;
        if let Some((id, end)) = session.take_found_ended() {
            self.tell_ended(&id, end, Some(&parts.extensions));
            if let Err(error) = self.store.remove_session(&id).await {
                tracing::warn!("the states of the pages of a session that ended were not removed: {error}");
            }
        }
        if let Err(error) = opened {
            tracing::debug!("the store failed to say whether a session lives: {error}");
            return push::plain(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable");
        }
        let checked = if session.ended() {
            Checked::Redirect(&page.url)
        } else {
            let left = self.sessions.left(&session, now_millis()).as_millis().div_ceil(1000);
            Checked::Left(u64::try_from(left).unwrap_or(u64::MAX))
        };
        let mut response = Response::new(Body::from(serde_json::to_string(&checked).expect("the answer is JSON")));
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }
}
