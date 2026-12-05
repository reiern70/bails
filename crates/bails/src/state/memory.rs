//! A state store in the server's memory.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::ready;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bytes::Bytes;

use super::{InstanceId, SessionId, StateKey, StateStore, StateToken, StoredState};
use crate::{BoxFuture, Result};

/// How much a [`MemoryStore`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryStoreLimits {
    /// Page instances in all, over all sessions; the least recently used go first.
    pub pages: usize,
    /// Page instances of one session; its least recently used go first.
    pub pages_per_session: usize,
    /// Versions of one page instance; the oldest go first.
    pub versions_per_page: usize,
}

impl Default for MemoryStoreLimits {
    /// 10 000 pages, 20 per session, 10 versions each.
    fn default() -> Self {
        Self {
            pages: 10_000,
            pages_per_session: 20,
            versions_per_page: 10,
        }
    }
}

/// Keeps the states in the server's memory, bounded: the least recently used page instances go first, overall and
/// within each session, and each instance keeps its last versions. Its tokens are `<instance>.<version>`, looked up
/// within the session that asks.
///
/// It is the default store, and suits one server; with several behind a load balancer, use a store they share or
/// [`SealedStore`](super::SealedStore).
#[derive(Debug, Default)]
pub struct MemoryStore {
    limits: MemoryStoreLimits,
    inner: Mutex<Inner>,
}

type PageKey = (SessionId, InstanceId);

#[derive(Debug, Default)]
struct Inner {
    pages: HashMap<PageKey, Page>,
    /// The pages by when they were last used, oldest first.
    used: BTreeMap<u64, PageKey>,
    sessions: HashMap<SessionId, usize>,
    clock: u64,
}

#[derive(Debug)]
struct Page {
    versions: VecDeque<Version>,
    used: u64,
}

#[derive(Debug)]
struct Version {
    number: u32,
    state: Bytes,
    expires: Instant,
}

impl MemoryStore {
    /// A store with the [default limits](MemoryStoreLimits::default).
    pub fn new() -> Self {
        Self::default()
    }

    /// A store with the given limits; each is at least 1.
    pub fn with_limits(limits: MemoryStoreLimits) -> Self {
        let limits = MemoryStoreLimits {
            pages: limits.pages.max(1),
            pages_per_session: limits.pages_per_session.max(1),
            versions_per_page: limits.versions_per_page.max(1),
        };
        Self {
            limits,
            inner: Mutex::default(),
        }
    }

    /// The number of page instances kept.
    pub fn len(&self) -> usize {
        self.lock().pages.len()
    }

    /// Whether it keeps nothing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic while holding the lock leaves consistent maps: every change completes before anything can panic.
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn save_now(&self, key: &StateKey, state: Bytes, ttl: Duration) -> StateToken {
        let mut inner = self.lock();
        let page_key = (key.session.clone(), key.instance);
        let expires = Instant::now() + ttl;
        let used = inner.tick();

        let is_new = !inner.pages.contains_key(&page_key);
        if is_new {
            inner.pages.insert(
                page_key.clone(),
                Page {
                    versions: VecDeque::new(),
                    used,
                },
            );
            *inner.sessions.entry(key.session.clone()).or_default() += 1;
        } else {
            let previous = inner.pages[&page_key].used;
            inner.used.remove(&previous);
        }
        inner.used.insert(used, page_key.clone());
        let page = inner.pages.get_mut(&page_key).expect("the page was just inserted");
        page.used = used;
        page.versions.retain(|version| version.number != key.version);
        page.versions.push_back(Version {
            number: key.version,
            state,
            expires,
        });
        while page.versions.len() > self.limits.versions_per_page {
            page.versions.pop_front();
        }

        if is_new {
            if inner.sessions[&key.session] > self.limits.pages_per_session {
                let oldest = inner
                    .used
                    .values()
                    .find(|(session, _)| *session == key.session)
                    .cloned()
                    .expect("it has pages");
                inner.remove(&oldest);
            }
            while inner.pages.len() > self.limits.pages {
                let oldest = inner.used.values().next().cloned().expect("there are pages");
                inner.remove(&oldest);
            }
        }
        StateToken::new(format!("{}.{}", key.instance.0, key.version))
    }

