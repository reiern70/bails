//! The tester's side of server push (#13): the current page's connection, opened as the JavaScript client opens it, and
//! the pushes it brings, applied as the client applies them. The connection is one of server-sent events, or a
//! WebSocket ([`crate::socket`], #14).

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use bails::Body;
use bails::ajax::{EVENT_ATTRIBUTE_PREFIX, PROTOCOL_VERSION};
use bails::push::{
    DATA_FIELD, LAST_PARAM, MARK_META, MARK_PARAM, PUSH_ATTRIBUTE, PUSH_EVENT, PUSH_PATH, Push, TOKEN_PARAM,
    TOPIC_FIELD,
};
use bails::socket::SOCKET_META;
use http::header::{ACCEPT, CONTENT_TYPE};
use http::{Method, StatusCode};
use http_body::Body as _;
use scraper::{ElementRef, Html};

use crate::{Posted, Tester, leaves, markup, resolve};

/// How long [`Tester::receive`] waits for a push, and an event sent over a socket for its answer.
pub(crate) const WAIT: Duration = Duration::from_secs(5);

/// The current page's connection.
pub(crate) enum Connection {
    Events(Events),
    Socket(Box<crate::socket::Connection>),
}

impl Connection {
    /// The next push of what came so far, with its id.
    fn next_event(&mut self) -> Option<(Option<String>, String)> {
        match self {
            Self::Events(events) => events.next_event(),
            Self::Socket(socket) => socket.next_push(),
        }
    }

    /// Whether what came so far holds a push not received yet.
    fn has_event(&self) -> bool {
        match self {
            Self::Events(events) => events.has_event(),
            Self::Socket(socket) => socket.has_push(),
        }
    }

    /// Reads what the connection has now, without waiting; whether it brought anything or ended.
    fn read_now(&mut self) -> bool {
        match self {
            Self::Events(events) => events.read_now(),
            Self::Socket(socket) => socket.read_now(),
        }
    }

    /// Waits for what comes next; `false` when the connection ended.
    async fn read(&mut self) -> bool {
        match self {
            Self::Events(events) => events.read().await,
            Self::Socket(socket) => socket.read().await,
        }
    }

    /// Whether the connection ended.
    fn ended(&self) -> bool {
        match self {
            Self::Events(events) => events.ended,
            Self::Socket(socket) => socket.ended(),
        }
    }
}

/// Whether `event` has a name, as the one that asks the page to say when it is left (#1881), and so is no push.
fn is_named(event: &str) -> bool {
    event.lines().any(|line| line.starts_with("event:"))
}

/// A connection of server-sent events: its events as they come.
pub(crate) struct Events {
    body: Pin<Box<Body>>,
    /// What came of the body and was not read yet.
    text: String,
    /// Whether the body ended.
    ended: bool,
}

impl Events {
    /// The next push of the events read so far, with its id.
    fn next_event(&mut self) -> Option<(Option<String>, String)> {
        loop {
            let end = self.text.find("\n\n")?;
            let event: String = self.text.drain(..end + 2).collect();
            if is_named(&event) {
                continue;
            }
            let mut id = None;
            let mut data: Option<String> = None;
            for line in event.lines() {
                if let Some(value) = line.strip_prefix("id:") {
                    id = Some(value.trim_start().to_owned());
                } else if let Some(value) = line.strip_prefix("data:") {
                    let value = value.strip_prefix(' ').unwrap_or(value);
                    match &mut data {
                        Some(data) => {
                            data.push('\n');
                            data.push_str(value);
                        }
                        None => data = Some(value.to_owned()),
                    }
                }
            }
            if let Some(data) = data {
                return Some((id, data));
            }
        }
    }

    /// Whether the events read so far hold a push not received yet.
    fn has_event(&self) -> bool {
        let mut events: Vec<&str> = self.text.split("\n\n").collect();
        // What follows the last blank line is an event not whole yet.
        events.pop();
        events
            .iter()
            .any(|event| !is_named(event) && event.lines().any(|line| line.starts_with("data:")))
    }

