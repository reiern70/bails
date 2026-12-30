//! Keeps Bails' page states, and the users' sessions, in Redis (#15), on one node or a cluster, through the `redis`
//! crate; and carries what the servers push to the pages between them ([`RedisPushBus`], #13).
//!
//! [`RedisStore`] keeps each version of a page's state under a key of its own, which Redis lets expire with the
//! state's time to live: no cleanup job is needed. It is shared, so several servers behind one load balancer find the
//! same states, and its keys start with a prefix, `bails` unless the application names another, so several
//! applications can share one Redis.
//!
//! ```
//! # async fn example() -> bails::Result<()> {
//! use bails::App;
//! use bails_redis::RedisStore;
//!
//! let store = RedisStore::connect("redis://127.0.0.1:6379").await?.prefix("shop");
//! let app = App::builder().session_store(store.sessions()).store(store).build();
//! # let _ = app;
//! # Ok(())
//! # }
//! ```
//!
//! # Encrypted connections
//!
//! **A `redis://` URL is not encrypted** (#1671): the password, the sessions and the pages' states cross the network as
//! they are. For TLS, turn on the feature `tls` of this crate and write the URL with `rediss://`, with two `s`, and the
//! port on which the server speaks TLS:
//!
//! ```toml
//! bails-redis = { version = "0.1", features = ["tls"] }
//! ```
//!
//! ```text
//! rediss://user:password@redis.example.com:6380
//! ```
//!
//! It never falls back: without the feature, or when the server speaks no TLS, a `rediss://` URL does not connect. The
//! server's certificate and name are checked against the certificates the system trusts; for an authority of your own,
//! add its certificate to the system's, or name its file in the environment variable `SSL_CERT_FILE`. The same holds
//! for the stores, the backings, the clusters and [`RedisPushBus`].
//!
//! TLS goes through `rustls`, with the provider of cryptography the process installed, or else `ring`, which the first
//! `rediss://` URL installs. `ring` has no post-quantum key exchange; an application that wants one
//! installs another provider, such as `rustls`' own of `aws-lc-rs`, before it connects.
//!
//! # The keys
//!
//! For a session `<session>`, with the prefix `bails`:
//!
//! - `bails:{<session>}:<instance>:<version>`: a version of a page's state, which expires with it;
//! - `bails:{<session>}:<instance>:versions`: the versions of a page, a sorted set by when they were saved;
//! - `bails:{<session>}:<instance>:renders`: the page's last 64 spent renders (#176), each its id in 16 hexadecimal
//!   digits, a sorted set by the number of the version each one's event makes;
//! - `bails:{<session>}:<instance>:spent`: a hash of what else the page's spent renders hold (#218): for each render,
//!   `of:<render>`, the number of the version it is of (#390); for each render whose event left the version it
//!   rendered as it was, `<render>`, the number of that version, which the store kept; and `forgotten`, when the
//!   newest render the page forgot past the 64 was made, in milliseconds since the Unix epoch;
//! - `bails:{<session>}:pages`: the pages of the session, a sorted set by when they were last saved;
//! - `bails:{<session>}:session`: the user's session, for the store's [`sessions`](RedisStore::sessions), which
//!   expires with it;
//! - `bails:{sessions}:expiries`: the sessions by when they expire (#181), a sorted set, for all the sessions;
//! - `bails:spent:<mark>`: a render spent by a page of a store that keeps its state in the page, for the store's
//!   [`spent_set`](RedisStore::spent_set) (#198), with the note of what its first event made, empty until then, which
//!   expires with it.
//!
//! The sets live as long as the longest-lived state they name, or render. A save keeps the last versions of its page and the
//! last pages of its session ([`RedisStoreLimits`]), in a Lua script, so it is one round trip and happens at once;
//! ending a session removes its keys the same way. An event's render is spent (#176) in a script too, in one round
//! trip: the version the render's event kept, or its score, if it was spent; else, when it was made no later than the
//! newest render the page forgot (#218), an error of kind [`Expired`](ErrorKind::Expired); or else the next version
//! number, one higher than the highest of the page's spent renders, its versions kept and the version rendered; in
//! the next [slot](RenderKey::slot) of its id when another version's render holds it (#390). A
//! version an event left as it was is kept (#218) in a script as well, in one round trip: its time to live renewed,
//! the newest of its page and its page the newest of its session, as a save would, and the render's event noted as
//! having kept it. The ids of the renders are written in hexadecimal so that the scripts read when each was made from
//! its first 11 digits exactly, which Lua's numbers could not from the id. All the keys of a session share the hash
//! tag `{<session>}`, so in a cluster they are on one node, where the scripts can reach them all.
//!
//! # Sessions that ended on their own
//!
//! Redis lets a session's key expire and says nothing, so the sessions note when each expires in
//! `bails:{sessions}:expiries`, to tell the application which of them ended on their own
//! ([`SessionStore::take_expired`], #181), each once, to one of the servers:
//!
//! - A save writes the session's key, then notes its expiry, by Redis' clock, in a script of its own; one round trip
//!   more per save of a session, which Bails saves when it changes, or at most once a minute to renew it.
//! - `take_expired` reads the entries past their time, and asks for each whether its key is gone; a script then takes
//!   the entry only if it is still past its time, so of the servers that ask at once one alone takes it. An entry
//!   whose key lives on, as after a save that stopped between its two steps, gets the key's time to live instead.
//! - A save whose entry was past its time, as when a browser brings back the cookie of a session that ended, takes it
//!   there, and keeps its id for `take_expired` on that server, the newest 10,000.
//! - [`take`](SessionStore::take) deletes the key: the call that deleted it took the session, and removes its entry.
//!   A key that expired is not taken: its entry stays for `take_expired`.
//! - Entries more than a day past their time go at the next save: the sessions of an application that never takes
//!   them, or that stopped for that long, are not told.
//!
//! The expiries are one key, with a hash tag of its own, `{sessions}`, so in a cluster they live on one node, apart
//! from the sessions' keys, and no script reaches both: a save writes the session's key and then the entry, and the
//! entry is taken only when its key is gone. The scripts read Redis' clock with `TIME`, which needs Redis 5 or later.
//! With a `maxmemory` policy of `allkeys-*`, Redis may evict the expiries themselves, and with them what the
//! application would be told; a `volatile-*` policy keeps them, as they have no time to live, and a session's key it
//! evicts is told of when the session's time would have run out. Each session costs an entry there of about a hundred
//! bytes while it lives.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::session::{Forgotten, IsSession, Replaced, SessionStore};
use bails::state::{
    InstanceId, RENDER_SLOTS, RenderKey, SessionId, Spend, SpentId, SpentSet, StateKey, StateStore, StateToken,
    StoredState,
};
use bails::{BoxFuture, Error, ErrorKind};
use bytes::Bytes;
use redis::aio::{ConnectionLike, ConnectionManager};
use redis::cluster_async::ClusterConnection;
use redis::{AsyncCommands, IntoConnectionInfo, Script};
// Only the tests in Docker use it, but a dev-dependency cannot be optional.
#[cfg(feature = "containers")]
use testcontainers_modules as _;

