//! The page the browsers showing a session's pages go to once it ended on its own (#577), and the guard that warns
//! before it ends and keeps it while the page asks (#793).

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE, SET_COOKIE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use serde::Serialize;

use super::base::{self, BasePath};
use super::{Inner, push, security, sites};
use crate::lifecycle::{SessionEnd, SessionEvent, SessionListener};
use crate::push::{Push, Pusher};
use crate::session::now_millis;
use crate::text::Scope;
use crate::{Body, ComponentPath, Language, Texts};

/// The longest text of the warning, in characters; a longer one is cut.
const MAX_TEXT: usize = 500;

/// Bails' own texts of the warning in each language they are written in, English first, which the application's texts
/// of the same keys replace.
const TEXTS: &[(&str, &str)] = &[
    ("en", include_str!("../../texts/session/en.ftl")),
    ("de", include_str!("../../texts/session/de.ftl")),
    ("es", include_str!("../../texts/session/es.ftl")),
    ("fr", include_str!("../../texts/session/fr.ftl")),
];

static DEFAULTS: LazyLock<Texts> = LazyLock::new(|| {
    TEXTS
        .iter()
        .fold(Texts::builder(), |builder, (language, ftl)| builder.add(language, *ftl))
        .default_language("en")
        .build()
        .expect("the warning's texts are valid Fluent")
});

/// The session guard of an application (#793), given to
/// [`AppBuilder::session_guard`](crate::AppBuilder::session_guard): every page of the application watches its
/// session, without a line of its own. Once the session ended on its own, the server pushes its end over the page's
/// connection, or the page finds it out, and the browser goes to the application's page for it. A while before, the
/// page shows a warning over itself with a count-down and a button that keeps the session. A page switches the guard
/// off with [`RenderContext::session_guard_off`](crate::RenderContext::session_guard_off).
///
/// The page the browser goes to is the application's choice: a page of its own such as `/logged-out`, or its login
/// page with a parameter it shows a message for, such as `/login?ended`.
///
/// The warning's texts are the application's texts `bails-session-warning-title`, `bails-session-warning-message` and
/// `bails-session-warning-keep`, in the page's language, or else Bails' own, in English, German, Spanish or French.
///
/// ```
/// use std::time::Duration;
/// use bails::SessionEndGuard;
///
/// let guard = SessionEndGuard::new("/login?ended").warning(Duration::from_secs(60));
/// ```
#[derive(Clone, Debug)]
pub struct SessionEndGuard {
    page: String,
    warning: Duration,
}

impl SessionEndGuard {
    /// A guard that sends the browser to `page`, a path of the application's, once the session ended, and warns two
    /// minutes before.
    ///
    /// # Panics
    ///
    /// When `page` is not a path of the application's.
    pub fn new(page: impl Into<String>) -> Self {
        let page = page.into();
        if let Some(problem) = unfit(&page) {
            panic!(
                "`{}` cannot be the page of a session that ended: {problem}",
                page.escape_debug()
            );
        }
        Self {
            page,
            warning: Duration::from_secs(120),
        }
    }

    /// The same guard, which warns `warning` before the session ends; none when zero. A warning as long as the idle
    /// timeout or longer shows half the timeout before the end.
    pub fn warning(mut self, warning: Duration) -> Self {
        self.warning = warning;
        self
    }
}

/// The page, and what the pages are told of it.
pub(crate) struct SessionEndPage {
    /// The page's path, below the base path.
    pub(crate) url: Arc<str>,
    /// The content of the pages' [`EXPIRY_META`](crate::session::EXPIRY_META): the idle timeout, in seconds.
    pub(crate) meta: String,
    /// The seconds before the end the warning shows; zero for none.
    warning: u64,
}

impl SessionEndPage {
    pub(crate) fn new(guard: &SessionEndGuard, base: Option<&BasePath>, idle: Duration) -> Self {
        let idle = idle.as_secs().max(1);
        let warning = guard.warning.as_secs();
        Self {
            url: base::join(base, &guard.page).into(),
            meta: idle.to_string(),
            warning: if warning >= idle { idle / 2 } else { warning },
        }
    }

