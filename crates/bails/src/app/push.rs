//! The connections the pages receive their pushes through (#13): the hub that holds this server's and hands each push
//! the bus brings to those it is for, and the server-sent events of [`PUSH_PATH`].
//!
//! A connection is a [`Connection`]: a queue of the pushes for one page, which the hub fills and the transport empties.
//! Server-sent events write each as an event; WebSockets (#14) can write them as messages.
//!
//! A page catches up (#139) from its [`Mark`], where the hub stood when the page began to render, signed for its
//! session and instance: its first connection gets what the hub kept of what was pushed to it since, and every later
//! one what came after the last push it got. When the hub no longer keeps a push the page wanted, the page reloads.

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
use crate::push::{Audience, LAST_PARAM, MARK_PARAM, PageKey, Push, Pushed, TOKEN_PARAM, Timer, Topic};
use crate::{Body, BoxFuture, InstanceId, SessionKey};

/// The most pushes a connection keeps waiting for its page to read them: past it, the page is too slow, or gone, and
/// the connection ends, so the page connects again and gets what it missed.
const MAX_WAITING: usize = 1024;

/// The most subscriptions a page's connection may name.
const MAX_TOKENS: usize = 64;

/// How many of the last pushes the hub remembers whom they were for, besides those it keeps whole: so a page that
/// catches up knows whether it lost one of its own, and reloads only then (#139).
const LOGGED: usize = 4096;

/// A push as the hub keeps it: what it is, and its JSON, written once for every connection.
pub(crate) struct Entry {
    pub(crate) pushed: Arc<Pushed>,
    pub(crate) json: Arc<str>,
}

impl Entry {
    /// The push that ends a connection, made by this server for it alone: it has no id.
    fn end() -> Self {
        Self::own(Push::end())
    }

    /// The push that reloads a page that lost pushes it wanted (#139), made by this server for its connection alone.
    fn reload() -> Self {
        Self::own(Push::reload())
    }

    fn own(push: Push) -> Self {
        Self::new(Arc::new(Pushed {
            id: String::new(),
            to: Audience::Page(PageKey::new(String::new())),
            push,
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

/// Where a hub stood when a page began to render (#139): the hub, its count of pushes, and the id of the last of them,
/// which another hub knows it by. Written `<run>.<count>.<id>`, in hexadecimal but the id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    /// The hub: random for each run of the server.
    run: u64,
    /// How many pushes the hub had got.
    count: u64,
    /// The id of the last of them; empty before the first.
    id: String,
}

impl Mark {
    /// The mark written as `text`; `None` when it is not one.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.');
        let (run, count, id) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || id.len() > 64 {
            return None;
        }
        Some(Self {
            run: u64::from_str_radix(run, 16).ok()?,
            count: u64::from_str_radix(count, 16).ok()?,
            id: id.to_owned(),
        })
    }
}

impl fmt::Display for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:x}.{:x}.{}", self.run, self.count, self.id)
    }
}

/// Where a page's connection starts (#139): the page's [`Mark`], and the id of the last push it got, if any.
pub(crate) struct Since {
    pub(crate) mark: Mark,
    pub(crate) last: Option<String>,
}

/// This server's connections, and the last pushes the bus brought, for those that connect again.
pub(crate) struct Hub {
    state: Mutex<HubState>,
    /// This run of the hub, which its marks name.
    run: u64,
    per_session: usize,
    per_server: usize,
    replay: usize,
}

#[derive(Default)]
struct HubState {
    next: u64,
    connections: HashMap<u64, Held>,
    /// How many pushes the hub got.
    count: u64,
    /// The last pushes, numbered by `count`, oldest first: whom each was for, and the newest `replay` of them whole.
    log: VecDeque<Logged>,
}

/// A push the hub remembers.
struct Logged {
    /// Its number: the hub's count of pushes once it came.
    count: u64,
    id: String,
    to: Audience,
    /// The push, while the hub keeps it whole.
    entry: Option<Arc<Entry>>,
}

struct Held {
    subscriber: Subscriber,
    mailbox: Arc<Mailbox>,
}

/// Why the hub takes no new connection.
pub(crate) struct Full;

/// What a connection that catches up gets first (#139).
enum CatchUp {
    /// The pushes it missed, in order.
    Missed(Vec<Arc<Entry>>),
    /// A push it wanted is lost: the page reloads.
    Lost,
}

impl Hub {
    pub(crate) fn new(per_session: usize, per_server: usize, replay: usize) -> Self {
        Self {
            state: Mutex::default(),
            run: u64::from_le_bytes(crate::state::random_bytes::<8>()),
            per_session,
            per_server,
            replay,
        }
    }

