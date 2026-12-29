//! What the application does with the downloads the events order (#179): the one-time URL it gives the client, sealed
//! for the session and the page instance, and the answer at that URL, `/_bails/download`, which is the resource's,
//! reached through the same checks as at its own URL; and the answer of an event that orders one without the client,
//! which is the resource's too.
//!
//! [`crate::download`] says what an application sees of them; `docs/ajax-protocol.md` of the repository, what the
//! client does.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bytes::Bytes;
use http::header::{
    ALLOW, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, IF_MATCH, IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_RANGE,
    IF_UNMODIFIED_SINCE, RANGE, SET_COOKIE,
};
use http::request::Parts;
use http::{HeaderMap, HeaderValue, Method, Response, StatusCode, Uri};
use http_body_util::Empty;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};

use super::renders::new_render;
use super::routes::{self, RESOURCE_PARAM, push_param, with_param};
use super::stateless::{NOT_OWN_PAGE, no_session};
use super::{Exchange, Failure, Inner, answering, panics, prefix, security};
use crate::ajax::{DOWNLOAD_COOKIE_PREFIX, DownloadOrder, KEY_PARAM, TICKET_PARAM};
use crate::current::{self, Scope};
use crate::download::{DownloadMode, Ordered, failure_text};
use crate::headers;
use crate::lifecycle::{Begun, Resolved};
use crate::session::{SessionCell, now_millis};
use crate::state::{hex, random_bytes};
use crate::{Body, Error, ErrorKind, InstanceId, Mode, Result, SessionKey};

/// How long a download's URL is good for: long enough for the client to fetch it at once, short enough that a URL
/// left in a log is of no use.
const TICKET_TTL: Duration = Duration::from_secs(60);

/// How long the cookie that tells the client how a download went lives, in seconds: the ticket's time.
const COOKIE_MAX_AGE: u64 = TICKET_TTL.as_secs();

/// The format of the [`Ticket`]s, the byte before each, within what is sealed (#281): a change to them needs a new one.
const TICKET_FORMAT: u8 = 1;

/// What a download's URL holds, sealed for the session (#179): read and changed by no one, opened by no other session.
#[derive(Serialize, Deserialize)]
struct Ticket {
    /// When it expires, in milliseconds since the Unix epoch.
    expires: u64,
    /// What the session marks as spent once it is used: a render's id, which the store spends when there is no session
    /// (#1652), then random bytes.
    id: [u8; 16],
    /// The key of the cookie that tells how it went, for the modes that need one.
    key: [u8; 8],
    /// The page instance whose handler ordered it, whose state alone a component's resource may be of.
    instance: u64,
    mode: DownloadMode,
    /// The resource's URL, a path with its query.
    url: String,
}

/// The download an event ordered without the client, which its answer is (#179): the resource's URL, and the page
/// instance it is of. The event's answer carries it in its extensions to the application, which answers with the
/// resource instead.
#[derive(Clone, Debug)]
pub(crate) struct ScriptlessDownload {
    url: String,
    instance: InstanceId,
}

impl ScriptlessDownload {
    pub(crate) fn new(url: String, instance: InstanceId) -> Self {
        Self { url, instance }
    }
}

/// What a cookie's value may hold as it is: the rest is percent-encoded, as `encodeURIComponent` does.
const COOKIE_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'!')
    .remove(b'*')
    .remove(b'(')
    .remove(b')');