    pub(super) fn load_now(&self, session: &SessionId, token: &StateToken) -> Option<StoredState> {
        let (instance, version) = token.as_str().split_once('.')?;
        let instance = InstanceId(instance.parse().ok()?);
        let version: u32 = version.parse().ok()?;
        let page_key = (session.clone(), instance);

        let mut inner = self.lock();
        let page = inner.pages.get_mut(&page_key)?;
        let now = Instant::now();
        page.versions.retain(|version| version.expires > now);
        let state = page
            .versions
            .iter()
            .find(|stored| stored.number == version)
            .map(|stored| stored.state.clone());
        if page.versions.is_empty() {
            inner.remove(&page_key);
            return None;
        }
        let state = state?;
        let used = inner.tick();
        let page = inner.pages.get_mut(&page_key).expect("the page is there");
        let previous = std::mem::replace(&mut page.used, used);
        inner.used.remove(&previous);
        inner.used.insert(used, page_key);
        Some(StoredState {
            key: StateKey {
                session: session.clone(),
                instance,
                version,
            },
            state,
        })
    }
}

impl MemoryStore {
    /// Forgets the version `key` names, and its page when it was the last.
    pub(super) fn forget(&self, key: &StateKey) {
        let page_key = (key.session.clone(), key.instance);
        let mut inner = self.lock();
        let Some(page) = inner.pages.get_mut(&page_key) else {
            return;
        };
        page.versions.retain(|version| version.number != key.version);
        if page.versions.is_empty() {
            inner.remove(&page_key);
        }
    }
}

impl Inner {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn remove(&mut self, key: &PageKey) {
        if let Some(page) = self.pages.remove(key) {
            self.used.remove(&page.used);
            let session = &key.0;
            if let Some(count) = self.sessions.get_mut(session) {
                *count -= 1;
                if *count == 0 {
                    self.sessions.remove(session);
                }
            }
        }
    }
}