mod backing;
mod push;
mod tls;

pub use backing::{DEFAULT_BACKING_PREFIX, RedisBacking};
pub use push::{DEFAULT_CHANNEL, RedisPushBus};

/// The keys' prefix, unless the application names another.
pub const DEFAULT_PREFIX: &str = "bails";

/// The longest time to live Redis is asked for: a hundred years, which no state needs, and far from overflowing.
const LONGEST_TTL: Duration = Duration::from_secs(100 * 365 * 24 * 3600);

/// Saves a version, and trims the page's versions and the session's pages to the limits.
///
/// KEYS: the state, the page's versions, the session's pages. ARGV: the state, its time to live in milliseconds, when
/// it was saved, the version, the instance, the versions per page, the pages per session, and the prefix of the
/// session's keys.
static SAVE: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local ttl = tonumber(ARGV[2])
if ttl <= 0 then
    redis.call('DEL', KEYS[1])
    redis.call('ZREM', KEYS[2], ARGV[4])
    return 0
end
redis.call('SET', KEYS[1], ARGV[1], 'PX', ttl)
redis.call('ZADD', KEYS[2], ARGV[3], ARGV[4])
redis.call('ZADD', KEYS[3], ARGV[3], ARGV[5])
for _, set in ipairs({KEYS[2], KEYS[3]}) do
    if redis.call('PTTL', set) < ttl then
        redis.call('PEXPIRE', set, ttl)
    end
end
local session = ARGV[8]
local old = redis.call('ZRANGE', KEYS[2], 0, -(tonumber(ARGV[6]) + 1))
for _, version in ipairs(old) do
    redis.call('DEL', session .. ARGV[5] .. ':' .. version)
    redis.call('ZREM', KEYS[2], version)
end
local gone = redis.call('ZRANGE', KEYS[3], 0, -(tonumber(ARGV[7]) + 1))
for _, page in ipairs(gone) do
    local versions = session .. page .. ':versions'
    for _, version in ipairs(redis.call('ZRANGE', versions, 0, -1)) do
        redis.call('DEL', session .. page .. ':' .. version)
    end
    redis.call('DEL', versions, session .. page .. ':renders', session .. page .. ':spent')
    redis.call('ZREM', KEYS[3], page)
end
return 1
",
    )
});

/// Removes every key of a session. KEYS: the session's pages. ARGV: the prefix of the session's keys.
static REMOVE_SESSION: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local session = ARGV[1]
for _, page in ipairs(redis.call('ZRANGE', KEYS[1], 0, -1)) do
    local versions = session .. page .. ':versions'
    for _, version in ipairs(redis.call('ZRANGE', versions, 0, -1)) do
        redis.call('DEL', session .. page .. ':' .. version)
    end
    redis.call('DEL', versions, session .. page .. ':renders', session .. page .. ':spent')
end
redis.call('DEL', KEYS[1])
return 1
",
    )
});

