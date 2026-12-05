//! Session data (#28): what a user's visit keeps across its pages, as Wicket's `Session` does: the logged-in user,
//! the language the user chose, anything the application puts there.
//!
//! # The session
//!
//! A browser gets a [`SessionId`] on its first visit, in the `bails-session` cookie, which binds the pages' states and
//! the request token to it. What the session keeps is a type of the application's own, a `serde` struct with
//! `Default` ([`SessionData`]), given with [`AppBuilder::session`](crate::AppBuilder::session), and read and changed
//! from the contexts of pages and events: [`PageContext::session`](crate::PageContext::session) in a page's `init`
//! and `load`, [`EventContext::session`](crate::EventContext::session) in a handler.
//!
//! ```
//! use bails::{App, EventContext, PageContext, Result};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Visit {
//!     user: Option<String>,
//! }
//!
//! /// Who is logged in, as a page's `load` reads it into the page's data.
//! fn user(cx: &PageContext<'_>) -> Result<Option<String>> {
//!     Ok(cx.session::<Visit>()?.user.clone())
//! }
//!
//! /// A login, in the handler of the login form: a new id, then the user.
//! fn login(cx: &mut EventContext<'_>, user: &str) -> Result<()> {
//!     cx.renew_session();
//!     cx.session::<Visit>()?.user = Some(user.to_owned());
//!     Ok(())
//! }
//!
//! /// A logout: the session and all it kept are gone.
//! fn logout(cx: &mut EventContext<'_>) {
//!     cx.end_session();
//! }
//!
//! let app = App::builder().session::<Visit>().build();
//! ```
//!
//! Rendering does not read it: a page shows its state and its data, and its [`load`](crate::DataPage::load) reads
//! from the session what the page shows.
//!
//! # Where it is kept
//!
//! In a [`SessionStore`]: in memory ([`MemorySessionStore`], the default), sealed into a cookie of its own
//! ([`SealedSessionStore`]), in a SQL database (`bails_sqlx::DatabaseStore::sessions`) or in Redis
//! (`bails_redis::RedisStore::sessions`). A session is kept only when there is something to keep, data other than its
//! default, a language the user chose, or calls kept for the next page the browser shows
//! ([`EventContext::call_on_next_page`](crate::EventContext::call_on_next_page)), not on every visit, and written only
//! when it changed, or to renew its idle timeout, at most once a minute.
//!
//! # Login and logout
//!
//! A login renews the session with [`EventContext::renew_session`](crate::EventContext::renew_session): it gets a
//! new id, against session fixation, and keeps its data. The request token changes with the id, and the states of the
//! old id's pages expire, so the browser goes on to a page: the one the handler sends it to, or the next version of
//! the event's page, kept under the new id. The old id's cookie finds nothing. A logout ends the session with
//! [`EventContext::end_session`](crate::EventContext::end_session): its data, its language and its pages' states go,
//! and the browser gets a new id.
//!
//! # Timeouts
//!
//! A session whose time is up is gone, as if it had never been kept: when it was idle longer than its idle timeout,
//! which each request renews, 30 minutes by default
//! ([`AppBuilder::session_idle_timeout`](crate::AppBuilder::session_idle_timeout)), or lived longer than its
//! absolute timeout since it was first kept, a login's new id included, 12 hours by default
//! ([`AppBuilder::session_absolute_timeout`](crate::AppBuilder::session_absolute_timeout)). The browser keeps its id,
//! and the pages' states expire on their own.
//!
//! Requests of one session at the same time each read the session as it was, and the last to end writes it.
//!
//! # The language
//!
//! The language the user chose with [`EventContext::set_language`](crate::EventContext::set_language) is kept in the
//! session. Each request is answered in it when the application speaks it, and else in the one its `Accept-Language`
//! asks for (#11).

use std::any::{Any, TypeId, type_name};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::ready;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http::{HeaderMap, HeaderValue};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ajax::Call;
use crate::client_info::ClientInfo;
use crate::state::{SealedStore, cookie};
use crate::{
    BoxFuture, Error, ErrorKind, InstanceId, Language, Result, SealingKey, SessionId, StateKey, StateStore, StateToken,
};

/// The name of the cookie that keeps the session in the browser, for a [`SealedSessionStore`].
pub const SESSION_DATA_COOKIE: &str = "bails-session-data";

/// What a session keeps: a type of the application's own, given with
/// [`AppBuilder::session`](crate::AppBuilder::session). Any `serde` struct with `Default` is one; a session starts
/// with the default, and is kept only once it holds something else.
pub trait SessionData: Serialize + DeserializeOwned + Default + Send + Sync + 'static {}

impl<T: Serialize + DeserializeOwned + Default + Send + Sync + 'static> SessionData for T {}

/// Keeps sessions between requests, encoded by the application: on the server in memory ([`MemorySessionStore`]), in a
/// SQL database (the crate `bails-sqlx`) or in Redis (`bails-redis`), or in the browser ([`SealedSessionStore`]). Each
/// passes the suite in `bails_test::stores`.
///
/// A store on the server keeps each session under its id. A store in the browser seals it into a cookie of its own,
/// [`SESSION_DATA_COOKIE`], bound to the id: [`save`](Self::save) gives back the cookie's value, and
/// [`load`](Self::load) opens the one the request brings.
pub trait SessionStore: Send + Sync {
    /// Keeps `session`, the encoded session of `id`, for at least `ttl`, in place of what it kept for `id`. A store
    /// in the browser gives back the value of the session's cookie; one on the server, `None`.
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>>;

    /// The session of `id`, as [`save`](Self::save) got it. `carried` is the value of the session's cookie the
    /// request brings, which a store in the browser opens and one on the server ignores.
    ///
    /// `None` when there is none, or it expired. A cookie that was changed is an error of kind
    /// [`Forbidden`](ErrorKind::Forbidden).
    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>>;

    /// Forgets the session of `id`, which ended. A store in the browser has nothing to forget: the application
    /// removes its cookie.
    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>>;