    /// Reads what the body has now, without waiting; whether it brought anything or ended.
    fn read_now(&mut self) -> bool {
        let mut read = false;
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        while !self.ended {
            match self.body.as_mut().poll_frame(&mut cx) {
                Poll::Ready(Some(Ok(frame))) => {
                    if let Ok(data) = frame.into_data() {
                        self.text.push_str(&String::from_utf8_lossy(&data));
                        read = true;
                    }
                }
                Poll::Ready(Some(Err(never))) => match never {},
                Poll::Ready(None) => {
                    self.ended = true;
                    read = true;
                }
                Poll::Pending => break,
            }
        }
        read
    }

    /// Waits for the next frame of the body; `false` when it ended.
    async fn read(&mut self) -> bool {
        if self.ended {
            return false;
        }
        match poll_fn(|cx| self.body.as_mut().poll_frame(cx)).await {
            Some(Ok(frame)) => {
                if let Ok(data) = frame.into_data() {
                    self.text.push_str(&String::from_utf8_lossy(&data));
                }
                true
            }
            Some(Err(never)) => match never {},
            None => {
                self.ended = true;
                false
            }
        }
    }
}

/// What opening a connection answered.
pub(crate) struct Opened {
    pub(crate) status: StatusCode,
    pub(crate) connection: Option<Events>,
}

impl Tester {
    /// Opens the current page's connection, through which it gets what the server pushes (#13), as the JavaScript
    /// client opens it: when the page has elements subscribed to topics, with their tokens, the page's mark and the id
    /// of the last push the tester got, if any, so the server sends first what was pushed to the page since it began
    /// to render, or since that push (#139). [`receive`](Self::receive) waits for the pushes and applies them; when
    /// the server no longer keeps one the page wanted, or the access rule refuses the page's connection, the first is one
    /// that reloads the page. A connection opened
    /// before is closed first.
    ///
    /// When the application takes WebSockets (#14), and so the page has the `<meta name="bails-socket">` element, the
    /// connection is a socket, as the client opens it, unless [`set_websocket`](Self::set_websocket) says otherwise:
    /// the page's events go over it then, as [`events_by_socket`](Self::events_by_socket) tells, and are answered as by
    /// Ajax. When the server refuses the socket, the tester connects with server-sent events, as the client does.
    ///
    /// # Panics
    ///
    /// When the page subscribes to no topic, or the server refuses the connection.
    #[track_caller]
    pub fn connect(&mut self) -> impl Future<Output = &mut Self> {
        let tokens = self.push_tokens();
        if tokens.is_empty() {
            self.fail(format_args!(
                "the current page subscribes to no topic: none of its elements has {PUSH_ATTRIBUTE}"
            ));
        }
        self.push = None;
        let since = Since {
            mark: self.push_mark(),
            last: self.push_last.clone(),
        };
        let socket = self.websocket && markup::meta(self.html(), SOCKET_META).is_some();
        async move {
            // When the socket does not open, server-sent events, as the client falls back to them.
            if socket && let Ok(connection) = self.open_socket(&tokens, &since).await {
                self.push = Some(Connection::Socket(Box::new(connection)));
                return self;
            }
            let opened = self.open_push(&tokens, &since).await;
            match opened.connection {
                Some(connection) => self.push = Some(Connection::Events(connection)),
                None => panic!("the server refused the page's connection: {}", opened.status),
            }
            self
        }
    }

    /// Closes the current page's connection, as the client does when the page goes. What is pushed until the
    /// tester [connects](Self::connect) again, the server keeps for a while, and sends then. The application's
    /// [connection listeners](bails::AppBuilder::connection_listener) hear that the page left once its
    /// [`push_grace`](bails::AppBuilder::push_grace) is over, which a test need not wait for (#1883):
    /// `tester.app().sweep_connections_after(Duration::from_secs(15))`.
    pub fn disconnect(&mut self) -> &mut Self {
        self.push = None;
        self
    }