impl Inner {
    /// What an Ajax answer tells the client of the download `ordered` (#179), whose component's resource is read from
    /// the version `state` of the page instance `instance` at `base`: its one-time URL, the mode, the component that
    /// hears how it went, and the key of the cookie that tells it, for the modes that need one. The URL is good for
    /// `session` alone.
    pub(crate) fn download_order(
        &self,
        exchange: &Exchange,
        session: &SessionKey,
        instance: InstanceId,
        ordered: &Ordered,
        base: &str,
        state: &str,
    ) -> Result<DownloadOrder> {
        let mut id: [u8; 16] = random_bytes();
        id[..8].copy_from_slice(&new_render().to_be_bytes());
        let ticket = Ticket {
            expires: now_millis().saturating_add(TICKET_TTL.as_millis() as u64),
            id,
            key: random_bytes(),
            instance: instance.0,
            mode: ordered.mode,
            url: ordered.url(base, state),
        };
        let payload =
            write_ticket(&ticket).map_err(|error| Error::internal("cannot write a download's ticket", error))?;
        let mut url = with_param(
            &exchange.based(crate::ajax::DOWNLOAD_PATH),
            TICKET_PARAM,
            &security::seal_ticket(&self.secret, session, &payload),
        );
        let key = (ticket.mode != DownloadMode::Blob).then(|| hex(&ticket.key));
        if let Some(key) = &key {
            push_param(&mut url, KEY_PARAM, &[key]);
        }
        Ok(DownloadOrder {
            url,
            mode: ticket.mode,
            id: (!ordered.from.is_root()).then(|| ordered.from.markup_id()),
            key,
        })
    }

    /// Answers a request for a download's URL, `/_bails/download?t=<ticket>` (#179), `GET` alone: the request must come
    /// from the page's own site and be no prefetch, and its ticket must be the session's, not changed, not expired, and
    /// not spent; the session marks it spent. Its resource answers then, as at its own URL, and its answer is never
    /// kept in a cache, as the URL serves once.
    ///
    /// A failure is never the file: the client of a blob reads its status and text; in the other modes the answer is
    /// `204 No Content`, which leaves the frame or the window as it is, and the cookie of the URL's key tells how it
    /// went, as it does after a success.
    ///
    /// The request listeners (#181) hear of it, when they follow it, `begun`.
    pub(super) async fn download<B>(self: &Arc<Self>, parts: Parts, body: B, begun: Option<Begun>) -> Response<Body> {
        // A `GET` has no body worth reading.
        drop(body);
        let (session, opened) = self.sessions.open(&parts.headers).await;
        let texts = self.texts.current(self.development_poll());
        let (language, locale, cookies) = self.language_and_cookies(&parts, &session, &texts);
        let (tracked, opened) = match begun {
            Some(begun) => {
                let (tracked, begun) = begun.tracked(Resolved::Download);
                (Some(tracked), begun.and(opened))
            }
            None => (None, opened),
        };
        let exchange = Exchange {
            base: routes::base_url(&parts.uri),
            parts,
            session: Arc::new(SessionCell::new(session).keyed(self.secret, false).answering(cookies)),
            ajax: false,
            language,
            locale,
            texts,
            resource: true,
            instance: None,
            unsaved: std::sync::Mutex::new(None),
            remade: std::sync::Mutex::new(None),
            restarted: AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked,
            started: None,
            prefix: None,
            base_path: self.base.clone(),
            asked_at: None,
        };
        // The current request (#187), which reads as the resource's once its URL is known.
        let scope = Scope::new(Arc::clone(self), exchange, None);
        let answered = async {
            let exchange = &scope.exchange;
            let opened = match (&exchange.tracked, opened) {
                (Some(tracked), Ok(())) => self.resolved(&exchange.parts, tracked),
                (_, opened) => opened,
            };
            let response = self.download_exchange(exchange, opened).await;
            if let Some(tracked) = &exchange.tracked {
                self.ended(&exchange.parts, tracked, response.status()).await;
            }
            response
        };
        current::scoped(Some(Arc::clone(&scope)), answered).await
    }