    /// Forgets the session of `id`, as [`remove`](Self::remove) does, and says whether this call forgot it (#181): of
    /// the requests and the servers that take one session at once, one alone gets `true`, so what follows the end of a
    /// session happens once. `false` when the store keeps nothing for `id`, or nothing that lives: a session whose
    /// time ran out stays for [`take_expired`](Self::take_expired), which tells of it.
    ///
    /// By default, [`remove`](Self::remove), then `true`: a store in the browser keeps nothing to take, so each
    /// request that brings a session ends it as it finds it.
    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move { self.remove(id).await.map(|()| true) })
    }

    /// Takes up to `limit` of the sessions the store forgot without being asked (#181): those whose time ran out,
    /// those it let go to keep within a limit of its own, and those whose expired record a [`save`](Self::save) of the
    /// same id replaced. Each is given once, to one call on one of the servers that share the store, and is gone from
    /// the store after it, so the application tells of each session's end once; a session the application ended
    /// itself, with [`remove`](Self::remove) or [`take`](Self::take), is never among them.
    ///
    /// By default none: a store that cannot tell, as one in the browser, whose sessions the server never sees again
    /// once their browsers drop them.
    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, Result<Vec<(SessionId, Forgotten)>>> {
        let _ = limit;
        Box::pin(ready(Ok(Vec::new())))
    }
}

/// Why a store forgot a session it was not asked to forget: see [`SessionStore::take_expired`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Forgotten {
    /// Its time ran out: it was idle for longer than its idle timeout, or lived for longer than its absolute one.
    Expired,
    /// The store let it go before its time to keep within a limit of its own, as a [`MemorySessionStore`] full of
    /// sessions does.
    Evicted,
}

/// A store shared with the code that made it, as a test that looks into it.
impl<T: SessionStore + ?Sized> SessionStore for Arc<T> {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        (**self).save(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        (**self).load(id, carried)
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        (**self).remove(id)
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        (**self).take(id)
    }

    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, Result<Vec<(SessionId, Forgotten)>>> {
        (**self).take_expired(limit)
    }
}

/// Keeps the sessions in the server's memory, bounded: when it holds more than its limit, the expired ones go, and
/// then those that would expire first.
///
/// It is the default store, and suits one server; with several behind a load balancer, use a store they share or
/// [`SealedSessionStore`].
///
/// It tells which sessions it forgot ([`SessionStore::take_expired`], #181): those it finds expired, at a request, at a
/// save, at a [`take`](SessionStore::take) or when it looks for them, and those it lets go when it is full. It keeps the ids of those not taken yet up to
/// its limit of sessions, and forgets the oldest past it.
pub struct MemorySessionStore {
    limit: usize,
    kept: Mutex<MemorySessions>,
}

/// What a [`MemorySessionStore`] keeps.
#[derive(Default)]
struct MemorySessions {
    sessions: HashMap<SessionId, Kept>,
    /// The sessions it forgot without being asked, not taken yet, the oldest first.
    forgotten: VecDeque<(SessionId, Forgotten)>,
}

struct Kept {
    session: Bytes,
    expires: Instant,
}

impl MemorySessions {
    /// Notes that `id` was forgotten, `why`, keeping the newest `limit`.
    fn forgot(&mut self, id: SessionId, why: Forgotten, limit: usize) {
        if self.forgotten.len() >= limit {
            self.forgotten.pop_front();
        }
        self.forgotten.push_back((id, why));
    }
}

impl Default for MemorySessionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for MemorySessionStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemorySessionStore")
            .field("limit", &self.limit)
            .field("sessions", &self.lock().sessions.len())
            .finish()
    }
}

impl MemorySessionStore {
    /// A store of up to 100 000 sessions.
    pub fn new() -> Self {
        Self::with_limit(100_000)
    }

    /// A store of up to `sessions` sessions, at least 1.
    pub fn with_limit(sessions: usize) -> Self {
        Self {
            limit: sessions.max(1),
            kept: Mutex::default(),
        }
    }

    /// The number of sessions it keeps that have not expired.
    pub fn len(&self) -> usize {
        let now = Instant::now();
        self.lock().sessions.values().filter(|kept| kept.expires > now).count()
    }

    /// Whether it keeps no session that has not expired.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn lock(&self) -> MutexGuard<'_, MemorySessions> {
        // Every change completes before anything can panic, so a poisoned map is still whole.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SessionStore for MemorySessionStore {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        let now = Instant::now();
        let mut kept = self.lock();
        let replaced = kept.sessions.insert(
            id.clone(),
            Kept {
                session,
                expires: now + ttl,
            },
        );
        // A session whose time ran out ended, though its id goes on with a new one.
        if replaced.is_some_and(|replaced| replaced.expires <= now) {
            kept.forgot(id.clone(), Forgotten::Expired, self.limit);
        }
        if kept.sessions.len() > self.limit {
            let expired: Vec<SessionId> = kept
                .sessions
                .iter()
                .filter(|(_, kept)| kept.expires <= now)
                .map(|(id, _)| id.clone())
                .collect();
            for id in expired {
                kept.sessions.remove(&id);
                kept.forgot(id, Forgotten::Expired, self.limit);
            }
        }
        while kept.sessions.len() > self.limit {
            let first = kept
                .sessions
                .iter()
                .filter(|(other, _)| *other != id)
                .min_by_key(|(_, kept)| kept.expires)
                .map(|(first, _)| first.clone())
                .expect("there are other sessions");
            kept.sessions.remove(&first);
            kept.forgot(first, Forgotten::Evicted, self.limit);
        }
        Box::pin(ready(Ok(None)))
    }

    fn load<'a>(&'a self, id: &'a SessionId, _carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        let mut kept = self.lock();
        let found = match kept.sessions.get(id) {
            Some(session) if session.expires > Instant::now() => Some(session.session.clone()),
            Some(_) => {
                kept.sessions.remove(id);
                kept.forgot(id.clone(), Forgotten::Expired, self.limit);
                None
            }
            None => None,
        };
        Box::pin(ready(Ok(found)))
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.lock().sessions.remove(id);
        Box::pin(ready(Ok(())))
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        let mut kept = self.lock();
        let taken = match kept.sessions.remove(id) {
            Some(session) if session.expires > Instant::now() => true,
            Some(_) => {
                kept.forgot(id.clone(), Forgotten::Expired, self.limit);
                false
            }
            None => false,
        };
        Box::pin(ready(Ok(taken)))
    }

    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, Result<Vec<(SessionId, Forgotten)>>> {
        let mut kept = self.lock();
        let mut taken: Vec<(SessionId, Forgotten)> = Vec::new();
        while taken.len() < limit {
            match kept.forgotten.pop_front() {
                Some(forgotten) => taken.push(forgotten),
                None => break,
            }
        }
        if taken.len() < limit {
            let now = Instant::now();
            let expired: Vec<SessionId> = kept
                .sessions
                .iter()
                .filter(|(_, kept)| kept.expires <= now)
                .map(|(id, _)| id.clone())
                .take(limit - taken.len())
                .collect();
            for id in expired {
                kept.sessions.remove(&id);
                taken.push((id, Forgotten::Expired));
            }
        }
        Box::pin(ready(Ok(taken)))
    }
}

