//! The tester's side of WebSockets (#14): the current page's socket, opened as the JavaScript client opens it, in
//! memory, with the [`Socket`] the application gives a server's adapter; the pushes it brings, and the answers to the
//! events the page sends over it.

use std::collections::VecDeque;
use std::task::{Context, Poll, Waker};

use bails::Body;
use bails::ajax::{PROTOCOL_VERSION, TOKEN_FIELD};
use bails::socket::{Accepted, COOKIE_FIELD, COOKIE_PATH, Outgoing, SOCKET_PATH, Socket, Upgrades};
use http::header::{CONNECTION, ORIGIN, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, UPGRADE};
use http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::push::{Since, WAIT, push_query};
use crate::{ORIGIN_URL, Posted, Tester};

/// The key of the handshake: the one of RFC 6455's example, as the server's adapter, not the application, answers it.
const HANDSHAKE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";

/// The current page's socket: the pushes and the answers that came and were not read yet.
pub(crate) struct Connection {
    socket: Socket,
    /// The pushes not received yet, each with its id.
    pushes: VecDeque<(Option<String>, String)>,
    /// The answers to the events sent, not read yet.
    replies: VecDeque<Value>,
    /// Whether the socket sent its first frame.
    greeted: bool,
    /// Whether the socket takes the page's events.
    events: bool,
    /// Whether the socket closed.
    ended: bool,
    /// The number of the last event sent.
    sent: u64,
}

/// What the socket answered to an event.
pub(crate) enum Reply {
    /// The Ajax answer, and the cookies it set, sealed.
    Answer(Value, Option<String>),
    /// The status the request would have had, its text, and the URL of its error page, if it has one.
    Error(StatusCode, String, Option<String>),
}

impl Connection {
    fn new(socket: Socket) -> Self {
        Self {
            socket,
            pushes: VecDeque::new(),
            replies: VecDeque::new(),
            greeted: false,
            events: false,
            ended: false,
            sent: 0,
        }
    }

    /// The next push that came, with its id.
    pub(crate) fn next_push(&mut self) -> Option<(Option<String>, String)> {
        self.pushes.pop_front()
    }

    /// Whether a push came that was not received yet.
    pub(crate) fn has_push(&self) -> bool {
        !self.pushes.is_empty()
    }

    /// Whether the socket closed.
    pub(crate) fn ended(&self) -> bool {
        self.ended
    }

    /// Whether the socket is open: it sent its first frame, and did not close.
    pub(crate) fn open(&self) -> bool {
        self.greeted && !self.ended
    }

    /// Whether the page's events go over the socket: it is open, and takes them.
    pub(crate) fn events(&self) -> bool {
        self.open() && self.events
    }

    /// Takes what the socket sends now, without waiting; whether it sent anything or closed.
    pub(crate) fn read_now(&mut self) -> bool {
        let mut cx = Context::from_waker(Waker::noop());
        let mut read = false;
        while !self.ended {
            match self.socket.poll_next(&mut cx) {
                Poll::Ready(frame) => {
                    self.take(frame);
                    read = true;
                }
                Poll::Pending => break,
            }
        }
        read
    }

    /// Waits for the socket's next frame; `false` when it closed.
    pub(crate) async fn read(&mut self) -> bool {
        if self.ended {
            return false;
        }
        let frame = self.socket.next().await;
        self.take(frame);
        !self.ended
    }

    /// Sends an event, `url` and `body` as the Ajax request would post them, and waits for its answer, at most five
    /// seconds; the pushes that come first wait to be received.
    pub(crate) async fn send(&mut self, url: &str, body: &str) -> Reply {
        self.sent += 1;
        let re = self.sent;
        let frame = json!({ "event": re, "url": url, "body": body }).to_string();
        if let Err(close) = self.socket.receive(&frame) {
            panic!(
                "the socket refused the event to `{url}` and closed ({}: {})",
                close.code, close.reason
            );
        }
        loop {
            if let Some(at) = self.replies.iter().position(|reply| reply["re"] == re) {
                let reply = self.replies.remove(at).expect("the reply is there");
                return match reply.get("error").and_then(Value::as_u64) {
                    Some(status) => {
                        let status = u16::try_from(status)
                            .ok()
                            .and_then(|status| StatusCode::from_u16(status).ok())
                            .unwrap_or_else(|| panic!("the socket answered `{url}` with no status: {reply}"));
                        let text = reply["text"].as_str().unwrap_or_default().to_owned();
                        let page = reply.get("page").and_then(Value::as_str).map(str::to_owned);
                        Reply::Error(status, text, page)
                    }
                    None => {
                        let cookie = reply.get("cookie").and_then(Value::as_str).map(str::to_owned);
                        let answer = reply
                            .get("answer")
                            .cloned()
                            .unwrap_or_else(|| panic!("the socket answered `{url}` with no answer: {reply}"));
                        Reply::Answer(answer, cookie)
                    }
                };
            }
            match tokio::time::timeout(WAIT, self.read()).await {
                Ok(true) => {}
                Ok(false) => panic!("the socket closed before it answered the event to `{url}`"),
                Err(_) => panic!("the socket did not answer the event to `{url}` in {WAIT:?}"),
            }
        }
    }

