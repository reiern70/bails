//! The connections the pages receive their pushes through (#13): the hub that holds this server's and hands each push
//! the bus brings to those it is for, and the server-sent events of [`PUSH_PATH`].
//!
//! A connection is a [`Connection`]: a queue of the pushes for one page, which the hub fills and the transport empties.
//! Server-sent events write each as an event; WebSockets (#14) can write them as messages.

use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderMap, HeaderValue, Method, Response, StatusCode};
use http_body::Frame;

use super::{Inner, security};
use crate::push::{Audience, LAST_PARAM, PageKey, Push, Pushed, TOKEN_PARAM, Timer, Topic};
use crate::{Body, BoxFuture, InstanceId, SessionId, SessionKey};

/// The most pushes a connection keeps waiting for its page to read them: past it, the page is too slow, or gone, and
/// the connection ends, so the page connects again and gets what it missed.
const MAX_WAITING: usize = 1024;

/// The most subscriptions a page's connection may name.
const MAX_TOKENS: usize = 64;

/// A push as the hub keeps it: what it is, and its JSON, written once for every connection.
pub(crate) struct Entry {
    pub(crate) pushed: Arc<Pushed>,
    pub(crate) json: Arc<str>,
}

impl Entry {
    /// The push that ends a connection, made by this server for it alone: it has no id.
    fn end() -> Self {
        Self::new(Arc::new(Pushed {
            id: String::new(),
            to: Audience::Page(PageKey::new(String::new())),
            push: Push::end(),
        }))
    }

    fn new(pushed: Arc<Pushed>) -> Self {
        let json = serde_json::to_string(&pushed.push).expect("a push is JSON");
        Self {
            pushed,
            json: json.into(),
        }
    }
}

/// Who a connection is: its session, its page and the topics it subscribes to.
pub(crate) struct Subscriber {
    pub(crate) session: SessionKey,
    pub(crate) page: PageKey,
    pub(crate) topics: HashSet<Topic>,
}

impl Subscriber {
    fn wants(&self, to: &Audience) -> bool {
        match to {
            Audience::Topic(topic) => self.topics.contains(topic),
            Audience::Session(session) => *session == self.session,
            Audience::Page(page) => *page == self.page,
        }
    }
}

/// This server's connections, and the last pushes the bus brought, for those that connect again.
pub(crate) struct Hub {
    state: Mutex<HubState>,
    per_session: usize,
    per_server: usize,
    replay: usize,
}

#[derive(Default)]
struct HubState {
    next: u64,
    connections: HashMap<u64, Held>,
    recent: VecDeque<Arc<Entry>>,
}

struct Held {
    subscriber: Subscriber,
    mailbox: Arc<Mailbox>,
}

/// Why the hub takes no new connection.
pub(crate) struct Full;

impl Hub {
    pub(crate) fn new(per_session: usize, per_server: usize, replay: usize) -> Self {
        Self {
            state: Mutex::default(),
            per_session,
            per_server,
            replay,
        }
    }

    fn lock(&self) -> MutexGuard<'_, HubState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hands `pushed` to the connections it is for, and keeps it for those that connect again.
    pub(crate) fn deliver(&self, pushed: Arc<Pushed>) {
        let entry = Arc::new(Entry::new(pushed));
        let mut state = self.lock();
        if self.replay > 0 {
            if state.recent.len() == self.replay {
                state.recent.pop_front();
            }
            state.recent.push_back(Arc::clone(&entry));
        }
        let mut gone = Vec::new();
        for (id, held) in &state.connections {
            if held.subscriber.wants(&entry.pushed.to) && !held.mailbox.put(Arc::clone(&entry)) {
                gone.push(*id);
            }
        }
        for id in gone {
            state.connections.remove(&id);
        }
    }

    /// A connection of `subscriber`, which gets first what the hub kept after the push `last`, when it kept that one.
    /// Past the session's limit, its oldest connection ends; past the server's, none is made.
    pub(crate) fn connect(self: &Arc<Self>, subscriber: Subscriber, last: Option<&str>) -> Result<Connection, Full> {
        let mut state = self.lock();
        let mut session: Vec<u64> = state
            .connections
            .iter()
            .filter(|(_, held)| held.subscriber.session == subscriber.session)
            .map(|(id, _)| *id)
            .collect();
        session.sort_unstable();
        let over = (session.len() + 1).saturating_sub(self.per_session);
        for id in session.into_iter().take(over) {
            if let Some(held) = state.connections.remove(&id) {
                held.mailbox.end();
            }
        }
        if state.connections.len() >= self.per_server {
            return Err(Full);
        }
        let mailbox = Arc::new(Mailbox::default());
        if let Some(last) = last
            && let Some(at) = state.recent.iter().position(|entry| entry.pushed.id == last)
        {
            for entry in state.recent.iter().skip(at + 1) {
                if subscriber.wants(&entry.pushed.to) {
                    mailbox.put(Arc::clone(entry));
                }
            }
        }
        let id = state.next;
        state.next += 1;
        state.connections.insert(
            id,
            Held {
                subscriber,
                mailbox: Arc::clone(&mailbox),
            },
        );
        Ok(Connection {
            hub: Arc::downgrade(self),
            id,
            mailbox,
        })
    }