    fn lock(&self) -> MutexGuard<'_, HubState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the hub stands now (#139).
    pub(crate) fn mark(&self) -> Mark {
        let state = self.lock();
        Mark {
            run: self.run,
            count: state.count,
            id: state.log.back().map(|logged| logged.id.clone()).unwrap_or_default(),
        }
    }

    /// Hands `pushed` to the connections it is for, and keeps it for those that connect again.
    pub(crate) fn deliver(&self, pushed: Arc<Pushed>) {
        let entry = Arc::new(Entry::new(pushed));
        let mut state = self.lock();
        state.count += 1;
        let logged = Logged {
            count: state.count,
            id: entry.pushed.id.clone(),
            to: entry.pushed.to.clone(),
            entry: (self.replay > 0).then(|| Arc::clone(&entry)),
        };
        state.log.push_back(logged);
        let len = state.log.len();
        if self.replay > 0 && len > self.replay {
            state.log[len - 1 - self.replay].entry = None;
        }
        if len > LOGGED.max(self.replay) {
            state.log.pop_front();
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

    /// A connection of `subscriber`, which gets first what was pushed to it `since` a page's mark and its last push,
    /// or, when the hub no longer keeps all of that, a push that reloads the page (#139). Past the session's limit, its
    /// oldest connection ends; past the server's, none is made.
    pub(crate) fn connect(self: &Arc<Self>, subscriber: Subscriber, since: Option<&Since>) -> Result<Connection, Full> {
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
        if let Some(since) = since {
            match self.catch_up(&state, &subscriber, since) {
                CatchUp::Missed(missed) => {
                    for entry in missed {
                        mailbox.put(entry);
                    }
                }
                CatchUp::Lost => {
                    mailbox.put(Arc::new(Entry::reload()));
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

    /// What `subscriber` missed `since` its page's mark and its last push (#139). It starts at the later of the two:
    /// the last push only moves it on from the mark, never back, as its id is not signed. On this run of the hub the
    /// mark says where by its count; on another, a server that restarted or another server, by its push's id. When
    /// the hub knows neither, it starts at the hub's first push, if it remembers all since; else the page reloads, as
    /// it does when the hub no longer keeps a push it wanted.
    fn catch_up(&self, state: &HubState, subscriber: &Subscriber, since: &Since) -> CatchUp {
        let count_of = |id: &str| {
            (!id.is_empty())
                .then(|| state.log.iter().rev().find(|logged| logged.id == id))
                .flatten()
                .map(|logged| logged.count)
        };
        let mark = if since.mark.run == self.run {
            Some(since.mark.count.min(state.count))
        } else {
            count_of(&since.mark.id)
        };
        let last = since.last.as_deref().and_then(count_of);
        let first = state.log.front().map_or(state.count + 1, |logged| logged.count);
        let from = match (mark, last) {
            (Some(mark), Some(last)) => mark.max(last),
            (Some(from), None) | (None, Some(from)) => from,
            (None, None) if first == 1 => 0,
            (None, None) => return CatchUp::Lost,
        };
        // The hub forgot the pushes before `first`.
        if from + 1 < first {
            return CatchUp::Lost;
        }
        let mut missed = Vec::new();
        let skip = usize::try_from(from + 1 - first).unwrap_or(usize::MAX);
        for logged in state.log.iter().skip(skip) {
            if subscriber.wants(&logged.to) {
                match &logged.entry {
                    Some(entry) => missed.push(Arc::clone(entry)),
                    None => return CatchUp::Lost,
                }
            }
        }
        CatchUp::Missed(missed)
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
            .field("count", &state.count)
            .finish_non_exhaustive()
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
    /// The application whose pages reload by themselves in development (#255), which looks at its files at each
    /// beat of this.
    watcher: Option<(Weak<Inner>, Beat)>,
}

/// What a [`Pulse`] found.
pub(crate) enum Pulsed {
    /// A heartbeat is due.
    Beat,
    /// The session is gone: the connection ends.
    Gone,
}

impl Pulse {
    /// A pulse of a heartbeat each `interval`, with `timer`; `checker` checks the session at each, and `watcher` looks
    /// at its files each `look`.
    pub(crate) fn new(
        timer: Option<Timer>,
        interval: Duration,
        checker: Option<Weak<Inner>>,
        watcher: Option<(Weak<Inner>, Duration)>,
    ) -> Self {
        Self {
            watcher: timer
                .clone()
                .zip(watcher)
                .map(|(timer, (app, look))| (app, Beat::new(timer, look))),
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
        let mut gone = false;
        if let Some((app, look)) = &mut self.watcher {
            while look.sleep.as_mut().poll(cx).is_ready() {
                look.again();
                match app.upgrade() {
                    Some(app) => app.look_for_changes(),
                    None => {
                        gone = true;
                        break;
                    }
                }
            }
        }
        if gone {
            self.watcher = None;
        }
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
    /// Where it starts, when the page brought its mark (#139).
    pub(crate) since: Option<Since>,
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
    /// session, and the page's mark, signed for both, if any (#139); otherwise its refusal: `405`, `403` or `400`. The
    /// id of the last push the page got counts only with the mark.
    pub(crate) fn subscribed(&self, parts: &Parts) -> Result<Subscribed, Response<Body>> {
        if parts.method != Method::GET {
            let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response.headers_mut().insert(ALLOW, HeaderValue::from_static("GET"));
            return Err(response);
        }
        if !security::is_same_origin(parts, &self.origins) {
            return Err(plain(StatusCode::FORBIDDEN, "Forbidden"));
        }
        let Some(id) = self.sessions.sent(&parts.headers).map(|sent| sent.id) else {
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
        let since = match query.iter().find(|(name, _)| name == MARK_PARAM) {
            Some((_, signed)) => {
                let Some(mark) =
                    security::read_push_mark(&self.secret, &session, instance, signed).and_then(Mark::parse)
                else {
                    return Err(plain(StatusCode::FORBIDDEN, "Forbidden"));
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
                Some(Since { mark, last })
            }
            None => None,
        };
        Ok(Subscribed {
            subscriber: Subscriber {
                page: security::page_key(&self.secret, &session, instance),
                session,
                topics,
            },
            since,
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
        let Subscribed {
            subscriber,
            since,
            kept,
        } = subscribed;
        let Ok(connection) = self.hub.connect(subscriber, since.as_ref()) else {
            return Err(plain(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable"));
        };
        if kept && !self.session_lives(&parts.headers).await {
            connection.end();
        }
        let timer = parts.extensions.get::<Timer>().cloned();
        // In development, the connections of the pages that reload by themselves look at the files (#255).
        let watcher = self.live_reload.as_ref().map(|_| {
            let look = self.poll_interval.max(super::live_reload::LEAST);
            (Arc::downgrade(self), look)
        });
        let pulse = Pulse::new(timer, self.push.heartbeat, kept.then(|| Arc::downgrade(self)), watcher);
        Ok((connection, pulse))
    }

    /// Whether the session the request's cookies bring lives still: the store keeps it, and it has not timed out. When
    /// the store fails, it is taken to live, so that a store down for a moment ends no connection: a logout ends them
    /// through the bus.
    async fn session_lives(&self, headers: &HeaderMap) -> bool {
        let (mut session, opened) = self.sessions.open(headers).await;
        if let Some((id, end)) = session.take_found_ended() {
            self.tell_ended(&id, end, None);
        }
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
                Poll::Ready(Some(entry)) if entry.pushed.push.answer.reload => got.push("reload".to_owned()),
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

    /// Where a connection starts: from `mark`, and after the push `last`.
    fn since(mark: &Mark, last: Option<&Arc<Pushed>>) -> Since {
        Since {
            mark: mark.clone(),
            last: last.map(|pushed| pushed.id.clone()),
        }
    }

    /// The messages a new connection of a page subscribed to `people` gets first, `since`.
    fn caught_up(hub: &Arc<Hub>, since: &Since) -> Vec<String> {
        drain(
            &hub.connect(subscriber("ana", "p", &["people"]), Some(since))
                .ok()
                .unwrap(),
        )
        .0
    }

    #[test]
    fn a_page_gets_first_what_was_pushed_to_it_since_its_mark() {
        let hub = Arc::new(Hub::new(8, 100, 16));
        hub.deliver(pushed(Audience::topic("people"), "before"));
        let mark = hub.mark();
        hub.deliver(pushed(Audience::topic("people"), "1"));
        hub.deliver(pushed(Audience::topic("news"), "2"));
        hub.deliver(pushed(SessionKey::new("ana".into()).into(), "3"));
        hub.deliver(pushed(SessionKey::new("bea".into()).into(), "4"));

        assert_eq!(caught_up(&hub, &since(&mark, None)), ["1", "3"]);
        assert!(caught_up(&hub, &since(&hub.mark(), None)).is_empty());
        assert!(
            drain(&hub.connect(subscriber("ana", "p", &["people"]), None).ok().unwrap())
                .0
                .is_empty(),
            "without a mark, nothing"
        );
    }

    #[test]
    fn a_connection_that_comes_again_gets_what_it_missed_since_its_last_push_and_never_before_its_mark() {
        let hub = Arc::new(Hub::new(8, 100, 16));
        let old = pushed(Audience::topic("people"), "old");
        hub.deliver(Arc::clone(&old));
        let mark = hub.mark();
        let first = pushed(Audience::topic("people"), "1");
        hub.deliver(Arc::clone(&first));
        hub.deliver(pushed(Audience::topic("people"), "2"));

        assert_eq!(caught_up(&hub, &since(&mark, Some(&first))), ["2"]);
        // The id of the last push is not signed: one from before the mark, or unknown, starts at the mark.
        assert_eq!(caught_up(&hub, &since(&mark, Some(&old))), ["1", "2"]);
        let unknown = Since {
            mark: mark.clone(),
            last: Some("nothing".into()),
        };
        assert_eq!(caught_up(&hub, &unknown), ["1", "2"]);
    }

    #[test]
    fn a_page_reloads_when_the_hub_no_longer_keeps_a_push_it_wanted() {
        let hub = Arc::new(Hub::new(8, 100, 2));
        let mark = hub.mark();
        hub.deliver(pushed(Audience::topic("news"), "1"));
        hub.deliver(pushed(Audience::topic("news"), "2"));
        hub.deliver(pushed(Audience::topic("people"), "3"));
        // The ring dropped two pushes, not for the page: it misses nothing.
        assert_eq!(caught_up(&hub, &since(&mark, None)), ["3"]);

        hub.deliver(pushed(Audience::topic("news"), "4"));
        hub.deliver(pushed(Audience::topic("news"), "5"));
        assert_eq!(caught_up(&hub, &since(&mark, None)), ["reload"]);
        let connection = hub
            .connect(subscriber("ana", "p", &["people"]), Some(&since(&mark, None)))
            .ok()
            .unwrap();
        hub.deliver(pushed(Audience::topic("people"), "6"));
        assert_eq!(
            drain(&connection),
            (vec!["reload".into(), "6".into()], false),
            "the reload has no id, and the connection goes on"
        );
    }

    #[test]
    fn a_page_reloads_when_the_hub_forgot_whom_the_pushes_since_its_mark_were_for() {
        let hub = Arc::new(Hub::new(8, 100, 1));
        let mark = hub.mark();
        for _ in 0..LOGGED {
            hub.deliver(pushed(Audience::topic("news"), "x"));
        }
        assert!(caught_up(&hub, &since(&mark, None)).is_empty());

        hub.deliver(pushed(Audience::topic("news"), "x"));
        assert_eq!(caught_up(&hub, &since(&mark, None)), ["reload"]);
    }

    #[test]
    fn a_hub_that_keeps_no_push_reloads_the_pages_that_missed_one() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let mark = hub.mark();
        hub.deliver(pushed(Audience::topic("news"), "1"));
        assert!(caught_up(&hub, &since(&mark, None)).is_empty());

        hub.deliver(pushed(Audience::topic("people"), "2"));
        assert_eq!(caught_up(&hub, &since(&mark, None)), ["reload"]);
        assert!(caught_up(&hub, &since(&hub.mark(), None)).is_empty());
    }

    #[test]
    fn another_hub_finds_a_mark_by_its_push() {
        let (one, two) = (Arc::new(Hub::new(8, 100, 16)), Arc::new(Hub::new(8, 100, 16)));
        let both = |push: Arc<Pushed>| {
            one.deliver(Arc::clone(&push));
            two.deliver(push);
        };
        both(pushed(Audience::topic("people"), "0"));
        let mark = one.mark();
        both(pushed(Audience::topic("people"), "1"));
        assert_eq!(caught_up(&two, &since(&mark, None)), ["1"]);

        // A mark whose push this hub never got, as one of a server that restarted: from this hub's first push, when
        // it remembers all since.
        let other = Arc::new(Hub::new(8, 100, 16));
        let lost = other.mark();
        other.deliver(pushed(Audience::topic("people"), "x"));
        let restarted = Mark {
            run: other.run,
            count: 1,
            id: "nothing".into(),
        };
        assert_eq!(caught_up(&two, &since(&lost, None)), ["0", "1"]);
        assert_eq!(caught_up(&two, &since(&restarted, None)), ["0", "1"]);

        let forgetful = Arc::new(Hub::new(8, 100, 1));
        for _ in 0..=LOGGED {
            forgetful.deliver(pushed(Audience::topic("news"), "x"));
        }
        assert_eq!(caught_up(&forgetful, &since(&restarted, None)), ["reload"]);
    }

    #[test]
    fn a_mark_is_written_and_read_back() {
        let hub = Hub::new(8, 100, 16);
        let empty = hub.mark();
        assert_eq!(Mark::parse(&empty.to_string()), Some(empty.clone()));
        assert!(empty.to_string().ends_with(".0."), "{empty}");
        let push = pushed(Audience::topic("people"), "1");
        hub.deliver(Arc::clone(&push));
        let mark = hub.mark();
        assert!(mark.to_string().ends_with(&format!(".1.{}", push.id)), "{mark}");
        assert_eq!(Mark::parse(&mark.to_string()), Some(mark));
        for bad in [
            "",
            "1.2",
            "1.2.3.4",
            "x.2.3",
            "1.x.3",
            &format!("1.2.{}", "a".repeat(65)),
        ] {
            assert_eq!(Mark::parse(bad), None, "{bad}");
        }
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
