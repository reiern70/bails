//! The Redis store on a Redis server (#15): the one `BAILS_REDIS_URL` names, as CI's service container, or one in
//! Docker through testcontainers, with the feature `containers`. Without either, the tests are ignored:
//! `BAILS_REDIS_URL=redis://127.0.0.1:6379 cargo test -p bails-redis -- --include-ignored`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::ErrorKind;
use bails::session::{Forgotten, SessionStore};
use bails::state::{Backing, BackingLimits, Found, Record, Spending};
use bails::state::{
    CachedStore, InstanceId, RENDER_SLOTS, RenderKey, SessionId, Spend, SpentId, SpentSet, StateKey, StateStore,
    StateToken, render_id,
};
use bails_redis::{RedisBacking, RedisStore, RedisStoreLimits};
use bails_test::backings::{BackingSuite, backed_store_suite, restart};
use bails_test::stores::{SessionIdSuite, SessionStoreSuite, SpentSetSuite, StoreSuite};
use bytes::Bytes;
use redis::AsyncCommands;
use redis::aio::ConnectionManager;

const HOUR: Duration = Duration::from_secs(3600);

/// A Redis server for one test, with what keeps it running.
struct Server {
    url: String,
    #[cfg(feature = "containers")]
    _container: Option<testcontainers_modules::testcontainers::ContainerAsync<testcontainers_modules::redis::Redis>>,
}

impl Server {
    async fn start() -> Self {
        if let Ok(url) = std::env::var("BAILS_REDIS_URL") {
            return Self {
                url,
                #[cfg(feature = "containers")]
                _container: None,
            };
        }
        #[cfg(feature = "containers")]
        {
            use testcontainers_modules::testcontainers::ImageExt;
            use testcontainers_modules::testcontainers::runners::AsyncRunner;

            let container = testcontainers_modules::redis::Redis::default()
                .with_tag("7.4-alpine")
                .start()
                .await
                .expect("Redis starts");
            let port = container.get_host_port_ipv4(6379).await.unwrap();
            Self {
                url: format!("redis://127.0.0.1:{port}"),
                _container: Some(container),
            }
        }
        #[cfg(not(feature = "containers"))]
        panic!("set BAILS_REDIS_URL to a Redis server, or run with the feature `containers`")
    }

    async fn store(&self) -> RedisStore {
        // Each test keeps its keys apart, since they may share one server.
        let prefix = format!("test-{}", SessionId::generate().as_str());
        RedisStore::connect(self.url.as_str())
            .await
            .expect("Redis answers")
            .prefix(&prefix)
    }

    async fn backing(&self) -> RedisBacking {
        let prefix = format!("test-{}", SessionId::generate().as_str());
        RedisBacking::connect(self.url.as_str())
            .await
            .expect("Redis answers")
            .prefix(&prefix)
    }

