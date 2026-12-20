//! A cache in the server's memory in front of another state store, which writes through to it.

use std::time::Duration;

use bytes::Bytes;

use super::{
    InstanceId, MemoryStore, MemoryStoreLimits, RenderKey, SessionId, Spend, StateKey, StateStore, StateToken,
    StoredState,
};
use crate::{BoxFuture, Result};

/// A cache in the server's memory in front of a store on another server, a database or Redis (#15), so a request that
/// lands on the server that saved or loaded a state, as the `GET` after a `POST` mostly does, finds it without a round
/// trip.
///
/// It writes through: a save goes to the store first, and only then into the cache; a load the cache cannot answer
/// goes to the store, and what it finds goes into the cache. Ending a session forgets its states in both. The cache is
/// a [`MemoryStore`], bounded and least recently used out first; by default it keeps 1000 pages, 5 per session and 3
/// versions each, for at most a minute. Its limits stay within the store's, or it may find a version the store already
/// let go.
///
/// Each server has its own cache, so what another server does reaches it only when its entry ends: a session ended
/// there still shows here for up to the cache's time to live. With one server, or sessions that stay on theirs,
/// nothing is ever stale; otherwise keep the time to live short. A version is never saved again under its number
/// (#176), so no cache holds one that another server replaced. A
/// state saved here is cached no longer than it is saved for; one loaded from the store is cached for the cache's time
/// to live, which may outlast the state's own by as much.
///
/// It caches only the states whose token is the one a [`MemoryStore`] makes, `<instance>.<version>`, as the database
/// and Redis stores' are; any other goes straight to the store.
///
/// The renders are spent in the store, never in the cache (#176), so a render is spent once over all the servers. A
/// version an event left as it was (#218) is kept by the store, and then in the cache too, when it holds it.
#[derive(Debug)]
pub struct CachedStore<S> {
    store: S,
    cache: MemoryStore,
    ttl: Duration,
}

impl<S: StateStore> CachedStore<S> {
    /// A cache with the default limits and time to live in front of `store`.
    pub fn new(store: S) -> Self {
        Self {
            store,
            cache: MemoryStore::with_limits(Self::DEFAULT_LIMITS),
            ttl: Duration::from_secs(60),
        }
    }

    /// 1000 pages, 5 per session, 3 versions each.
    pub const DEFAULT_LIMITS: MemoryStoreLimits = MemoryStoreLimits {
        pages: 1000,
        pages_per_session: 5,
        versions_per_page: 3,
        pages_per_tab: usize::MAX,
    };

    /// Keeps as much as `limits` says in the cache.
    pub fn limits(mut self, limits: MemoryStoreLimits) -> Self {
        self.cache = MemoryStore::with_limits(limits);
        self
    }

    /// Keeps a state in the cache for at most `ttl`, and never longer than the store keeps it.
    pub fn ttl(mut self, ttl: Duration) -> Self {
        self.ttl = ttl;
        self
    }

    /// The store behind the cache.
    pub fn store(&self) -> &S {
        &self.store
    }

    /// The number of page instances in the cache.
    pub fn cached(&self) -> usize {
        self.cache.len()
    }
}

