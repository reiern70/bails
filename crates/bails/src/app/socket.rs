//! The pages' WebSockets (#14): the handshake the application checks before anything is upgraded, the [`Socket`] it
//! hands the server's adapter, which carries the page's pushes from the hub and its events to the application, and
//! [`COOKIE_PATH`](crate::socket::COOKIE_PATH), which sets the cookies the answers to those events set.

use std::collections::VecDeque;
use std::fmt;
use std::future::{poll_fn, ready};
use std::sync::{Arc, Weak};
use std::task::{Context, Poll, Waker};

use bytes::Bytes;
use http::header::{
    ACCEPT, ALLOW, CACHE_CONTROL, CONNECTION, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, ORIGIN, SET_COOKIE,
    TRANSFER_ENCODING, UPGRADE,
};
use http::request::Parts;
use http::{Extensions, HeaderMap, HeaderValue, Method, Request, Response, StatusCode, Uri};
use http_body_util::BodyExt;
use serde::Deserialize;

use super::push::{Connection, Entry, Pulse, plain};
use super::routes::{EVENT_PARAM, RESOURCE_PARAM};
use super::{Inner, errors, security};
use crate::ajax::{AJAX_HEADER, ERROR_PAGE_HEADER, PROTOCOL_VERSION, TOKEN_FIELD};
use crate::lifecycle::OverSocket;
use crate::session::SessionCookies;
use crate::socket::{Accepted, COOKIE_FIELD, Close, Outgoing, Upgrades};
use crate::state::cookie;
use crate::{Body, BoxError, BoxFuture, ErrorKind};

/// The most events a socket keeps waiting while it handles one; the page sends one at a time.
const MAX_WAITING: usize = 8;

/// What a frame may hold besides the body of its event, which the application's body limit bounds: its URL and the
/// JSON around them.
const FRAME_OVERHEAD: usize = 8 * 1024;

/// The most of an error's text the frame that answers an event brings.
const MAX_ERROR_TEXT: usize = 1024;

/// The largest body of a request to [`COOKIE_PATH`](crate::socket::COOKIE_PATH).
const MAX_COOKIE_BODY: usize = 16 * 1024;

/// The frame that tells the page its events no longer go over the socket.
const EVENTS_OFF: &str = r#"{"events":false}"#;

/// An event the page sent: `{"event": 7, "url": "/people?e=people.action", "body": "bails-state=…&bails-token=…"}`,
/// the URL it would post to and the body it would post, as Ajax.
#[derive(Deserialize)]
struct EventFrame {
    event: u64,
    url: String,
    body: String,
}

/// An event handled: the frame of its answer, and the cookies the answer set.
struct Handled {
    frame: String,
    cookies: Vec<String>,
}

impl Handled {
    fn refused(re: u64, status: StatusCode) -> Self {
        Self {
            frame: error_frame(re, status, status.canonical_reason().unwrap_or("Error"), None, None),
            cookies: Vec::new(),
        }
    }
}

/// A page's WebSocket (#14), as the application took it: the frames to send to the page, its pushes and the answers
/// to its events, and the frames the page sent, its events. It runs on no runtime of its own: the server's adapter
/// polls [`poll_next`](Self::poll_next), or awaits [`next`](Self::next), and sends what it gives, and hands it each
/// text frame the page sends with [`receive`](Self::receive). Polling it also handles the events, one at a time, in
/// order, while the pushes keep coming. Dropped, it leaves the server's connections.
///
/// The frames are those of `docs/ajax-protocol.md`, "WebSocket": first `{"v":1,"events":true}`, then the pushes and
/// the answers.
pub struct Socket {
    inner: Weak<Inner>,
    connection: Connection,
    pulse: Pulse,
    /// The headers of the upgrade, those an event's request takes, with the socket's view of the cookies, which the
    /// answers to its events change.
    headers: HeaderMap,
    /// The cookies of [`headers`](Self::headers), in order.
    cookies: Vec<(String, String)>,
    /// The extensions of the upgrade, which an event's request takes.
    extensions: Extensions,
    /// Whether the page is asked to say when it is left (#1881).
    leave: bool,
    /// Whether the first frame was sent.
    greeted: bool,
    /// Whether the page's events may come over the socket.
    events: bool,
    /// The events received and not handled yet.
    received: VecDeque<EventFrame>,
    /// The event being handled.
    handling: Option<BoxFuture<'static, Handled>>,
    /// The frames to send first: an answer's, and the one that says events no longer go over the socket.
    out: VecDeque<String>,
    /// The push that ends the connection, held while an event is handled, so that its answer goes first.
    ending: Option<Arc<Entry>>,
    /// Whether the last frame was sent: the socket closes.
    finished: bool,
    waker: Option<Waker>,
    max_frame: usize,
    /// The names of the application's session cookies (#236, #199).
    names: SessionCookies,
}

