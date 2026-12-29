//! The connections the pages receive their pushes through (#13): the hub that holds this server's and hands each push
//! the bus brings to those it is for, and the server-sent events of [`PUSH_PATH`].
//!
//! A connection is a [`Connection`]: a queue of the pushes for one page, which the hub fills and the transport empties.
//! Server-sent events write each as an event; WebSockets (#14) can write them as messages.
//!
//! A page catches up (#139) from its [`Mark`], where the hub stood when the page began to render, signed for its
//! session and instance: its first connection gets what the hub kept of what was pushed to it since, and every later
//! one what came after the last push it got. When the hub no longer keeps a push the page wanted, the page reloads.

use std::borrow::Cow;
use std::collections::hash_map::Entry as Slot;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{Extensions, HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use http_body::Frame;

use super::routes::{MountId, Target};
use super::sites::Sites;
use super::{ClientAddress, Exchange, Inner, connections, panics, security};
use crate::access::{self, Access, AccessContext, Requested};
use crate::lifecycle::{ConnectionEnd, Opening, PageConnection};
use crate::push::{Audience, LAST_PARAM, MARK_PARAM, PageKey, Push, Pushed, TOKEN_PARAM, Timer, Topic};
use crate::session::{KeptData, SessionCell};
use crate::{Body, BoxFuture, InstanceId, SessionKey};

/// The most pushes a connection keeps waiting for its page to read them: past it, the page is too slow, or gone, and
/// the connection ends, so the page connects again and gets what it missed.
const MAX_WAITING: usize = 1024;

/// The most subscriptions a page's connection may name.
const MAX_TOKENS: usize = 64;

/// How many of the last pushes the hub remembers whom they were for, besides those it keeps whole: so a page that
/// catches up knows whether it lost one of its own, and reloads only then (#139).
const LOGGED: usize = 4096;

/// `pushed` as the hub may take it, checked against the other sites of `sites` (#374): itself when it sends the browser
/// nowhere, or to a path of the application's; with the URL as it was parsed when it sends it to another site of an
/// allowed origin; and `None` for any other redirect, a URL a browser takes for another host's, `//…`, one of what is
/// not a page, `javascript:`, or another site's of an origin the application does not allow. Such a push is dropped
/// whole, never kept and never sent to a page, and the error is logged with the push's id and the URL's origin alone.
///
/// The bus brings here every push, whoever made it: [`Push::redirect`], a [`Push`] written by hand, a handler's, a
/// [`Pusher`](crate::push::Pusher)'s, one published on the bus by the application, or one another server sent, which
/// is checked against this server's sites.
pub(crate) fn sent_to_sites(pushed: Arc<Pushed>, sites: &Sites) -> Option<Arc<Pushed>> {
    let Some(url) = pushed.push.answer.redirect.as_deref() else {
        return Some(pushed);
    };
    match sites.fit(url) {
        Ok(sent) if sent == url => Some(pushed),
        Ok(sent) => {
            let mut parsed = Pushed::clone(&pushed);
            parsed.push.answer.redirect = Some(sent);
            Some(Arc::new(parsed))
        }
        Err(error) => {
            tracing::error!(
                id = %pushed.id,
                "a push that sends the browser elsewhere is dropped, and reaches no page: {error}"
            );
            None
        }
    }
}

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

    /// The push that reloads a page whose connection the access rule refused, and ends the connection (#297).
    fn refused() -> Self {
        Self::own(Push::refused())
    }

    fn own(push: Push) -> Self {
        Self::new(Arc::new(Pushed {
            id: String::new(),
            to: Audience::Page(PageKey::new(String::new())),
            push,
            reconnect: false,
            but: None,
            left: false,
        }))
    }

    /// The push that answers a connection the access rule refused as it opened (#1882): [`refused`](Self::refused), which
    /// says so, so that the page does not load again and again.
    fn refused_at_once() -> Self {
        let refused = Self::refused();
        let mut json = serde_json::to_value(&refused.pushed.push).expect("a push is JSON");
        json["refused"] = true.into();
        Self {
            json: json.to_string().into(),
            ..refused
        }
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
    /// Whether it is a WebSocket, not server-sent events.
    pub(crate) socket: bool,
    /// What the application hears of it (#1596); `None` for one it does not hear of, as development's own.
    pub(crate) about: Option<PageConnection>,
}

impl Subscriber {
    fn wants(&self, to: &Audience) -> bool {
        match to {
            Audience::Topic(topic) => self.topics.contains(topic),
            Audience::Session(session) => *session == self.session,
            Audience::Page(page) => *page == self.page,
        }
    }

    /// Every audience it is of: those [`wants`](Self::wants) says yes to.
    fn audiences(&self) -> impl Iterator<Item = Audience> + '_ {
        let own = [
            Audience::Session(self.session.clone()),
            Audience::Page(self.page.clone()),
        ];
        own.into_iter().chain(self.topics.iter().cloned().map(Audience::Topic))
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
    /// The pages connected, for the application's connection listeners (#1596); locked after `state`, never before.
    pub(crate) heard: connections::Connections,
}

#[derive(Default)]
struct HubState {
    connections: Connections,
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
    /// The page of `to` it was not for (#1879).
    but: Option<PageKey>,
    /// The push, while the hub keeps it whole.
    entry: Option<Arc<Entry>>,
}

struct Held {
    subscriber: Subscriber,
    mailbox: Arc<Mailbox>,
}

/// The connections a hub holds, found by whom a push is for (#1015), so a push costs only those it reaches.
#[derive(Default)]
struct Connections {
    next: u64,
    held: HashMap<u64, Held>,
    /// The ids of the connections of each audience, oldest first; an audience without any is not kept.
    by_audience: HashMap<Audience, BTreeSet<u64>>,
}

impl Connections {
    fn len(&self) -> usize {
        self.held.len()
    }

    /// The connections `to` is for, oldest first.
    fn of<'a>(&'a self, to: &Audience) -> impl Iterator<Item = (u64, &'a Held)> + use<'a> {
        let ids = self.by_audience.get(to).into_iter().flatten();
        ids.filter_map(|id| Some((*id, self.held.get(id)?)))
    }

    fn insert(&mut self, held: Held) -> u64 {
        let id = self.next;
        self.next += 1;
        for audience in held.subscriber.audiences() {
            self.by_audience.entry(audience).or_default().insert(id);
        }
        self.held.insert(id, held);
        id
    }

    fn remove(&mut self, id: u64) -> Option<Held> {
        let held = self.held.remove(&id)?;
        for audience in held.subscriber.audiences() {
            if let Slot::Occupied(mut ids) = self.by_audience.entry(audience) {
                ids.get_mut().remove(&id);
                if ids.get().is_empty() {
                    ids.remove();
                }
            }
        }
        Some(held)
    }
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
            heard: connections::Connections::default(),
        }
    }

    /// The same hub, whose connections `heard` tells of (#1596).
    pub(crate) fn heard_by(mut self, heard: connections::Connections) -> Self {
        self.heard = heard;
        self
    }

    fn lock(&self) -> MutexGuard<'_, HubState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the connection `id` out of `state`: for good, as `end` says, or, with `None`, its page may come back.
    /// The caller [tells](connections::Connections::tell) the listeners once it let go of the lock.
    fn remove(&self, state: &mut HubState, id: u64, end: Option<ConnectionEnd>) -> Option<Held> {
        let held = state.connections.remove(id)?;
        self.heard.closed(id, &held.subscriber.page, end);
        Some(held)
    }

    /// The connection `id` leaves, if it did not yet.
    fn leave(&self, id: u64, end: Option<ConnectionEnd>) {
        self.remove(&mut self.lock(), id, end);
        self.heard.tell();
    }

    /// What the application hears of the connections `to` is for, oldest first (#1596).
    pub(crate) fn connected(&self, to: &Audience) -> Vec<PageConnection> {
        let state = self.lock();
        let of = state.connections.of(to);
        of.filter_map(|(_, held)| held.subscriber.about.clone()).collect()
    }

    /// How many connections the application hears of `to` is for (#1596).
    pub(crate) fn count(&self, to: &Audience) -> usize {
        let state = self.lock();
        let of = state.connections.of(to);
        of.filter(|(_, held)| held.subscriber.about.is_some()).count()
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

    /// Hands `pushed` to the connections it is for, and keeps it for those that connect again. A push that closes
    /// connections (#297) closes those it is for, and is not kept: a page that connects again must not get it.
    pub(crate) fn deliver(&self, pushed: Arc<Pushed>) {
        if pushed.left {
            if let Audience::Page(page) = &pushed.to {
                self.heard.left(page);
            }
            return;
        }
        if pushed.reconnects() {
            let mut state = self.lock();
            let closed: Vec<u64> = state.connections.of(&pushed.to).map(|(id, _)| id).collect();
            for id in closed {
                if let Some(held) = self.remove(&mut state, id, None) {
                    held.mailbox.close();
                }
            }
            drop(state);
            self.heard.tell();
            return;
        }
        let entry = Arc::new(Entry::new(pushed));
        let mut state = self.lock();
        state.count += 1;
        let logged = Logged {
            count: state.count,
            id: entry.pushed.id.clone(),
            to: entry.pushed.to.clone(),
            but: entry.pushed.but.clone(),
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
        for (id, held) in state.connections.of(&entry.pushed.to) {
            if entry.pushed.but.as_ref() != Some(&held.subscriber.page) && !held.mailbox.put(Arc::clone(&entry)) {
                gone.push(id);
            }
        }
        // The page whose push ended its connection does not connect again; one that read too slowly does. A logout or a
        // login, on any server, sends the session it ended a push that says only that, and `App::end_session` one that
        // reloads its pages too (#1876).
        let end = match &entry.pushed.to {
            _ if !entry.pushed.push.end => None,
            Audience::Session(_) if entry.pushed.push == Push::end() || entry.pushed.push == Push::refused() => {
                Some(ConnectionEnd::SessionEnded)
            }
            _ => Some(ConnectionEnd::Pushed),
        };
        for id in gone {
            self.remove(&mut state, id, end);
        }
        drop(state);
        self.heard.tell();
    }

    /// A connection of `subscriber`, which gets first what was pushed to it `since` a page's mark and its last push,
    /// or, when the hub no longer keeps all of that, a push that reloads the page (#139). Past the session's limit, its
    /// oldest connection ends; past the server's, none is made.
    pub(crate) fn connect(self: &Arc<Self>, subscriber: Subscriber, since: Option<&Since>) -> Result<Connection, Full> {
        let connected = self.take(subscriber, since);
        self.heard.tell();
        connected
    }

    fn take(self: &Arc<Self>, mut subscriber: Subscriber, since: Option<&Since>) -> Result<Connection, Full> {
        let mut state = self.lock();
        let session = Audience::Session(subscriber.session.clone());
        let session: Vec<u64> = state.connections.of(&session).map(|(id, _)| id).collect();
        let over = (session.len() + 1).saturating_sub(self.per_session);
        for id in session.into_iter().take(over) {
            // The page's own last one, which broke unseen, is not the page's end.
            let own = state.connections.held.get(&id).map(|held| &held.subscriber.page) == Some(&subscriber.page);
            if let Some(held) = self.remove(&mut state, id, (!own).then_some(ConnectionEnd::Limit)) {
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
        if let Some(about) = &mut subscriber.about {
            self.heard.keep_since(about);
        }
        let about = subscriber.about.clone();
        let id = state.connections.insert(Held {
            subscriber,
            mailbox: Arc::clone(&mailbox),
        });
        if let Some(about) = &about {
            self.heard.opened(id, about);
        }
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
            if subscriber.wants(&logged.to) && logged.but.as_ref() != Some(&subscriber.page) {
                match &logged.entry {
                    Some(entry) => missed.push(Arc::clone(entry)),
                    None => return CatchUp::Lost,
                }
            }
        }
        CatchUp::Missed(missed)
    }

    /// Whether `page` has a WebSocket open to this server that still takes pushes (#1031).
    pub(crate) fn has_socket(&self, page: &PageKey) -> bool {
        self.lock()
            .connections
            .of(&Audience::Page(page.clone()))
            .any(|(_, held)| held.subscriber.socket && !held.mailbox.lock().ended)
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
        self.end_keeping(|_| true);
    }

    /// Ends the connection as [`end`](Self::end) does, after what waits and is `kept`.
    fn end_keeping(&self, kept: impl Fn(&Entry) -> bool) {
        let mut state = self.lock();
        state.waiting.retain(|entry| kept(entry));
        if !state.ended {
            state.waiting.push_back(Arc::new(Entry::end()));
            state.ended = true;
        }
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    }

    /// Ends the connection whose session is gone: what waits was pushed to that session, so it is dropped (#1666), but the
    /// push that sends the page where an ended session's go (#577).
    fn end_gone(&self) {
        self.end_keeping(|entry| entry.pushed.push.end || entry.pushed.push.session_end);
    }

    /// Closes the connection at once, without a push that ends it, so the page opens it again (#297): what waits is
    /// dropped, as the page gets it when it connects again, if it is still allowed to.
    fn close(&self) {
        let mut state = self.lock();
        state.waiting.clear();
        state.ended = true;
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    }

    /// Ends the connection at once with a push that reloads the page (#297): the access rule refused it, so what waits
    /// is dropped.
    fn refuse(&self) {
        let mut state = self.lock();
        state.waiting.clear();
        state.waiting.push_back(Arc::new(Entry::refused()));
        state.ended = true;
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
    /// A connection the access rule refused as it opened (#1882): no hub has it, and all it gets is the push that says so.
    fn refused() -> Self {
        let mailbox = Mailbox::default();
        mailbox.put(Arc::new(Entry::refused_at_once()));
        Self {
            hub: Weak::new(),
            id: 0,
            mailbox: Arc::new(mailbox),
        }
    }

    /// The next push for the page; `None` once the connection ended.
    pub(crate) fn poll_next(&self, cx: &mut Context<'_>) -> Poll<Option<Arc<Entry>>> {
        self.mailbox.poll_next(cx)
    }

    /// Ends the connection with a push that says so, after what waits.
    pub(crate) fn end(&self) {
        self.mailbox.end();
    }

    /// Ends the connection at once, with a push that reloads the page, and drops what waits (#297).
    pub(crate) fn refuse(&self) {
        self.mailbox.refuse();
    }

    /// Closes the connection at once, without a push, so the page opens it again; drops what waits (#297).
    pub(crate) fn close(&self) {
        self.mailbox.close();
    }

    /// Leaves the hub: the connection gets nothing more, as it is about to end, for good when `end` says why.
    fn leave(&self, end: Option<ConnectionEnd>) {
        if let Some(hub) = self.hub.upgrade() {
            hub.leave(self.id, end);
        }
    }

    /// What a check of the connection's [`Pulse`] found, done: the connection ends or closes at once, and leaves the hub.
    pub(crate) fn pulsed(&self, pulsed: &Pulsed) {
        let end = match pulsed {
            Pulsed::Gone => {
                self.mailbox.end_gone();
                Some(ConnectionEnd::SessionEnded)
            }
            Pulsed::Refused => {
                self.refuse();
                Some(ConnectionEnd::Refused)
            }
            Pulsed::Unknown => {
                self.close();
                None
            }
        };
        self.leave(end);
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.leave(None);
    }
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Who a page's connection is for, as its check asks (#297): the session its tokens were signed for, the page's mount,
/// the parameters its tokens carry, and whether the store kept the session when the page rendered.
#[derive(Clone)]
pub(crate) struct Watched {
    pub(crate) session: SessionKey,
    pub(crate) mount: MountId,
    /// Each set of URL-encoded parameters the tokens carry, once: the page's for the states of the renders that made
    /// them, which a page whose parameters changed has more than one of. `None` for a page that gave none.
    pub(crate) params: Vec<Option<String>>,
    pub(crate) kept: bool,
}

/// What the check of a page's connection found (#297).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// The session lives, and the access rule allows the page's connection.
    Allowed,
    /// The session is gone: the connection ends, and the page does not open it again.
    Gone,
    /// The access rule refused the connection, or its page is not mounted: it ends, and the page reloads.
    Refused,
    /// The check could not tell, as the store failed or the rule panicked: the connection closes, and the page opens
    /// it again, which asks anew.
    Unknown,
}

/// A check of a page's connection on its way.
type Check = BoxFuture<'static, Asked>;

/// What a page's connection checks, apart from its pushes, for both transports: a heartbeat when nothing was sent for
/// a while, so proxies keep it open and the server finds those that broke; and at a fixed interval, whatever was sent,
/// whether the page's session lives still and the access rule allows the connection still (#297).
pub(crate) struct Pulse {
    beat: Option<Beat>,
    /// The checks of the connection, when the runtime gives a timer.
    checks: Option<Checks>,
    /// The application whose pages reload by themselves in development (#255), which looks at its files at each
    /// beat of this.
    watcher: Option<(Weak<Inner>, Beat)>,
}

/// The checks of a connection (#297): at a fixed interval, the first at a random moment within it, so the connections
/// a deploy opened again together are not checked together.
struct Checks {
    app: Weak<Inner>,
    watched: Watched,
    beat: Beat,
    /// Whether the time of a check came that did not start yet.
    due: bool,
    check: Option<Check>,
}

/// What a check of a [`Pulse`] found, when the connection must end.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pulsed {
    /// The session is gone: the connection ends.
    Gone,
    /// The access rule refused the connection: it ends, and the page reloads.
    Refused,
    /// The check could not tell: the connection closes, and the page opens it again.
    Unknown,
}

impl Pulse {
    /// A pulse of a heartbeat each `interval`, with `timer`; with `checks`, the application and who the connection is
    /// for, its checks at the same interval (#297); and `watcher` looks at its files each `look`.
    pub(crate) fn new(
        timer: Option<Timer>,
        interval: Duration,
        checks: Option<(Weak<Inner>, Watched)>,
        watcher: Option<(Weak<Inner>, Duration)>,
    ) -> Self {
        Self {
            watcher: timer
                .clone()
                .zip(watcher)
                .map(|(timer, (app, look))| (app, Beat::new(timer, look))),
            checks: timer.clone().zip(checks).map(|(timer, (app, watched))| Checks {
                app,
                watched,
                beat: Beat::jittered(timer, interval),
                due: false,
                check: None,
            }),
            beat: timer.map(|timer| Beat::new(timer, interval)),
        }
    }

    /// Something was sent: the next heartbeat waits a whole interval. The checks keep their time.
    pub(crate) fn sent(&mut self) {
        if let Some(beat) = &mut self.beat {
            beat.again();
        }
    }

    /// Whether the connection may send what waits for it (#297): asked before each push, so that one that always has
    /// more to send is checked too (#1666). A check of the request's `headers` and `extensions`, as they are now, starts
    /// at each of its times. Pending while one is on its way: what waits stays until it answers, as a page that read
    /// nothing for long may have lost its right since. Ready with what the check found when the connection must end,
    /// which is not checked again, and else with `None`.
    pub(crate) fn poll_check(
        &mut self,
        cx: &mut Context<'_>,
        headers: &HeaderMap,
        extensions: &Extensions,
    ) -> Poll<Option<Pulsed>> {
        let Some(checks) = &mut self.checks else {
            return Poll::Ready(None);
        };
        let polled = checks.poll(cx, headers, extensions);
        if let Poll::Ready(Some(_)) = polled {
            self.checks = None;
        }
        polled
    }

    /// Whether a heartbeat is due.
    pub(crate) fn poll(&mut self, cx: &mut Context<'_>) -> Poll<()> {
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
        if let Some(beat) = &mut self.beat
            && beat.sleep.as_mut().poll(cx).is_ready()
        {
            beat.again();
            return Poll::Ready(());
        }
        Poll::Pending
    }
}

impl Checks {
    /// Polls the check on its way, and starts one when its time came: pending while one is on its way, ready with what
    /// it found when the connection must end, and with `None` when nothing is due. Each new sleep and check is polled
    /// once, so the task wakes for it.
    fn poll(&mut self, cx: &mut Context<'_>, headers: &HeaderMap, extensions: &Extensions) -> Poll<Option<Pulsed>> {
        let mut allowed = false;
        loop {
            if let Some(check) = &mut self.check {
                let Poll::Ready(asked) = check.as_mut().poll(cx) else {
                    return Poll::Pending;
                };
                self.check = None;
                match asked {
                    Asked::Allowed => allowed = true,
                    Asked::Gone => return Poll::Ready(Some(Pulsed::Gone)),
                    Asked::Refused => return Poll::Ready(Some(Pulsed::Refused)),
                    Asked::Unknown => return Poll::Ready(Some(Pulsed::Unknown)),
                }
            }
            if self.beat.sleep.as_mut().poll(cx).is_ready() {
                self.beat.again();
                self.due = true;
            } else if !self.due {
                return Poll::Ready(None);
            }
            if allowed {
                // One that was just allowed sends first, so a timer that is always ready does not hold the pushes.
                cx.waker().wake_by_ref();
                return Poll::Ready(None);
            }
            self.due = false;
            self.check = Some(check(self.app.clone(), self.watched.clone(), headers, extensions));
        }
    }
}

/// The check of the connection `watched` (#297), with the request's `headers` and `extensions` as they are now; once
/// the application is gone, its session is too.
fn check(app: Weak<Inner>, watched: Watched, headers: &HeaderMap, extensions: &Extensions) -> Check {
    let mut parts = Request::new(()).into_parts().0;
    parts.headers = headers.clone();
    parts.extensions = extensions.clone();
    Box::pin(async move {
        match app.upgrade() {
            Some(app) => app.ask(&watched, parts, None).await,
            None => Asked::Gone,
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

    /// A beat each `interval`, the first at a random moment within the first interval, never at once.
    fn jittered(timer: Timer, interval: Duration) -> Self {
        let random = u64::from_le_bytes(crate::state::random_bytes::<8>());
        let millis = u64::try_from(interval.as_millis()).unwrap_or(u64::MAX).max(1);
        let sleep = timer.sleep(Duration::from_millis(1 + random % millis));
        Self { timer, interval, sleep }
    }

    fn again(&mut self) {
        self.sleep = self.timer.sleep(self.interval);
    }
}

/// The server-sent events of a connection: a comment first, so proxies pass the headers on at once, or the event
/// `leave`, which asks the page to say when it is left (#1881); then each push as
/// an event, with its id; a comment as a heartbeat when nothing was pushed for a while.
struct EventStream {
    connection: Connection,
    started: bool,
    /// Whether the page is asked to say when it is left (#1881).
    leave: bool,
    pulse: Pulse,
    /// The headers of the request, whose cookies bring the session the pulse checks.
    headers: HeaderMap,
    /// The extensions of the request, which the access rule reads at each check (#297).
    extensions: Extensions,
}

impl http_body::Body for EventStream {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        const COMMENT: &[u8] = b":\n\n";
        const LEAVE: &[u8] = b"event: leave\ndata: 1\n\n";
        let this = self.get_mut();
        if !this.started {
            this.started = true;
            let first = if this.leave { LEAVE } else { COMMENT };
            return Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(first)))));
        }
        let checked = this.pulse.poll_check(cx, &this.headers, &this.extensions);
        if let Poll::Ready(Some(pulsed)) = &checked {
            // The connection ends, or closes: what it sends last, if anything, comes next.
            this.connection.pulsed(pulsed);
        }
        let next = match checked {
            Poll::Ready(_) => this.connection.poll_next(cx),
            Poll::Pending => Poll::Pending,
        };
        match next {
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
        this.pulse
            .poll(cx)
            .map(|()| Some(Ok(Frame::data(Bytes::from_static(COMMENT)))))
    }
}

/// Who a page's connection is for, as its request says, for both transports.
pub(crate) struct Subscribed {
    pub(crate) subscriber: Subscriber,
    /// Where it starts, when the page brought its mark (#139).
    pub(crate) since: Option<Since>,
    /// What its checks ask about (#297).
    pub(crate) watched: Watched,
}

impl Inner {
    /// Answers a request for [`PUSH_PATH`](crate::push::PUSH_PATH): a `GET` with the page's connection, as server-sent
    /// events, and a `POST`, which says that the browser left the page (#1881), with `204`.
    pub(crate) async fn push(self: &Arc<Self>, parts: &Parts) -> Response<Body> {
        let leaves = parts.method == Method::POST;
        if parts.method != Method::GET && !leaves {
            let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response
                .headers_mut()
                .insert(ALLOW, HeaderValue::from_static("GET, POST"));
            return response;
        }
        let subscribed = match self.subscribed(parts) {
            Ok(subscribed) => subscribed,
            Err(refused) => return refused,
        };
        if leaves {
            // By the bus, as the page may have been connected to another server.
            if self.hub.heard.heard() {
                self.pusher.publish(Pushed::left(subscribed.subscriber.page));
            }
            let mut response = Response::new(Body::empty());
            *response.status_mut() = StatusCode::NO_CONTENT;
            let headers = response.headers_mut();
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            return response;
        }
        let (connection, pulse) = match self.connect(parts, subscribed).await {
            Ok(connected) => connected,
            Err(refused) => return refused,
        };
        let stream = EventStream {
            connection,
            started: false,
            leave: self.hub.heard.asks_to_leave(),
            pulse,
            headers: parts.headers.clone(),
            extensions: parts.extensions.clone(),
        };
        let mut response = Response::new(Body::stream(stream));
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        // Nginx passes the events on as they come, rather than gathering them.
        headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
        response
    }

    /// Who the request for a page's connection is for, by either transport (#13, #14): from the page's own site, with the session's cookie and 1 to 64 tokens of the page's subscriptions, all of one page and signed for that
    /// session, and the page's mark, signed for both, if any (#139); otherwise its refusal: `403` or `400`. The
    /// id of the last push the page got counts only with the mark.
    pub(crate) fn subscribed(&self, parts: &Parts) -> Result<Subscribed, Response<Body>> {
        if !security::is_same_origin(parts, &self.origins) {
            return Err(forbidden());
        }
        let Some(id) = self.sessions.sent(&parts.headers).map(|sent| sent.id) else {
            return Err(forbidden());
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
        let mut page: Option<(InstanceId, MountId)> = None;
        let mut params: Vec<Option<String>> = Vec::new();
        let mut kept = false;
        let mut last: Option<&str> = None;
        for token in tokens {
            let Some(whole) = security::whole_push_token(token, last) else {
                return Err(forbidden());
            };
            let Some(read) = security::read_push_token(&self.secret, &session, &whole) else {
                return Err(forbidden());
            };
            if matches!(whole, Cow::Borrowed(_)) {
                last = Some(token);
            }
            // The tokens of one page name one instance, of one mount (#297).
            if page.is_some_and(|page| page != (read.instance, read.mount)) {
                return Err(plain(StatusCode::BAD_REQUEST, "Bad Request"));
            }
            page = Some((read.instance, read.mount));
            kept |= read.kept;
            if !params.contains(&read.params) {
                params.push(read.params);
            }
            topics.insert(read.topic);
        }
        let Some((instance, mount)) = page else {
            return Err(plain(StatusCode::BAD_REQUEST, "Bad Request"));
        };
        let since = match query.iter().find(|(name, _)| name == MARK_PARAM) {
            Some((_, signed)) => {
                let Some(mark) =
                    security::read_push_mark(&self.secret, &session, instance, signed).and_then(Mark::parse)
                else {
                    return Err(forbidden());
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
                session: session.clone(),
                topics,
                socket: false,
                about: None,
            },
            since,
            watched: Watched {
                session,
                mount,
                params,
                kept,
            },
        })
    }

    /// The connection of `subscribed` to this server's hub, with its pulse, which the runtime's timer in the request's
    /// extensions beats, once the access rule allowed it (#297). One the rule refused gets the push that reloads the
    /// page and nothing else (#1882), for a browser logs as an error each connection answered with one; `503` when the check could not tell, or the hub takes no more. A connection whose session is
    /// gone already ends at once, with a push that says so, and gets nothing it missed.
    pub(crate) async fn connect(
        self: &Arc<Self>,
        parts: &Parts,
        subscribed: Subscribed,
    ) -> Result<(Connection, Pulse), Response<Body>> {
        let Subscribed {
            mut subscriber,
            since,
            watched,
        } = subscribed;
        let mut asked_parts = Request::new(()).into_parts().0;
        asked_parts.method = parts.method.clone();
        asked_parts.headers = parts.headers.clone();
        asked_parts.extensions = parts.extensions.clone();
        let mut data = KeptData::default();
        let asked = self.ask(&watched, asked_parts, Some(&mut data)).await;
        let since = match asked {
            Asked::Allowed => {
                let client = parts.extensions.get::<ClientAddress>().map(|client| client.0);
                let params = watched.params.iter().flatten().next().cloned();
                let opening = Opening::new(params, (self.sessions.types.clone(), data), client);
                subscriber.about = self.page_connection(&subscriber, watched.mount, opening);
                since
            }
            Asked::Gone => {
                self.hub.heard.refused(&subscriber.page, ConnectionEnd::SessionEnded);
                None
            }
            Asked::Refused => {
                self.hub.heard.refused(&subscriber.page, ConnectionEnd::Refused);
                self.hub.heard.tell();
                let timer = parts.extensions.get::<Timer>().cloned();
                let pulse = Pulse::new(timer, self.push.heartbeat, None, None);
                return Ok((Connection::refused(), pulse));
            }
            Asked::Unknown => return Err(plain(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable")),
        };
        let Ok(connection) = self.hub.connect(subscriber, since.as_ref()) else {
            return Err(plain(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable"));
        };
        if asked == Asked::Gone {
            connection.end();
        }
        let timer = parts.extensions.get::<Timer>().cloned();
        // In development, the connections of the pages that reload by themselves look at the files (#255).
        let watcher = self.live_reload.as_ref().map(|_| {
            let look = self.poll_interval.max(super::live_reload::LEAST);
            (Arc::downgrade(self), look)
        });
        let pulse = Pulse::new(
            timer,
            self.push.heartbeat,
            Some((Arc::downgrade(self), watched)),
            watcher,
        );
        Ok((connection, pulse))
    }

    /// What the application hears of the connection of `subscriber`, whose page is mounted at `mount` (#1596); `None`
    /// for one that only development opens, for its reloads.
    fn page_connection(&self, subscriber: &Subscriber, mount: MountId, opening: Opening) -> Option<PageConnection> {
        let route = self.routes.page_by_mount(mount)?;
        let own = self.live_reload.as_ref().map(|reload| &reload.topic);
        let mut topics: Vec<Topic> = subscriber
            .topics
            .iter()
            .filter(|topic| Some(*topic) != own)
            .cloned()
            .collect();
        if topics.is_empty() {
            return None;
        }
        topics.sort_unstable();
        Some(PageConnection::new(
            subscriber.session.clone(),
            subscriber.page.clone(),
            (route.type_id(), route.name(), Arc::clone(route.shared_pattern())),
            topics.into(),
            subscriber.socket,
            opening,
        ))
    }

    /// Checks the page's connection `watched`, with the request of `parts` (#297): whether the session its cookies
    /// bring lives still, and is the one the connection's tokens were signed for; and then, as for an event of the
    /// page, the page's own access and the application's access rule, about the page the tokens name, with the
    /// parameters they carry and the session as the store keeps it now. Tokens with more than one set of parameters
    /// are allowed when each set is.
    ///
    /// It fails closed: a session the store cannot read, and a rule that panics, cannot tell; a page that is no
    /// longer mounted, as after a deploy that moved it, is refused. Nothing is held across the store's answer, its only
    /// wait: the session's lock and the rule are taken after it.
    ///
    /// With `data`, it writes there what the session of an allowed connection keeps, for the application to read (#1880).
    pub(crate) async fn ask(&self, watched: &Watched, parts: Parts, data: Option<&mut KeptData>) -> Asked {
        let (mut session, opened) = self.sessions.open(&parts.headers).await;
        if let Some((id, end)) = session.take_found_ended() {
            self.tell_ended(&id, end, None);
        }
        if let Err(error) = opened {
            tracing::debug!("the store failed to say whether a connection's session lives: {error}");
            return Asked::Unknown;
        }
        let key = SessionKey::new(security::session_key(&self.secret, session.id()));
        if !session.brought() || key != watched.session || (watched.kept && !session.kept()) {
            return Asked::Gone;
        }
        // An error page is no page of the application, so no access is asked: its token, which only development
        // signs, names the topic of its reloads alone (#291).
        if watched.mount == MountId::ERROR_PAGE {
            return match self.live_reload {
                Some(_) => Asked::Allowed,
                None => Asked::Refused,
            };
        }
        let Some(route) = self.routes.page_by_mount(watched.mount) else {
            tracing::debug!("a connection names a page that is not mounted, so it is refused");
            return Asked::Refused;
        };
        let Target::Page(handler) = &route.target else {
            return Asked::Refused;
        };
        let texts = self.texts.current(self.development_poll());
        let (language, locale, _) = self.language_and_cookies(&parts, &session, &texts);
        let mut exchange = Exchange::for_connection(
            parts,
            SessionCell::new(session).keyed(self.secret, false),
            (language, locale),
            texts,
        );
        exchange.base_path = self.base.clone();
        let target = access::Target {
            name: route.name(),
            type_id: route.type_id(),
            resource: false,
        };
        let sign_in = self.access.is_sign_in_page(route.type_id());
        let decided = panics::catch_now(
            || {
                let cx = AccessContext::new(&exchange, Some(target), route.pattern(), Requested::Push, sign_in);
                // Each set of parameters must be allowed; a connection without any, which has no token, is not.
                let mut decided = Access::Deny;
                for params in &watched.params {
                    decided = self
                        .access
                        .page(handler.connection_access(route, params.as_deref(), &cx), &cx);
                    if decided != Access::Allow {
                        break;
                    }
                }
                decided
            },
            self.forward_panics,
        );
        match decided {
            Ok(Access::Allow) => {
                if let Some(data) = data {
                    *data = exchange.session.lock().kept_data().unwrap_or_default();
                }
                Asked::Allowed
            }
            Ok(Access::SignIn | Access::Deny) => Asked::Refused,
            Err(panic) => {
                tracing::error!(
                    page = route.name(),
                    route = route.pattern(),
                    "the access of a page's connection for pushes {panic}: it closes"
                );
                Asked::Unknown
            }
        }
    }
}

/// The refusal of a connection: the same bytes whatever is wrong with it.
fn forbidden() -> Response<Body> {
    plain(StatusCode::FORBIDDEN, "Forbidden")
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
    use crate::lifecycle::{ConnectionListener, Named};

    /// The pages subscribed to the topic `name`.
    fn topic(name: &'static str) -> Audience {
        Topic::new(name).into()
    }

    #[test]
    fn a_push_reaches_the_hub_only_when_its_redirect_goes_to_a_path_or_an_allowed_origin() {
        let origin = crate::app::sites::origin("https://pay.example").unwrap();
        let sites = Sites::new(vec![origin], crate::Mode::Production);
        let pushed = |push: Push| Arc::new(Pushed::new(topic("orders"), push));

        // A push that sends the browser nowhere, or to a path of the application's, is the same.
        for push in [
            Push::new().message(serde_json::json!("hi")),
            Push::redirect("/shop?s=1"),
        ] {
            let push = pushed(push);
            assert!(Arc::ptr_eq(&sent_to_sites(Arc::clone(&push), &sites).unwrap(), &push));
        }

        // Another site's of an allowed origin, as it was parsed.
        let away = sent_to_sites(pushed(Push::redirect("HTTPS://Pay.Example:443/a b")), &sites).unwrap();
        assert_eq!(away.push.answer.redirect.as_deref(), Some("https://pay.example/a%20b"));

        for url in [
            "https://evil.example/",
            "https://pay.example.evil/",
            "http://pay.example/",
            "//pay.example/",
            "javascript:alert(1)",
        ] {
            assert!(sent_to_sites(pushed(Push::redirect(url)), &sites).is_none(), "{url}");
        }
    }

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
            socket: false,
            about: None,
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

        hub.deliver(pushed(topic("people"), "people"));
        hub.deliver(pushed(topic("news"), "news"));
        hub.deliver(pushed(SessionKey::new("ana".into()).into(), "ana"));
        hub.deliver(pushed(PageKey::new("bea-1".into()).into(), "bea-1"));
        hub.deliver(pushed(topic("other"), "other"));

        assert_eq!(drain(&ana), (vec!["people".into(), "ana".into()], false));
        assert_eq!(
            drain(&bea),
            (vec!["people".into(), "news".into(), "bea-1".into()], false)
        );
        assert_eq!(drain(&ana2), (vec!["news".into(), "ana".into()], false));
    }

    #[test]
    fn a_connection_that_leaves_takes_its_audiences_with_it() {
        let hub = Arc::new(Hub::new(8, 100, 16));
        let audiences = || {
            let state = hub.lock();
            let mut sizes: Vec<usize> = state.connections.by_audience.values().map(BTreeSet::len).collect();
            sizes.sort_unstable();
            sizes
        };
        let connect = |page: &str, topics: &[&str]| hub.connect(subscriber("ana", page, topics), None).ok().unwrap();
        let first = connect("1", &["people", "news"]);
        let second = connect("2", &["people"]);
        // The two pages and `news` have one connection each, the session and `people` both.
        assert_eq!(audiences(), [1, 1, 1, 2, 2]);

        drop(first);
        assert_eq!(audiences(), [1, 1, 1]);
        hub.deliver(pushed(topic("people"), "people"));
        assert_eq!(drain(&second), (vec!["people".into()], false));

        // One that ended leaves at the next push for it.
        second.end();
        hub.deliver(pushed(topic("people"), "late"));
        assert_eq!((hub.len(), audiences().len()), (0, 0));
    }

    #[test]
    fn a_page_has_a_socket_while_its_own_is_open_and_takes_pushes() {
        let hub = Arc::new(Hub::new(8, 100, 16));
        let key = |page: &str| PageKey::new(page.into());
        let socket = |page: &str| Subscriber {
            socket: true,
            ..subscriber("ana", page, &[])
        };
        let _events = hub.connect(subscriber("ana", "events", &[]), None).ok().unwrap();
        let dropped = hub.connect(socket("dropped"), None).ok().unwrap();
        let ended = hub.connect(socket("ended"), None).ok().unwrap();
        assert!(!hub.has_socket(&key("events")), "server-sent events are no socket");
        assert!(hub.has_socket(&key("dropped")) && hub.has_socket(&key("ended")));

        drop(dropped);
        ended.end();
        assert!(!hub.has_socket(&key("dropped")));
        assert!(!hub.has_socket(&key("ended")), "it takes no more pushes");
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
        hub.deliver(pushed(topic("people"), "before"));
        let mark = hub.mark();
        hub.deliver(pushed(topic("people"), "1"));
        hub.deliver(pushed(topic("news"), "2"));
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
        let old = pushed(topic("people"), "old");
        hub.deliver(Arc::clone(&old));
        let mark = hub.mark();
        let first = pushed(topic("people"), "1");
        hub.deliver(Arc::clone(&first));
        hub.deliver(pushed(topic("people"), "2"));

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
        hub.deliver(pushed(topic("news"), "1"));
        hub.deliver(pushed(topic("news"), "2"));
        hub.deliver(pushed(topic("people"), "3"));
        // The ring dropped two pushes, not for the page: it misses nothing.
        assert_eq!(caught_up(&hub, &since(&mark, None)), ["3"]);

        hub.deliver(pushed(topic("news"), "4"));
        hub.deliver(pushed(topic("news"), "5"));
        assert_eq!(caught_up(&hub, &since(&mark, None)), ["reload"]);
        let connection = hub
            .connect(subscriber("ana", "p", &["people"]), Some(&since(&mark, None)))
            .ok()
            .unwrap();
        hub.deliver(pushed(topic("people"), "6"));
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
            hub.deliver(pushed(topic("news"), "x"));
        }
        assert!(caught_up(&hub, &since(&mark, None)).is_empty());

        hub.deliver(pushed(topic("news"), "x"));
        assert_eq!(caught_up(&hub, &since(&mark, None)), ["reload"]);
    }

    #[test]
    fn a_hub_that_keeps_no_push_reloads_the_pages_that_missed_one() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let mark = hub.mark();
        hub.deliver(pushed(topic("news"), "1"));
        assert!(caught_up(&hub, &since(&mark, None)).is_empty());

        hub.deliver(pushed(topic("people"), "2"));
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
        both(pushed(topic("people"), "0"));
        let mark = one.mark();
        both(pushed(topic("people"), "1"));
        assert_eq!(caught_up(&two, &since(&mark, None)), ["1"]);

        // A mark whose push this hub never got, as one of a server that restarted: from this hub's first push, when
        // it remembers all since.
        let other = Arc::new(Hub::new(8, 100, 16));
        let lost = other.mark();
        other.deliver(pushed(topic("people"), "x"));
        let restarted = Mark {
            run: other.run,
            count: 1,
            id: "nothing".into(),
        };
        assert_eq!(caught_up(&two, &since(&lost, None)), ["0", "1"]);
        assert_eq!(caught_up(&two, &since(&restarted, None)), ["0", "1"]);

        let forgetful = Arc::new(Hub::new(8, 100, 1));
        for _ in 0..=LOGGED {
            forgetful.deliver(pushed(topic("news"), "x"));
        }
        assert_eq!(caught_up(&forgetful, &since(&restarted, None)), ["reload"]);
    }

    #[test]
    fn a_mark_is_written_and_read_back() {
        let hub = Hub::new(8, 100, 16);
        let empty = hub.mark();
        assert_eq!(Mark::parse(&empty.to_string()), Some(empty.clone()));
        assert!(empty.to_string().ends_with(".0."), "{empty}");
        let push = pushed(topic("people"), "1");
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
    fn a_page_that_takes_the_place_of_its_own_broken_connection_is_not_told_gone() {
        #[derive(Default)]
        struct Heard(Mutex<Vec<Option<ConnectionEnd>>>);
        impl ConnectionListener for Arc<Heard> {
            fn opened(&self, _page: &PageConnection) {
                self.0.lock().unwrap().push(None);
            }
            fn ended(&self, _page: &PageConnection, end: ConnectionEnd) {
                self.0.lock().unwrap().push(Some(end));
            }
        }
        let heard = Arc::new(Heard::default());
        let listener: Named<dyn ConnectionListener> = Named::new::<Arc<Heard>>(Box::new(Arc::clone(&heard)));
        let connections = connections::Connections::new(vec![listener], false, Duration::from_secs(60));
        let hub = Arc::new(Hub::new(1, 100, 0).heard_by(connections));
        let connect = |page: &str| {
            let mut subscriber = subscriber("ana", page, &["people"]);
            subscriber.about = Some(PageConnection::new(
                subscriber.session.clone(),
                subscriber.page.clone(),
                (std::any::TypeId::of::<()>(), "Page", "/".into()),
                subscriber.topics.iter().cloned().collect(),
                false,
                Opening::new(None, Default::default(), None),
            ));
            hub.connect(subscriber, None).ok().unwrap()
        };
        let broken = connect("1");
        let _again = connect("1");
        drop(broken);
        assert_eq!(*heard.0.lock().unwrap(), [None]);
        let _other = connect("2");
        assert_eq!(*heard.0.lock().unwrap(), [None, Some(ConnectionEnd::Limit), None]);
    }

    #[test]
    fn a_push_that_ends_ends_the_connection_after_what_waits() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let ana = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();

        hub.deliver(pushed(topic("t"), "before"));
        hub.deliver(Arc::new(Pushed::new(topic("t"), Push::end())));
        hub.deliver(pushed(topic("t"), "after"));

        assert_eq!(drain(&ana), (vec!["before".into(), "end".into()], true));
        assert_eq!(hub.len(), 0, "an ended connection leaves the hub at the next push");
    }

    #[test]
    fn a_connection_whose_page_reads_too_slowly_ends() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let slow = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();
        for _ in 0..=MAX_WAITING {
            hub.deliver(pushed(topic("t"), "x"));
        }

        assert_eq!(drain(&slow), (vec![], true));
    }

    /// The push of `Pusher::end_session` (#297): as it comes over a bus, from JSON.
    fn reconnect(to: Audience) -> Arc<Pushed> {
        let json = serde_json::to_value(Pushed::reconnect(to)).unwrap();
        assert_eq!(json["reconnect"], serde_json::json!(true), "{json}");
        let pushed: Pushed = serde_json::from_value(json).unwrap();
        assert!(pushed.reconnects());
        Arc::new(pushed)
    }

    #[test]
    fn only_the_push_of_end_session_says_it_closes_connections_and_a_bus_carries_it() {
        let pushed = Pushed::new(topic("people"), Push::new());
        assert!(!pushed.reconnects());
        let json = serde_json::to_value(&pushed).unwrap();
        assert!(json.get("reconnect").is_none(), "{json}");
        let mut json = json;
        // As a server before #297 wrote it, and as one wrote it after.
        assert!(!serde_json::from_value::<Pushed>(json.clone()).unwrap().reconnects());
        json["reconnect"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Pushed>(json).unwrap().reconnects());
    }

    #[test]
    fn a_push_that_reconnects_closes_the_connections_it_is_for_without_a_push_and_is_not_kept() {
        let hub = Arc::new(Hub::new(8, 100, 16));
        let mark = hub.mark();
        let ana = hub.connect(subscriber("ana", "1", &["people"]), None).ok().unwrap();
        let tab = hub.connect(subscriber("ana", "2", &["people"]), None).ok().unwrap();
        let bea = hub.connect(subscriber("bea", "1", &["people"]), None).ok().unwrap();
        hub.deliver(pushed(topic("people"), "waiting"));

        hub.deliver(reconnect(SessionKey::new("ana".into()).into()));

        assert_eq!(drain(&ana), (vec![], true), "closed, and what waited dropped");
        assert_eq!(drain(&tab), (vec![], true));
        assert_eq!(drain(&bea), (vec!["waiting".into()], false), "another session's stays");
        assert_eq!(hub.len(), 1);
        assert_eq!(
            caught_up(&hub, &since(&mark, None)),
            ["waiting"],
            "a page that connects again gets what it missed, and not the push that closed it"
        );
        assert_eq!(hub.mark().count, 1, "it was not counted");
    }

    #[test]
    fn a_refused_connection_drops_what_waits_and_reloads_the_page() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let ana = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();
        hub.deliver(pushed(topic("t"), "waiting"));

        ana.pulsed(&Pulsed::Refused);

        let woken = Arc::new(Woken(Mutex::new(0)));
        let waker = Waker::from(woken);
        let mut cx = Context::from_waker(&waker);
        let Poll::Ready(Some(entry)) = ana.poll_next(&mut cx) else {
            panic!("a push that reloads");
        };
        assert!(entry.pushed.push.answer.reload && entry.pushed.push.end);
        assert!(
            entry.pushed.id.is_empty(),
            "made for the connection alone, without an id"
        );
        assert!(matches!(ana.poll_next(&mut cx), Poll::Ready(None)));
        assert_eq!(hub.len(), 0, "it left the hub");
        hub.deliver(pushed(topic("t"), "after"));
        assert!(
            matches!(ana.poll_next(&mut cx), Poll::Ready(None)),
            "and gets nothing more"
        );
    }

    #[test]
    fn a_connection_that_cannot_tell_closes_without_a_push_and_one_whose_session_is_gone_ends() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let unknown = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();
        let gone = hub.connect(subscriber("ana", "2", &["t"]), None).ok().unwrap();
        let told = hub.connect(subscriber("luis", "3", &["t"]), None).ok().unwrap();
        hub.deliver(pushed(topic("t"), "waiting"));
        // The push that sends the pages of a session that ended to the page for it (#577).
        let mut ended = Push::redirect("/ended");
        ended.session_end = true;
        hub.deliver(Arc::new(Pushed::new(
            Audience::Session(SessionKey::new("luis".into())),
            ended,
        )));

        unknown.pulsed(&Pulsed::Unknown);
        gone.pulsed(&Pulsed::Gone);
        told.pulsed(&Pulsed::Gone);

        assert_eq!(drain(&unknown), (vec![], true));
        assert_eq!(
            drain(&gone),
            (vec!["end".into()], true),
            "nothing of what waited (#1666)"
        );
        let Poll::Ready(Some(entry)) = told.poll_next(&mut Context::from_waker(Waker::noop())) else {
            panic!("the push that says the session ended");
        };
        assert_eq!(entry.pushed.push.answer.redirect.as_deref(), Some("/ended"));
        assert_eq!(drain(&told), (vec!["end".into()], true));
        assert_eq!(hub.len(), 0);
    }

    #[test]
    fn the_first_check_comes_within_the_first_interval_and_never_at_once() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let timer = {
            let asked = Arc::clone(&asked);
            Timer::new(move |duration| {
                asked.lock().unwrap().push(duration);
                Box::pin(std::future::pending())
            })
        };
        let interval = Duration::from_secs(30);
        for _ in 0..64 {
            let mut beat = Beat::jittered(timer.clone(), interval);
            beat.again();
        }
        let asked = asked.lock().unwrap();
        let firsts: Vec<Duration> = asked.iter().step_by(2).copied().collect();
        assert!(
            firsts.iter().all(|first| *first > Duration::ZERO && *first <= interval),
            "{firsts:?}"
        );
        assert!(firsts.iter().any(|first| *first != firsts[0]), "at random moments");
        assert!(
            asked.iter().skip(1).step_by(2).all(|then| *then == interval),
            "then each interval"
        );
    }

    #[test]
    fn a_waiting_connection_is_woken_by_a_push() {
        let hub = Arc::new(Hub::new(8, 100, 0));
        let ana = hub.connect(subscriber("ana", "1", &["t"]), None).ok().unwrap();
        let woken = Arc::new(Woken(Mutex::new(0)));
        let waker = Waker::from(Arc::clone(&woken));
        assert!(ana.poll_next(&mut Context::from_waker(&waker)).is_pending());

        hub.deliver(pushed(topic("t"), "x"));

        assert_eq!(*woken.0.lock().unwrap(), 1);
    }
}