/// Spends a render (#176) in a slot of its id (#390): its version number when it was spent, the one it kept if it kept
/// one (#218), or else the next one, which it takes; unless the render was made no later than the newest one the page
/// forgot, or the slot holds a render of another version.
///
/// KEYS: the page's spent renders, the page's versions, the session's pages, what else the page's renders hold. ARGV:
/// the slot, in 16 hexadecimal digits, the version rendered, the time to live in milliseconds, how many spent renders
/// the page keeps, the time for the session's pages, the instance, when the render was made, and the latest time a
/// render may have been made, now and the time to live. Gives whether the render was spent now (1), before (0), is
/// older than those the page remembers (2), or the slot holds a render of another version (3), and the version number.
/// The page joins the session's pages, so its renders go with them. A render forgotten past the limit notes when it was
/// made, from the first 11 digits of its id, for the page, unless that is later than the latest time, as a render an
/// older Bails noted in decimal digits reads.
static SPEND: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local spent = redis.call('ZSCORE', KEYS[1], ARGV[1])
if spent then
    local of = redis.call('HGET', KEYS[4], 'of:' .. ARGV[1])
    if of and tonumber(of) ~= tonumber(ARGV[2]) then
        return {3, 0}
    end
    local kept = redis.call('HGET', KEYS[4], ARGV[1])
    return {0, tonumber(kept or spent)}
end
local forgotten = tonumber(redis.call('HGET', KEYS[4], 'forgotten') or '-1')
if tonumber(ARGV[7]) <= forgotten then
    return {2, 0}
end
local version = tonumber(ARGV[2])
local top = redis.call('ZRANGE', KEYS[1], -1, -1, 'WITHSCORES')
if top[2] and tonumber(top[2]) > version then
    version = tonumber(top[2])
end
for _, saved in ipairs(redis.call('ZRANGE', KEYS[2], 0, -1)) do
    if tonumber(saved) > version then
        version = tonumber(saved)
    end
end
version = version + 1
redis.call('ZADD', KEYS[1], version, ARGV[1])
redis.call('HSET', KEYS[4], 'of:' .. ARGV[1], ARGV[2])
local gone = redis.call('ZRANGE', KEYS[1], 0, -(tonumber(ARGV[4]) + 1))
if #gone > 0 then
    for _, render in ipairs(gone) do
        local made = tonumber(string.sub(render, 1, 11), 16)
        if made and made > forgotten and made <= tonumber(ARGV[8]) then
            forgotten = made
        end
        redis.call('HDEL', KEYS[4], render, 'of:' .. render)
    end
    redis.call('HSET', KEYS[4], 'forgotten', string.format('%.0f', forgotten))
    redis.call('ZREMRANGEBYRANK', KEYS[1], 0, -(tonumber(ARGV[4]) + 1))
end
redis.call('ZADD', KEYS[3], ARGV[5], ARGV[6])
local ttl = tonumber(ARGV[3])
for _, set in ipairs({KEYS[1], KEYS[3], KEYS[4]}) do
    if redis.call('PTTL', set) < ttl then
        redis.call('PEXPIRE', set, ttl)
    end
end
return {1, version}
",
    )
});

/// Keeps a version whose render's event left it as it was (#218): its time to live renewed, the newest of its page, its
/// page the newest of its session, and, while the page remembers the render, the render noted as having kept it, in
/// the slot of its version (#390).
///
/// KEYS: the version, the page's versions, the session's pages, the page's spent renders, what else they hold. ARGV:
/// the version's number, the time to live in milliseconds, the time for the version and its page, the instance, and
/// the render's slots, each in 16 hexadecimal digits. Gives 1 when it kept the version, 0 when the version is gone.
static KEEP: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local ttl = tonumber(ARGV[2])
if ttl <= 0 or redis.call('EXISTS', KEYS[1]) == 0 then
    return 0
end
if redis.call('PTTL', KEYS[1]) < ttl then
    redis.call('PEXPIRE', KEYS[1], ttl)
end
redis.call('ZADD', KEYS[2], ARGV[3], ARGV[1])
redis.call('ZADD', KEYS[3], ARGV[3], ARGV[4])
for slot = 5, #ARGV do
    if redis.call('ZSCORE', KEYS[4], ARGV[slot])
        and tonumber(redis.call('HGET', KEYS[5], 'of:' .. ARGV[slot])) == tonumber(ARGV[1]) then
        redis.call('HSET', KEYS[5], ARGV[slot], ARGV[1])
        break
    end
end
for _, set in ipairs({KEYS[2], KEYS[3], KEYS[5]}) do
    if redis.call('PTTL', set) < ttl then
        redis.call('PEXPIRE', set, ttl)
    end
end
return 1
",
    )
});

/// How many spent renders a page keeps (#176); those of the lowest version numbers go first.
const RENDERS_PER_PAGE: usize = 64;

/// Notes in the sessions' expiries when a session saved now expires (#181), and gives 1 when the session's last entry
/// there had expired, so the save brings back the id of a session that ended.
///
/// KEYS: the sessions' expiries. ARGV: the session, and its time to live in milliseconds, 0 when the save removed it.
/// Entries more than a day past their time go: their sessions were not taken by then.
static NOTE_EXPIRY: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
local last = redis.call('ZSCORE', KEYS[1], ARGV[1])
local ttl = tonumber(ARGV[2])
if ttl > 0 then
    redis.call('ZADD', KEYS[1], now + ttl, ARGV[1])
else
    redis.call('ZREM', KEYS[1], ARGV[1])
end
redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', now - 86400000)
if last and tonumber(last) <= now then
    return 1
end
return 0
",
    )
});