impl<S: StateStore> StateStore for CachedStore<S> {
    fn instance_of(&self, session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        self.store.instance_of(session, token)
    }

    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            let token = self.store.save(key, state.clone(), ttl).await?;
            if self.cache.save_now(key, state, ttl.min(self.ttl)) != token {
                // The store's tokens are not the cache's: it cannot answer for them.
                self.cache.forget(key);
            }
            Ok(token)
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(async move {
            if let Some(stored) = self.cache.load_now(session, token) {
                return Ok(Some(stored));
            }
            let stored = self.store.load(session, token).await?;
            if let Some(stored) = &stored
                && self.cache.save_now(&stored.key, stored.state.clone(), self.ttl) != *token
            {
                self.cache.forget(&stored.key);
            }
            Ok(stored)
        })
    }

    fn replaced<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.store.replaced(key)
    }

    fn spends_renders(&self) -> bool {
        self.store.spends_renders()
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.store.spend(render, ttl)
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        Box::pin(async move {
            let kept = self.store.keep(render, token, ttl).await?;
            if kept.is_some() {
                // Kept here too, so the next request on this server finds it without a round trip.
                self.cache.keep_now(render, ttl.min(self.ttl));
            }
            Ok(kept)
        })
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            // The cache first: should the store fail, a later load finds nothing stale here.
            self.cache.remove_session(session).await?;
            self.store.remove_session(session).await
        })
    }

    fn sets_aside(&self) -> bool {
        self.store.sets_aside()
    }

    fn set_aside<'a>(&'a self, session: &'a SessionId, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.cache.remove_session(session).await?;
            self.store.set_aside(session, ttl).await
        })
    }

    fn claim<'a>(&'a self, session: &'a SessionId, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        self.store.claim(session, user, ttl)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::super::{InstanceId, SealedStore, SealingKey};
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    /// A store that counts the loads that reach it.
    #[derive(Default)]
    struct Counting<S> {
        store: S,
        loads: AtomicUsize,
    }

    impl<S: StateStore> StateStore for Counting<S> {
        fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
            self.store.save(key, state, ttl)
        }

        fn load<'a>(
            &'a self,
            session: &'a SessionId,
            token: &'a StateToken,
        ) -> BoxFuture<'a, Result<Option<StoredState>>> {
            self.loads.fetch_add(1, Ordering::Relaxed);
            self.store.load(session, token)
        }

        fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
            self.store.remove_session(session)
        }

        fn spends_renders(&self) -> bool {
            self.store.spends_renders()
        }

        fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
            self.store.spend(render, ttl)
        }

        fn keep<'a>(
            &'a self,
            render: &'a RenderKey,
            token: &'a StateToken,
            ttl: Duration,
        ) -> BoxFuture<'a, Result<Option<StateToken>>> {
            self.store.keep(render, token, ttl)
        }
    }

    fn key(session: &SessionId, instance: u64, version: u32) -> StateKey {
        StateKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version,
            tab: None,
        }
    }

    fn loads<S>(store: &CachedStore<Counting<S>>) -> usize {
        store.store.loads.load(Ordering::Relaxed)
    }

    #[tokio::test]
    async fn a_saved_state_is_found_without_a_round_trip() {
        let store = CachedStore::new(Counting::<MemoryStore>::default());
        let session = SessionId::generate();

        let token = store
            .save(&key(&session, 1, 1), Bytes::from_static(b"cart"), HOUR)
            .await
            .unwrap();

        assert_eq!(store.load(&session, &token).await.unwrap().unwrap().state, "cart");
        assert_eq!(loads(&store), 0);
    }

    #[tokio::test]
    async fn a_state_the_cache_lacks_is_loaded_once() {
        let inner = Counting::<MemoryStore>::default();
        let session = SessionId::generate();
        let token = inner
            .save(&key(&session, 1, 1), Bytes::from_static(b"cart"), HOUR)
            .await
            .unwrap();
        let store = CachedStore::new(inner);

        for _ in 0..3 {
            assert_eq!(store.load(&session, &token).await.unwrap().unwrap().state, "cart");
        }

        assert_eq!(loads(&store), 1, "saved by another server, loaded once");
        assert_eq!(store.load(&SessionId::generate(), &token).await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_cache_keeps_a_state_no_longer_than_its_time_to_live() {
        let store = CachedStore::new(Counting::<MemoryStore>::default()).ttl(Duration::ZERO);
        let session = SessionId::generate();

        let token = store
            .save(&key(&session, 1, 1), Bytes::from_static(b"cart"), HOUR)
            .await
            .unwrap();

        assert_eq!(store.load(&session, &token).await.unwrap().unwrap().state, "cart");
        assert_eq!(loads(&store), 1, "the store answered");
    }

    #[tokio::test]
    async fn an_ended_session_is_forgotten_in_the_cache_too() {
        let store = CachedStore::new(Counting::<MemoryStore>::default());
        let session = SessionId::generate();
        let token = store
            .save(&key(&session, 1, 1), Bytes::from_static(b"cart"), HOUR)
            .await
            .unwrap();

        store.remove_session(&session).await.unwrap();

        assert_eq!(store.load(&session, &token).await.unwrap(), None);
        assert_eq!(store.cached(), 0);
    }

    #[tokio::test]
    async fn a_version_kept_by_the_store_is_kept_in_the_cache_too() {
        let store = CachedStore::new(Counting::<MemoryStore>::default()).ttl(Duration::from_millis(300));
        let session = SessionId::generate();
        let token = store
            .save(&key(&session, 1, 1), Bytes::from_static(b"cart"), HOUR)
            .await
            .unwrap();
        let ticked = RenderKey {
            session: session.clone(),
            instance: InstanceId(1),
            version: 1,
            render: crate::state::new_render_id(),
        };
        assert_eq!(store.spend(&ticked, HOUR).await.unwrap(), Spend::First { version: 2 });
        tokio::time::sleep(Duration::from_millis(200)).await;

        assert_eq!(store.keep(&ticked, &token, HOUR).await.unwrap(), Some(token.clone()));

        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(store.load(&session, &token).await.unwrap().unwrap().state, "cart");
        assert_eq!(loads(&store), 0, "the cache kept it past the time it first had");
        assert!(matches!(
            store.spend(&ticked, HOUR).await.unwrap(),
            Spend::Spent { version: 1, .. }
        ));
    }

    #[tokio::test]
    async fn tokens_of_another_kind_go_straight_to_the_store() {
        let sealed = SealedStore::signed(vec![SealingKey::generate(1)]);
        let store = CachedStore::new(Counting {
            store: sealed,
            loads: AtomicUsize::new(0),
        });
        let session = SessionId::generate();

        let token = store
            .save(&key(&session, 1, 1), Bytes::from_static(b"cart"), HOUR)
            .await
            .unwrap();

        assert_eq!(store.load(&session, &token).await.unwrap().unwrap().state, "cart");
        assert_eq!(loads(&store), 1);
        assert_eq!(store.cached(), 0, "nothing the cache cannot answer for is kept");
        let forged = StateToken::new("1.1");
        assert!(
            store.load(&session, &forged).await.is_err(),
            "the store judges the token"
        );
    }
}
