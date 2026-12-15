//! A backing in Redis (#568), behind a [`BackedStore`](bails::state::BackedStore).

use std::fmt;
use std::sync::{Arc, LazyLock};
use std::time::{SystemTime, UNIX_EPOCH};

use bails::state::{BackedVersion, Backing, BackingLimits, Found, InstanceId, Record, SessionId, Spending, StateKey};
use bails::{BoxFuture, Error, ErrorKind};
use bytes::Bytes;
use redis::Script;
use redis::aio::{ConnectionLike, ConnectionManager};
use redis::cluster::ClusterClient;
use redis::cluster_async::ClusterConnection;

use crate::{LONGEST_TTL, cannot_connect, checked_prefix};

/// The prefix of the backing's keys, unless the application names another.
pub const DEFAULT_BACKING_PREFIX: &str = "bails:backing";

/// Removes a page: its versions, their set and its spending. Defined in each script that removes pages.
const REMOVE_PAGE: &str = r"
local function remove_page(session, page, pages)
    local versions = session .. page .. ':versions'
    for _, version in ipairs(redis.call('ZRANGE', versions, 0, -1)) do
        redis.call('DEL', session .. page .. ':' .. version)
    end
    redis.call('DEL', versions, session .. page .. ':spent')
    redis.call('ZREM', pages, page)
end
";

/// Writes a version, and its page's spending unless the page has one of a higher stamp; lets go of the versions and
/// pages written longest ago past the limits.
///
/// KEYS: the version, the page's versions, the page's spending, the session's pages. ARGV: the version's bytes, its
/// time to live in milliseconds, its number, the spending's stamp in 20 digits, the spending, the instance, the
/// versions per page, the pages per session, the prefix of the session's keys, and when the version expires.
static WRITE: LazyLock<Script> = LazyLock::new(|| {
    Script::new(&format!(
        r"{REMOVE_PAGE}
local ttl = tonumber(ARGV[2])
if ttl <= 0 then
    return 0
end
local stamp = redis.call('HGET', KEYS[3], 'stamp')
if not stamp or stamp <= ARGV[4] then
    redis.call('HSET', KEYS[3], 'stamp', ARGV[4], 'spending', ARGV[5])
end
redis.call('SET', KEYS[1], ARGV[1], 'PX', ttl)
redis.call('ZADD', KEYS[2], ARGV[4], ARGV[3])
local written = redis.call('ZSCORE', KEYS[4], ARGV[6])
if not written or tonumber(written) < tonumber(ARGV[10]) then
    redis.call('ZADD', KEYS[4], ARGV[10], ARGV[6])
end
for _, key in ipairs({{KEYS[2], KEYS[3], KEYS[4]}}) do
    if redis.call('PTTL', key) < ttl then
        redis.call('PEXPIRE', key, ttl)
    end
end
local session = ARGV[9]
for _, version in ipairs(redis.call('ZRANGE', KEYS[2], 0, -(tonumber(ARGV[7]) + 1))) do
    redis.call('DEL', session .. ARGV[6] .. ':' .. version)
    redis.call('ZREM', KEYS[2], version)
end
local others = tonumber(ARGV[8]) - 1
for _, page in ipairs(redis.call('ZREVRANGE', KEYS[4], 0, -1)) do
    if page ~= ARGV[6] then
        if others > 0 then
            others = others - 1
        else
            remove_page(session, page, KEYS[4])
        end
    end
end
return 1
"
    ))
});

/// Removes every key of a session. KEYS: the session's pages. ARGV: the prefix of the session's keys.
static REMOVE_SESSION: LazyLock<Script> = LazyLock::new(|| {
    Script::new(&format!(
        r"{REMOVE_PAGE}
for _, page in ipairs(redis.call('ZRANGE', KEYS[1], 0, -1)) do
    remove_page(ARGV[1], page, KEYS[1])
end
redis.call('DEL', KEYS[1])
return 1
"
    ))
});

/// Every version of a session, each with its page, its number, the stamp of its write, its bytes and its page's
/// spending, five items each; a page's in the order of their stamps. KEYS: the session's pages. ARGV: the prefix of the
/// session's keys.
static PAGES: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
local found = {}
for _, page in ipairs(redis.call('ZRANGE', KEYS[1], 0, -1)) do
    local spending = redis.call('HGET', ARGV[1] .. page .. ':spent', 'spending')
    if spending then
        local versions = redis.call('ZRANGE', ARGV[1] .. page .. ':versions', 0, -1, 'WITHSCORES')
        for at = 1, #versions, 2 do
            local version = redis.call('GET', ARGV[1] .. page .. ':' .. versions[at])
            if version then
                table.insert(found, page)
                table.insert(found, versions[at])
                table.insert(found, versions[at + 1])
                table.insert(found, version)
                table.insert(found, spending)
            end
        end
    end