    /// Takes a frame the socket sent: its first, a push, an answer, or the end of its events; `None` when it closed.
    fn take(&mut self, frame: Option<Outgoing>) {
        let text = match frame {
            Some(Outgoing::Text(text)) => text,
            // The browser answers the heartbeat by itself.
            Some(Outgoing::Ping) => return,
            None => {
                self.ended = true;
                return;
            }
        };
        let frame: Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("the socket sent what is not JSON: {error}\n{text}"));
        if !self.greeted {
            if frame["v"] != PROTOCOL_VERSION {
                panic!("the socket is not of version {PROTOCOL_VERSION} of the protocol: {text}");
            }
            self.greeted = true;
            self.events = frame["events"] == true;
        } else if let Some(push) = frame.get("push") {
            let id = frame.get("id").and_then(Value::as_str).map(str::to_owned);
            self.pushes.push_back((id, push.to_string()));
        } else if frame.get("re").is_some() {
            self.replies.push_back(frame);
        } else if frame["events"] == false {
            self.events = false;
        } else {
            panic!("the socket sent a frame of no kind of the protocol: {text}");
        }
    }
}

impl Tester {
    /// Opens a socket with `tokens`, `since` the page's mark and its last push, as the client opens it, with the
    /// handshake of a browser and the [`Upgrades`] a server's adapter puts into the request; the status of its refusal.
    pub(crate) async fn open_socket(&mut self, tokens: &[String], since: &Since) -> Result<Connection, StatusCode> {
        let url = format!("{}{SOCKET_PATH}?{}", self.base(), push_query(tokens, since));
        let mut request = self
            .request(Method::GET, &url)
            .header(ORIGIN, ORIGIN_URL)
            .header(CONNECTION, "Upgrade")
            .header(UPGRADE, "websocket")
            .header(SEC_WEBSOCKET_VERSION, "13")
            .header(SEC_WEBSOCKET_KEY, HANDSHAKE_KEY)
            .body(Body::empty())
            .unwrap_or_else(|error| panic!("cannot open a socket at `{url}`: {error}"));
        request.extensions_mut().insert(Upgrades);
        let (parts, _) = self.call(request).await;
        let socket = (parts.status == StatusCode::SWITCHING_PROTOCOLS)
            .then(|| parts.extensions.get::<Accepted>().and_then(Accepted::take))
            .flatten()
            .ok_or(parts.status)?;
        let mut connection = Connection::new(socket);
        connection.read_now();
        Ok(connection)
    }

    /// Sends the event `body` to `url` over the current page's socket, when the page has one that takes its events and
    /// `body` is a form without files: the socket's reply, after the cookies it brings are set as the client sets them,
    /// through [`COOKIE_PATH`]. `None` when the event goes by Ajax.
    pub(crate) async fn send_by_socket(&mut self, url: &str, body: &Posted) -> Option<Reply> {
        if !body.content_type.starts_with("application/x-www-form-urlencoded") {
            return None;
        }
        let Some(crate::push::Connection::Socket(socket)) = &mut self.push else {
            return None;
        };
        socket.read_now();
        if !socket.events() {
            return None;
        }
        let text = String::from_utf8_lossy(&body.bytes).into_owned();
        let reply = socket.send(url, &text).await;
        if let Reply::Answer(_, Some(sealed)) = &reply {
            self.set_cookies(sealed).await;
        }
        Some(reply)
    }

    /// Whether the current page's events go over its socket (#14): it has one open that takes them, which it does
    /// unless the browser carries the session in a cookie, as
    /// [`SealedSessionStore`](bails::SealedSessionStore) keeps it. A form's submit with files goes by Ajax still.
    pub fn events_by_socket(&mut self) -> bool {
        match &mut self.push {
            Some(crate::push::Connection::Socket(socket)) => {
                socket.read_now();
                socket.events()
            }
            _ => false,
        }
    }

    /// Sets the cookies a socket's answer brought, `sealed`, through [`COOKIE_PATH`], as the client does.
    async fn set_cookies(&mut self, sealed: &str) {
        let token = match self.tokens() {
            Ok(tokens) => tokens.into_iter().find(|(name, _)| name == TOKEN_FIELD),
            Err(why) => panic!("cannot set the cookies of the socket's answer: {why}"),
        };
        let Some((_, token)) = token else {
            panic!("cannot set the cookies of the socket's answer: the page has no request token");
        };
        let fields = [
            (COOKIE_FIELD.to_owned(), sealed.to_owned()),
            (TOKEN_FIELD.to_owned(), token),
        ];
        let url = format!("{}{COOKIE_PATH}", self.base());
        let (status, _, body) = self.send(&Method::POST, &url, Some(Posted::form(&fields)), false).await;
        if status != StatusCode::NO_CONTENT {
            panic!(
                "the cookies of the socket's answer were not set: {status}\n{}",
                String::from_utf8_lossy(&body)
            );
        }
    }
}