    /// Answers the request of `exchange` at a download's URL, as [`download`](Self::download) says, its session
    /// `opened` or not.
    async fn download_exchange(self: &Arc<Self>, exchange: &Exchange, opened: Result<()>) -> Response<Body> {
        let parts = &exchange.parts;
        let https = headers::is_https(parts);
        let key = form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
            .find(|(name, _)| name == KEY_PARAM)
            .map(|(_, key)| key.into_owned())
            .filter(|key| key.len() == 16 && key.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')));

        // A request another site sent, or a prefetch's, hears no more than its refusal: no cookie.
        if let Err(failure) = self.check_download(exchange) {
            let (response, _) = self.failure_mapped(exchange, failure, false);
            return self.finish(exchange, response, false).await;
        }
        // Refused here, the request does not know the mode: the URL's key says whether a cookie tells how it went.
        let mut mode = if key.is_some() {
            DownloadMode::Frame
        } else {
            DownloadMode::Blob
        };
        let ticket = match opened {
            Ok(()) => self.spend_ticket(exchange, key.as_deref()).await,
            Err(error) => Err(error.into()),
        };
        let answered = match ticket {
            Ok(ticket) => {
                mode = ticket.mode;
                self.redispatch(exchange, &ticket.url, InstanceId(ticket.instance))
                    .await
            }
            Err(failure) => Err(failure),
        };
        // The request listeners commit what the download did before its session is written (#181).
        let answered = match answered {
            Ok(response) if response.status().is_success() => match self.completing(exchange).await {
                Ok(()) => Ok(response),
                Err(error) => Err(error.into()),
            },
            answered => answered,
        };
        let (response, kept) = self.downloaded(exchange, answered, mode, key.as_deref(), https);
        if let Some(tracked) = &exchange.tracked {
            tracked.kept.store(kept, Ordering::Relaxed);
        }
        self.finish(exchange, response, kept).await
    }

    /// Whether a request may be answered at a download's URL: a `GET` of the page's own site, not a prefetch.
    fn check_download(&self, exchange: &Exchange) -> Result<(), Failure> {
        let parts = &exchange.parts;
        if parts.method != Method::GET {
            return Err(Failure::method_not_allowed("GET"));
        }
        if !security::is_same_origin(parts, &self.origins) {
            return Err(Error::new(ErrorKind::Forbidden, "the request comes from another site").into());
        }
        if security::is_prefetch(parts) {
            return Err(Error::new(ErrorKind::Forbidden, "a prefetch downloads nothing").into());
        }
        Ok(())
    }

    /// The ticket of the request's URL, spent by its session: `403` when the request brought no session, or brought
    /// another session's ticket, a ticket changed, or another key than the ticket's; `410` when it expired, was spent
    /// before, or is of a format this server does not know.
    ///
    /// The ticket of a page without a session (#1652) is of none: it is good for a request that brings none and comes from
    /// a page of the application, and the store spends it.
    async fn spend_ticket(&self, exchange: &Exchange, key: Option<&str>) -> Result<Ticket, Failure> {
        let forbidden = |why: &str| Failure::from(Error::new(ErrorKind::Forbidden, why.to_owned()));
        let sealed = form_urlencoded::parse(exchange.parts.uri.query().unwrap_or_default().as_bytes())
            .find(|(name, _)| name == TICKET_PARAM)
            .map(|(_, ticket)| ticket.into_owned())
            .ok_or_else(|| Failure::from(Error::new(ErrorKind::BadRequest, "the request brought no ticket")))?;
        let session = (!exchange.new_session()).then(|| exchange.session.key()).flatten();
        let payload = match &session {
            Some(session) => security::open_ticket(&self.secret, session, &sealed)
                .ok_or_else(|| forbidden("the ticket is another session's, or was changed"))?,
            None => security::open_ticket(&self.secret, &no_session(), &sealed)
                .ok_or_else(|| forbidden("the request brought no session"))?,
        };
        if session.is_none() && !security::is_own_page(&exchange.parts, &self.origins) {
            return Err(forbidden(NOT_OWN_PAGE));
        }
        let ticket = read_ticket(&payload)?;
        let now = now_millis();
        check_ticket(&ticket, key, now)?;
        let first = match session {
            Some(_) => exchange.session.lock().spend(ticket.id, ticket.expires, now),
            None => {
                let (id, _) = ticket.id.split_first_chunk().expect("it has 16 bytes");
                self.spend_download(InstanceId(ticket.instance), u64::from_be_bytes(*id), TICKET_TTL)
                    .await?
            }
        };
        if !first {
            return Err(Error::new(ErrorKind::Expired, "the download's URL was used before").into());
        }
        Ok(ticket)
    }

    /// The answer of the resource at `url`, a path with its query, read by `GET` for the page `instance`, as at its own
    /// URL: the request is the same, but for its URL and its method, and it asks for no part of the resource, nor
    /// whether it changed.
    async fn redispatch(
        self: &Arc<Self>,
        exchange: &Exchange,
        url: &str,
        instance: InstanceId,
    ) -> Result<Response<Body>, Failure> {
        let uri: Uri = url
            .parse()
            .map_err(|error| Error::internal(format!("a download's URL, `{url}`, is no URL"), error))?;
        let mut parts = exchange.parts.clone();
        parts.method = Method::GET;
        // The page wrote the URL below the base path (#199), which the resource is found within.
        parts.uri = match &self.base {
            Some(base) => base.strip_uri(&uri).ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "a download's URL, `{url}`, is not below the base path, `{}`",
                        base.as_str()
                    ),
                )
            })?,
            None => uri,
        };
        // The page wrote the URL with the language its URLs began with, which the resource answers in (#184).
        let url_language = self.url_language(parts.uri.path()).map(|(language, path)| {
            parts.uri = prefix::with_path(&parts.uri, &path);
            language
        });
        // A component's resource is below its page's URL, which may be sealed (#1145).
        if let routes::Opening::Opened(opened) = self.routes.open(parts.uri.path(), parts.uri.query()) {
            parts.uri = opened
                .parse()
                .map_err(|error| Error::internal("a download's URL opened to no URL", error))?;
        }
        for name in [
            IF_MATCH,
            IF_MODIFIED_SINCE,
            IF_NONE_MATCH,
            IF_RANGE,
            IF_UNMODIFIED_SINCE,
            RANGE,
        ] {
            parts.headers.remove(name);
        }

        let mounted = self.routes.find(parts.uri.path());
        // The URL was sealed by the application: its own resource's, or a component's.
        let resource = mounted.as_ref().is_some_and(|(route, _)| {
            route.is_resource()
                || form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                    .any(|(name, _)| name == RESOURCE_PARAM)
        });
        if !resource {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a download's URL, `{url}`, is no resource's"),
            )
            .into());
        }
        let answering = mounted.as_ref().map(|(route, _)| answering(route, &parts));
        // The same request, with the same session, for the resource, which is the current request while it answers.
        let language = url_language
            .as_ref()
            .and_then(|language| exchange.texts.speaks(language))
            .unwrap_or_else(|| exchange.language.clone());
        let locale = if language == exchange.language {
            exchange.locale.clone()
        } else {
            language.locale(url_language.as_ref(), super::accept_language(&parts))
        };
        let base = routes::base_url(&parts.uri);
        let base = match &mounted {
            Some((route, _)) => self.routes.sealed(route, base),
            None => base,
        };
        let redispatched = Exchange {
            base,
            parts,
            session: Arc::clone(&exchange.session),
            ajax: exchange.ajax,
            language,
            locale,
            texts: Arc::clone(&exchange.texts),
            resource: exchange.resource,
            instance: Some(instance),
            unsaved: std::sync::Mutex::new(None),
            remade: std::sync::Mutex::new(None),
            restarted: AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked: None,
            started: None,
            prefix: url_language.map(prefix::UrlPrefix::new),
            base_path: self.base.clone(),
            asked_at: None,
        };
        let scope = Scope::new(Arc::clone(self), redispatched, answering);
        let answered = async {
            match panics::catch(
                self.route(&scope.exchange, mounted, Empty::<Bytes>::new()),
                self.forward_panics,
            )
            .await
            {
                Ok(answered) => answered,
                Err(panic) => Err(Failure::panicked(scope.answering.as_ref(), &panic)),
            }
        };
        current::scoped(Some(Arc::clone(&scope)), answered).await
    }

    /// The answer at a download's URL, made of the resource's `answered` in `mode`, with the cookie of `key` for the
    /// modes that have one, `Secure` when the request came over HTTPS; and whether the request's changes to the session
    /// are kept: only after a success. The ticket the request spent is kept whatever the answer.
    fn downloaded(
        &self,
        exchange: &Exchange,
        answered: Result<Response<Body>, Failure>,
        mode: DownloadMode,
        key: Option<&str>,
        https: bool,
    ) -> (Response<Body>, bool) {
        let cookie = key.filter(|_| mode != DownloadMode::Blob);
        let (status, text, allow) = match answered {
            Ok(mut response) if response.status().is_success() => {
                let headers = response.headers_mut();
                headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
                if let Some(key) = cookie {
                    headers.append(SET_COOKIE, outcome_cookie(key, "200", https, self.cookie_root()));
                }
                return (response, true);
            }
            // The resource's own refusal, or its redirect, which the client does not follow.
            Ok(response) => {
                let status = response.status();
                (status, status.canonical_reason().unwrap_or("Error").to_owned(), None)
            }
            Err(failure) => {
                let details = self.logged(exchange, &failure);
                // The request listeners hear of it, but a download's failure is answered as it is: no answer of theirs
                // can take the place of its cookie.
                self.failed(exchange, &failure, &details, false);
                let reason = failure.status.canonical_reason().unwrap_or("Error");
                let text = match self.mode {
                    Mode::Development => format!("{reason}: {details}"),
                    _ => reason.to_owned(),
                };
                (failure.status, text, failure.allow)
            }
        };
        let text = failure_text(&text);
        let mut response = match cookie {
            Some(key) => {
                let value: String = utf8_percent_encode(&text, COOKIE_VALUE).collect();
                let mut response = Response::new(Body::empty());
                *response.status_mut() = StatusCode::NO_CONTENT;
                response.headers_mut().append(
                    SET_COOKIE,
                    outcome_cookie(key, &format!("{}:{value}", status.as_u16()), https, self.cookie_root()),
                );
                response
            }
            None => {
                let mut response = Response::new(Body::from(text));
                *response.status_mut() = status;
                response
                    .headers_mut()
                    .insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
                response
            }
        };
        let headers = response.headers_mut();
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        if let Some(allow) = allow {
            headers.insert(
                ALLOW,
                HeaderValue::from_str(&allow).expect("the allowed methods are ASCII"),
            );
        }
        (response, false)
    }

    /// The answer of an event that ordered `download` without the client (#179): the resource's, as an attachment, so
    /// the browser saves the file and stays on the page; a failure is answered as the event's would be, never as the
    /// file.
    pub(super) async fn scriptless_download(
        self: &Arc<Self>,
        exchange: &Exchange,
        download: ScriptlessDownload,
    ) -> Result<Response<Body>, Failure> {
        let mut response = self.redispatch(exchange, &download.url, download.instance).await?;
        if response.status().is_success() {
            attachment(response.headers_mut());
        } else {
            response.headers_mut().remove(CONTENT_DISPOSITION);
        }
        Ok(response)
    }
}