/// Notes in the sessions' expiries when a session written in place of the one kept now expires (#1660), unless its entry
/// went meanwhile with a session that was taken. KEYS: the sessions' expiries. ARGV: the session, and its time to live in
/// milliseconds.
static RENEW_EXPIRY: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
return redis.call('ZADD', KEYS[1], 'XX', now + tonumber(ARGV[2]), ARGV[1])
",
    )
});

/// The sessions whose entry in the sessions' expiries is past its time (#181). KEYS: the sessions' expiries. ARGV:
/// how many at most.
static EXPIRED: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
return redis.call('ZRANGEBYSCORE', KEYS[1], '-inf', now, 'LIMIT', 0, tonumber(ARGV[1]))
",
    )
});

/// Takes a session from the sessions' expiries (#181): gives 1 to the one call that removes its entry, when it is
/// past its time and the session's key is gone. When the key lives on, as after a save that stopped before it noted
/// the new expiry, its entry gets the key's time to live, and stays.
///
/// KEYS: the sessions' expiries. ARGV: the session, and the time to live of its key in milliseconds, 0 when it is
/// gone.
static TAKE_EXPIRED: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
local score = redis.call('ZSCORE', KEYS[1], ARGV[1])
if not score or tonumber(score) > now then
    return 0
end
local ttl = tonumber(ARGV[2])
if ttl > 0 then
    redis.call('ZADD', KEYS[1], now + ttl, ARGV[1])
    return 0
end
redis.call('ZREM', KEYS[1], ARGV[1])
return 1
",
    )
});

/// How many ids of sessions whose expired key a save replaced a store keeps until the sessions' `take_expired` takes
/// them (#181).
const FORGOTTEN_KEPT: usize = 10_000;

/// How many ids of sessions are read at once, as one is looked for by its key.
const LISTED: usize = 1000;

/// How much a [`RedisStore`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RedisStoreLimits {
    /// Page instances of one session; those saved longest ago go first.
    pub pages_per_session: usize,
    /// Versions of one page instance; those saved longest ago go first.
    pub versions_per_page: usize,
}

impl Default for RedisStoreLimits {
    /// 20 pages per session, 10 versions each, as a [`MemoryStore`](bails::state::MemoryStore) keeps.
    fn default() -> Self {
        Self {
            pages_per_session: 20,
            versions_per_page: 10,
        }
    }
}

/// Keeps the states in Redis; see [the crate](crate). Its tokens are `<instance>.<version>`, looked up within the
/// session that asks.
///
/// It works on any of the `redis` crate's async connections: a [`ConnectionManager`] to one node, which
/// [`connect`](RedisStore::connect) opens and which reconnects by itself, or a [`ClusterConnection`], which
/// [`connect_cluster`](RedisStore::connect_cluster) opens. It is cheap to clone: the clones share the connection.
#[derive(Clone)]
pub struct RedisStore<C = ConnectionManager> {
    connection: C,
    prefix: Arc<str>,
    limits: RedisStoreLimits,
    clock: Arc<std::sync::atomic::AtomicI64>,
    forgotten: Arc<Mutex<VecDeque<SessionId>>>,
}

impl<C> fmt::Debug for RedisStore<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedisStore")
            .field("prefix", &self.prefix)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl RedisStore<ConnectionManager> {
    /// A store on one Redis node, at `url`, such as `redis://127.0.0.1:6379`, through a connection that reconnects
    /// by itself. With the feature `tls`, a `rediss://` URL connects with TLS: see
    /// [the crate](crate#encrypted-connections).
    pub async fn connect(url: impl IntoConnectionInfo) -> bails::Result<Self> {
        let client = tls::client(url).map_err(cannot_connect)?;
        let connection = ConnectionManager::new(client).await.map_err(cannot_connect)?;
        Ok(Self::new(connection))
    }
}

impl RedisStore<ClusterConnection> {
    /// A store on a Redis cluster, which it finds through `nodes`: one or more of its nodes' URLs.
    pub async fn connect_cluster<T: IntoConnectionInfo>(nodes: impl IntoIterator<Item = T>) -> bails::Result<Self> {
        let client = tls::cluster(nodes).map_err(cannot_connect)?;
        let connection = client.get_async_connection().await.map_err(cannot_connect)?;
        Ok(Self::new(connection))
    }
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> RedisStore<C> {
    /// A store on `connection`, with the keys' prefix `bails` and the [default limits](RedisStoreLimits::default).
    pub fn new(connection: C) -> Self {
        Self {
            connection,
            prefix: Arc::from(DEFAULT_PREFIX),
            limits: RedisStoreLimits::default(),
            clock: Arc::default(),
            forgotten: Arc::default(),
        }
    }

    /// Starts the keys with `prefix`, so several applications can share one Redis.
    ///
    /// # Panics
    ///
    /// When `prefix` is empty or holds `{`, `}` or whitespace: the braces would change the keys' hash tag.
    pub fn prefix(mut self, prefix: &str) -> Self {
        self.prefix = Arc::from(checked_prefix(prefix));
        self
    }

    /// Keeps as much as `limits` says; each is at least 1.
    pub fn limits(mut self, limits: RedisStoreLimits) -> Self {
        self.limits = RedisStoreLimits {
            pages_per_session: limits.pages_per_session.max(1),
            versions_per_page: limits.versions_per_page.max(1),
        };
        self
    }

    /// The prefix of a session's keys: `<prefix>:{<session>}:`, whose braces make the session the hash tag. `None`
    /// for a session id with braces, which Bails never makes.
    fn session_keys(&self, session: &SessionId) -> Option<String> {
        let session = session.as_str();
        (!session.contains(['{', '}'])).then(|| format!("{}:{{{session}}}:", self.prefix))
    }

    /// A score for when a state is saved: microseconds since the Unix epoch, which a sorted set's score holds exactly,
    /// and always later than the last one this store gave, so two saves never tie.
    fn tick(&self) -> i64 {
        let now = i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros(),
        )
        .unwrap_or(i64::MAX);
        let mut last = self.clock.load(std::sync::atomic::Ordering::Relaxed);
        loop {
            let next = now.max(last.saturating_add(1));
            match self.clock.compare_exchange_weak(
                last,
                next,
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
            ) {
                Ok(_) => return next,
                Err(seen) => last = seen,
            }
        }
    }