    /// How many connections the hub holds.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.lock().connections.len()
    }
}

impl fmt::Debug for Hub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.lock();
        f.debug_struct("Hub")
            .field("connections", &state.connections.len())
            .field("recent", &state.recent.len())
            .finish()
    }
}

/// The pushes waiting for one connection.
#[derive(Default)]
struct Mailbox {
    state: Mutex<MailboxState>,
}

#[derive(Default)]
struct MailboxState {
    waiting: VecDeque<Arc<Entry>>,
    ended: bool,
    waker: Option<Waker>,
}

impl Mailbox {
    fn lock(&self) -> MutexGuard<'_, MailboxState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts `entry` in; `false` when the connection ended, now or before. A push that ends the connection ends it.
    fn put(&self, entry: Arc<Entry>) -> bool {
        let mut state = self.lock();
        if state.ended {
            return false;
        }
        let ends = entry.pushed.push.end;
        if state.waiting.len() >= MAX_WAITING {
            state.waiting.clear();
            state.ended = true;
        } else {
            state.waiting.push_back(entry);
            state.ended = ends;
        }
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
        !state.ended
    }

    /// Ends the connection, after what waits: with a push that says so, so the page does not connect again.
    fn end(&self) {
        let mut state = self.lock();
        if !state.ended {
            state.waiting.push_back(Arc::new(Entry::end()));
            state.ended = true;
        }
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    }