    async fn keys(&self, pattern: &str) -> Vec<String> {
        let client = redis::Client::open(self.url.as_str()).unwrap();
        let mut connection = ConnectionManager::new(client).await.unwrap();
        let mut keys: Vec<String> = connection.keys(pattern).await.unwrap();
        keys.sort();
        keys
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

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_redis_backing_passes_the_backing_suite() {
    let server = Server::start().await;
    let limits = BackingLimits {
        pages_per_session: 3,
        versions_per_page: 3,
    };

    BackingSuite::new(&server.backing().await.limits(limits))
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_store_backed_on_redis_passes_the_store_suite_and_survives_a_restart() {
    let server = Server::start().await;
    let backing = server.backing().await;

    backed_store_suite(backing.clone()).await;
    restart(backing.clone(), backing).await;
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_redis_backing_keeps_its_keys_within_its_limits_and_removes_a_session_whole() {
    let server = Server::start().await;
    let prefix = format!("test-{}", SessionId::generate().as_str());
    let backing = server.backing().await.prefix(&prefix).limits(BackingLimits {
        pages_per_session: 2,
        versions_per_page: 2,
    });
    let session = SessionId::generate();
    let record = |instance: u64, version: u32| Record {
        key: key(&session, instance, version),
        state: Bytes::from_static(b"state"),
        expires: now_millis() + 3_600_000 + instance,
        spending: Spending {
            stamp: u64::from(version),
            ..Spending::default()
        },
    };
    for version in 1..=3 {
        backing.write(record(1, version)).await.unwrap();
    }
    for instance in 2..=3 {
        backing.write(record(instance, 1)).await.unwrap();
    }
    let keys = |suffixes: &[&str]| -> Vec<String> {
        let mut keys: Vec<String> = suffixes
            .iter()
            .map(|suffix| format!("{prefix}:{{{}}}:{suffix}", session.as_str()))
            .collect();
        keys.sort();
        keys
    };
    assert_eq!(
        server.keys(&format!("{prefix}:*")).await,
        keys(&["2:1", "2:spent", "2:versions", "3:1", "3:spent", "3:versions", "pages"])
    );

    let other = SessionId::generate();
    backing
        .write(Record {
            key: key(&other, 1, 1),
            ..record(1, 1)
        })
        .await
        .unwrap();
    backing.remove_session(&session).await.unwrap();
    assert_eq!(
        server.keys(&format!("{prefix}:{{{}}}:*", session.as_str())).await,
        Vec::<String>::new()
    );
    assert_eq!(
        server.keys(&format!("{prefix}:{{{}}}:*", other.as_str())).await.len(),
        4
    );

    let braces = SessionId::new("a{b}c".to_owned());
    assert!(
        backing
            .write(Record {
                key: key(&braces, 1, 1),
                ..record(1, 1)
            })
            .await
            .is_err()
    );
    assert_eq!(backing.read(&key(&braces, 1, 1)).await.unwrap(), Found::default());
    backing.remove_session(&braces).await.unwrap();
}

fn now_millis() -> u64 {
    u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap()
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_redis_store_passes_the_store_suite() {
    let server = Server::start().await;
    let store = server.store().await;

    let limits = RedisStoreLimits::default();
    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_redis_store_passes_the_store_suite_with_tight_limits() {
    let server = Server::start().await;
    let store = server.store().await.limits(RedisStoreLimits {
        pages_per_session: 2,
        versions_per_page: 2,
    });

    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(2)
        .pages_per_session(2)
        .run()
        .await;
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_redis_store_with_a_cache_in_front_passes_the_store_suite() {
    let server = Server::start().await;
    let store = CachedStore::new(server.store().await);

    let limits = RedisStoreLimits::default();
    StoreSuite::new(&store)
        .keeps_versions()
        .versions_per_page(limits.versions_per_page)
        .pages_per_session(limits.pages_per_session)
        .run()
        .await;
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_redis_store_passes_the_session_store_suite() {
    let server = Server::start().await;
    let store = server.store().await;

    SessionStoreSuite::new(&store.sessions()).run().await;
    SessionStoreSuite::new(&store.sessions()).finding().await;
    SessionIdSuite::new(store.sessions()).run().await;
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_session_is_kept_beside_its_pages_and_apart_from_them() {
    let server = Server::start().await;
    let store = server.store().await.prefix("shop-sessions");
    let sessions = store.sessions();
    let id = SessionId::new("0123456789abcdef0123456789abcdef");
    sessions.remove(&id).await.unwrap();
    store.remove_session(&id).await.unwrap();

    sessions.save(&id, Bytes::from_static(b"visit"), HOUR).await.unwrap();
    store
        .save(&key(&id, 1, 1), Bytes::from_static(b"page"), HOUR)
        .await
        .unwrap();
    store.remove_session(&id).await.unwrap();

    assert_eq!(
        server.keys("shop-sessions:*").await,
        [
            "shop-sessions:{0123456789abcdef0123456789abcdef}:session",
            "shop-sessions:{sessions}:expiries",
        ],
        "removing a session's page states keeps the session, and its entry in the expiries (#181)"
    );
    sessions.remove(&id).await.unwrap();
    assert!(server.keys("shop-sessions:*").await.is_empty());
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_sessions_expiries_tell_of_a_session_once_its_key_is_gone() {
    let server = Server::start().await;
    let sessions = server.store().await.prefix("shop-expiries").sessions();
    let id = SessionId::generate();
    let expiries = "shop-expiries:{sessions}:expiries";
    let session = format!("shop-expiries:{{{}}}:session", id.as_str());
    let client = redis::Client::open(server.url.as_str()).unwrap();
    let mut redis = ConnectionManager::new(client).await.unwrap();
    let now = || {
        i64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap()
    };

    sessions.save(&id, Bytes::from_static(b"visit"), HOUR).await.unwrap();
    let expires: i64 = redis.zscore(expiries, id.as_str()).await.unwrap();
    assert!(
        (expires - now() - 3_600_000).abs() < 60_000,
        "the entry is the session's expiry, in milliseconds: {expires}"
    );

    // A save that stopped before it noted the session's new expiry leaves an old entry: the key lives, so it stays.
    let _: () = redis.zadd(expiries, id.as_str(), 1).await.unwrap();
    assert!(sessions.take_expired(10).await.unwrap().is_empty());
    let expires: i64 = redis.zscore(expiries, id.as_str()).await.unwrap();
    assert!(expires > now(), "the entry got the key's time to live");

    // The key expires.
    let _: () = redis.del(&session).await.unwrap();
    let _: () = redis.zadd(expiries, id.as_str(), 1).await.unwrap();
    assert!(
        !sessions.take(&id).await.unwrap(),
        "a session whose key is gone is not taken"
    );
    assert_eq!(
        sessions.take_expired(10).await.unwrap(),
        [(id.clone(), Forgotten::Expired)]
    );
    assert!(sessions.take_expired(10).await.unwrap().is_empty());
    assert!(server.keys("shop-expiries:*").await.is_empty(), "the entry went");
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_keys_carry_the_prefix_and_the_session_as_their_hash_tag() {
    let server = Server::start().await;
    let store = server.store().await.prefix("shop-keys").limits(RedisStoreLimits {
        pages_per_session: 1,
        versions_per_page: 1,
    });
    let session = SessionId::new("0123456789abcdef0123456789abcdef");
    store.remove_session(&session).await.unwrap();
    store
        .save(&key(&session, 7, 1), Bytes::from_static(b"one"), HOUR)
        .await
        .unwrap();
    store
        .save(&key(&session, 7, 2), Bytes::from_static(b"two"), HOUR)
        .await
        .unwrap();
    let render = RenderKey {
        session: session.clone(),
        instance: InstanceId(7),
        version: 2,
        render: 99,
    };
    assert_eq!(store.spend(&render, HOUR).await.unwrap(), Spend::First { version: 3 });
    assert_eq!(
        server.keys("shop-keys:*").await,
        [
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:2",
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:renders",
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:spent",
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:versions",
            "shop-keys:{0123456789abcdef0123456789abcdef}:pages",
        ]
    );
    // An event that left its version as it was (#218).
    let token = StateToken::new("7.2");
    assert_eq!(store.keep(&render, &token, HOUR).await.unwrap(), Some(token));

    assert_eq!(
        server.keys("shop-keys:*").await,
        [
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:2",
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:renders",
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:spent",
            "shop-keys:{0123456789abcdef0123456789abcdef}:7:versions",
            "shop-keys:{0123456789abcdef0123456789abcdef}:pages",
        ]
    );

    store
        .save(&key(&session, 8, 1), Bytes::from_static(b"other page"), HOUR)
        .await
        .unwrap();
    assert_eq!(
        server.keys("shop-keys:*").await,
        [
            "shop-keys:{0123456789abcdef0123456789abcdef}:8:1",
            "shop-keys:{0123456789abcdef0123456789abcdef}:8:versions",
            "shop-keys:{0123456789abcdef0123456789abcdef}:pages",
        ],
        "the page saved longest ago went, with its versions and its renders"
    );

    store.remove_session(&session).await.unwrap();
    assert!(
        server.keys("shop-keys:*").await.is_empty(),
        "an ended session leaves no key"
    );
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_page_keeps_its_last_64_spent_renders_and_refuses_older_ones() {
    let server = Server::start().await;
    let store = server.store().await;
    let session = SessionId::generate();
    // A moment of 2026, in milliseconds since the Unix epoch.
    let start = 1_780_000_000_000;
    let made = |minted, id| RenderKey {
        session: session.clone(),
        instance: InstanceId(1),
        version: 0,
        render: render_id(minted, id),
    };
    let render = |id| made(start + id, id);
    for id in 0..=64 {
        assert_eq!(
            store.spend(&render(id), HOUR).await.unwrap(),
            Spend::First { version: id as u32 + 1 }
        );
    }

    assert!(matches!(
        store.spend(&render(64), HOUR).await.unwrap(),
        Spend::Spent { version: 65, .. }
    ));
    for (older, what) in [
        (render(0), "the render spent longest ago, forgotten"),
        (made(start, 999), "an unspent render made with it"),
        (
            made(start - 5_000, 999),
            "an unspent render of a server whose clock lags",
        ),
    ] {
        let refused = store.spend(&older, HOUR).await.unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::Expired, "{what}");
    }
    assert_eq!(
        store.spend(&made(start + 65, 999), HOUR).await.unwrap(),
        Spend::First { version: 66 },
        "a render made after it is spent"
    );
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_render_an_older_bails_noted_in_decimal_digits_refuses_no_render_once_forgotten() {
    let server = Server::start().await;
    let store = server.store().await.prefix("old-renders");
    let session = SessionId::new("0123456789abcdef0123456789abcdef");
    store.remove_session(&session).await.unwrap();
    // Its first 11 digits read in hexadecimal as a time centuries from now.
    let client = redis::Client::open(server.url.as_str()).unwrap();
    let mut connection = ConnectionManager::new(client).await.unwrap();
    let _: () = connection
        .zadd(
            "old-renders:{0123456789abcdef0123456789abcdef}:1:renders",
            "9876543210987654321",
            1,
        )
        .await
        .unwrap();
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap();
    let made = |minted, id| RenderKey {
        session: session.clone(),
        instance: InstanceId(1),
        version: 1,
        render: render_id(minted, id),
    };
    for id in 0..64 {
        assert_eq!(
            store.spend(&made(now + id, id), HOUR).await.unwrap(),
            Spend::First { version: id as u32 + 2 },
        );
    }

    assert_eq!(
        store.spend(&made(now + 64, 64), HOUR).await.unwrap(),
        Spend::First { version: 66 },
        "the old render, forgotten past the 64, refuses none made now"
    );
    let refused = store.spend(&made(now - 1, 999), HOUR).await.unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::Expired, "a new render forgotten does");
}

/// The render `id` of `version` of page 1 of `session`.
fn of(session: &SessionId, version: u32, id: u64) -> RenderKey {
    RenderKey {
        session: session.clone(),
        instance: InstanceId(1),
        version,
        render: id,
    }
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_render_whose_id_a_render_of_another_version_holds_takes_the_next_slot() {
    let server = Server::start().await;
    let store = server.store().await.prefix("slots");
    let session = SessionId::new("0123456789abcdef0123456789abcdef");
    store.remove_session(&session).await.unwrap();
    let id = render_id(1_780_000_000_000, 9);
    let (older, newer) = (of(&session, 3, id), of(&session, 8, id));

    assert_eq!(store.spend(&older, HOUR).await.unwrap(), Spend::First { version: 4 });
    assert_eq!(store.spend(&newer, HOUR).await.unwrap(), Spend::First { version: 9 });

    let client = redis::Client::open(server.url.as_str()).unwrap();
    let mut connection = ConnectionManager::new(client).await.unwrap();
    let page = "slots:{0123456789abcdef0123456789abcdef}:1";
    let members: Vec<String> = connection.zrange(format!("{page}:renders"), 0, -1).await.unwrap();
    let slots = [format!("{:016x}", older.slot(0)), format!("{:016x}", newer.slot(1))];
    assert_eq!(members, slots);
    let mut of_versions = Vec::new();
    for slot in &slots {
        let version: Option<u32> = connection
            .hget(format!("{page}:spent"), format!("of:{slot}"))
            .await
            .unwrap();
        of_versions.push(version);
    }
    assert_eq!(of_versions, [Some(3), Some(8)]);
    for (render, version) in [(&older, 4), (&newer, 9)] {
        assert!(matches!(
            store.spend(render, HOUR).await.unwrap(),
            Spend::Spent { version: named, .. } if named == version
        ));
    }

    // The newer one's event kept its version: its render in the second slot notes it, the older one's is left.
    store.save(&key(&session, 1, 8), Bytes::new(), HOUR).await.unwrap();
    let token = StateToken::new("1.8");
    assert_eq!(store.keep(&newer, &token, HOUR).await.unwrap(), Some(token));
    assert!(matches!(
        store.spend(&newer, HOUR).await.unwrap(),
        Spend::Spent { version: 8, .. }
    ));
    assert!(matches!(
        store.spend(&older, HOUR).await.unwrap(),
        Spend::Spent { version: 4, .. }
    ));
    store.remove_session(&session).await.unwrap();
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_render_whose_every_slot_renders_of_other_versions_hold_clashes_and_spends_nothing() {
    let server = Server::start().await;
    let store = server.store().await;
    let session = SessionId::generate();
    let crowded = of(&session, 1, render_id(1_780_000_000_000, 9));
    for slot in 0..RENDER_SLOTS {
        let holder = of(&session, 100 + slot, crowded.slot(slot));
        assert!(matches!(store.spend(&holder, HOUR).await.unwrap(), Spend::First { .. }));
    }

    assert_eq!(store.spend(&crowded, HOUR).await.unwrap(), Spend::Clashed);
    assert_eq!(store.spend(&crowded, HOUR).await.unwrap(), Spend::Clashed, "still");
    assert!(matches!(
        store.spend(&of(&session, 100, crowded.slot(0)), HOUR).await.unwrap(),
        Spend::Spent { version: 101, .. }
    ));
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_render_an_older_bails_spent_without_its_version_is_taken_as_any_versions() {
    // In a rolling deploy, a server of the version before spends a render without `of:` (#390).
    let server = Server::start().await;
    let store = server.store().await.prefix("old-spends");
    let session = SessionId::new("0123456789abcdef0123456789abcdef");
    store.remove_session(&session).await.unwrap();
    let id = render_id(1_780_000_000_000, 9);
    let client = redis::Client::open(server.url.as_str()).unwrap();
    let mut connection = ConnectionManager::new(client).await.unwrap();
    let _: () = connection
        .zadd(
            "old-spends:{0123456789abcdef0123456789abcdef}:1:renders",
            format!("{id:016x}"),
            7,
        )
        .await
        .unwrap();

    for version in [3, 6] {
        assert!(
            matches!(
                store.spend(&of(&session, version, id), HOUR).await.unwrap(),
                Spend::Spent { version: 7, .. }
            ),
            "a render of version {version}"
        );
    }
    assert_eq!(
        store.spend(&of(&session, 6, id + 1), HOUR).await.unwrap(),
        Spend::First { version: 8 }
    );
    store.remove_session(&session).await.unwrap();
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_render_forgotten_past_the_64_takes_its_version_with_it() {
    let server = Server::start().await;
    let store = server.store().await.prefix("forgotten-of");
    let session = SessionId::new("0123456789abcdef0123456789abcdef");
    store.remove_session(&session).await.unwrap();
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap();
    for id in 0..=64 {
        store
            .spend(&of(&session, 0, render_id(now + id, id)), HOUR)
            .await
            .unwrap();
    }

    let client = redis::Client::open(server.url.as_str()).unwrap();
    let mut connection = ConnectionManager::new(client).await.unwrap();
    let fields: Vec<String> = connection
        .hkeys("forgotten-of:{0123456789abcdef0123456789abcdef}:1:spent")
        .await
        .unwrap();
    assert_eq!(fields.iter().filter(|field| field.starts_with("of:")).count(), 64);
    assert!(!fields.contains(&format!("of:{:016x}", render_id(now, 0))));
    store.remove_session(&session).await.unwrap();
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn two_applications_share_one_redis() {
    let server = Server::start().await;
    let (shop, blog) = (server.store().await, server.store().await);
    let session = SessionId::generate();

    let token = shop
        .save(&key(&session, 1, 1), Bytes::from_static(b"cart"), HOUR)
        .await
        .unwrap();

    assert_eq!(blog.load(&session, &token).await.unwrap(), None);
    blog.remove_session(&session).await.unwrap();
    assert_eq!(shop.load(&session, &token).await.unwrap().unwrap().state, "cart");
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_session_id_with_braces_is_refused() {
    let server = Server::start().await;
    let store = server.store().await;
    let session = SessionId::new("a}b");

    let error = store.save(&key(&session, 1, 1), Bytes::new(), HOUR).await.unwrap_err();

    assert!(error.to_string().contains("braces"), "{error}");
    assert_eq!(store.load(&session, &StateToken::new("1.1")).await.unwrap(), None);
    store.remove_session(&session).await.unwrap();
}

#[tokio::test]
#[should_panic(expected = "a prefix of the keys is not empty and holds no braces")]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_prefix_with_braces_is_refused() {
    let server = Server::start().await;
    let _ = server.store().await.prefix("shop{1}");
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn the_spent_set_passes_its_suite_on_two_servers() {
    let server = Server::start().await;
    let prefix = format!("test-{}", SessionId::generate().as_str());
    // Two servers: a connection each, with the same prefix.
    let connect = || async {
        RedisStore::connect(server.url.as_str())
            .await
            .expect("Redis answers")
            .prefix(&prefix)
    };
    let (store, other) = (connect().await, connect().await);

    SpentSetSuite::new(&store.spent_set())
        .other_server(&other.spent_set())
        .run()
        .await;
    let marks = server.keys(&format!("{prefix}:spent:*")).await;
    assert!(!marks.is_empty());
    assert!(
        marks.iter().all(|key| key.len() == prefix.len() + ":spent:".len() + 32),
        "{marks:?}"
    );
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_spent_mark_expires_with_its_time_to_live() {
    let server = Server::start().await;
    let set = server.store().await.spent_set();
    let mark = SpentId::new(SessionId::generate().as_str()).unwrap();

    assert!(
        set.spend(&mark, Duration::ZERO).await.unwrap(),
        "a mark for no time at all is spent for a moment"
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        set.spend(&mark, Duration::from_millis(300)).await.unwrap(),
        "the mark expired"
    );
    set.note(&mark, Bytes::from_static(b"made"), Duration::from_millis(300))
        .await
        .unwrap();
    assert_eq!(set.noted(&mark).await.unwrap().as_deref(), Some(&b"made"[..]));
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(set.noted(&mark).await.unwrap(), None);
    assert!(set.spend(&mark, HOUR).await.unwrap(), "the mark and its note expired");
}