/// Keeps the session in the browser, in the cookie [`SESSION_DATA_COOKIE`]: signed with HMAC-SHA256 or encrypted with
/// ChaCha20-Poly1305, with its expiry, and bound to the session's id, as [`SealedStore`] seals pages' states. The
/// server keeps nothing, so any number of servers can answer any request.
///
/// Keys rotate as [`SealedStore`]'s do, and its keys may be the same: a session's cookie and a page's state token
/// cannot stand in for each other. A cookie that was changed is refused: the request is answered with 403, and the
/// cookie removed.
///
/// A cookie holds about 4 KB, so the session must stay small; a larger one is an internal error. A signed session can
/// be read by whoever has the browser; encrypt it when it holds anything the user should not see.
///
/// What the browser keeps, the server cannot take back: a cookie someone kept opens until it expires, after a logout
/// too. Keep the timeouts short, or the sessions on the server, when that matters.
///
/// Nor can it tell which sessions ended on their own (#181): [`take_expired`](SessionStore::take_expired) gives
/// none, as the server never sees a session again once its browser drops the cookie, or keeps it past its time without
/// coming back. And its [`take`](SessionStore::take) answers `true` to every call, as nothing on the server tells which
/// request took a session first: requests at once that end one session each hear that they took it.
#[derive(Debug)]
pub struct SealedSessionStore {
    sealed: SealedStore,
    limit: usize,
}

impl SealedSessionStore {
    /// A store whose cookies are signed, readable but not changeable by the user.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn signed(keys: Vec<SealingKey>) -> Self {
        Self {
            sealed: SealedStore::for_sessions(keys, false),
            limit: 4000,
        }
    }

    /// A store whose cookies are encrypted, neither readable nor changeable by the user.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn encrypted(keys: Vec<SealingKey>) -> Self {
        Self {
            sealed: SealedStore::for_sessions(keys, true),
            limit: 4000,
        }
    }

    /// The largest the cookie's value may be, in bytes; 4000 by default, as browsers keep cookies of up to 4096
    /// bytes, with their names.
    pub fn limit(mut self, bytes: usize) -> Self {
        self.limit = bytes;
        self
    }

    /// The key a session is sealed under: its id alone.
    fn key(id: &SessionId) -> StateKey {
        StateKey {
            session: id.clone(),
            instance: InstanceId(0),
            version: 0,
        }
    }
}

impl SessionStore for SealedSessionStore {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        let cookie = self.sealed.seal(&Self::key(id), &session, ttl);
        let saved = if cookie.as_str().len() > self.limit {
            Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the session takes {} bytes in its cookie, more than the limit of {}: keep less in it, or keep \
                     it on the server",
                    cookie.as_str().len(),
                    self.limit
                ),
            ))
        } else {
            Ok(Some(cookie.as_str().to_owned()))
        };
        Box::pin(ready(saved))
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        let opened = match carried {
            None => Ok(None),
            Some(cookie) => match self.sealed.open(id, &StateToken::new(cookie)) {
                Ok(stored) => Ok(stored.map(|stored| stored.state)),
                Err(error) => {
                    Err(Error::new(ErrorKind::Forbidden, "the session's cookie was changed").with_source(error))
                }
            },
        };
        Box::pin(ready(opened))
    }

    fn remove<'a>(&'a self, _id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(Ok(())))
    }
}

/// The session's data, read and changed through a context: what
/// [`PageContext::session`](crate::PageContext::session) and [`EventContext::session`](crate::EventContext::session)
/// give.
///
/// It holds the session while it lives, so it cannot be kept across an `.await`; take from it what is needed and let it
/// go. Changes are kept when the request is answered.
pub struct SessionGuard<'a, S> {
    session: MutexGuard<'a, RequestSession>,
    data: PhantomData<fn() -> S>,
}

impl<S: SessionData> Deref for SessionGuard<'_, S> {
    type Target = S;

    fn deref(&self) -> &S {
        self.session
            .data
            .as_ref()
            .and_then(|data| data.as_any().downcast_ref())
            .expect("the guard was made for the session's data")
    }
}

impl<S: SessionData> DerefMut for SessionGuard<'_, S> {
    fn deref_mut(&mut self) -> &mut S {
        self.session
            .data
            .as_mut()
            .and_then(|data| data.as_any_mut().downcast_mut())
            .expect("the guard was made for the session's data")
    }
}

impl<S: SessionData + fmt::Debug> fmt::Debug for SessionGuard<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

// What the application does with sessions.

/// The application's type of session data.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SessionType {
    id: TypeId,
    name: &'static str,
}

impl SessionType {
    pub(crate) fn of<S: SessionData>() -> Self {
        Self {
            id: TypeId::of::<S>(),
            name: type_name::<S>(),
        }
    }
}

/// The session's data, of the application's type.
trait AnyData: Send + Sync {
    /// The data, encoded; `None` when it is the default, which there is no need to keep.
    fn kept(&self) -> Result<Option<Vec<u8>>>;