    fn poll_next(&self, cx: &mut Context<'_>) -> Poll<Option<Arc<Entry>>> {
        let mut state = self.lock();
        if let Some(entry) = state.waiting.pop_front() {
            return Poll::Ready(Some(entry));
        }
        if state.ended {
            return Poll::Ready(None);
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// One page's connection to this server: the pushes for it, in order, until it ends. Dropped, it leaves the hub.
pub(crate) struct Connection {
    hub: Weak<Hub>,
    id: u64,
    mailbox: Arc<Mailbox>,
}

impl Connection {
    /// The next push for the page; `None` once the connection ended.
    pub(crate) fn poll_next(&self, cx: &mut Context<'_>) -> Poll<Option<Arc<Entry>>> {
        self.mailbox.poll_next(cx)
    }

    /// Ends the connection with a push that says so, after what waits.
    pub(crate) fn end(&self) {
        self.mailbox.end();
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.lock().connections.remove(&self.id);
        }
    }
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Whether the session a connection was made for lives still.
type Check = BoxFuture<'static, bool>;

/// What a page's connection checks, apart from its pushes, for both transports: a heartbeat when nothing was sent for
/// a while, so proxies keep it open and the server finds those that broke; and at each, whether the page's session
/// lives still, when the store kept it when the page rendered.
pub(crate) struct Pulse {
    beat: Option<Beat>,
    check: Option<Check>,
    /// The application, which checks the session, when the store kept it when the page rendered.
    checker: Option<Weak<Inner>>,
}

/// What a [`Pulse`] found.
pub(crate) enum Pulsed {
    /// A heartbeat is due.
    Beat,
    /// The session is gone: the connection ends.
    Gone,
}

impl Pulse {
    pub(crate) fn new(timer: Option<Timer>, interval: Duration, checker: Option<Weak<Inner>>) -> Self {
        Self {
            beat: timer.map(|timer| Beat::new(timer, interval)),
            check: None,
            checker,
        }
    }

    /// Something was sent: the next heartbeat waits a whole interval.
    pub(crate) fn sent(&mut self) {
        if let Some(beat) = &mut self.beat {
            beat.again();
        }
    }

    /// Whether a heartbeat is due, or the session was found gone; the check of the session the request's `headers`
    /// bring starts with each heartbeat. The next poll, which follows the heartbeat's frame, polls the new sleep and
    /// the check.
    pub(crate) fn poll(&mut self, cx: &mut Context<'_>, headers: &HeaderMap) -> Poll<Pulsed> {
        if let Some(check) = &mut self.check
            && let Poll::Ready(alive) = check.as_mut().poll(cx)
        {
            self.check = None;
            if !alive {
                return Poll::Ready(Pulsed::Gone);
            }
        }
        if let Some(beat) = &mut self.beat
            && beat.sleep.as_mut().poll(cx).is_ready()
        {
            beat.again();
            if self.check.is_none()
                && let Some(checker) = &self.checker
            {
                self.check = Some(check(checker.clone(), headers.clone()));
            }
            return Poll::Ready(Pulsed::Beat);
        }
        Poll::Pending
    }
}

/// Whether the session the request's `headers` bring lives still; not once the application is gone.
fn check(inner: Weak<Inner>, headers: HeaderMap) -> Check {
    Box::pin(async move {
        match inner.upgrade() {
            Some(inner) => inner.session_lives(&headers).await,
            None => false,
        }
    })
}

struct Beat {
    timer: Timer,
    interval: Duration,
    sleep: BoxFuture<'static, ()>,
}

impl Beat {
    fn new(timer: Timer, interval: Duration) -> Self {
        let sleep = timer.sleep(interval);
        Self { timer, interval, sleep }
    }

    fn again(&mut self) {
        self.sleep = self.timer.sleep(self.interval);
    }
}

/// The server-sent events of a connection: a comment first, so proxies pass the headers on at once; then each push as
/// an event, with its id; a comment as a heartbeat when nothing was pushed for a while.
struct EventStream {
    connection: Connection,
    started: bool,
    pulse: Pulse,
    /// The headers of the request, whose cookies bring the session the pulse checks.
    headers: HeaderMap,
}

impl http_body::Body for EventStream {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        const COMMENT: &[u8] = b":\n\n";
        let this = self.get_mut();
        if !this.started {
            this.started = true;
            return Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(COMMENT)))));
        }
        loop {
            match this.connection.poll_next(cx) {
                Poll::Ready(Some(entry)) => {
                    this.pulse.sent();
                    let id = &entry.pushed.id;
                    let event = if id.is_empty() {
                        format!("data: {}\n\n", entry.json)
                    } else {
                        format!("id: {id}\ndata: {}\n\n", entry.json)
                    };
                    return Poll::Ready(Some(Ok(Frame::data(Bytes::from(event)))));
                }
                Poll::Ready(None) => return Poll::Ready(None),
                Poll::Pending => {}
            }
            match this.pulse.poll(cx, &this.headers) {
                // The session is gone: the connection ends, with a push that says so.
                Poll::Ready(Pulsed::Gone) => this.connection.end(),
                Poll::Ready(Pulsed::Beat) => return Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(COMMENT))))),
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}

/// Who a page's connection is for, as its request says, for both transports.
pub(crate) struct Subscribed {
    pub(crate) subscriber: Subscriber,
    /// The id of the last push the page got.
    pub(crate) last: Option<String>,
    /// Whether the store kept the session when the page rendered, so the connection ends once it no longer does.
    pub(crate) kept: bool,
}

impl Inner {
    /// Answers a request for [`PUSH_PATH`](crate::push::PUSH_PATH): the page's connection, as server-sent events.
    pub(crate) async fn push(self: &Arc<Self>, parts: &Parts) -> Response<Body> {
        let subscribed = match self.subscribed(parts) {
            Ok(subscribed) => subscribed,
            Err(refused) => return refused,
        };
        let (connection, pulse) = match self.connect(parts, subscribed).await {
            Ok(connected) => connected,
            Err(refused) => return refused,
        };
        let stream = EventStream {
            connection,
            started: false,
            pulse,
            headers: parts.headers.clone(),
        };
        let mut response = Response::new(Body::stream(stream));
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        // Nginx passes the events on as they come, rather than gathering them.
        headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
        response
    }

