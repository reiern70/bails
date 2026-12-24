//! What the benchmark adds around the application: the time of each request by its kind, the counts and times of what
//! the state store keeps, and a store that writes each version of a page's state into a file of its own, as Wicket's
//! `DiskPageStore` writes pages to disk. The driver resets them before each measured run and reads them after, at
//! `/bench/stats`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use bails::{
    BoxFuture, Error, ErrorKind, InstanceId, RenderKey, Result, SessionId, Spend, StateKey, StateStore, StateToken,
    StoredState,
};
use bytes::Bytes;

/// What the application did since the last reset.
#[derive(Default)]
pub struct Stats {
    requests: Mutex<BTreeMap<&'static str, Vec<u64>>>,
    saves: AtomicU64,
    save_nanos: AtomicU64,
    state_bytes: AtomicU64,
    last_state_bytes: AtomicU64,
    max_state_bytes: AtomicU64,
    token_bytes: AtomicU64,
    last_token_bytes: AtomicU64,
    loads: AtomicU64,
    load_nanos: AtomicU64,
    writes: AtomicU64,
    write_nanos: AtomicU64,
}

impl Stats {
    fn counters(&self) -> [&AtomicU64; 11] {
        [
            &self.saves,
            &self.save_nanos,
            &self.state_bytes,
            &self.last_state_bytes,
            &self.max_state_bytes,
            &self.token_bytes,
            &self.last_token_bytes,
            &self.loads,
            &self.load_nanos,
            &self.writes,
            &self.write_nanos,
        ]
    }
}

fn percentile(sorted: &[u64], percent: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((percent / 100.0 * sorted.len() as f64).ceil() as usize).max(1) - 1;
    sorted[index.min(sorted.len() - 1)] as f64 / 1000.0
}

/// The counts, as `/bench/stats` answers them, the same as the Wicket application's.
pub async fn stats(State(stats): State<Arc<Stats>>) -> Json<serde_json::Value> {
    let requests: serde_json::Map<String, serde_json::Value> = stats
        .requests
        .lock()
        .unwrap()
        .iter()
        .map(|(kind, times)| {
            let mut sorted = times.clone();
            sorted.sort_unstable();
            let mean = sorted.iter().sum::<u64>() as f64 / sorted.len().max(1) as f64 / 1000.0;
            let value = serde_json::json!({
                "count": sorted.len(),
                "mean_us": mean,
                "p50_us": percentile(&sorted, 50.0),
                "p95_us": percentile(&sorted, 95.0),
                "p99_us": percentile(&sorted, 99.0),
            });
            ((*kind).to_owned(), value)
        })
        .collect();
    #[cfg(feature = "alloc")]
    let alloc = serde_json::json!({ "bytes": crate::alloc::bytes(), "count": crate::alloc::count() });
    #[cfg(not(feature = "alloc"))]
    let alloc = serde_json::Value::Null;
    Json(serde_json::json!({
        "requests": requests,
        "alloc": alloc,
        "store": {
            "saves": stats.saves.load(Relaxed),
            "save_nanos": stats.save_nanos.load(Relaxed),
            "state_bytes": stats.state_bytes.load(Relaxed),
            "last_state_bytes": stats.last_state_bytes.load(Relaxed),
            "max_state_bytes": stats.max_state_bytes.load(Relaxed),
            "token_bytes": stats.token_bytes.load(Relaxed),
            "last_token_bytes": stats.last_token_bytes.load(Relaxed),
            "loads": stats.loads.load(Relaxed),
            "load_nanos": stats.load_nanos.load(Relaxed),
            "writes": stats.writes.load(Relaxed),
            "write_nanos": stats.write_nanos.load(Relaxed),
        },
    }))
}

/// Forgets what was counted, for the next measured run.
pub async fn reset(State(stats): State<Arc<Stats>>) -> Json<serde_json::Value> {
    stats.requests.lock().unwrap().clear();
    for counter in stats.counters() {
        counter.store(0, Relaxed);
    }
    #[cfg(feature = "alloc")]
    crate::alloc::reset();
    crate::store::stats(State(stats)).await
}

/// Times each request by its kind, from when the router has it to when its answer, whole in memory, is ready: `new`
/// for a fresh visit, `get` for a version of the page again (`?s=`), `ajax` for an event sent by Ajax,
/// `post` for a form sent without it.
pub async fn timing(State(stats): State<Arc<Stats>>, request: Request, next: Next) -> Response {
    if request.uri().path().starts_with("/bench/") {
        return next.run(request).await;
    }
    let query = request.uri().query().unwrap_or("");
    let kind = if request.headers().contains_key("bails-ajax") {
        "ajax"
    } else if request.method() == Method::GET && query.split('&').any(|pair| pair.starts_with("s=")) {
        "get"
    } else if request.method() == Method::GET {
        "new"
    } else if request.method() == Method::POST {
        "post"
    } else {
        "other"
    };
    let start = Instant::now();
    let response = next.run(request).await;
    let nanos = start.elapsed().as_nanos() as u64;
    stats.requests.lock().unwrap().entry(kind).or_default().push(nanos);
    response
}