    /// Waits for the next push to the current page, at most five seconds, and applies it as the client does (#13):
    /// `redirect` or `reload`, which the tester follows; then the scripts and style sheets, the updates and the focus;
    /// then the topics it fires, whose subscribed elements with a handler send their events, by Ajax, in order. The
    /// push is [`pushed`](Self::pushed) then, with its calls and messages; the Ajax answer of the last event it fired is
    /// [`ajax_answer`](Self::ajax_answer). A push that ends the connection closes it.
    ///
    /// # Panics
    ///
    /// When the tester has no connection open, nothing is pushed in time, or the connection ends first.
    #[track_caller]
    pub fn receive(&mut self) -> impl Future<Output = &mut Self> {
        if self.push.is_none() {
            self.fail(format_args!("the tester has no connection open: connect first"));
        }
        async move {
            let push = loop {
                let connection = self.push.as_mut().expect("a connection is open");
                if let Some((id, data)) = connection.next_event() {
                    if let Some(id) = id.filter(|id| !id.is_empty()) {
                        self.push_last = Some(id);
                    }
                    break serde_json::from_str::<Push>(&data)
                        .unwrap_or_else(|error| panic!("the server pushed no push of the protocol: {error}\n{data}"));
                }
                match tokio::time::timeout(WAIT, connection.read()).await {
                    Ok(true) => {}
                    Ok(false) => panic!("the connection ended, and nothing more was pushed"),
                    Err(_) => panic!("nothing was pushed in {WAIT:?}"),
                }
            };
            self.apply_push(push).await;
            self
        }
    }

    /// Asserts that nothing was pushed to the current page that the tester has not received yet: what the server sent
    /// so far, without waiting.
    ///
    /// # Panics
    ///
    /// When the tester has no connection open, or something was pushed.
    #[track_caller]
    pub fn assert_no_push(&mut self) -> &mut Self {
        let Some(connection) = self.push.as_mut() else {
            self.fail(format_args!("the tester has no connection open: connect first"));
        };
        connection.read_now();
        if let Some((_, data)) = connection.next_event() {
            panic!("something was pushed: {data}");
        }
        self
    }

    /// Whether the current page's connection is open: it ends with a push that says so, as when the session ended.
    pub fn is_connected(&mut self) -> bool {
        let Some(connection) = self.push.as_mut() else {
            return false;
        };
        connection.read_now();
        if connection.ended() && !connection.has_event() {
            self.push = None;
            return false;
        }
        true
    }

    /// The last push the tester [received](Self::receive), as the server wrote it: its calls, in its
    /// [`answer`](Push::answer), and its messages for the page's scripts.
    pub fn pushed(&self) -> Option<&Push> {
        self.pushed.as_ref()
    }

    /// The current page's push mark (#139), when it has one.
    fn push_mark(&self) -> Option<String> {
        let document = Html::parse_document(self.html());
        document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .find(|element| element.value().name() == "meta" && element.value().attr("name") == Some(MARK_META))
            .and_then(|meta| meta.value().attr("content"))
            .map(str::to_owned)
    }

    /// The tokens of the current page's subscriptions, each once, in the order of the page.
    pub(crate) fn push_tokens(&self) -> Vec<String> {
        let document = Html::parse_document(self.html());
        let mut tokens: Vec<String> = Vec::new();
        for element in document.tree.nodes().filter_map(ElementRef::wrap) {
            for token in element
                .value()
                .attr(PUSH_ATTRIBUTE)
                .unwrap_or_default()
                .split_ascii_whitespace()
            {
                if !tokens.iter().any(|own| own == token) {
                    tokens.push(token.to_owned());
                }
            }
        }
        tokens
    }

    /// Opens a connection with `tokens`, `since` the page's mark and its last push.
    pub(crate) async fn open_push(&mut self, tokens: &[String], since: &Since) -> Opened {
        let url = format!("{}{PUSH_PATH}?{}", self.base(), push_query(tokens, since));
        let request = self
            .request(Method::GET, &url)
            .header(ACCEPT, "text/event-stream")
            .body(Body::empty())
            .unwrap_or_else(|error| panic!("cannot open a connection at `{url}`: {error}"));
        let (parts, body) = self.call(request).await;
        let events = parts
            .headers
            .get(CONTENT_TYPE)
            .is_some_and(|value| value.as_bytes().starts_with(b"text/event-stream"));
        let connection = (parts.status == StatusCode::OK && events).then(|| Events {
            body: Box::pin(body),
            text: String::new(),
            ended: false,
        });
        Opened {
            status: parts.status,
            connection,
        }
    }