impl Socket {
    /// The largest text frame, in bytes, the socket takes from the page: the application's body limit, and room for
    /// the event's URL. The adapter may refuse larger ones before it reads them whole, with [`Close::TOO_BIG`].
    pub fn max_frame(&self) -> usize {
        self.max_frame
    }

    /// Takes `text`, a text frame the page sent: an event, handled once those before it are. An error when the frame
    /// is not one, is too large, or comes while the socket keeps as many waiting as it may: the adapter closes the
    /// connection with it. For a binary frame, which the protocol has none of, it closes with [`Close::UNSUPPORTED`].
    pub fn receive(&mut self, text: &str) -> Result<(), Close> {
        if text.len() > self.max_frame {
            return Err(Close::TOO_BIG);
        }
        let event: EventFrame = serde_json::from_str(text).map_err(|_| Close::POLICY)?;
        if !self.events || self.received.len() >= MAX_WAITING {
            return Err(Close::POLICY);
        }
        self.received.push_back(event);
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
        Ok(())
    }

    /// The next frame to send to the page; `None` once the socket is done, when the adapter closes the connection.
    pub fn poll_next(&mut self, cx: &mut Context<'_>) -> Poll<Option<Outgoing>> {
        self.waker = Some(cx.waker().clone());
        if !self.greeted {
            self.greeted = true;
            self.pulse.sent();
            let leave = if self.leave { r#","leave":true"# } else { "" };
            let hello = format!(r#"{{"v":{PROTOCOL_VERSION},"events":{}{leave}}}"#, self.events);
            return Poll::Ready(Some(Outgoing::Text(hello)));
        }
        loop {
            if let Some(frame) = self.out.pop_front() {
                self.pulse.sent();
                return Poll::Ready(Some(Outgoing::Text(frame)));
            }
            if let Some(handling) = &mut self.handling {
                if let Poll::Ready(handled) = handling.as_mut().poll(cx) {
                    self.handling = None;
                    self.out.push_back(handled.frame);
                    if self.took(&handled.cookies) {
                        self.out.push_back(EVENTS_OFF.to_owned());
                    }
                    continue;
                }
            } else if let Some(event) = self.received.pop_front() {
                self.handling = Some(self.handle(event));
                continue;
            }
            if self.handling.is_none()
                && let Some(end) = self.ending.take()
            {
                self.finished = true;
                return Poll::Ready(Some(Outgoing::Text(push_frame(&end))));
            }
            if self.finished {
                return Poll::Ready(None);
            }
            let checked = self.pulse.poll_check(cx, &self.headers, &self.extensions);
            if let Poll::Ready(Some(pulsed)) = &checked {
                // The connection ends, or closes: what it sends last, if anything, comes next.
                self.connection.pulsed(pulsed);
            }
            if self.ending.is_none() && checked.is_ready() {
                match self.connection.poll_next(cx) {
                    Poll::Ready(Some(entry)) if entry.pushed.push.end && self.handling.is_some() => {
                        self.ending = Some(entry);
                        continue;
                    }
                    Poll::Ready(Some(entry)) => {
                        self.finished = entry.pushed.push.end;
                        self.pulse.sent();
                        return Poll::Ready(Some(Outgoing::Text(push_frame(&entry))));
                    }
                    // The page read too slowly: the socket closes, and the page connects again.
                    Poll::Ready(None) => return Poll::Ready(None),
                    Poll::Pending => {}
                }
            }
            return self.pulse.poll(cx).map(|()| Some(Outgoing::Ping));
        }
    }

    /// The next frame to send to the page, as [`poll_next`](Self::poll_next) gives it.
    pub async fn next(&mut self) -> Option<Outgoing> {
        poll_fn(|cx| self.poll_next(cx)).await
    }

    /// Handles `event`: the request it is, answered by the application as an Ajax request.
    fn handle(&self, event: EventFrame) -> BoxFuture<'static, Handled> {
        let re = event.event;
        let Some(inner) = self.inner.upgrade() else {
            return Box::pin(ready(Handled::refused(re, StatusCode::SERVICE_UNAVAILABLE)));
        };
        let request = match self.request(&inner, event) {
            Ok(request) => request,
            Err(status) => return Box::pin(ready(Handled::refused(re, status))),
        };
        let binding = security::cookie_binding(&self.headers, &self.names);
        Box::pin(async move {
            let (parts, body) = inner.answer(request).await.into_parts();
            let body = match body.collect().await {
                Ok(collected) => collected.to_bytes(),
                Err(never) => match never {},
            };
            let cookies: Vec<String> = parts
                .headers
                .get_all(SET_COOKIE)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .map(str::to_owned)
                .collect();
            let sealed = (!cookies.is_empty()).then(|| security::seal_cookies(&inner.secret, &binding, &cookies));
            let json = parts.status == StatusCode::OK
                && parts
                    .headers
                    .get(CONTENT_TYPE)
                    .is_some_and(|value| value.as_bytes().starts_with(b"application/json"));
            let frame = match std::str::from_utf8(&body) {
                Ok(answer) if json => match &sealed {
                    Some(sealed) => format!(
                        r#"{{"re":{re},"answer":{answer},"cookie":{}}}"#,
                        serde_json::Value::from(sealed.as_str())
                    ),
                    None => format!(r#"{{"re":{re},"answer":{answer}}}"#),
                },
                _ => {
                    let page = parts
                        .headers
                        .get(ERROR_PAGE_HEADER)
                        .and_then(|value| value.to_str().ok());
                    error_frame(
                        re,
                        parts.status,
                        &String::from_utf8_lossy(&body),
                        sealed.as_deref(),
                        page,
                    )
                }
            };
            Handled { frame, cookies }
        })
    }

    /// The Ajax request `event` stands for: a `POST` of its body to its URL, with the upgrade's headers and extensions
    /// and the socket's cookies. Only a page's events: `400` for another URL, `404` for one no page is mounted at, or
    /// one not below the application's base path (#199), which the request's URL is then without.
    fn request(&self, inner: &Inner, event: EventFrame) -> Result<Request<Body>, StatusCode> {
        let uri: Uri = event.url.parse().map_err(|_| StatusCode::BAD_REQUEST)?;
        if uri.scheme().is_some() || uri.authority().is_some() || !uri.path().starts_with('/') {
            return Err(StatusCode::BAD_REQUEST);
        }
        let uri = match &inner.base {
            Some(base) => base.strip_uri(&uri).ok_or(StatusCode::NOT_FOUND)?,
            None => uri,
        };
        let query = form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes());
        let (mut event_param, mut resource_param) = (false, false);
        for (name, _) in query {
            event_param |= name == EVENT_PARAM;
            resource_param |= name == RESOURCE_PARAM;
        }
        if !event_param || resource_param {
            return Err(StatusCode::BAD_REQUEST);
        }
        match inner.route_at(&uri) {
            Some(route) if !route.is_resource() => {}
            Some(_) => return Err(StatusCode::BAD_REQUEST),
            None => return Err(StatusCode::NOT_FOUND),
        }
        let mut request = Request::new(Body::from(event.body));
        *request.method_mut() = Method::POST;
        *request.uri_mut() = uri;
        *request.headers_mut() = self.headers.clone();
        *request.extensions_mut() = self.extensions.clone();
        if inner.listens() {
            // The request listeners hear that it is a message over the socket (#181).
            request.extensions_mut().insert(OverSocket);
        }
        let headers = request.headers_mut();
        headers.insert(AJAX_HEADER, HeaderValue::from_static("1"));
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded;charset=UTF-8"),
        );
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        Ok(request)
    }