    fn as_any(&self) -> &dyn Any;

    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<S: SessionData> AnyData for S {
    fn kept(&self) -> Result<Option<Vec<u8>>> {
        let encode = |data: &S| {
            postcard::to_allocvec(data).map_err(|error| Error::internal("cannot encode the session's data", error))
        };
        let bytes = encode(self)?;
        Ok((bytes != encode(&S::default())?).then_some(bytes))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A session as its store keeps it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Record {
    /// When it was first kept, in milliseconds since the Unix epoch: for its absolute timeout.
    created: u64,
    /// When it was last written: for its idle timeout.
    seen: u64,
    /// The language the user chose.
    language: Option<String>,
    /// The application's data; `None` when it is the default.
    data: Option<Vec<u8>>,
    /// The calls kept for the next page the browser shows (#63), as JSON; `None` when there are none.
    calls: Option<String>,
    /// The ids of the download tickets the session spent (#179), each with when the ticket expires, in milliseconds
    /// since the Unix epoch: kept until then, so a ticket is spent once.
    spent: Vec<(u64, [u8; 16])>,
    /// What the browser told of itself (#186), when a page asked.
    client: Option<ClientInfo>,
}

/// How many spent download tickets a session keeps at most (#179).
const SPENT_LIMIT: usize = 64;

/// The session of the request being answered.
pub(crate) struct RequestSession {
    ty: Option<SessionType>,
    /// The id the browser sent, in its cookie.
    sent: Option<SessionId>,
    /// The session's id: the one sent, or a new one.
    id: SessionId,
    /// What the store keeps for the id sent.
    stored: Option<Record>,
    /// Whether the request brought the session's cookie, of a store in the browser.
    carried: bool,
    /// The data, once a context asked for it.
    data: Option<Box<dyn AnyData>>,
    /// The language the user chose.
    language: Option<Language>,
    /// Whether a login renewed the session, or a logout ended it, so it has a new id.
    moved: bool,
    /// The calls kept for the next page the browser shows (#63).
    calls: Vec<Call>,
    /// The download tickets the session spent (#179), with when each expires.
    spent: Vec<(u64, [u8; 16])>,
    /// Whether the request spent a ticket, which the session keeps whatever its answer.
    spends: bool,
    /// What the browser told of itself (#186).
    client: Option<ClientInfo>,
}

impl RequestSession {
    fn new(ty: Option<SessionType>, sent: Option<SessionId>, carried: bool) -> Self {
        Self {
            ty,
            id: sent.clone().unwrap_or_else(SessionId::generate),
            sent,
            stored: None,
            carried,
            data: None,
            language: None,
            moved: false,
            calls: Vec::new(),
            spent: Vec::new(),
            spends: false,
            client: None,
        }
    }

    /// The session's id, which a login or a logout changes.
    pub(crate) fn id(&self) -> &SessionId {
        &self.id
    }

    /// Whether the store keeps the session, as the request found it (#13).
    pub(crate) fn kept(&self) -> bool {
        self.stored.is_some()
    }

    /// Whether the request brought a session: its id, in its cookie.
    pub(crate) fn brought(&self) -> bool {
        self.sent.is_some()
    }

    /// Whether a login or a logout gave the session a new id in this request, so the page's tokens are no longer
    /// those of the session: the browser must go on to a page (#10).
    pub(crate) fn moved(&self) -> bool {
        self.moved
    }

    /// The language the user chose.
    pub(crate) fn language(&self) -> Option<&Language> {
        self.language.as_ref()
    }

    pub(crate) fn set_language(&mut self, language: Option<Language>) {
        self.language = language;
    }

    /// A new id, with the same data.
    pub(crate) fn renew(&mut self) {
        self.id = SessionId::generate();
        self.moved = true;
    }

    /// A new id, and nothing kept.
    pub(crate) fn end(&mut self) {
        self.renew();
        self.stored = None;
        self.data = None;
        self.language = None;
        self.calls.clear();
        self.client = None;
    }

    /// What the browser told of itself (#186), when a page of the session asked.
    pub(crate) fn client_info(&self) -> Option<&ClientInfo> {
        self.client.as_ref()
    }

    /// Keeps `client` as what the browser told of itself, in place of what it told before (#186).
    pub(crate) fn set_client_info(&mut self, client: ClientInfo) {
        self.client = Some(client);
    }

    /// Keeps `calls` for the next page the browser shows, after those kept already (#63).
    pub(crate) fn keep_calls(&mut self, calls: Vec<Call>) {
        self.calls.extend(calls);
    }

    /// The calls kept for the next page the browser shows, which this answer makes: none are kept any longer.
    pub(crate) fn take_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }

    /// Spends the download ticket `id`, which expires at `expires`, at `now`, both in milliseconds since the Unix epoch
    /// (#179): `false` when the session spent it before. The session keeps it until it expires, whatever the answer, and
    /// keeps the last [`SPENT_LIMIT`] alone, so a page that downloads in a loop does not grow the session's record: one
    /// forgotten early lets the session download again what it could order again anyway.
    pub(crate) fn spend(&mut self, id: [u8; 16], expires: u64, now: u64) -> bool {
        self.spent.retain(|(until, _)| *until > now);
        if self.spent.iter().any(|(_, spent)| *spent == id) {
            return false;
        }
        if self.spent.len() >= SPENT_LIMIT {
            self.spent.drain(..=self.spent.len() - SPENT_LIMIT);
        }
        self.spent.push((expires, id));
        self.spends = true;
        true
    }

    /// The data, as `S`: decoded from what the store keeps the first time it is asked for, or the default.
    fn data<S: SessionData>(&mut self) -> Result<&mut S> {
        let Some(ty) = self.ty else {
            return Err(Error::new(
                ErrorKind::Internal,
                "the application keeps no session data: give it its type with `AppBuilder::session`",
            ));
        };
        if ty.id != TypeId::of::<S>() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the application's session data is `{}`, not `{}`",
                    ty.name,
                    type_name::<S>()
                ),
            ));
        }
        let data = self.data.get_or_insert_with(|| {
            let stored = self.stored.as_ref().and_then(|record| record.data.as_deref());
            let data = stored.map_or_else(S::default, |bytes| {
                postcard::from_bytes(bytes).unwrap_or_else(|error| {
                    tracing::debug!(
                        "the session's data no longer fits `{}`, so it starts anew: {error}",
                        ty.name
                    );
                    S::default()
                })
            });
            Box::new(data) as Box<dyn AnyData>
        });
        Ok(data
            .as_any_mut()
            .downcast_mut()
            .expect("the data is of the application's type"))
    }
}

/// What names a session to the application without being its id (#66): a keyed hash of the id, made with the
/// application's [secret](crate::AppBuilder::secret), the same for the whole session and another once a login renews
/// its id. The application keeps it where it keeps something of the session, such as an upload, and compares it with
/// the key of a later request: [`PageContext::session_key`](crate::PageContext::session_key) and its kin. Unlike the
/// id, the cookie's secret, it does not let anyone act as the session.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SessionKey(String);

impl SessionKey {
    pub(crate) fn new(key: String) -> Self {
        Self(key)
    }

    /// The key as text: 43 characters of URL-safe base64.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The session of the request being answered, which its contexts share.
pub(crate) struct SessionCell {
    session: Mutex<RequestSession>,
    /// The application's secret, which the session's key is made with.
    secret: [u8; 32],
    /// Whether the request keeps the session it makes when it brings none: a page's or an event's does, a resource's
    /// does not.
    keeps_new: bool,
    /// The cookies the request's handlers set, which its answer gets (#239).
    cookies: crate::cookie::AnswerCookies,
}

impl SessionCell {
    pub(crate) fn new(session: RequestSession) -> Self {
        Self {
            session: Mutex::new(session),
            secret: [0; 32],
            keeps_new: false,
            cookies: crate::cookie::AnswerCookies::default(),
        }
    }

    /// The same cell, whose request's handlers set `cookies` on its answer (#239).
    pub(crate) fn answering(mut self, cookies: crate::cookie::AnswerCookies) -> Self {
        self.cookies = cookies;
        self
    }