    async fn save_now(&self, key: &StateKey, state: Bytes, ttl: Duration) -> bails::Result<StateToken> {
        let Some(session) = self.session_keys(&key.session) else {
            return Err(Error::new(
                ErrorKind::Internal,
                "the Redis store keeps no session whose id holds braces",
            ));
        };
        let instance = key.instance.0;
        let ttl = i64::try_from(ttl.min(LONGEST_TTL).as_millis()).expect("a hundred years of milliseconds fit");
        let mut connection = self.connection.clone();
        let _: i64 = SAVE
            .key(format!("{session}{instance}:{}", key.version))
            .key(format!("{session}{instance}:versions"))
            .key(format!("{session}pages"))
            .arg(state.as_ref())
            .arg(ttl)
            .arg(self.tick())
            .arg(key.version)
            .arg(instance)
            .arg(self.limits.versions_per_page)
            .arg(self.limits.pages_per_session)
            .arg(&session)
            .invoke_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis store cannot save a page state", error))?;
        Ok(StateToken::new(format!("{instance}.{}", key.version)))
    }

    async fn load_now(&self, session: &SessionId, token: &StateToken) -> bails::Result<Option<StoredState>> {
        let (Some(keys), Some((instance, version))) = (self.session_keys(session), parse(token)) else {
            return Ok(None);
        };
        let mut connection = self.connection.clone();
        let state: Option<Vec<u8>> = connection
            .get(format!("{keys}{}:{version}", instance.0))
            .await
            .map_err(|error| Error::internal("the Redis store cannot load a page state", error))?;
        Ok(state.map(|state| StoredState {
            key: StateKey {
                session: session.clone(),
                instance,
                version,
                tab: None,
            },
            state: Bytes::from(state),
        }))
    }

    /// Spends `render` (#176) in the first slot of its id that holds no render of another version (#390).
    async fn spend_now(&self, render: &RenderKey, ttl: Duration) -> bails::Result<Spend> {
        let Some(session) = self.session_keys(&render.session) else {
            return Err(Error::new(
                ErrorKind::Internal,
                "the Redis store keeps no session whose id holds braces",
            ));
        };
        let instance = render.instance.0;
        let ttl = i64::try_from(ttl.min(LONGEST_TTL).as_millis()).expect("a hundred years of milliseconds fit");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let latest = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
        let mut connection = self.connection.clone();
        for slot in 0..RENDER_SLOTS {
            let (spent, version): (i64, i64) = SPEND
                .key(format!("{session}{instance}:renders"))
                .key(format!("{session}{instance}:versions"))
                .key(format!("{session}pages"))
                .key(format!("{session}{instance}:spent"))
                .arg(member(render.slot(slot)))
                .arg(render.version)
                .arg(ttl)
                .arg(RENDERS_PER_PAGE)
                .arg(self.tick())
                .arg(instance)
                .arg(render.minted())
                .arg(latest.saturating_add(ttl))
                .invoke_async(&mut connection)
                .await
                .map_err(|error| Error::internal("the Redis store cannot spend a render", error))?;
            let version = || {
                u32::try_from(version).map_err(|_| {
                    Error::new(
                        ErrorKind::Internal,
                        "the page instance has had as many versions as their numbers can count",
                    )
                })
            };
            match spent {
                1 => return Ok(Spend::First { version: version()? }),
                0 => {
                    let version = version()?;
                    return Ok(Spend::Spent {
                        version,
                        token: StateToken::new(format!("{instance}.{version}")),
                    });
                }
                2 => {
                    return Err(Error::new(
                        ErrorKind::Expired,
                        "the render is older than those its page remembers spent",
                    ));
                }
                _ => {}
            }
        }
        Ok(Spend::Clashed)
    }

    async fn keep_now(&self, render: &RenderKey, ttl: Duration) -> bails::Result<Option<StateToken>> {
        let Some(session) = self.session_keys(&render.session) else {
            return Ok(None);
        };
        let instance = render.instance.0;
        let ttl = i64::try_from(ttl.min(LONGEST_TTL).as_millis()).expect("a hundred years of milliseconds fit");
        let mut connection = self.connection.clone();
        let kept: i64 = KEEP
            .key(format!("{session}{instance}:{}", render.version))
            .key(format!("{session}{instance}:versions"))
            .key(format!("{session}pages"))
            .key(format!("{session}{instance}:renders"))
            .key(format!("{session}{instance}:spent"))
            .arg(render.version)
            .arg(ttl)
            .arg(self.tick())
            .arg(instance)
            .arg(
                (0..RENDER_SLOTS)
                    .map(|slot| member(render.slot(slot)))
                    .collect::<Vec<_>>(),
            )
            .invoke_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis store cannot keep a page state", error))?;
        Ok((kept == 1).then(|| StateToken::new(format!("{instance}.{}", render.version))))
    }