/// What is sealed of `ticket`: its format, then its fields.
fn write_ticket(ticket: &Ticket) -> postcard::Result<Vec<u8>> {
    postcard::to_extend(ticket, vec![TICKET_FORMAT])
}

/// The ticket [`write_ticket`] wrote: `410` for one of another format, as a server of another version writes in a
/// rolling deploy (#281), and for one of no format, whose first byte, of its expiry, is none.
fn read_ticket(payload: &[u8]) -> Result<Ticket, Failure> {
    match payload.split_first() {
        Some((&TICKET_FORMAT, fields)) => postcard::from_bytes(fields)
            .map_err(|error| Error::internal("a download's ticket does not read", error).into()),
        _ => Err(Error::new(
            ErrorKind::Expired,
            "the download's URL is of another version of the server",
        )
        .into()),
    }
}

/// Whether `ticket` may be used at `now` by a URL with `key`: `403` when the key is not the ticket's, as when the URL
/// of a blob has one or a frame's has none; `410` once it expired.
fn check_ticket(ticket: &Ticket, key: Option<&str>, now: u64) -> Result<(), Failure> {
    let keyed = match (ticket.mode, key) {
        (DownloadMode::Blob, None) => true,
        (DownloadMode::Blob, Some(_)) | (_, None) => false,
        (_, Some(key)) => security::same_bytes(key.as_bytes(), hex(&ticket.key).as_bytes()),
    };
    if !keyed {
        return Err(Error::new(ErrorKind::Forbidden, "the URL's key is not the ticket's").into());
    }
    if now >= ticket.expires {
        return Err(Error::new(ErrorKind::Expired, "the download's URL expired").into());
    }
    Ok(())
}