    /// The cookies the request's handlers set, which its answer gets (#239).
    pub(crate) fn cookies(&self) -> &crate::cookie::AnswerCookies {
        &self.cookies
    }

    /// The same cell, whose session's key is made with `secret`; `keeps_new` when the request keeps the session it
    /// makes when it brings none.
    pub(crate) fn keyed(mut self, secret: [u8; 32], keeps_new: bool) -> Self {
        self.secret = secret;
        self.keeps_new = keeps_new;
        self
    }

    /// The session's key (#66); `None` when the request brought no session and keeps none.
    pub(crate) fn key(&self) -> Option<SessionKey> {
        let session = self.lock();
        (session.brought() || self.keeps_new)
            .then(|| SessionKey(crate::app::security::session_key(&self.secret, session.id())))
    }

    /// The key of the page `instance` of the session (#13).
    pub(crate) fn page_key(&self, instance: InstanceId) -> crate::push::PageKey {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::page_key(&self.secret, &session, instance)
    }

    /// The token of the page `instance`'s subscription to `topic` (#13), signed for the session as it is now: kept in
    /// the store or not.
    pub(crate) fn push_token(&self, instance: InstanceId, topic: &crate::push::Topic) -> String {
        let session = self.lock();
        let kept = session.stored.is_some() && !session.moved;
        let key = SessionKey(crate::app::security::session_key(&self.secret, session.id()));
        crate::app::security::push_token(&self.secret, &key, instance, kept, topic)
    }

    /// The session's request token, which a form writes for a post without the client (#131).
    pub(crate) fn request_token(&self) -> String {
        crate::app::security::request_token(&self.secret, self.lock().id())
    }

    /// The keys that let the links of the page `instance` send their events to it without the client (#131), for the
    /// session's id as it is now: one render's links, or one link's check, within the request. The session's key is
    /// derived once for all of them (#168).
    pub(crate) fn link_keys(&self, instance: InstanceId) -> crate::app::security::LinkKeys {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::LinkKeys::new(&self.secret, &session, instance)
    }

    /// The keys of the session's renders (#176).
    pub(crate) fn render_keys(&self) -> crate::app::security::RenderKeys {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::RenderKeys::new(&self.secret, &session)
    }

    /// The grant that lets the file field whose control is named `control`, on the page `instance`, bring files
    /// within `limits` (#177).
    pub(crate) fn file_grant(&self, instance: InstanceId, control: &str, limits: &str) -> String {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::file_grant(&self.secret, &session, instance, control, limits)
    }

    /// The session, for the application, which never asks while a guard lives.
    pub(crate) fn lock(&self) -> MutexGuard<'_, RequestSession> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session, for a context that may have lent a guard of it: an error while the guard lives.
    pub(crate) fn borrow(&self) -> Result<MutexGuard<'_, RequestSession>> {
        match self.session.try_lock() {
            Ok(session) => Ok(session),
            Err(TryLockError::Poisoned(poisoned)) => Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => Err(Error::new(
                ErrorKind::Internal,
                "the session is in use: let its guard go before asking for it again",
            )),
        }
    }

    /// The session's data, for a context. An error when the application's data is not an `S`, or a guard of it lives
    /// still.
    pub(crate) fn data<S: SessionData>(&self) -> Result<SessionGuard<'_, S>> {
        let mut session = self.borrow()?;
        session.data::<S>()?;
        Ok(SessionGuard {
            session,
            data: PhantomData,
        })
    }
}

/// What the application does with sessions: where it keeps them, their type and their timeouts.
pub(crate) struct Sessions {
    pub(crate) store: Box<dyn SessionStore>,
    pub(crate) ty: Option<SessionType>,
    pub(crate) idle: Duration,
    pub(crate) absolute: Duration,
}

/// What the end of a request does with its session, worked out while the session is held.
pub(crate) struct Closing {
    id: SessionId,
    write: Write,
    /// The id the browser sent, when its session ended or moved to a new id: what was kept for it goes.
    ended: Option<SessionId>,
    /// Whether the browser gets the id's cookie.
    send_id: bool,
    /// Whether the session's cookie the browser brought no longer fits, so it goes unless a new one takes its place.
    drop_carried: bool,
}

enum Write {
    Nothing,
    Save(Bytes, Duration),
    Remove,
}

impl Closing {
    /// The id the browser sent, when a login or a logout gave the session a new one (#13).
    pub(crate) fn ended(&self) -> Option<&SessionId> {
        self.ended.as_ref()
    }
}