end
return found
",
    )
});

/// Keeps the versions of the pages in Redis (#568), under keys that start with a prefix, `bails:backing` unless the
/// application names another: for a session `<session>`, `<prefix>:{<session>}:<instance>:<version>` for each
/// version, when it expires then its state; `…:<instance>:versions`, its page's versions by the stamp of their write;
/// `…:<instance>:spent`, its page's spending and its stamp; and `<prefix>:{<session>}:pages`, the session's pages by
/// when their versions expire. Redis lets them expire; a write is one script, one round trip. Written in the request,
/// or behind [`Queued`](bails::state::Queued). With several servers, sticky sessions: a server that takes a session
/// over finds its pages.
///
/// It is cheap to clone: the clones share the connection.
#[derive(Clone)]
pub struct RedisBacking<C = ConnectionManager> {
    connection: C,
    prefix: Arc<str>,
    limits: BackingLimits,
}

impl<C> fmt::Debug for RedisBacking<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedisBacking")
            .field("prefix", &self.prefix)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl RedisBacking<ConnectionManager> {
    /// A backing on one Redis node, at `url`, through a connection that reconnects by itself.
    pub async fn connect(url: impl redis::IntoConnectionInfo) -> bails::Result<Self> {
        let client = redis::Client::open(url).map_err(cannot_connect)?;
        let connection = ConnectionManager::new(client).await.map_err(cannot_connect)?;
        Ok(Self::new(connection))
    }
}