    /// Takes the cookies an answer set into the socket's view of them, as the browser takes them once the page set
    /// them; whether the socket takes the page's events no longer, as the session is now carried in a cookie that
    /// other requests change too.
    fn took(&mut self, cookies: &[String]) -> bool {
        let mut off = false;
        for set in cookies {
            let mut attributes = set.split(';');
            let Some((name, value)) = attributes.next().and_then(|pair| pair.split_once('=')) else {
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            let gone = value.is_empty()
                || attributes.any(|attribute| {
                    let (key, age) = attribute.split_once('=').unwrap_or((attribute, ""));
                    key.trim().eq_ignore_ascii_case("max-age") && age.trim().parse::<i64>().is_ok_and(|age| age <= 0)
                });
            self.cookies.retain(|(own, _)| own != name);
            if !gone {
                self.cookies.push((name.to_owned(), value.to_owned()));
                if name == self.names.data() && self.events {
                    self.events = false;
                    off = true;
                }
            }
        }
        self.write_cookies();
        off
    }

    /// Writes the socket's view of the cookies into its headers.
    fn write_cookies(&mut self) {
        self.headers.remove(COOKIE);
        if self.cookies.is_empty() {
            return;
        }
        let line: Vec<String> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        if let Ok(value) = HeaderValue::from_str(&line.join("; ")) {
            self.headers.insert(COOKIE, value);
        }
    }
}

impl fmt::Debug for Socket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Socket")
            .field("connection", &self.connection)
            .field("events", &self.events)
            .field("waiting", &self.received.len())
            .finish_non_exhaustive()
    }
}