impl Sessions {
    /// The session the request brings: its id, and what the store keeps for it. An error when the store fails, or the
    /// session's cookie was changed: the request is then answered with that error.
    pub(crate) async fn open(&self, headers: &HeaderMap) -> (RequestSession, Result<()>) {
        let sent = SessionId::from_cookies(headers);
        let carried = cookie(headers, SESSION_DATA_COOKIE).filter(|value| !value.is_empty());
        let mut session = RequestSession::new(self.ty, sent.clone(), carried.is_some());
        let Some(id) = sent else {
            return (session, Ok(()));
        };
        let bytes = match self.store.load(&id, carried).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return (session, Ok(())),
            Err(error) => return (session, Err(error)),
        };
        match postcard::from_bytes::<Record>(&bytes) {
            Ok(record) if self.expired(&record, now_millis()) => {
                if let Err(error) = self.store.remove(&id).await {
                    return (session, Err(error));
                }
            }
            Ok(record) => {
                session.language = record.language.as_deref().and_then(Language::parse);
                session.calls = record
                    .calls
                    .as_deref()
                    .and_then(|calls| serde_json::from_str(calls).ok())
                    .unwrap_or_default();
                session.spent.clone_from(&record.spent);
                session.client.clone_from(&record.client);
                session.stored = Some(record);
            }
            Err(error) => tracing::debug!("the session no longer fits its record, so it starts anew: {error}"),
        }
        (session, Ok(()))
    }

    fn expired(&self, record: &Record, now: u64) -> bool {
        now >= record.seen.saturating_add(millis(self.idle))
            || now >= record.created.saturating_add(millis(self.absolute))
    }

    /// How long after it was written a session that did not change is written again, to renew its idle timeout: a
    /// quarter of the timeout, at most a minute.
    fn renew_every(&self) -> u64 {
        millis(self.idle / 4).min(60_000)
    }

    /// Works out what the end of a request does with `session`. Only an answer that is `kept`, a success or a
    /// redirect, keeps what the request did to it; but the download ticket it spent, whatever its answer (#179).
    pub(crate) fn closing(&self, session: &RequestSession, kept: bool) -> Result<Closing> {
        self.closing_at(session, kept, now_millis())
    }

    fn closing_at(&self, session: &RequestSession, kept: bool, now: u64) -> Result<Closing> {
        let mut closing = Closing {
            id: session.id.clone(),
            write: Write::Nothing,
            ended: None,
            send_id: false,
            drop_carried: session.carried && session.stored.is_none(),
        };
        if !kept && (!session.spends || session.moved()) {
            return Ok(closing);
        }
        let stored = session.stored.as_ref();
        let (data, language, calls, client) = if kept {
            let data = match &session.data {
                Some(data) => data.kept()?,
                None => stored.and_then(|record| record.data.clone()),
            };
            let language = session.language.as_ref().map(ToString::to_string);
            let calls = if session.calls.is_empty() {
                None
            } else {
                Some(
                    serde_json::to_string(&session.calls)
                        .map_err(|error| Error::internal("cannot encode the session's calls", error))?,
                )
            };
            (data, language, calls, session.client.clone())
        } else {
            // A failed answer keeps the session as it was, with the ticket it spent.
            (
                stored.and_then(|record| record.data.clone()),
                stored.and_then(|record| record.language.clone()),
                stored.and_then(|record| record.calls.clone()),
                stored.and_then(|record| record.client.clone()),
            )
        };
        let spent: Vec<(u64, [u8; 16])> = session
            .spent
            .iter()
            .filter(|(until, _)| *until > now)
            .copied()
            .collect();
        // What the store keeps for the session's id: nothing yet for a new one.
        let kept_now = session.stored.as_ref().filter(|_| !session.moved());
        closing.drop_carried = session.carried && kept_now.is_none();
        if data.is_none() && language.is_none() && calls.is_none() && spent.is_empty() && client.is_none() {
            if kept_now.is_some() {
                closing.write = Write::Remove;
                closing.drop_carried = session.carried;
            }
        } else {
            let created = session.stored.as_ref().map_or(now, |record| record.created);
            let record = Record {
                created,
                seen: now,
                language,
                data,
                calls,
                spent,
                client,
            };
            let changed = kept_now.is_none_or(|kept| {
                kept.data != record.data
                    || kept.language != record.language
                    || kept.calls != record.calls
                    || kept.spent != record.spent
                    || kept.client != record.client
                    || now.saturating_sub(kept.seen) >= self.renew_every()
            });
            if changed {
                let left = millis(self.absolute).saturating_sub(now.saturating_sub(created));
                let ttl = self.idle.min(Duration::from_millis(left));
                let bytes = postcard::to_allocvec(&record)
                    .map_err(|error| Error::internal("cannot encode the session", error))?;
                closing.write = Write::Save(Bytes::from(bytes), ttl);
            }
        }
        if session.moved() {
            closing.ended = session.sent.clone();
        }
        closing.send_id = session.sent.as_ref() != Some(&session.id);
        Ok(closing)
    }

    /// Does what [`closing`](Self::closing) worked out: the session written or removed, what an ended id kept removed
    /// with its pages' states in `states`. Gives back the `Set-Cookie` headers of the answer.
    pub(crate) async fn close(&self, closing: Closing, states: &dyn StateStore) -> Result<Vec<HeaderValue>> {
        let mut cookies = Vec::new();
        if closing.send_id {
            cookies.push(header(&closing.id.set_cookie())?);
        }
        let mut carried = None;
        match closing.write {
            Write::Nothing => {}
            Write::Save(session, ttl) => carried = self.store.save(&closing.id, session, ttl).await?,
            Write::Remove => self.store.remove(&closing.id).await?,
        }
        if let Some(ended) = &closing.ended {
            self.store.remove(ended).await?;
            states.remove_session(ended).await?;
        }
        match carried {
            Some(value) => {
                if value.is_empty()
                    || !value
                        .bytes()
                        .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b',' | b';' | b'\\'))
                {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        "the session store gave a value that cannot be a cookie's",
                    ));
                }
                cookies.push(header(&format!(
                    "{SESSION_DATA_COOKIE}={value}; Path=/; Secure; HttpOnly; SameSite=Lax"
                ))?);
            }
            None if closing.drop_carried => cookies.push(header(&format!(
                "{SESSION_DATA_COOKIE}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax"
            ))?),
            None => {}
        }
        Ok(cookies)
    }
}

/// A request's session, for the tests of the contexts.
#[cfg(test)]
pub(crate) fn for_tests<S: SessionData>() -> SessionCell {
    SessionCell::new(RequestSession::new(Some(SessionType::of::<S>()), None, false))
}