impl StateStore for MemoryStore {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(ready(Ok(self.save_now(key, state, ttl))))
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(ready(Ok(self.load_now(session, token))))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        let mut inner = self.lock();
        if inner.sessions.contains_key(session) {
            let pages: Vec<PageKey> = inner.pages.keys().filter(|(s, _)| s == session).cloned().collect();
            for page in &pages {
                inner.remove(page);
            }
        }
        Box::pin(ready(Ok(())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    fn key(session: &SessionId, instance: u64, version: u32) -> StateKey {
        StateKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version,
        }
    }

    fn state(text: &'static str) -> Bytes {
        Bytes::from_static(text.as_bytes())
    }

    async fn load(store: &MemoryStore, session: &SessionId, token: &StateToken) -> Option<Bytes> {
        store.load(session, token).await.unwrap().map(|stored| stored.state)
    }

    #[tokio::test]
    async fn a_saved_state_comes_back_with_its_key() {
        let store = MemoryStore::new();
        let session = SessionId::generate();

        let token = store.save(&key(&session, 42, 3), state("cart"), HOUR).await.unwrap();

        assert_eq!(token.as_str(), "42.3");
        let stored = store.load(&session, &token).await.unwrap().unwrap();
        assert_eq!(stored.state, "cart");
        assert_eq!(stored.key, key(&session, 42, 3));
    }

    #[tokio::test]
    async fn another_session_finds_nothing() {
        let store = MemoryStore::new();
        let token = store
            .save(&key(&SessionId::generate(), 1, 1), state("mine"), HOUR)
            .await
            .unwrap();

        assert_eq!(load(&store, &SessionId::generate(), &token).await, None);
    }

    #[tokio::test]
    async fn a_malformed_or_unknown_token_finds_nothing() {
        let store = MemoryStore::new();
        let session = SessionId::generate();
        store.save(&key(&session, 1, 1), state("x"), HOUR).await.unwrap();

        for token in ["", "1", "1.", "x.1", "1.x", "1.2", "2.1", "1.1.1"] {
            assert_eq!(load(&store, &session, &StateToken::new(token)).await, None, "{token}");
        }
    }

    #[tokio::test]
    async fn an_expired_state_is_gone() {
        let store = MemoryStore::new();
        let session = SessionId::generate();

        let token = store
            .save(&key(&session, 1, 1), state("x"), Duration::ZERO)
            .await
            .unwrap();

        assert_eq!(load(&store, &session, &token).await, None);
        assert!(store.is_empty(), "a page without versions left goes");
    }

    #[tokio::test]
    async fn a_page_keeps_its_last_versions() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            versions_per_page: 2,
            ..MemoryStoreLimits::default()
        });
        let session = SessionId::generate();
        let mut tokens = Vec::new();
        for (version, text) in [(1, "one"), (2, "two"), (3, "three")] {
            tokens.push(store.save(&key(&session, 9, version), state(text), HOUR).await.unwrap());
        }

        assert_eq!(load(&store, &session, &tokens[0]).await, None, "the oldest went");
        assert_eq!(load(&store, &session, &tokens[1]).await.unwrap(), "two", "back works");
        assert_eq!(load(&store, &session, &tokens[2]).await.unwrap(), "three");
        assert_eq!(store.len(), 1);
    }

    #[tokio::test]
    async fn saving_a_version_again_replaces_it() {
        let store = MemoryStore::new();
        let session = SessionId::generate();
        store.save(&key(&session, 1, 1), state("old"), HOUR).await.unwrap();

        let token = store.save(&key(&session, 1, 1), state("new"), HOUR).await.unwrap();

        assert_eq!(load(&store, &session, &token).await.unwrap(), "new");
    }

    #[tokio::test]
    async fn the_least_recently_used_page_of_a_session_goes_first() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages_per_session: 2,
            ..MemoryStoreLimits::default()
        });
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let first = store.save(&key(&ana, 1, 1), state("1"), HOUR).await.unwrap();
        let second = store.save(&key(&ana, 2, 1), state("2"), HOUR).await.unwrap();
        let other = store.save(&key(&luis, 1, 1), state("luis"), HOUR).await.unwrap();
        load(&store, &ana, &first).await.unwrap();

        let third = store.save(&key(&ana, 3, 1), state("3"), HOUR).await.unwrap();

        assert_eq!(load(&store, &ana, &second).await, None, "used longest ago");
        assert!(load(&store, &ana, &first).await.is_some(), "used again since");
        assert!(load(&store, &ana, &third).await.is_some());
        assert!(
            load(&store, &luis, &other).await.is_some(),
            "another session keeps its pages"
        );
    }

    #[tokio::test]
    async fn an_ended_session_takes_its_pages_along() {
        let store = MemoryStore::new();
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let first = store.save(&key(&ana, 1, 1), state("1"), HOUR).await.unwrap();
        let second = store.save(&key(&ana, 2, 1), state("2"), HOUR).await.unwrap();
        let other = store.save(&key(&luis, 1, 1), state("luis"), HOUR).await.unwrap();

        store.remove_session(&ana).await.unwrap();

        assert_eq!(load(&store, &ana, &first).await, None);
        assert_eq!(load(&store, &ana, &second).await, None);
        assert!(
            load(&store, &luis, &other).await.is_some(),
            "another session keeps its pages"
        );
        assert_eq!(store.len(), 1);
        store.remove_session(&ana).await.unwrap();
    }

    #[tokio::test]
    async fn the_least_recently_used_page_overall_goes_first() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages: 2,
            ..MemoryStoreLimits::default()
        });
        let sessions: Vec<SessionId> = (0..3).map(|_| SessionId::generate()).collect();
        let mut tokens = Vec::new();
        for session in &sessions {
            tokens.push(store.save(&key(session, 1, 1), state("x"), HOUR).await.unwrap());
        }

        assert_eq!(store.len(), 2);
        assert_eq!(load(&store, &sessions[0], &tokens[0]).await, None);
        assert!(load(&store, &sessions[2], &tokens[2]).await.is_some());
    }
}