/// Makes the answer of `headers` an attachment, with its file's name when it had one: a download without the client
/// saves its file, and never shows it in place of the page.
fn attachment(headers: &mut HeaderMap) {
    let value = match headers.get(CONTENT_DISPOSITION).map(HeaderValue::to_str) {
        Some(Ok(value)) => {
            let (kind, rest) = value.split_once(';').unwrap_or((value, ""));
            if kind.trim().eq_ignore_ascii_case("attachment") {
                return;
            }
            if rest.is_empty() {
                "attachment".to_owned()
            } else {
                format!("attachment;{rest}")
            }
        }
        _ => "attachment".to_owned(),
    };
    headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&value).expect("a header's value stays one"),
    );
}

/// The cookie that tells the client how the download of key `key` went (#179): `value`, `200` or the failure's
/// `<status>:<text>`, for the whole application, its `root` path, `/` or its base path (#199), as the page that waits
/// may be at any of its paths; read by the client, so not `HttpOnly`; never sent to another site; gone in a minute, if
/// the client does not remove it first; `Secure` over HTTPS, and not over plain HTTP, where the browser would drop it.
fn outcome_cookie(key: &str, value: &str, https: bool, root: &str) -> HeaderValue {
    let secure = if https { "; Secure" } else { "" };
    let cookie = format!(
        "{DOWNLOAD_COOKIE_PREFIX}{key}={value}; Path={root}; Max-Age={COOKIE_MAX_AGE}; SameSite=Strict{secure}"
    );
    HeaderValue::from_str(&cookie).expect("a download's cookie is ASCII")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disposition(value: Option<&str>) -> String {
        let mut headers = HeaderMap::new();
        if let Some(value) = value {
            headers.insert(CONTENT_DISPOSITION, HeaderValue::from_str(value).unwrap());
        }
        attachment(&mut headers);
        headers[CONTENT_DISPOSITION].to_str().unwrap().to_owned()
    }

    #[test]
    fn without_the_client_a_download_is_an_attachment_with_its_name() {
        assert_eq!(disposition(None), "attachment");
        assert_eq!(disposition(Some("inline")), "attachment");
        assert_eq!(
            disposition(Some("inline; filename=\"a.pdf\"")),
            "attachment; filename=\"a.pdf\""
        );
        assert_eq!(
            disposition(Some("Attachment; filename=\"a.pdf\"")),
            "Attachment; filename=\"a.pdf\""
        );
        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_DISPOSITION,
            HeaderValue::from_bytes(b"inline; filename=\"\xe9.pdf\"").unwrap(),
        );
        attachment(&mut headers);
        assert_eq!(
            headers[CONTENT_DISPOSITION], "attachment",
            "a name that is not ASCII is left out"
        );
    }

    #[test]
    fn a_ticket_is_used_with_its_key_until_it_expires() {
        let ticket = |mode| Ticket {
            expires: 61_000,
            id: [1; 16],
            key: [0x3f, 0x1a, 0x9c, 0x0d, 0x5e, 0x7b, 0x24, 0x68],
            instance: 7,
            mode,
            url: "/orders?s=7f3a.5&r=table.csv".into(),
        };
        let status = |ticket: &Ticket, key, now| check_ticket(ticket, key, now).err().map(|failure| failure.status);
        let (blob, frame) = (ticket(DownloadMode::Blob), ticket(DownloadMode::Frame));

        assert_eq!(status(&blob, None, 1_000), None);
        assert_eq!(status(&frame, Some("3f1a9c0d5e7b2468"), 60_999), None);

        assert_eq!(
            status(&blob, Some("3f1a9c0d5e7b2468"), 1_000),
            Some(StatusCode::FORBIDDEN)
        );
        assert_eq!(status(&frame, None, 1_000), Some(StatusCode::FORBIDDEN));
        assert_eq!(
            status(&frame, Some("3f1a9c0d5e7b2469"), 1_000),
            Some(StatusCode::FORBIDDEN)
        );
        assert_eq!(
            status(&frame, Some("3F1A9C0D5E7B2468"), 1_000),
            Some(StatusCode::FORBIDDEN)
        );

        assert_eq!(status(&blob, None, 61_000), Some(StatusCode::GONE), "expired");
        assert_eq!(status(&frame, Some("3f1a9c0d5e7b2468"), 90_000), Some(StatusCode::GONE));
    }

    #[test]
    fn a_ticket_reads_as_it_was_and_one_of_another_format_has_expired() {
        let ticket = Ticket {
            expires: 1_764_892_800_000,
            id: [7; 16],
            key: [9; 8],
            instance: 77,
            mode: DownloadMode::NewWindow,
            url: "/orders?s=7f3a.5&r=table.csv".into(),
        };
        let written = write_ticket(&ticket).unwrap();
        let kept = crate::fixtures::kept(&format!("download-ticket-{TICKET_FORMAT}.bin"), &written);
        assert_eq!(
            written, kept,
            "a change to the ticket needs a new format, and a fixture of its own"
        );
        let read = read_ticket(&kept).unwrap_or_else(|_| panic!("the ticket reads"));
        assert_eq!(
            (read.expires, read.id, read.key, read.instance, read.mode, read.url),
            (
                ticket.expires,
                ticket.id,
                ticket.key,
                ticket.instance,
                ticket.mode,
                ticket.url
            )
        );

        let status = |payload: &[u8]| read_ticket(payload).err().map(|failure| failure.status);
        let newer = [&[TICKET_FORMAT + 1], &kept[1..]].concat();
        assert_eq!(status(&newer), Some(StatusCode::GONE), "a newer format");
        assert_eq!(status(&kept[1..]), Some(StatusCode::GONE), "before the formats");
    }

    #[test]
    fn the_outcome_cookie_is_secure_over_https_alone() {
        assert_eq!(
            outcome_cookie("3f1a9c0d5e7b2468", "200", true, "/"),
            "bails-download-3f1a9c0d5e7b2468=200; Path=/; Max-Age=60; SameSite=Strict; Secure"
        );
        assert_eq!(
            outcome_cookie("3f1a9c0d5e7b2468", "404:Not%20Found", false, "/"),
            "bails-download-3f1a9c0d5e7b2468=404:Not%20Found; Path=/; Max-Age=60; SameSite=Strict"
        );
        // Below the application's base path (#199).
        assert_eq!(
            outcome_cookie("3f1a9c0d5e7b2468", "200", true, "/shop"),
            "bails-download-3f1a9c0d5e7b2468=200; Path=/shop; Max-Age=60; SameSite=Strict; Secure"
        );
    }
}
