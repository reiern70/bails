//! The stores that come with Bails pass the store suites (#15).

use std::sync::Arc;

use bails::MemorySessionStore;
use bails::state::{CachedStore, MemoryStore, MemoryStoreLimits, SealedStore, SealingKey};
use bails_test::stores::{SessionIdSuite, SessionStoreSuite, StoreSuite};

#[tokio::test]
async fn the_memory_store_passes_the_store_suite() {
    let limits = MemoryStoreLimits::default();
    let store = MemoryStore::with_limits(limits);

    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
async fn the_memory_store_passes_the_store_suite_with_tight_limits() {
    let store = MemoryStore::with_limits(MemoryStoreLimits {
        pages: 1000,
        pages_per_session: 2,
        versions_per_page: 2,
        pages_per_tab: usize::MAX,
    });

    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(2)
        .pages_per_session(2)
        .run()
        .await;
}

#[tokio::test]
async fn the_sealed_store_passes_the_store_suite() {
    for store in [
        SealedStore::signed(vec![SealingKey::generate(1)]),
        SealedStore::encrypted(vec![SealingKey::generate(1)]),
    ] {
        StoreSuite::new(&store).keeps_versions().in_the_page().run().await;
    }
}

#[tokio::test]
async fn a_cache_in_front_of_a_store_passes_the_store_suite() {
    let limits = MemoryStoreLimits::default();
    let store = CachedStore::new(MemoryStore::with_limits(limits));

    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
async fn a_cache_in_front_of_a_sealed_store_passes_the_store_suite() {
    let store = CachedStore::new(SealedStore::encrypted(vec![SealingKey::generate(1)]));

    StoreSuite::new(&store).keeps_versions().in_the_page().run().await;
}

#[tokio::test]
async fn the_memory_session_store_passes_the_session_store_suite() {
    SessionStoreSuite::new(&MemorySessionStore::new()).run().await;
}

#[tokio::test]
async fn the_memory_session_store_passes_the_session_id_suite() {
    SessionIdSuite::new(Arc::new(MemorySessionStore::new())).run().await;
}