    async fn remove_session_now(&self, session: &SessionId) -> bails::Result<()> {
        let Some(keys) = self.session_keys(session) else {
            return Ok(());
        };
        let mut connection = self.connection.clone();
        let _: i64 = REMOVE_SESSION
            .key(format!("{keys}pages"))
            .arg(&keys)
            .invoke_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis store cannot remove a session's states", error))?;
        Ok(())
    }
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> StateStore for RedisStore<C> {
    fn instance_of(&self, _session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        parse(token).map(|(instance, _)| instance)
    }

    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, bails::Result<StateToken>> {
        Box::pin(self.save_now(key, state, ttl))
    }

    fn load<'a>(
        &'a self,
        session: &'a SessionId,
        token: &'a StateToken,
    ) -> BoxFuture<'a, bails::Result<Option<StoredState>>> {
        Box::pin(self.load_now(session, token))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(self.remove_session_now(session))
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, bails::Result<Spend>> {
        Box::pin(self.spend_now(render, ttl))
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        _token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, bails::Result<Option<StateToken>>> {
        Box::pin(self.keep_now(render, ttl))
    }
}

/// A render as the page's spent renders name it: the id of its slot (#390) in 16 hexadecimal digits, whose first 11
/// tell when it was made (#218).
fn member(slot: u64) -> String {
    format!("{slot:016x}")
}

/// The renders spent by the pages of a store that keeps their states in the page, such as a
/// [`SealedStore`](bails::SealedStore), kept in a [`RedisStore`]'s Redis as a [`SpentSet`] (#198), so several servers
/// without sticky sessions run a double submit once. The store's [`spent_set`](RedisStore::spent_set) gives it, and it
/// shares the store's connection and prefix.
///
/// Each mark is a key of its own, `<prefix>:spent:<mark>`, which Redis lets expire: `SET … NX PX` spends it, in one
/// round trip and one atomic step, with an empty value; `SET … XX PX` notes what the render's first event made in its
/// place, unless the mark is gone; `GET` reads it. A key alone, it needs no hash tag, and works on a cluster as on one
/// node. The marks and the notes are the application's own, sealed with its secret: Redis gets no session, no page and
/// no state.
///
/// ```
/// # async fn example(keys: Vec<bails::SealingKey>, secret: [u8; 32]) -> bails::Result<()> {
/// use bails::{App, SealedStore};
/// use bails_redis::RedisStore;
///
/// let redis = RedisStore::connect("redis://127.0.0.1:6379").await?;
/// let app = App::builder()
///     .secret(secret)
///     .store(SealedStore::encrypted(keys))
///     .spent_set(redis.spent_set())
///     .build();
/// # let _ = app;
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct RedisSpentSet<C = ConnectionManager> {
    store: RedisStore<C>,
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> RedisStore<C> {
    /// The renders spent by the pages of a store that keeps their states in the page (#198), in the same Redis, under
    /// the same prefix.
    pub fn spent_set(&self) -> RedisSpentSet<C> {
        RedisSpentSet { store: self.clone() }
    }
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> RedisSpentSet<C> {
    fn key(&self, id: &SpentId) -> String {
        format!("{}:spent:{}", self.store.prefix, id.as_str())
    }
}

/// A time to live in milliseconds, as `SET … PX` takes it: at least 1, and at most [`LONGEST_TTL`].
fn px(ttl: Duration) -> i64 {
    i64::try_from(ttl.min(LONGEST_TTL).as_millis())
        .expect("a hundred years of milliseconds fit")
        .max(1)
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> SpentSet for RedisSpentSet<C> {
    fn spend<'a>(&'a self, id: &'a SpentId, ttl: Duration) -> BoxFuture<'a, bails::Result<bool>> {
        Box::pin(async move {
            let mut connection = self.store.connection.clone();
            let set: Option<String> = redis::cmd("SET")
                .arg(self.key(id))
                .arg("")
                .arg("NX")
                .arg("PX")
                .arg(px(ttl))
                .query_async(&mut connection)
                .await
                .map_err(|error| Error::internal("the Redis store cannot spend a render's mark", error))?;
            Ok(set.is_some())
        })
    }

    fn note<'a>(&'a self, id: &'a SpentId, note: Bytes, ttl: Duration) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(async move {
            let mut connection = self.store.connection.clone();
            let _: Option<String> = redis::cmd("SET")
                .arg(self.key(id))
                .arg(note.as_ref())
                .arg("XX")
                .arg("PX")
                .arg(px(ttl))
                .query_async(&mut connection)
                .await
                .map_err(|error| Error::internal("the Redis store cannot note what an event made", error))?;
            Ok(())
        })
    }

    fn noted<'a>(&'a self, id: &'a SpentId) -> BoxFuture<'a, bails::Result<Option<Bytes>>> {
        Box::pin(async move {
            let mut connection = self.store.connection.clone();
            let note: Option<Vec<u8>> = connection
                .get(self.key(id))
                .await
                .map_err(|error| Error::internal("the Redis store cannot read what an event made", error))?;
            Ok(note.filter(|note| !note.is_empty()).map(Bytes::from))
        })
    }
}

/// The users' sessions, kept in a [`RedisStore`]'s Redis, as a [`SessionStore`]: each under the key
/// `<prefix>:{<session>}:session`, which expires with it, and noted by when it expires in
/// `<prefix>:{sessions}:expiries`, to tell which ended ([`take_expired`](SessionStore::take_expired)): see
/// [the crate](crate#sessions-that-ended-on-their-own). The store's [`sessions`](RedisStore::sessions) give it, and it
/// shares the store's connection and prefix.
#[derive(Clone, Debug)]
pub struct RedisSessionStore<C = ConnectionManager> {
    store: RedisStore<C>,
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> RedisStore<C> {
    /// The users' sessions, in the same Redis, under the same prefix.
    pub fn sessions(&self) -> RedisSessionStore<C> {
        RedisSessionStore { store: self.clone() }
    }
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> SessionStore for RedisSessionStore<C> {
    fn save<'a>(
        &'a self,
        id: &'a SessionId,
        session: Bytes,
        ttl: Duration,
    ) -> BoxFuture<'a, bails::Result<Option<String>>> {
        Box::pin(async move {
            let Some(keys) = self.store.session_keys(id) else {
                return Err(Error::new(
                    ErrorKind::Internal,
                    "the Redis store keeps no session whose id holds braces",
                ));
            };
            let key = format!("{keys}session");
            let ttl = u64::try_from(ttl.min(LONGEST_TTL).as_millis()).expect("a hundred years of milliseconds fit");
            let failed = |error| Error::internal("the Redis store cannot save a session", error);
            let mut connection = self.store.connection.clone();
            let saved: redis::RedisResult<()> = if ttl == 0 {
                connection.del(key).await
            } else {
                connection.pset_ex(key, session.as_ref(), ttl).await
            };
            saved.map_err(failed)?;
            // Apart from the session's own keys, as in a cluster the expiries are on another node.
            let revived: i64 = NOTE_EXPIRY
                .key(self.expiries())
                .arg(id.as_str())
                .arg(ttl)
                .invoke_async(&mut connection)
                .await
                .map_err(failed)?;
            if revived == 1 {
                let mut forgotten = self.store.forgotten.lock().unwrap_or_else(PoisonError::into_inner);
                if forgotten.len() >= FORGOTTEN_KEPT {
                    forgotten.pop_front();
                }
                forgotten.push_back(id.clone());
            }
            Ok(None)
        })
    }