    /// Who the request for a page's connection is for, by either transport (#13, #14): a `GET` from the page's own site,
    /// with the session's cookie and 1 to 64 tokens of the page's subscriptions, all of one page and signed for that
    /// session; otherwise its refusal: `405`, `403` or `400`.
    pub(crate) fn subscribed(&self, parts: &Parts) -> Result<Subscribed, Response<Body>> {
        if parts.method != Method::GET {
            let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response.headers_mut().insert(ALLOW, HeaderValue::from_static("GET"));
            return Err(response);
        }
        if !security::is_same_origin(parts, &self.origins) {
            return Err(plain(StatusCode::FORBIDDEN, "Forbidden"));
        }
        let Some(id) = SessionId::from_cookies(&parts.headers) else {
            return Err(plain(StatusCode::FORBIDDEN, "Forbidden"));
        };
        let session = SessionKey::new(security::session_key(&self.secret, &id));
        let query: Vec<(String, String)> = form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();
        let tokens: Vec<&str> = query
            .iter()
            .filter(|(name, _)| name == TOKEN_PARAM)
            .map(|(_, value)| value.as_str())
            .collect();
        if tokens.is_empty() || tokens.len() > MAX_TOKENS {
            return Err(plain(StatusCode::BAD_REQUEST, "Bad Request"));
        }
        let mut topics = HashSet::new();
        let mut page: Option<InstanceId> = None;
        let mut kept = false;
        for token in tokens {
            let Some((topic, instance, kept_then)) = security::read_push_token(&self.secret, &session, token) else {
                return Err(plain(StatusCode::FORBIDDEN, "Forbidden"));
            };
            if page.is_some_and(|page| page != instance) {
                return Err(plain(StatusCode::BAD_REQUEST, "Bad Request"));
            }
            page = Some(instance);
            kept |= kept_then;
            topics.insert(topic);
        }
        let Some(instance) = page else {
            return Err(plain(StatusCode::BAD_REQUEST, "Bad Request"));
        };
        let last = query
            .iter()
            .find(|(name, _)| name == LAST_PARAM)
            .map(|(_, value)| value.clone())
            .or_else(|| {
                parts
                    .headers
                    .get("last-event-id")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned)
            });
        Ok(Subscribed {
            subscriber: Subscriber {
                page: security::page_key(&self.secret, &session, instance),
                session,
                topics,
            },
            last,
            kept,
        })
    }

    /// The connection of `subscribed` to this server's hub, with its pulse, which the runtime's timer in the request's
    /// extensions beats; `503` when the hub takes no more. A connection whose session is gone already ends at once,
    /// with a push that says so.
    pub(crate) async fn connect(
        self: &Arc<Self>,
        parts: &Parts,
        subscribed: Subscribed,
    ) -> Result<(Connection, Pulse), Response<Body>> {
        let Subscribed { subscriber, last, kept } = subscribed;
        let Ok(connection) = self.hub.connect(subscriber, last.as_deref()) else {
            return Err(plain(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable"));
        };
        if kept && !self.session_lives(&parts.headers).await {
            connection.end();
        }
        let timer = parts.extensions.get::<Timer>().cloned();
        let pulse = Pulse::new(timer, self.push.heartbeat, kept.then(|| Arc::downgrade(self)));
        Ok((connection, pulse))
    }

    /// Whether the session the request's cookies bring lives still: the store keeps it, and it has not timed out. When
    /// the store fails, it is taken to live, so that a store down for a moment ends no connection: a logout ends them
    /// through the bus.
    async fn session_lives(&self, headers: &HeaderMap) -> bool {
        let (session, opened) = self.sessions.open(headers).await;
        match opened {
            Ok(()) => session.kept(),
            Err(error) => {
                tracing::debug!("the store failed to say whether a connection's session lives: {error}");
                true
            }
        }
    }
}

pub(crate) fn plain(status: StatusCode, text: &'static str) -> Response<Body> {
    let mut response = Response::new(Body::from(text));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use std::task::Wake;

    use super::*;

    struct Woken(Mutex<u32>);

    impl Wake for Woken {
        fn wake(self: Arc<Self>) {
            *self.0.lock().unwrap() += 1;
        }
    }

    fn subscriber(session: &str, page: &str, topics: &[&str]) -> Subscriber {
        Subscriber {
            session: SessionKey::new(session.into()),
            page: PageKey::new(page.into()),
            topics: topics.iter().map(|topic| Topic::new(topic.to_string())).collect(),
        }
    }

    fn pushed(to: Audience, text: &str) -> Arc<Pushed> {
        Arc::new(Pushed::new(to, Push::new().message(serde_json::json!(text))))
    }

    /// The messages of the pushes waiting for `connection`, and whether it ended.
    fn drain(connection: &Connection) -> (Vec<String>, bool) {
        let woken = Arc::new(Woken(Mutex::new(0)));
        let waker = Waker::from(woken);
        let mut cx = Context::from_waker(&waker);
        let mut got = Vec::new();
        loop {
            match connection.poll_next(&mut cx) {
                Poll::Ready(Some(entry)) if entry.pushed.push.end => got.push("end".to_owned()),
                Poll::Ready(Some(entry)) => got.push(entry.pushed.push.messages[0].as_str().unwrap().to_owned()),
                Poll::Ready(None) => return (got, true),
                Poll::Pending => return (got, false),
            }
        }
    }

    #[test]
    fn a_push_reaches_the_connections_of_its_topic_session_or_page() {
        let hub = Arc::new(Hub::new(8, 100, 16));
        let ana = hub.connect(subscriber("ana", "ana-1", &["people"]), None).ok().unwrap();
        let bea = hub
            .connect(subscriber("bea", "bea-1", &["people", "news"]), None)
            .ok()
            .unwrap();
        let ana2 = hub.connect(subscriber("ana", "ana-2", &["news"]), None).ok().unwrap();

        hub.deliver(pushed(Audience::topic("people"), "people"));
        hub.deliver(pushed(Audience::topic("news"), "news"));
        hub.deliver(pushed(SessionKey::new("ana".into()).into(), "ana"));
        hub.deliver(pushed(PageKey::new("bea-1".into()).into(), "bea-1"));
        hub.deliver(pushed(Audience::topic("other"), "other"));

        assert_eq!(drain(&ana), (vec!["people".into(), "ana".into()], false));
        assert_eq!(
            drain(&bea),
            (vec!["people".into(), "news".into(), "bea-1".into()], false)
        );
        assert_eq!(drain(&ana2), (vec!["news".into(), "ana".into()], false));
    }

    #[test]
    fn a_connection_that_comes_again_gets_what_it_missed_since_its_last_push() {
        let hub = Arc::new(Hub::new(8, 100, 3));
        let first = pushed(Audience::topic("people"), "1");
        for push in [
            Arc::clone(&first),
            pushed(Audience::topic("news"), "2"),
            pushed(Audience::topic("people"), "3"),
        ] {
            hub.deliver(push);
        }
        let again = hub
            .connect(subscriber("ana", "p", &["people"]), Some(&first.id))
            .ok()
            .unwrap();
        assert_eq!(drain(&again).0, ["3"]);

        // What the hub no longer keeps, or never had, is lost.
        hub.deliver(pushed(Audience::topic("people"), "4"));
        let late = hub
            .connect(subscriber("ana", "q", &["people"]), Some(&first.id))
            .ok()
            .unwrap();
        assert!(drain(&late).0.is_empty());
        let unknown = hub
            .connect(subscriber("ana", "r", &["people"]), Some("nothing"))
            .ok()
            .unwrap();
        assert!(drain(&unknown).0.is_empty());
    }

    #[test]
    fn a_session_past_its_limit_ends_its_oldest_connection_and_a_full_server_takes_none() {
        let hub = Arc::new(Hub::new(2, 3, 0));
        let one = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();
        let two = hub.connect(subscriber("ana", "2", &["t"]), None).ok().unwrap();
        let three = hub.connect(subscriber("ana", "3", &["t"]), None).ok().unwrap();

        assert_eq!(drain(&one), (vec!["end".into()], true));
        assert_eq!(drain(&two), (vec![], false));
        assert_eq!(hub.len(), 2);

        let _bea = hub.connect(subscriber("bea", "1", &["t"]), None).ok().unwrap();
        assert!(hub.connect(subscriber("cid", "1", &["t"]), None).is_err());
        drop(three);
        assert_eq!(hub.len(), 2, "a dropped connection leaves the hub");
        assert!(hub.connect(subscriber("cid", "1", &["t"]), None).is_ok());
    }

    #[test]
    fn a_push_that_ends_ends_the_connection_after_what_waits() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let ana = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();

        hub.deliver(pushed(Audience::topic("t"), "before"));
        hub.deliver(Arc::new(Pushed::new(Audience::topic("t"), Push::end())));
        hub.deliver(pushed(Audience::topic("t"), "after"));

        assert_eq!(drain(&ana), (vec!["before".into(), "end".into()], true));
        assert_eq!(hub.len(), 0, "an ended connection leaves the hub at the next push");
    }

    #[test]
    fn a_connection_whose_page_reads_too_slowly_ends() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let slow = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();
        for _ in 0..=MAX_WAITING {
            hub.deliver(pushed(Audience::topic("t"), "x"));
        }

        assert_eq!(drain(&slow), (vec![], true));
    }

    #[test]
    fn a_waiting_connection_is_woken_by_a_push() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let ana = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();
        let woken = Arc::new(Woken(Mutex::new(0)));
        let waker = Waker::from(Arc::clone(&woken));
        assert!(ana.poll_next(&mut Context::from_waker(&waker)).is_pending());

        hub.deliver(pushed(Audience::topic("t"), "x"));

        assert_eq!(*woken.0.lock().unwrap(), 1);
    }
}