/// The frame of a push: `{"id":"…","push":{…}}`, without the id for the push that ends the connection.
fn push_frame(entry: &Entry) -> String {
    let id = &entry.pushed.id;
    if id.is_empty() {
        format!(r#"{{"push":{}}}"#, entry.json)
    } else {
        format!(
            r#"{{"id":{},"push":{}}}"#,
            serde_json::Value::from(id.as_str()),
            entry.json
        )
    }
}

/// The frame of an event that failed with `status`: `{"re":7,"error":403,"text":"Forbidden"}`, with the URL of its error
/// `page`, if it has one (#1138).
fn error_frame(re: u64, status: StatusCode, text: &str, sealed: Option<&str>, page: Option<&str>) -> String {
    let mut frame =
        serde_json::json!({ "re": re, "error": status.as_u16(), "text": errors::up_to(text, MAX_ERROR_TEXT) });
    if let Some(sealed) = sealed {
        frame["cookie"] = sealed.into();
    }
    if let Some(page) = page {
        frame["page"] = page.into();
    }
    frame.to_string()
}

/// Whether the request asks to be upgraded to a WebSocket.
fn asks_upgrade(headers: &HeaderMap) -> bool {
    let has = |name, token: &str| {
        headers
            .get_all(name)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .any(|item| item.trim().eq_ignore_ascii_case(token))
    };
    has(UPGRADE, "websocket") && has(CONNECTION, "upgrade")
}

impl Inner {
    /// Answers a request for [`SOCKET_PATH`](crate::socket::SOCKET_PATH): `101 Switching Protocols` with the page's
    /// [`Socket`] in its extensions, once the request passed the checks of a connection of server-sent events and
    /// brings `Origin`; otherwise its refusal.
    pub(crate) async fn socket(self: &Arc<Self>, mut parts: Parts) -> Response<Body> {
        if !self.push.sockets {
            return plain(StatusCode::NOT_FOUND, "Not Found");
        }
        if parts.method != Method::GET {
            let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response.headers_mut().insert(ALLOW, HeaderValue::from_static("GET"));
            return response;
        }
        if !asks_upgrade(&parts.headers) {
            let mut response = plain(StatusCode::UPGRADE_REQUIRED, "Upgrade Required");
            response
                .headers_mut()
                .insert(UPGRADE, HeaderValue::from_static("websocket"));
            return response;
        }
        if parts.extensions.remove::<Upgrades>().is_none() {
            return plain(StatusCode::NOT_IMPLEMENTED, "Not Implemented");
        }
        // Browsers send `Origin` with every handshake. A page of another site may open a socket to this one, and the
        // browser sends it this site's cookies: without `Origin`, its session could not be told from the page's own.
        if !parts.headers.contains_key(ORIGIN) {
            return plain(StatusCode::FORBIDDEN, "Forbidden");
        }
        let mut subscribed = match self.subscribed(&parts) {
            Ok(subscribed) => subscribed,
            Err(refused) => return refused,
        };
        subscribed.subscriber.socket = true;
        // A session the browser carries in a cookie sends its events by Ajax: other requests change that cookie.
        let events = cookie(&parts.headers, self.sessions.data_cookie()).is_none_or(str::is_empty);
        let (connection, pulse) = match self.connect(&parts, subscribed).await {
            Ok(connected) => connected,
            Err(refused) => return refused,
        };
        let cookies: Vec<(String, String)> = parts
            .headers
            .get_all(COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.split_once('='))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect();
        let mut headers = parts.headers;
        for name in [
            CONNECTION,
            UPGRADE,
            CONTENT_LENGTH,
            TRANSFER_ENCODING,
            CONTENT_TYPE,
            ACCEPT,
            COOKIE,
        ] {
            headers.remove(name);
        }
        for name in [
            "sec-websocket-key",
            "sec-websocket-version",
            "sec-websocket-extensions",
            "sec-websocket-protocol",
            "last-event-id",
        ] {
            headers.remove(name);
        }
        let mut socket = Socket {
            inner: Arc::downgrade(self),
            connection,
            pulse,
            headers,
            cookies,
            extensions: parts.extensions,
            leave: self.hub.heard.asks_to_leave(),
            greeted: false,
            events,
            received: VecDeque::new(),
            handling: None,
            out: VecDeque::new(),
            ending: None,
            finished: false,
            waker: None,
            max_frame: self.body_limit.saturating_add(FRAME_OVERHEAD),
            names: self.sessions.cookies.clone(),
        };
        socket.write_cookies();
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
        let headers = response.headers_mut();
        headers.insert(UPGRADE, HeaderValue::from_static("websocket"));
        headers.insert(CONNECTION, HeaderValue::from_static("upgrade"));
        response.extensions_mut().insert(Accepted::new(socket));
        response
    }

    /// Answers a request for [`COOKIE_PATH`](crate::socket::COOKIE_PATH): sets the cookies sealed in its field
    /// [`COOKIE_FIELD`] with `204 No Content`, when they were sealed for the session's cookies the request brings, in
    /// the last 30 seconds, and the request comes from the page's own site with the session's request token; otherwise
    /// it sets nothing.
    pub(crate) async fn cookies<B>(&self, parts: &Parts, body: B) -> Response<Body>
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<BoxError>,
    {
        if !self.push.sockets {
            return plain(StatusCode::NOT_FOUND, "Not Found");
        }
        if parts.method != Method::POST {
            let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response.headers_mut().insert(ALLOW, HeaderValue::from_static("POST"));
            return response;
        }
        if !security::is_same_origin(parts, &self.origins) {
            return plain(StatusCode::FORBIDDEN, "Forbidden");
        }
        let Some(session) = self.sessions.sent(&parts.headers).map(|sent| sent.id) else {
            return plain(StatusCode::FORBIDDEN, "Forbidden");
        };
        let body = match self.unread(parts, body).whole(MAX_COOKIE_BODY as u64).await {
            Ok(body) => body,
            Err(error) if error.kind() == ErrorKind::TimedOut => {
                return plain(StatusCode::REQUEST_TIMEOUT, "Request Timeout");
            }
            Err(_) => return plain(StatusCode::BAD_REQUEST, "Bad Request"),
        };
        let fields: Vec<(String, String)> = form_urlencoded::parse(&body).into_owned().collect();
        let field = |name: &str| {
            fields
                .iter()
                .find(|(own, _)| own == name)
                .map(|(_, value)| value.as_str())
        };
        if !field(TOKEN_FIELD).is_some_and(|token| security::is_request_token(&self.secret, &session, token)) {
            return plain(StatusCode::FORBIDDEN, "Forbidden");
        }
        let binding = security::cookie_binding(&parts.headers, &self.sessions.cookies);
        let Some(cookies) =
            field(COOKIE_FIELD).and_then(|sealed| security::open_cookies(&self.secret, &binding, sealed))
        else {
            return plain(StatusCode::FORBIDDEN, "Forbidden");
        };
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::NO_CONTENT;
        let headers = response.headers_mut();
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        for cookie in cookies {
            if let Ok(value) = HeaderValue::from_str(&cookie) {
                headers.append(SET_COOKIE, value);
            }
        }
        response
    }
}