fn header(value: &str) -> Result<HeaderValue> {
    HeaderValue::from_str(value).map_err(|error| Error::internal("cannot set a cookie", error))
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub(crate) fn now_millis() -> u64 {
    millis(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Visit {
        user: Option<String>,
        visits: u32,
    }

    fn bytes(text: &'static str) -> Bytes {
        Bytes::from_static(text.as_bytes())
    }

    #[tokio::test]
    async fn the_memory_store_keeps_a_session_under_its_id() {
        let store = MemorySessionStore::new();
        let (ana, luis) = (SessionId::generate(), SessionId::generate());

        assert_eq!(store.save(&ana, bytes("ana"), HOUR).await.unwrap(), None);

        assert_eq!(store.load(&ana, None).await.unwrap().unwrap(), "ana");
        assert_eq!(store.load(&luis, Some("ana")).await.unwrap(), None);
        store.save(&ana, bytes("ana again"), HOUR).await.unwrap();
        assert_eq!(store.load(&ana, None).await.unwrap().unwrap(), "ana again");
        assert_eq!(store.len(), 1);

        store.remove(&ana).await.unwrap();
        assert_eq!(store.load(&ana, None).await.unwrap(), None);
        assert!(store.is_empty());
    }

    #[tokio::test]
    async fn the_memory_store_forgets_an_expired_session() {
        let store = MemorySessionStore::new();
        let id = SessionId::generate();

        store.save(&id, bytes("x"), Duration::ZERO).await.unwrap();

        assert!(store.is_empty());
        assert_eq!(store.load(&id, None).await.unwrap(), None);
        assert_eq!(store.lock().sessions.len(), 0, "loading it removed it");
        assert_eq!(
            store.take_expired(10).await.unwrap(),
            [(id, Forgotten::Expired)],
            "it tells of it once"
        );
        assert_eq!(store.take_expired(10).await.unwrap(), []);
    }

    #[tokio::test]
    async fn over_its_limit_the_memory_store_drops_the_expired_sessions_then_those_expiring_first() {
        let store = MemorySessionStore::with_limit(2);
        let ids: Vec<SessionId> = (0..4).map(|_| SessionId::generate()).collect();
        store.save(&ids[0], bytes("0"), Duration::ZERO).await.unwrap();
        store.save(&ids[1], bytes("1"), HOUR).await.unwrap();
        store.save(&ids[2], bytes("2"), HOUR * 2).await.unwrap();
        assert_eq!(store.lock().sessions.len(), 2, "the expired one went");

        store.save(&ids[3], bytes("3"), HOUR / 2).await.unwrap();

        assert_eq!(store.load(&ids[1], None).await.unwrap(), None, "it would expire first");
        assert!(store.load(&ids[2], None).await.unwrap().is_some());
        assert!(
            store.load(&ids[3], None).await.unwrap().is_some(),
            "the one saved stays"
        );
        assert_eq!(
            store.take_expired(1).await.unwrap(),
            [(ids[0].clone(), Forgotten::Expired)]
        );
        assert_eq!(
            store.take_expired(10).await.unwrap(),
            [(ids[1].clone(), Forgotten::Evicted)]
        );
    }

    #[tokio::test]
    async fn the_memory_store_keeps_the_newest_ids_it_forgot_up_to_its_limit() {
        let store = MemorySessionStore::with_limit(2);
        let ids: Vec<SessionId> = (0..5).map(|_| SessionId::generate()).collect();
        for id in &ids {
            store.save(id, bytes("x"), Duration::ZERO).await.unwrap();
            store.load(id, None).await.unwrap();
        }

        let told: Vec<SessionId> = store
            .take_expired(10)
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();

        assert_eq!(told, &ids[3..]);
    }

    #[test]
    fn the_memory_store_keeps_its_sessions_out_of_debug_output() {
        let store = MemorySessionStore::with_limit(5);

        assert_eq!(format!("{store:?}"), "MemorySessionStore { limit: 5, sessions: 0 }");
    }

    fn sealed() -> [SealedSessionStore; 2] {
        let key = SealingKey::new(1, [7; 32]);
        [
            SealedSessionStore::signed(vec![key.clone()]),
            SealedSessionStore::encrypted(vec![key]),
        ]
    }

    #[tokio::test]
    async fn a_sealed_session_comes_back_from_its_cookie_for_its_id_only() {
        for store in sealed() {
            let (id, other) = (SessionId::generate(), SessionId::generate());

            let cookie = store.save(&id, bytes("user=ana"), HOUR).await.unwrap().unwrap();

            assert_eq!(store.load(&id, Some(&cookie)).await.unwrap().unwrap(), "user=ana");
            assert_eq!(store.load(&id, None).await.unwrap(), None);
            assert_eq!(store.load(&other, Some(&cookie)).await.unwrap(), None);
            store.remove(&id).await.unwrap();
            assert!(
                store.load(&id, Some(&cookie)).await.unwrap().is_some(),
                "it keeps nothing to remove"
            );
        }
    }

    #[tokio::test]
    async fn a_sealed_session_expires() {
        for store in sealed() {
            let id = SessionId::generate();

            let cookie = store.save(&id, bytes("x"), Duration::ZERO).await.unwrap().unwrap();

            assert_eq!(store.load(&id, Some(&cookie)).await.unwrap(), None);
        }
    }

    #[tokio::test]
    async fn a_changed_session_cookie_is_refused() {
        for store in sealed() {
            let id = SessionId::generate();
            let cookie = store.save(&id, bytes("user=ana"), HOUR).await.unwrap().unwrap();
            let mut changed = URL_SAFE_NO_PAD.decode(&cookie).unwrap();
            let last = changed.len() - 1;
            changed[last] ^= 1;

            for cookie in [URL_SAFE_NO_PAD.encode(changed), "junk".into(), String::new()] {
                let error = store.load(&id, Some(&cookie)).await.unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Forbidden, "{cookie}");
            }
        }
    }

    #[tokio::test]
    async fn a_state_token_is_no_session_cookie_and_the_other_way_round() {
        let key = SealingKey::new(1, [7; 32]);
        let (sessions, states) = (
            SealedSessionStore::encrypted(vec![key.clone()]),
            SealedStore::encrypted(vec![key]),
        );
        let id = SessionId::generate();
        let state = states
            .save(&SealedSessionStore::key(&id), bytes("state"), HOUR)
            .await
            .unwrap();
        let session = sessions.save(&id, bytes("session"), HOUR).await.unwrap().unwrap();

        assert_eq!(
            sessions.load(&id, Some(state.as_str())).await.unwrap_err().kind(),
            ErrorKind::Forbidden
        );
        assert_eq!(
            states.load(&id, &StateToken::new(session)).await.unwrap_err().kind(),
            ErrorKind::Forbidden
        );
    }

    #[tokio::test]
    async fn a_sealed_session_over_its_limit_is_an_internal_error() {
        let store = SealedSessionStore::signed(vec![SealingKey::generate(1)]).limit(200);
        let id = SessionId::generate();

        let error = store.save(&id, Bytes::from(vec![b'x'; 100]), HOUR).await.unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(error.to_string().contains("more than the limit of 200"), "{error}");
        assert!(store.save(&id, bytes("small"), HOUR).await.unwrap().is_some());
    }

    #[test]
    fn the_data_is_the_default_until_it_changes() {
        let cell = for_tests::<Visit>();

        assert_eq!(*cell.data::<Visit>().unwrap(), Visit::default());
        assert_eq!(
            cell.lock().data.as_ref().unwrap().kept().unwrap(),
            None,
            "nothing to keep"
        );

        cell.data::<Visit>().unwrap().visits += 1;

        assert_eq!(cell.data::<Visit>().unwrap().visits, 1);
        assert!(cell.lock().data.as_ref().unwrap().kept().unwrap().is_some());
    }

    #[test]
    fn the_data_is_of_the_applications_type() {
        let cell = for_tests::<Visit>();

        let error = cell.data::<String>().unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(
            error
                .message()
                .contains("is `bails::session::tests::Visit`, not `alloc::string::String`"),
            "{error}"
        );

        let none = SessionCell::new(RequestSession::new(None, None, false));
        let error = none.data::<Visit>().unwrap_err();
        assert!(error.message().contains("AppBuilder::session"), "{error}");
    }

    #[test]
    fn the_data_is_lent_once_at_a_time() {
        let cell = for_tests::<Visit>();
        let guard = cell.data::<Visit>().unwrap();

        let error = cell.data::<Visit>().unwrap_err();

        assert!(error.message().contains("the session is in use"), "{error}");
        drop(guard);
        assert!(cell.data::<Visit>().is_ok());
    }

    fn sessions() -> Sessions {
        Sessions {
            store: Box::new(MemorySessionStore::new()),
            ty: Some(SessionType::of::<Visit>()),
            idle: HOUR,
            absolute: HOUR * 12,
        }
    }

    #[test]
    fn a_session_with_nothing_to_keep_is_not_written() {
        let sessions = sessions();
        let session = RequestSession::new(sessions.ty, Some(SessionId::generate()), false);

        let closing = sessions.closing(&session, true).unwrap();

        assert!(matches!(closing.write, Write::Nothing));
        assert!(!closing.send_id && closing.ended.is_none());
    }

    #[test]
    fn a_session_that_did_not_change_is_written_again_to_renew_its_idle_timeout() {
        let sessions = sessions();
        let record = |seen| Record {
            created: 0,
            seen,
            language: Some("es".into()),
            data: None,
            calls: None,
            spent: Vec::new(),
            client: None,
        };
        let mut session = RequestSession::new(sessions.ty, Some(SessionId::generate()), false);
        session.language = Language::parse("es");

        session.stored = Some(record(now_millis()));
        assert!(matches!(
            sessions.closing(&session, true).unwrap().write,
            Write::Nothing
        ));

        session.stored = Some(record(now_millis() - 60_000));
        assert!(matches!(
            sessions.closing(&session, true).unwrap().write,
            Write::Save(..)
        ));
    }

    #[test]
    fn a_session_lives_no_longer_than_its_timeouts() {
        let sessions = sessions();
        let now = now_millis();
        let record = |created, seen| Record {
            created,
            seen,
            language: None,
            data: None,
            calls: None,
            spent: Vec::new(),
            client: None,
        };

        assert!(!sessions.expired(&record(now - 1000, now - 1000), now));
        assert!(sessions.expired(&record(now, now - millis(HOUR)), now), "idle");
        assert!(sessions.expired(&record(now - millis(HOUR * 12), now), now), "absolute");
    }

    #[test]
    fn a_download_ticket_is_spent_once_until_it_expires() {
        let mut session = RequestSession::new(None, Some(SessionId::generate()), false);
        let (one, two) = ([1; 16], [2; 16]);

        assert!(session.spend(one, 2_000, 1_000));
        assert!(!session.spend(one, 2_000, 1_500), "spent");
        assert!(session.spend(two, 3_000, 1_500));
        assert!(session.spend(one, 4_000, 2_000), "expired, and forgotten");
        assert_eq!(session.spent, [(3_000, two), (4_000, one)]);
    }

    #[test]
    fn a_session_keeps_the_last_spent_tickets_alone() {
        let mut session = RequestSession::new(None, Some(SessionId::generate()), false);
        let id = |n: usize| {
            let mut id = [0; 16];
            id[..8].copy_from_slice(&(n as u64).to_be_bytes());
            id
        };
        for n in 0..SPENT_LIMIT + 10 {
            assert!(session.spend(id(n), 61_000, 1_000));
        }
        assert_eq!(session.spent.len(), SPENT_LIMIT);
        assert_eq!(session.spent[0].1, id(10), "the oldest went first");
        assert!(!session.spend(id(SPENT_LIMIT + 9), 61_000, 1_000), "the last are kept");
        assert!(session.spend(id(0), 61_000, 1_000), "forgotten early");
    }

    #[test]
    fn a_spent_ticket_is_kept_whatever_the_answer_and_forgotten_once_it_expires() {
        let sessions = sessions();
        let mut session = RequestSession::new(sessions.ty, Some(SessionId::generate()), false);
        session.language = Language::parse("es");
        session.stored = Some(Record {
            created: 0,
            seen: 1_000,
            language: Some("en".into()),
            data: None,
            calls: None,
            spent: Vec::new(),
            client: None,
        });
        assert!(matches!(
            sessions.closing_at(&session, false, 1_000).unwrap().write,
            Write::Nothing
        ));

        assert!(session.spend([7; 16], 61_000, 1_000));
        let Write::Save(bytes, _) = sessions.closing_at(&session, false, 1_000).unwrap().write else {
            panic!("a spent ticket is kept after an error too");
        };
        let record: Record = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(record.spent, [(61_000, [7; 16])]);
        assert_eq!(
            record.language.as_deref(),
            Some("en"),
            "what the failed request changed is not kept"
        );

        // Once it expired, the session has nothing to keep.
        session.language = None;
        session.stored = Some(Record {
            language: None,
            ..record
        });
        assert!(matches!(
            sessions.closing_at(&session, true, 61_000).unwrap().write,
            Write::Remove
        ));
    }

    #[tokio::test]
    async fn a_session_kept_in_the_browser_goes_in_a_cookie_of_its_own() {
        let sessions = Sessions {
            store: Box::new(SealedSessionStore::signed(vec![SealingKey::generate(1)])),
            ..sessions()
        };
        let states = crate::MemoryStore::new();
        let cell = SessionCell::new(RequestSession::new(sessions.ty, None, false));
        cell.data::<Visit>().unwrap().visits = 1;

        let closing = sessions.closing(&cell.lock(), true).unwrap();
        let cookies = sessions.close(closing, &states).await.unwrap();

        let cookies: Vec<&str> = cookies.iter().map(|cookie| cookie.to_str().unwrap()).collect();
        assert_eq!(cookies.len(), 2, "{cookies:?}");
        assert!(
            cookies[0].starts_with("bails-session="),
            "the new id first: {cookies:?}"
        );
        assert!(cookies[1].starts_with("bails-session-data="), "{cookies:?}");
        assert!(
            cookies[1].ends_with("; Path=/; Secure; HttpOnly; SameSite=Lax"),
            "{cookies:?}"
        );

        let mut session = RequestSession::new(sessions.ty, Some(SessionId::generate()), true);
        session.end();
        let closing = sessions.closing(&session, true).unwrap();
        let cookies = sessions.close(closing, &states).await.unwrap();

        assert_eq!(
            cookies[1].to_str().unwrap(),
            "bails-session-data=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
            "an ended session's cookie is removed"
        );
    }

    #[test]
    fn what_a_failed_request_did_to_the_session_is_not_kept() {
        let sessions = sessions();
        let cell = SessionCell::new(RequestSession::new(sessions.ty, Some(SessionId::generate()), true));
        cell.data::<Visit>().unwrap().visits = 3;
        cell.lock().renew();

        let closing = sessions.closing(&cell.lock(), false).unwrap();

        assert!(matches!(closing.write, Write::Nothing));
        assert!(!closing.send_id && closing.ended.is_none());
        assert!(closing.drop_carried, "a session's cookie that opened to nothing goes");
    }
}