    /// Applies `push` to the current page, as the client does.
    async fn apply_push(&mut self, push: Push) {
        if push.answer.version != PROTOCOL_VERSION {
            panic!(
                "the push is of version {} of the protocol, not {PROTOCOL_VERSION}",
                push.answer.version
            );
        }
        self.ajax = None;
        self.redirects.clear();
        self.pushed = Some(push.clone());
        if push.end {
            self.push = None;
        }
        let page = self.current().url.clone();
        self.left = None;
        if let Some(location) = &push.answer.redirect {
            self.push = None;
            if leaves(location) {
                // Another site's page (#372): the tester does not follow it.
                self.left = Some(location.clone());
                self.redirects.push(location.clone());
            } else {
                self.redirected(resolve(&page, location)).await;
            }
            return;
        }
        if push.answer.reload {
            self.push = None;
            self.navigate(Method::GET, page, None).await;
            return;
        }
        let mut answer = push.answer.clone();
        answer.state = None;
        answer.url = None;
        answer.mark = None;
        self.apply(&answer);
        for fire in &push.fire {
            for url in self.push_handlers(fire.topic.as_str()) {
                let mut fields = match self.tokens() {
                    Ok(tokens) => tokens,
                    Err(why) => panic!("cannot send the push of `{}`: {why}", fire.topic),
                };
                fields.push((TOPIC_FIELD.to_owned(), fire.topic.to_string()));
                if !fire.data.is_null() {
                    fields.push((DATA_FIELD.to_owned(), fire.data.to_string()));
                }
                self.post_event(url, Posted::form(&fields)).await;
            }
        }
    }

    /// The event URLs of the elements of the current page subscribed to `topic` with a handler, in the order of the
    /// page.
    fn push_handlers(&self, topic: &str) -> Vec<String> {
        let document = Html::parse_document(self.html());
        let attribute = format!("{EVENT_ATTRIBUTE_PREFIX}{PUSH_EVENT}");
        document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .filter(|element| {
                element
                    .value()
                    .attr(PUSH_ATTRIBUTE)
                    .unwrap_or_default()
                    .split_ascii_whitespace()
                    .any(|token| token.split('~').next() == Some(topic))
            })
            .filter_map(|element| element.value().attr(&attribute).map(str::to_owned))
            .collect()
    }
}

/// Where a page's connection starts (#139): the page's mark, and the id of the last push it got.
pub(crate) struct Since {
    pub(crate) mark: Option<String>,
    pub(crate) last: Option<String>,
}

/// The query of a page's connection: its `tokens`, and where it starts.
pub(crate) fn push_query(tokens: &[String], since: &Since) -> String {
    let mut query = form_urlencoded::Serializer::new(String::new());
    for token in cut_tokens(tokens) {
        query.append_pair(TOKEN_PARAM, &token);
    }
    if let Some(mark) = &since.mark {
        query.append_pair(MARK_PARAM, mark);
    }
    if let Some(last) = &since.last {
        query.append_pair(LAST_PARAM, last);
    }
    query.finish()
}

/// The tokens as the client writes them into the URL (#1013): those of the same page, mount and parameters together, the
/// first whole and the others cut to `<topic>~<signature>`.
fn cut_tokens(tokens: &[String]) -> Vec<String> {
    let mut pages: Vec<(&str, Vec<String>)> = Vec::new();
    for token in tokens {
        let parts = token
            .split_once('~')
            .and_then(|(topic, rest)| rest.rsplit_once('~').map(|(page, mac)| (topic, page, mac)));
        let (topic, page, mac) = parts.unwrap_or_else(|| panic!("`{token}` is no push token"));
        match pages.iter_mut().find(|(own, _)| *own == page) {
            Some((_, same)) => same.push(format!("{topic}~{mac}")),
            None => pages.push((page, vec![token.clone()])),
        }
    }
    pages.into_iter().flat_map(|(_, tokens)| tokens).collect()
}