/// A store that counts the bytes of the states it saves and of the tokens it gives back.
pub struct Counting<S> {
    inner: S,
    stats: Arc<Stats>,
}

impl<S> Counting<S> {
    pub fn new(inner: S, stats: Arc<Stats>) -> Self {
        Self { inner, stats }
    }
}

impl<S: StateStore> StateStore for Counting<S> {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        let bytes = state.len() as u64;
        Box::pin(async move {
            let start = Instant::now();
            let token = self.inner.save(key, state, ttl).await?;
            let stats = &self.stats;
            stats.save_nanos.fetch_add(start.elapsed().as_nanos() as u64, Relaxed);
            stats.saves.fetch_add(1, Relaxed);
            stats.state_bytes.fetch_add(bytes, Relaxed);
            stats.last_state_bytes.store(bytes, Relaxed);
            stats.max_state_bytes.fetch_max(bytes, Relaxed);
            let token_bytes = token.as_str().len() as u64;
            stats.token_bytes.fetch_add(token_bytes, Relaxed);
            stats.last_token_bytes.store(token_bytes, Relaxed);
            Ok(token)
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(async move {
            let start = Instant::now();
            let state = self.inner.load(session, token).await;
            self.stats
                .load_nanos
                .fetch_add(start.elapsed().as_nanos() as u64, Relaxed);
            self.stats.loads.fetch_add(1, Relaxed);
            state
        })
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.inner.remove_session(session)
    }

    fn instance_of(&self, session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        self.inner.instance_of(session, token)
    }

    fn replaced<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.inner.replaced(key)
    }

    fn spends_renders(&self) -> bool {
        self.inner.spends_renders()
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.inner.spend(render, ttl)
    }
}

/// Keeps each version of a page's state in a file of its own, `<dir>/<session>/<instance>.<version>`, written as the
/// request saves it. It never removes them: it is for measuring, not for running.
pub struct FileStore {
    dir: PathBuf,
    stats: Arc<Stats>,
}

impl FileStore {
    pub fn new(dir: PathBuf, stats: Arc<Stats>) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir, stats })
    }
}

fn io(error: std::io::Error) -> Error {
    Error::internal("the file store failed", error)
}

impl StateStore for FileStore {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, _ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            let dir = self.dir.join(key.session.as_str());
            let token = format!("{}.{}", key.instance.0, key.version);
            let start = Instant::now();
            std::fs::create_dir_all(&dir).map_err(io)?;
            std::fs::write(dir.join(&token), &state).map_err(io)?;
            self.stats.writes.fetch_add(1, Relaxed);
            self.stats
                .write_nanos
                .fetch_add(start.elapsed().as_nanos() as u64, Relaxed);
            Ok(StateToken::new(token))
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(async move {
            let Some((instance, version)) = token.as_str().split_once('.') else {
                return Err(Error::new(ErrorKind::Forbidden, "not a token of the file store"));
            };
            let (Ok(instance), Ok(version)) = (instance.parse::<u64>(), version.parse::<u32>()) else {
                return Err(Error::new(ErrorKind::Forbidden, "not a token of the file store"));
            };
            let path = self.dir.join(session.as_str()).join(format!("{instance}.{version}"));
            match std::fs::read(path) {
                Ok(state) => Ok(Some(StoredState {
                    key: StateKey {
                        session: session.clone(),
                        instance: bails::InstanceId(instance),
                        version,
                        tab: None,
                    },
                    state: Bytes::from(state),
                })),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(io(error)),
            }
        })
    }
}

/// Memory stores side by side, each with a lock of its own, a session's pages all in the one its id picks (#821): what
/// the memory store would do with its pages split by session, to measure what its one lock costs. The limits are each
/// store's, so it keeps `shards` times as many pages in all; it is for measuring, not for running.
pub struct Sharded(Box<[bails::MemoryStore]>);

impl Sharded {
    /// `shards` memory stores with the default limits.
    pub fn new(shards: usize) -> Self {
        Self((0..shards).map(|_| bails::MemoryStore::new()).collect())
    }

    /// The store of `session`'s pages, by a hash of its id (FNV-1a).
    fn of(&self, session: &SessionId) -> &bails::MemoryStore {
        let hash = session.as_str().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        &self.0[(hash % self.0.len() as u64) as usize]
    }
}

impl StateStore for Sharded {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        self.of(&key.session).save(key, state, ttl)
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.of(session).load(session, token)
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.of(session).remove_session(session)
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.of(&render.session).spend(render, ttl)
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        self.of(&render.session).keep(render, token, ttl)
    }
}