    fn replace<'a>(
        &'a self,
        id: &'a SessionId,
        session: Bytes,
        ttl: Duration,
    ) -> BoxFuture<'a, bails::Result<Replaced>> {
        Box::pin(async move {
            let Some(keys) = self.store.session_keys(id) else {
                return Ok(Replaced::Gone);
            };
            let failed = |error| Error::internal("the Redis store cannot save a session", error);
            let mut connection = self.store.connection.clone();
            // `XX`: only while the key is there, in one atomic step. No time to live is the shortest one, so the session
            // is told of as one that expired.
            let ttl = px(ttl);
            let written: Option<String> = redis::cmd("SET")
                .arg(format!("{keys}session"))
                .arg(session.as_ref())
                .arg("XX")
                .arg("PX")
                .arg(ttl)
                .query_async(&mut connection)
                .await
                .map_err(failed)?;
            if written.is_none() {
                return Ok(Replaced::Gone);
            }
            let _: i64 = RENEW_EXPIRY
                .key(self.expiries())
                .arg(id.as_str())
                .arg(ttl)
                .invoke_async(&mut connection)
                .await
                .map_err(failed)?;
            Ok(Replaced::Kept(None))
        })
    }

    fn load<'a>(&'a self, id: &'a SessionId, _carried: Option<&'a str>) -> BoxFuture<'a, bails::Result<Option<Bytes>>> {
        Box::pin(async move {
            let Some(keys) = self.store.session_keys(id) else {
                return Ok(None);
            };
            let mut connection = self.store.connection.clone();
            let session: Option<Vec<u8>> = connection
                .get(format!("{keys}session"))
                .await
                .map_err(|error| Error::internal("the Redis store cannot load a session", error))?;
            Ok(session.map(Bytes::from))
        })
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(async move {
            let Some(keys) = self.store.session_keys(id) else {
                return Ok(());
            };
            let failed = |error| Error::internal("the Redis store cannot remove a session", error);
            let mut connection = self.store.connection.clone();
            let _: i64 = connection.del(format!("{keys}session")).await.map_err(failed)?;
            let _: i64 = connection.zrem(self.expiries(), id.as_str()).await.map_err(failed)?;
            Ok(())
        })
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, bails::Result<bool>> {
        Box::pin(async move { self.take_now(id).await })
    }

    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, bails::Result<Vec<(SessionId, Forgotten)>>> {
        Box::pin(async move {
            let mut taken: Vec<SessionId> = {
                let mut forgotten = self.store.forgotten.lock().unwrap_or_else(PoisonError::into_inner);
                let kept = forgotten.len().min(limit);
                forgotten.drain(..kept).collect()
            };
            if taken.len() < limit {
                match self.take_expired_now(limit - taken.len()).await {
                    Ok(more) => taken.extend(more),
                    Err(error) => {
                        // What the saves took waits for the next call.
                        let mut forgotten = self.store.forgotten.lock().unwrap_or_else(PoisonError::into_inner);
                        for id in taken.into_iter().rev() {
                            forgotten.push_front(id);
                        }
                        return Err(error);
                    }
                }
            }
            Ok(taken.into_iter().map(|id| (id, Forgotten::Expired)).collect())
        })
    }

    fn find<'a>(&'a self, is: &'a IsSession<'a>) -> BoxFuture<'a, bails::Result<Option<SessionId>>> {
        Box::pin(async move {
            let failed = |error| Error::internal("the Redis store cannot list the sessions", error);
            let mut connection = self.store.connection.clone();
            let mut cursor = 0_u64;
            loop {
                let (next, listed): (u64, Vec<(String, f64)>) = redis::cmd("ZSCAN")
                    .arg(self.expiries())
                    .arg(cursor)
                    .arg("COUNT")
                    .arg(LISTED)
                    .query_async(&mut connection)
                    .await
                    .map_err(failed)?;
                let mut ids = listed.into_iter().map(|(id, _)| SessionId::new(id));
                if let Some(found) = ids.find(|id| is(id)) {
                    // The entry of a session that expired stays for `take_expired`.
                    return Ok(self.load(&found, None).await?.map(|_| found));
                }
                if next == 0 {
                    return Ok(None);
                }
                cursor = next;
            }
        })
    }
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> RedisSessionStore<C> {
    /// The key of the sessions' expiries (#181): `<prefix>:{sessions}:expiries`, a sorted set of the sessions by when
    /// they expire, in milliseconds since the Unix epoch by Redis' clock, with a hash tag of its own.
    fn expiries(&self) -> String {
        format!("{}:{{sessions}}:expiries", self.store.prefix)
    }

    /// Deletes the session's key, and its entry in the expiries when this call deleted it: whether it did.
    async fn take_now(&self, id: &SessionId) -> bails::Result<bool> {
        let Some(keys) = self.store.session_keys(id) else {
            return Ok(false);
        };
        let failed = |error| Error::internal("the Redis store cannot take a session", error);
        let mut connection = self.store.connection.clone();
        let deleted: i64 = connection.del(format!("{keys}session")).await.map_err(failed)?;
        if deleted == 0 {
            // Its key expired, or another took it: the entry stays for `take_expired`, or went with the other.
            return Ok(false);
        }
        let _: i64 = connection.zrem(self.expiries(), id.as_str()).await.map_err(failed)?;
        Ok(true)
    }

    /// Takes up to `limit` of the sessions whose entry in the expiries is past its time and whose key is gone.
    async fn take_expired_now(&self, limit: usize) -> bails::Result<Vec<SessionId>> {
        let failed = |error| Error::internal("the Redis store cannot take the expired sessions", error);
        let expiries = self.expiries();
        let mut connection = self.store.connection.clone();
        let candidates: Vec<String> = EXPIRED
            .key(&expiries)
            .arg(limit)
            .invoke_async(&mut connection)
            .await
            .map_err(failed)?;
        let mut taken = Vec::with_capacity(candidates.len());
        for id in candidates {
            let id = SessionId::new(id);
            let ttl = match self.store.session_keys(&id) {
                Some(keys) => {
                    let ttl: i64 = connection.pttl(format!("{keys}session")).await.map_err(failed)?;
                    // -2: no key; -1: a key without a time to live, which a save never leaves: looked at a day later.
                    match ttl {
                        -2 => 0,
                        -1 => 86_400_000,
                        ttl => ttl.max(1),
                    }
                }
                None => 0,
            };
            let took: i64 = TAKE_EXPIRED
                .key(&expiries)
                .arg(id.as_str())
                .arg(ttl)
                .invoke_async(&mut connection)
                .await
                .map_err(failed)?;
            if took == 1 {
                taken.push(id);
            }
        }
        Ok(taken)
    }
}

/// `prefix`, when it is not empty and holds no braces and no whitespace.
fn checked_prefix(prefix: &str) -> &str {
    assert!(
        !prefix.is_empty() && !prefix.contains(['{', '}']) && !prefix.contains(char::is_whitespace),
        "a prefix of the keys is not empty and holds no braces and no whitespace: {prefix:?}"
    );
    prefix
}

fn cannot_connect(error: redis::RedisError) -> Error {
    Error::internal("the Redis store cannot connect to Redis", error)
}

/// The page instance and the version a token names: `<instance>.<version>`.
fn parse(token: &StateToken) -> Option<(InstanceId, u32)> {
    let (instance, version) = token.as_str().split_once('.')?;
    Some((InstanceId(instance.parse().ok()?), version.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_names_an_instance_and_a_version() {
        assert_eq!(
            parse(&StateToken::new("18446744073709551615.7")),
            Some((InstanceId(u64::MAX), 7))
        );
        for token in ["", "1", "1.", ".1", "x.1", "1.x", "1.2.3", "-1.2", "1.4294967296"] {
            assert_eq!(parse(&StateToken::new(token)), None, "{token}");
        }
    }
}