impl RedisBacking<ClusterConnection> {
    /// A backing on a Redis cluster, which it finds through `nodes`: one or more of its nodes' URLs.
    pub async fn connect_cluster<T: redis::IntoConnectionInfo>(
        nodes: impl IntoIterator<Item = T>,
    ) -> bails::Result<Self> {
        let client = ClusterClient::new(nodes).map_err(cannot_connect)?;
        let connection = client.get_async_connection().await.map_err(cannot_connect)?;
        Ok(Self::new(connection))
    }
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> RedisBacking<C> {
    /// A backing on `connection`, with the keys' prefix `bails:backing` and the
    /// [default limits](BackingLimits::default).
    pub fn new(connection: C) -> Self {
        Self {
            connection,
            prefix: Arc::from(DEFAULT_BACKING_PREFIX),
            limits: BackingLimits::default(),
        }
    }

    /// Starts the keys with `prefix`.
    ///
    /// # Panics
    ///
    /// When `prefix` is empty or holds `{`, `}` or whitespace: the braces would change the keys' hash tag.
    pub fn prefix(mut self, prefix: &str) -> Self {
        self.prefix = Arc::from(checked_prefix(prefix));
        self
    }

    /// Keeps as much as `limits` says; each is at least 1.
    pub fn limits(mut self, limits: BackingLimits) -> Self {
        self.limits = BackingLimits {
            pages_per_session: limits.pages_per_session.max(1),
            versions_per_page: limits.versions_per_page.max(1),
        };
        self
    }

    /// The prefix of a session's keys: `<prefix>:{<session>}:`. `None` for a session id with braces, which Bails
    /// never makes.
    fn session_keys(&self, session: &SessionId) -> Option<String> {
        let session = session.as_str();
        (!session.contains(['{', '}'])).then(|| format!("{}:{{{session}}}:", self.prefix))
    }

    async fn write_now(&self, record: Record) -> bails::Result<()> {
        let Some(session) = self.session_keys(&record.key.session) else {
            return Err(Error::new(
                ErrorKind::Internal,
                "the Redis backing keeps no session whose id holds braces",
            ));
        };
        let left = record.expires.saturating_sub(now_millis());
        let ttl = left.min(u64::try_from(LONGEST_TTL.as_millis()).expect("a hundred years of milliseconds fit"));
        let instance = record.key.instance.0;
        let page = format!("{session}{instance}:");
        let mut version = Vec::with_capacity(8 + record.state.len());
        version.extend_from_slice(&record.expires.to_be_bytes());
        version.extend_from_slice(&record.state);
        let mut connection = self.connection.clone();
        let _: i64 = WRITE
            .key(format!("{page}{}", record.key.version))
            .key(format!("{page}versions"))
            .key(format!("{page}spent"))
            .key(format!("{session}pages"))
            .arg(version)
            .arg(ttl)
            .arg(record.key.version)
            .arg(format!("{:020}", record.spending.stamp))
            .arg(record.spending.to_bytes())
            .arg(instance)
            .arg(self.limits.versions_per_page)
            .arg(self.limits.pages_per_session)
            .arg(&session)
            .arg(record.expires)
            .invoke_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis backing cannot write a page's version", error))?;
        Ok(())
    }

    async fn read_now(&self, key: &StateKey) -> bails::Result<Found> {
        let Some(session) = self.session_keys(&key.session) else {
            return Ok(Found::default());
        };
        let page = format!("{session}{}:", key.instance.0);
        let mut connection = self.connection.clone();
        let (version, spending): (Option<Vec<u8>>, Option<Vec<u8>>) = redis::pipe()
            .get(format!("{page}{}", key.version))
            .hget(format!("{page}spent"), "spending")
            .query_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis backing cannot read a page's version", error))?;
        let version = version
            .as_deref()
            .and_then(|bytes| bytes.split_first_chunk::<8>())
            .map(|(expires, state)| BackedVersion {
                state: Bytes::copy_from_slice(state),
                expires: u64::from_be_bytes(*expires),
            })
            .filter(|version| version.expires > now_millis());
        Ok(Found {
            version,
            spending: spending.as_deref().map(Spending::from_bytes).transpose()?,
        })
    }

    async fn forget_now(&self, key: &StateKey) -> bails::Result<()> {
        let Some(session) = self.session_keys(&key.session) else {
            return Ok(());
        };
        let page = format!("{session}{}:", key.instance.0);
        let mut connection = self.connection.clone();
        let _: (i64, i64) = redis::pipe()
            .atomic()
            .del(format!("{page}{}", key.version))
            .zrem(format!("{page}versions"), key.version)
            .query_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis backing cannot remove a page's version", error))?;
        Ok(())
    }

    /// Every version of `session` that did not expire, each page's in the order of the stamps of their writes (#578).
    async fn pages_now(&self, session: &SessionId) -> bails::Result<Vec<Record>> {
        let Some(keys) = self.session_keys(session) else {
            return Ok(Vec::new());
        };
        let mut connection = self.connection.clone();
        let found: Vec<Vec<u8>> = PAGES
            .key(format!("{keys}pages"))
            .arg(&keys)
            .invoke_async(&mut connection)
            .await
            .map_err(|error| Error::internal("the Redis backing cannot read a session's pages", error))?;
        let now = now_millis();
        let number = |bytes: &[u8]| -> Option<u64> {
            let text = std::str::from_utf8(bytes).ok()?;
            text.parse::<u64>().ok().or_else(|| {
                let float = text.parse::<f64>().ok()?;
                // A score is a double: the stamps a page counts to stay far below 2⁵³.
                (float.is_finite() && float >= 0.0).then_some(float as u64)
            })
        };
        let mut records = Vec::new();
        for [page, version, stamp, bytes, spending] in found.as_chunks::<5>().0 {
            let (Some(instance), Some(version), Some(stamp)) = (number(page), number(version), number(stamp)) else {
                continue;
            };
            let Some((expires, state)) = bytes.split_first_chunk::<8>() else {
                continue;
            };
            let expires = u64::from_be_bytes(*expires);
            if expires <= now {
                continue;
            }
            records.push(Record {
                key: StateKey {
                    session: session.clone(),
                    instance: InstanceId(instance),
                    version: u32::try_from(version).unwrap_or_default(),
                    tab: None,
                },
                state: Bytes::copy_from_slice(state),
                expires,
                spending: Spending {
                    stamp,
                    ..Spending::from_bytes(spending)?
                },
            });
        }
        Ok(records)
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
            .map_err(|error| Error::internal("the Redis backing cannot remove a session's pages", error))?;
        Ok(())
    }
}

impl<C: ConnectionLike + Clone + Send + Sync + 'static> Backing for RedisBacking<C> {
    fn write(&self, record: Record) -> BoxFuture<'_, bails::Result<()>> {
        Box::pin(self.write_now(record))
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, bails::Result<Found>> {
        Box::pin(self.read_now(key))
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(self.forget_now(key))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, bails::Result<()>> {
        Box::pin(self.remove_session_now(session))
    }

    /// Nothing to do: Redis lets the keys expire.
    fn clean_up(&self) -> BoxFuture<'_, bails::Result<()>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn lists_pages(&self) -> bool {
        true
    }

    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, bails::Result<Vec<Record>>> {
        Box::pin(self.pages_now(session))
    }
}

fn now_millis() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
}