    /// The content of the pages' [`WARNING_META`](crate::session::WARNING_META) in `language`: the warning's seconds
    /// and texts, as JSON; `None` when the guard does not warn.
    pub(crate) fn warning_meta(&self, texts: &Texts, language: &Language) -> Option<String> {
        if self.warning == 0 {
            return None;
        }
        let find = |texts: &Texts, language: &Language, key: &str| {
            texts
                .try_find(language, language, &Scope::default(), &ComponentPath::root(), key, None)
                .ok()
                .flatten()
        };
        let own = DEFAULTS.speaks(language).unwrap_or_default();
        let text = |key: &str| {
            let found = find(texts, language, key)
                .or_else(|| find(&DEFAULTS, &own, key))
                .unwrap_or_default();
            found.chars().take(MAX_TEXT).collect::<String>()
        };
        let warning = Warning {
            seconds: self.warning,
            title: text("bails-session-warning-title"),
            message: text("bails-session-warning-message"),
            keep: text("bails-session-warning-keep"),
        };
        Some(serde_json::to_string(&warning).expect("the warning is JSON"))
    }
}

/// What the pages are told of the warning.
#[derive(Serialize)]
struct Warning {
    seconds: u64,
    title: String,
    message: String,
    keep: String,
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
        if matches!(end, SessionEnd::Expired | SessionEnd::Evicted | SessionEnd::Revoked) {
            let mut push = Push::redirect(self.url.to_string());
            push.session_end = true;
            self.pusher.send(session.key().clone(), push);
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
    /// Answers [`SESSION_PATH`](crate::session::SESSION_PATH): where the page goes when the session its cookie names
    /// ended, or the seconds it has left. A `GET` does not renew the session; a `POST`, the guard's keep-alive (#793),
    /// renews the session the cookie names, never one the request names otherwise.
    pub(crate) async fn session_check(&self, parts: &Parts) -> Response<Body> {
        let Some(page) = &self.session_end else {
            return push::plain(StatusCode::NOT_FOUND, "Not Found");
        };
        let keep = parts.method == Method::POST;
        if parts.method != Method::GET && !keep {
            let mut response = push::plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response
                .headers_mut()
                .insert(ALLOW, HeaderValue::from_static("GET, POST"));
            return response;
        }
        if !security::is_same_origin(parts, &self.origins) {
            return push::plain(StatusCode::FORBIDDEN, "Forbidden");
        }
        let (mut session, opened) = self.sessions.open(&parts.headers).await;
        if let Some((id, end)) = session.take_found_ended() {
            self.tell_ended(&id, end, Some(&parts.extensions));
            if let Err(error) = self.sessions.let_go(self.store.as_ref(), &id).await {
                tracing::warn!("the states of the pages of a session that ended were not let go: {error}");
            }
        }
        if let Err(error) = opened {
            tracing::debug!("the store failed to say whether a session lives: {error}");
            return push::plain(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable");
        }
        let mut cookies = Vec::new();
        let checked = if session.ended() {
            Checked::Redirect(&page.url)
        } else if keep && session.found() {
            session.touch();
            let now = now_millis();
            let closed = match self.sessions.closing(&session, true) {
                Ok(closing) => self.sessions.close(closing, self.store.as_ref()).await,
                Err(error) => Err(error),
            };
            match closed {
                // The session ended as it was renewed (#1660).
                Ok(closed) if closed.too_late => return checked_answer(&Checked::Redirect(&page.url), Vec::new()),
                Ok(closed) => {
                    self.tell_closed(&closed.told, &parts.extensions);
                    cookies = closed.cookies;
                }
                Err(error) => {
                    tracing::debug!("the session guard's keep-alive did not renew the session: {error}");
                    return push::plain(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable");
                }
            }
            seconds(self.sessions.left_renewed(&session, now))
        } else {
            seconds(self.sessions.left(&session, now_millis()))
        };
        checked_answer(&checked, cookies)
    }
}

/// The answer that says `checked`, with `cookies`.
fn checked_answer(checked: &Checked<'_>, cookies: Vec<HeaderValue>) -> Response<Body> {
    let mut response = Response::new(Body::from(serde_json::to_string(checked).expect("the answer is JSON")));
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for cookie in cookies {
        headers.append(SET_COOKIE, cookie);
    }
    response
}

/// The seconds of `left`, rounded up.
fn seconds<'a>(left: Duration) -> Checked<'a> {
    Checked::Left(u64::try_from(left.as_millis().div_ceil(1000)).unwrap_or(u64::MAX))
}
