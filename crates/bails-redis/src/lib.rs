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
//! # The keys
//!
//! For a session `<session>`, with the prefix `bails`:
//!
//! - `bails:{<session>}:<instance>:<version>`: a version of a page's state, which expires with it;
//! - `bails:{<session>}:<instance>:versions`: the versions of a page, a sorted set by when they were saved;
//! - `bails:{<session>}:<instance>:renders`: the page's last 64 spent renders (#176), a sorted set by the number of
//!   the version each one's event makes;
//! - `bails:{<session>}:pages`: the pages of the session, a sorted set by when they were last saved;
//! - `bails:{<session>}:session`: the user's session, for the store's [`sessions`](RedisStore::sessions), which
//!   expires with it.
//!
//! The sets live as long as the longest-lived state they name, or render. A save keeps the last versions of its page and the
//! last pages of its session ([`RedisStoreLimits`]), in a Lua script, so it is one round trip and happens at once;
//! ending a session removes its keys the same way. An event's render is spent (#176) in a script too, in one round
//! trip: the render's score, if it was spent, or else the next version number, one higher than the highest of the
//! page's spent renders, its versions kept and the version rendered. All the keys of a session share the hash tag `{<session>}`, so in
//! a cluster they are on one node, where the scripts can reach them all.

use std::fmt;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::session::SessionStore;
use bails::state::{InstanceId, RenderKey, SessionId, Spend, StateKey, StateStore, StateToken, StoredState};
use bails::{BoxFuture, Error, ErrorKind};
use bytes::Bytes;
use redis::aio::{ConnectionLike, ConnectionManager};
use redis::cluster::ClusterClient;
use redis::cluster_async::ClusterConnection;
use redis::{AsyncCommands, IntoConnectionInfo, Script};
// Only the tests in Docker use it, but a dev-dependency cannot be optional.
#[cfg(feature = "containers")]
use testcontainers_modules as _;

mod push;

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
    redis.call('DEL', versions, session .. page .. ':renders')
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
    redis.call('DEL', versions, session .. page .. ':renders')
end
redis.call('DEL', KEYS[1])
return 1
",
    )
});

/// Spends a render (#176): its version number when it was spent, or else the next one, which it takes.
///
/// KEYS: the page's spent renders, the page's versions, the session's pages. ARGV: the render, the version rendered,
/// the time to live in milliseconds, how many spent renders the page keeps, the time for the session's pages, and the
/// instance. Gives whether the render was spent now (1) or before (0), and the version number. The page joins the
/// session's pages, so its renders go with them.
static SPEND: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local spent = redis.call('ZSCORE', KEYS[1], ARGV[1])
if spent then
    return {0, tonumber(spent)}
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
redis.call('ZREMRANGEBYRANK', KEYS[1], 0, -(tonumber(ARGV[4]) + 1))
redis.call('ZADD', KEYS[3], ARGV[5], ARGV[6])
local ttl = tonumber(ARGV[3])
for _, set in ipairs({KEYS[1], KEYS[3]}) do
    if redis.call('PTTL', set) < ttl then
        redis.call('PEXPIRE', set, ttl)
    end
end
return {1, version}
",
    )
});

/// How many spent renders a page keeps (#176); those of the lowest version numbers go first.
const RENDERS_PER_PAGE: usize = 64;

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
    /// A store on one Redis node, at `url` (such as `redis://127.0.0.1:6379` or `rediss://` with TLS), through a
    /// connection that reconnects by itself.
    pub async fn connect(url: impl IntoConnectionInfo) -> bails::Result<Self> {
        let client = redis::Client::open(url).map_err(cannot_connect)?;
        let connection = ConnectionManager::new(client).await.map_err(cannot_connect)?;
        Ok(Self::new(connection))
    }
}

impl RedisStore<ClusterConnection> {
    /// A store on a Redis cluster, which it finds through `nodes`: one or more of its nodes' URLs.
    pub async fn connect_cluster<T: IntoConnectionInfo>(nodes: impl IntoIterator<Item = T>) -> bails::Result<Self> {
        let client = ClusterClient::new(nodes).map_err(cannot_connect)?;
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
        }
    }

    /// Starts the keys with `prefix`, so several applications can share one Redis.
    ///
    /// # Panics
    ///
    /// When `prefix` is empty or holds `{`, `}` or whitespace: the braces would change the keys' hash tag.
    pub fn prefix(mut self, prefix: &str) -> Self {
        assert!(
            !prefix.is_empty() && !prefix.contains(['{', '}']) && !prefix.contains(char::is_whitespace),
            "a prefix of the keys is not empty and holds no braces and no whitespace: {prefix:?}"
        );
        self.prefix = Arc::from(prefix);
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
            },
            state: Bytes::from(state),
        }))
    }

    async fn spend_now(&self, render: &RenderKey, ttl: Duration) -> bails::Result<Spend> {
        let Some(session) = self.session_keys(&render.session) else {
            return Err(Error::new(
                ErrorKind::Internal,
                "the Redis store keeps no session whose id holds braces",
            ));
        };
        let instance = render.instance.0;
        let ttl = i64::try_from(ttl.min(LONGEST_TTL).as_millis()).expect("a hundred years of milliseconds fit");
        let mut connection = self.connection.clone();
        let (first, version): (i64, i64) = SPEND
            .key(format!("{session}{instance}:renders"))
            .key(format!("{session}{instance}:versions"))
            .key(format!("{session}pages"))
            .arg(render.render)
            .arg(render.version)
            .arg(ttl)
            .arg(RENDERS_PER_PAGE)
            .arg(self.tick())
            .arg(instance)
            .invoke_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis store cannot spend a render", error))?;
        let version = u32::try_from(version).map_err(|_| {
            Error::new(
                ErrorKind::Internal,
                "the page instance has had as many versions as their numbers can count",
            )
        })?;
        Ok(if first == 1 {
            Spend::First { version }
        } else {
            Spend::Spent {
                version,
                token: StateToken::new(format!("{instance}.{version}")),
            }
        })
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
}

/// The users' sessions, kept in a [`RedisStore`]'s Redis, as a [`SessionStore`]: each under the key
/// `<prefix>:{<session>}:session`, which expires with it. The store's [`sessions`](RedisStore::sessions) give it, and
/// it shares the store's connection and prefix.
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
            let mut connection = self.store.connection.clone();
            let saved: redis::RedisResult<()> = if ttl == 0 {
                connection.del(key).await
            } else {
                connection.pset_ex(key, session.as_ref(), ttl).await
            };
            saved.map_err(|error| Error::internal("the Redis store cannot save a session", error))?;
            Ok(None)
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
            let mut connection = self.store.connection.clone();
            let _: () = connection
                .del(format!("{keys}session"))
                .await
                .map_err(|error| Error::internal("the Redis store cannot remove a session", error))?;
            Ok(())
        })
    }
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
