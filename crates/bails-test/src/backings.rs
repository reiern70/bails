//! A test suite that every [`Backing`] passes (#568): on disk, in a database, in Redis or the application's own.
//!
//! [`BackingSuite::run`] runs every check, each a method of its own too, on a Tokio runtime: the expiry check waits
//! about two seconds. Each check works in sessions of its own, random ones; one that fails panics, naming the check
//! and what it found.
//!
//! ```
//! # async fn example(backing: bails::state::FileBacking) {
//! use bails_test::backings::BackingSuite;
//!
//! BackingSuite::new(&backing).run().await;
//! # }
//! ```

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bails::state::{
    BackedStore, Backing, Found, InstanceId, MemoryStoreLimits, Queued, Record, RenderKey, SessionId, Spend, Spending,
    SpentRender, StateKey, StateStore, StateToken, render_id,
};
use bytes::Bytes;

use crate::stores::StoreSuite;

const HOUR: Duration = Duration::from_secs(3600);

/// The checks every [`Backing`] passes; see [the module](self).
#[derive(Debug)]
pub struct BackingSuite<'b, B: ?Sized> {
    backing: &'b B,
    versions_per_page: Option<usize>,
    pages_per_session: Option<usize>,
}

impl<'b, B: Backing + ?Sized> BackingSuite<'b, B> {
    /// The suite for `backing`, with no bound on the number of versions and pages it keeps.
    pub fn new(backing: &'b B) -> Self {
        Self {
            backing,
            versions_per_page: None,
            pages_per_session: None,
        }
    }

    /// The backing keeps the last `versions` versions written of a page, at least 2.
    pub fn versions_per_page(mut self, versions: usize) -> Self {
        assert!(
            versions >= 2,
            "the suite needs a backing that keeps at least 2 versions"
        );
        self.versions_per_page = Some(versions);
        self
    }

    /// The backing keeps the last `pages` pages written of a session, at least 2.
    pub fn pages_per_session(mut self, pages: usize) -> Self {
        assert!(pages >= 2, "the suite needs a backing that keeps at least 2 pages");
        self.pages_per_session = Some(pages);
        self
    }

    /// Runs every check.
    pub async fn run(&self) {
        self.round_trips().await;
        self.spendings().await;
        self.forgetting().await;
        self.removal().await;
        self.limits().await;
        self.places().await;
        self.listing().await;
        self.expiry().await;
    }

    /// A version written is read back whole, a large one too, with its page's spending; written again, it is
    /// replaced. A version never written is not found, its page's spending is; nothing is found in another session.
    pub async fn round_trips(&self) {
        const CHECK: &str = "round trips";
        let session = SessionId::generate();
        let written = record(&session, 1, 1, Bytes::from_static(b"one"), 1);
        self.write(CHECK, written.clone()).await;
        let found = self.read(CHECK, &written.key).await;
        assert_eq!(
            found.version.as_ref().map(|version| (&version.state, version.expires)),
            Some((&written.state, written.expires)),
            "{CHECK}: a version written was not read back"
        );
        assert_eq!(
            found.spending.as_ref(),
            Some(&written.spending),
            "{CHECK}: a page's spending was not read back"
        );

        self.write(CHECK, record(&session, 1, 1, Bytes::from_static(b"again"), 2))
            .await;
        assert_eq!(
            self.state(CHECK, &session, 1, 1).await.as_deref(),
            Some(&b"again"[..]),
            "{CHECK}: a version written again was not replaced"
        );

        let large = Bytes::from((0..1024 * 1024u32).map(|n| n.to_le_bytes()[0]).collect::<Vec<_>>());
        self.write(CHECK, record(&session, 2, 1, large.clone(), 1)).await;
        assert_eq!(
            self.state(CHECK, &session, 2, 1).await,
            Some(large),
            "{CHECK}: a version of 1 MiB did not come back whole"
        );

        let never = self.read(CHECK, &key(&session, 1, 9)).await;
        assert_eq!(never.version, None, "{CHECK}: a version never written was found");
        assert_eq!(
            never.spending.map(|spending| spending.stamp),
            Some(2),
            "{CHECK}: the spending of a page was not found with a version it never wrote"
        );
        assert_eq!(
            self.read(CHECK, &key(&SessionId::generate(), 1, 1)).await,
            Found::default(),
            "{CHECK}: another session's page was found"
        );
    }

    /// A page keeps the spending of the highest stamp written: a lower one written later leaves it as it was, while
    /// its version is written all the same.
    pub async fn spendings(&self) {
        const CHECK: &str = "spendings";
        let session = SessionId::generate();
        self.write(CHECK, record(&session, 1, 2, Bytes::from_static(b"two"), 2))
            .await;
        self.write(CHECK, record(&session, 1, 1, Bytes::from_static(b"one"), 1))
            .await;
        let found = self.read(CHECK, &key(&session, 1, 1)).await;
        assert_eq!(
            found.version.map(|version| version.state).as_deref(),
            Some(&b"one"[..]),
            "{CHECK}: a version written with an older spending was not kept"
        );
        assert_eq!(
            found.spending,
            Some(spending(2)),
            "{CHECK}: an older spending replaced a newer one"
        );
        self.write(CHECK, record(&session, 1, 3, Bytes::from_static(b"three"), 3))
            .await;
        assert_eq!(
            self.read(CHECK, &key(&session, 1, 1)).await.spending,
            Some(spending(3)),
            "{CHECK}: a newer spending did not replace an older one"
        );
    }

    /// A version forgotten is no longer found, its page's spending still is, and the page's other versions and
    /// another session's are; written again, it is found again. Forgetting one never written does nothing.
    pub async fn forgetting(&self) {
        const CHECK: &str = "forgetting";
        let (session, other) = (SessionId::generate(), SessionId::generate());
        for written in [&session, &other] {
            for version in 1..=2 {
                self.write(
                    CHECK,
                    record(written, 1, version, Bytes::from_static(b"x"), u64::from(version)),
                )
                .await;
            }
        }
        self.forget(CHECK, &key(&session, 1, 1)).await;
        let found = self.read(CHECK, &key(&session, 1, 1)).await;
        assert_eq!(found.version, None, "{CHECK}: a version forgotten was found");
        assert_eq!(
            found.spending,
            Some(spending(2)),
            "{CHECK}: forgetting a version lost its page's spending"
        );
        assert!(
            self.state(CHECK, &session, 1, 2).await.is_some(),
            "{CHECK}: forgetting a version forgot another of its page"
        );
        assert!(
            self.state(CHECK, &other, 1, 1).await.is_some(),
            "{CHECK}: forgetting a version forgot another session's"
        );
        self.forget(CHECK, &key(&session, 1, 9)).await;
        self.forget(CHECK, &key(&session, 7, 1)).await;
        self.forget(CHECK, &key(&SessionId::generate(), 1, 1)).await;
        self.write(CHECK, record(&session, 1, 1, Bytes::from_static(b"again"), 3))
            .await;
        assert_eq!(
            self.state(CHECK, &session, 1, 1).await.as_deref(),
            Some(&b"again"[..]),
            "{CHECK}: a version forgotten then written again was not found"
        );
    }

    /// Removing a session removes its pages, versions and spendings, and no other session's; removing one never
    /// written does nothing.
    pub async fn removal(&self) {
        const CHECK: &str = "removal";
        let (gone, kept) = (SessionId::generate(), SessionId::generate());
        for session in [&gone, &kept] {
            for instance in 1..=2 {
                self.write(CHECK, record(session, instance, 1, Bytes::from_static(b"x"), 1))
                    .await;
            }
        }
        self.backing
            .remove_session(&gone)
            .await
            .unwrap_or_else(|error| panic!("{CHECK}: removing a session failed: {error}"));
        self.backing
            .remove_session(&SessionId::generate())
            .await
            .unwrap_or_else(|error| panic!("{CHECK}: removing a session never written failed: {error}"));
        for instance in 1..=2 {
            assert_eq!(
                self.read(CHECK, &key(&gone, instance, 1)).await,
                Found::default(),
                "{CHECK}: a page of a session removed was found"
            );
            assert!(
                self.state(CHECK, &kept, instance, 1).await.is_some(),
                "{CHECK}: removing a session removed another's page"
            );
        }
    }

    /// A version forgotten gives back its place among those its page keeps.
    pub async fn places(&self) {
        const CHECK: &str = "places";
        let session = SessionId::generate();
        let versions = u32::try_from(self.versions_per_page.unwrap_or(4)).expect("a few versions");
        for number in 1..=versions {
            self.write(
                CHECK,
                record(&session, 1, number, Bytes::from_static(b"v"), u64::from(number)),
            )
            .await;
        }
        self.forget(CHECK, &key(&session, 1, versions)).await;
        let next = versions + 1;
        self.write(
            CHECK,
            record(&session, 1, next, Bytes::from_static(b"v"), u64::from(next)),
        )
        .await;
        for number in (1..versions).chain([next]) {
            assert!(
                self.state(CHECK, &session, 1, number).await.is_some(),
                "{CHECK}: a version forgotten did not give back its place: version {number} was let go"
            );
        }
    }

    /// Past its bounds the backing lets go of the versions and the pages written longest ago, a version written again
    /// being written last; within them it keeps every one.
    pub async fn limits(&self) {
        const CHECK: &str = "limits";
        let session = SessionId::generate();
        let versions = self.versions_per_page.unwrap_or(4);
        let numbers = u32::try_from(versions).expect("a few versions") + 2;
        for number in 1..=numbers {
            self.write(
                CHECK,
                record(&session, 1, number, Bytes::from_static(b"v"), u64::from(number)),
            )
            .await;
        }
        // The first version is written again: the second is now the one written longest ago.
        self.write(
            CHECK,
            record(&session, 1, 1, Bytes::from_static(b"v"), u64::from(numbers) + 1),
        )
        .await;
        let mut kept = Vec::new();
        for number in 1..=numbers {
            if self.state(CHECK, &session, 1, number).await.is_some() {
                kept.push(number);
            }
        }
        let expected: Vec<u32> = match self.versions_per_page {
            Some(_) => std::iter::once(1)
                .chain(numbers - u32::try_from(versions).unwrap() + 2..=numbers)
                .collect(),
            None => (1..=numbers).collect(),
        };
        assert_eq!(
            kept, expected,
            "{CHECK}: the versions of a page kept were not the last written"
        );

        let pages = self.pages_per_session.unwrap_or(4);
        let instances = u64::try_from(pages).expect("a few pages") + 2;
        for instance in 10..10 + instances {
            self.write(CHECK, record(&session, instance, 1, Bytes::from_static(b"p"), 1))
                .await;
        }
        let mut kept = Vec::new();
        for instance in 10..10 + instances {
            if self.state(CHECK, &session, instance, 1).await.is_some() {
                kept.push(instance);
            }
        }
        let expected: Vec<u64> = match self.pages_per_session {
            Some(_) => (10 + instances - u64::try_from(pages).unwrap()..10 + instances).collect(),
            None => (10..10 + instances).collect(),
        };
        assert_eq!(
            kept, expected,
            "{CHECK}: the pages of a session kept were not the last written"
        );
    }

    /// A version written as expired is not found; one written for a second is found at once and not two seconds
    /// later, nor after [`clean_up`](Backing::clean_up), which keeps one written for an hour.
    pub async fn expiry(&self) {
        const CHECK: &str = "expiry";
        let session = SessionId::generate();
        let mut expired = record(&session, 1, 1, Bytes::from_static(b"old"), 1);
        expired.expires = now_millis() - 1;
        self.write(CHECK, expired).await;
        assert_eq!(
            self.read(CHECK, &key(&session, 1, 1)).await.version,
            None,
            "{CHECK}: a version written as expired was found"
        );

        let mut short = record(&session, 2, 1, Bytes::from_static(b"short"), 1);
        short.expires = now_millis() + 1000;
        let written = Instant::now();
        self.write(CHECK, short).await;
        self.write(CHECK, record(&session, 3, 1, Bytes::from_static(b"long"), 1))
            .await;
        assert_eq!(
            self.state(CHECK, &session, 2, 1).await.as_deref(),
            Some(&b"short"[..]),
            "{CHECK}: a version written for a second was gone at once"
        );
        tokio::time::sleep_until((written + Duration::from_secs(2)).into()).await;
        assert_eq!(
            self.state(CHECK, &session, 2, 1).await,
            None,
            "{CHECK}: a version written for a second was there two seconds later"
        );
        self.backing
            .clean_up()
            .await
            .unwrap_or_else(|error| panic!("{CHECK}: cleaning up failed: {error}"));
        assert_eq!(
            self.state(CHECK, &session, 2, 1).await,
            None,
            "{CHECK}: a version expired was there after cleaning up"
        );
        assert_eq!(
            self.state(CHECK, &session, 3, 1).await.as_deref(),
            Some(&b"long"[..]),
            "{CHECK}: cleaning up removed a version written for an hour"
        );
    }

    /// A backing that [lists the pages](Backing::lists_pages) of a session (#578) gives every version of the session
    /// that did not expire, each with its page's spending under the stamp of its own write, a page's in the order they
    /// were written; none of another session, nor of a session it keeps nothing of.
    pub async fn listing(&self) {
        const CHECK: &str = "listing";
        if !self.backing.lists_pages() {
            return;
        }
        let session = SessionId::generate();
        let first = record(&session, 1, 1, Bytes::from_static(b"one"), 1);
        let second = record(&session, 1, 2, Bytes::from_static(b"two"), 2);
        let other = record(&session, 2, 7, Bytes::from_static(b"other"), 1);
        let mut expired = record(&session, 3, 1, Bytes::from_static(b"old"), 1);
        expired.expires = now_millis() - 1;
        for written in [&first, &second, &other, &expired] {
            self.write(CHECK, written.clone()).await;
        }
        self.write(
            CHECK,
            record(&SessionId::generate(), 1, 1, Bytes::from_static(b"else"), 1),
        )
        .await;

        let mut pages = self.pages(CHECK, &session).await;
        // The pages in any order, the versions of each in theirs.
        pages.sort_by_key(|listed| listed.key.instance);
        let listed: Vec<_> = pages
            .iter()
            .map(|listed| {
                (
                    listed.key.instance.0,
                    listed.key.version,
                    listed.state.clone(),
                    listed.expires,
                    listed.spending.clone(),
                )
            })
            .collect();
        let with_stamp = |stamp: u64| Spending { stamp, ..spending(2) };
        assert_eq!(
            listed,
            [
                (1, 1, first.state.clone(), first.expires, with_stamp(1)),
                (1, 2, second.state.clone(), second.expires, with_stamp(2)),
                (2, 7, other.state.clone(), other.expires, spending(1)),
            ],
            "{CHECK}: the versions of a session were not listed as they were written"
        );
        assert!(
            pages.iter().all(|listed| listed.key.session == session),
            "{CHECK}: a version was listed under another session"
        );
        assert!(
            self.pages(CHECK, &SessionId::generate()).await.is_empty(),
            "{CHECK}: a session kept nothing of had pages"
        );
    }

    async fn pages(&self, check: &str, session: &SessionId) -> Vec<Record> {
        self.backing
            .pages(session)
            .await
            .unwrap_or_else(|error| panic!("{check}: listing a session's pages failed: {error}"))
    }

    async fn write(&self, check: &str, record: Record) {
        self.backing
            .write(record)
            .await
            .unwrap_or_else(|error| panic!("{check}: writing a version failed: {error}"));
    }

    async fn forget(&self, check: &str, key: &StateKey) {
        self.backing
            .forget(key)
            .await
            .unwrap_or_else(|error| panic!("{check}: forgetting a version failed: {error}"));
    }

    async fn read(&self, check: &str, key: &StateKey) -> Found {
        self.backing
            .read(key)
            .await
            .unwrap_or_else(|error| panic!("{check}: reading a version failed: {error}"))
    }

    async fn state(&self, check: &str, session: &SessionId, instance: u64, version: u32) -> Option<Bytes> {
        self.read(check, &key(session, instance, version))
            .await
            .version
            .map(|version| version.state)
    }
}

/// The [store suite](StoreSuite) on the memory store in front of `backing`: with the default limits, with little
/// memory, and through a [`Queued`] whose writer runs on Tokio.
pub async fn backed_store_suite<B: Backing + Clone + 'static>(backing: B) {
    StoreSuite::new(&BackedStore::new(backing.clone()))
        .keeps_versions()
        .run()
        .await;
    StoreSuite::new(&BackedStore::new(backing.clone()).limits(MemoryStoreLimits {
        pages: 2,
        pages_per_session: 1,
        versions_per_page: 1,
        pages_per_tab: usize::MAX,
    }))
    .keeps_versions()
    .run()
    .await;

    let queued = Queued::new(backing, 8);
    let writer = tokio::spawn(queued.writer().expect("a new queue gives its writer"));
    StoreSuite::new(&BackedStore::new(queued.clone()).limits(MemoryStoreLimits {
        pages: 4,
        pages_per_session: 2,
        versions_per_page: 2,
        pages_per_tab: usize::MAX,
    }))
    .keeps_versions()
    .run()
    .await;
    queued.close().await;
    writer.await.expect("the queue's writer ends");
    assert_eq!(queued.pending(), 0, "the queue closed with writes pending");
}

/// A store in front of `before` saves, spends and keeps; one in front of `after`, as after a restart or on another
/// server, finds its pages, their renders spent, and never gives the number of a kept render again.
pub async fn restart<B: Backing>(before: B, after: B) {
    const CHECK: &str = "restart";
    let session = SessionId::generate();
    let spent = render(&session, 7);
    let kept = render(&session, 8);
    let one = StateToken::new("1.1");
    {
        let store = BackedStore::new(before);
        store
            .save(&key(&session, 1, 1), Bytes::from_static(b"one"), HOUR)
            .await
            .unwrap();
        assert_eq!(store.spend(&spent, HOUR).await.unwrap(), Spend::First { version: 2 });
        store
            .save(&key(&session, 1, 2), Bytes::from_static(b"two"), HOUR)
            .await
            .unwrap();
        assert_eq!(store.spend(&kept, HOUR).await.unwrap(), Spend::First { version: 3 });
        assert_eq!(store.keep(&kept, &one, HOUR).await.unwrap(), Some(one.clone()));
    }

    let store = BackedStore::new(after);
    let two = store.load(&session, &StateToken::new("1.2")).await.unwrap();
    assert_eq!(
        two.map(|stored| stored.state).as_deref(),
        Some(&b"two"[..]),
        "{CHECK}: a version saved before was not found"
    );
    assert_eq!(
        store.spend(&spent, HOUR).await.unwrap(),
        Spend::Spent {
            version: 2,
            token: StateToken::new("1.2")
        },
        "{CHECK}: a render spent before was not"
    );
    assert_eq!(
        store.spend(&kept, HOUR).await.unwrap(),
        Spend::Spent { version: 1, token: one },
        "{CHECK}: a render whose event kept its version was not spent"
    );
    assert_eq!(
        store.spend(&render(&session, 9), HOUR).await.unwrap(),
        Spend::First { version: 4 },
        "{CHECK}: the number a kept render took was given again"
    );
    assert!(
        store
            .load(&SessionId::generate(), &StateToken::new("1.2"))
            .await
            .unwrap()
            .is_none(),
        "{CHECK}: another session's page was found"
    );
}

/// The render `id` of the first version of the page 1 of `session`, made now.
fn render(session: &SessionId, id: u64) -> RenderKey {
    RenderKey {
        session: session.clone(),
        instance: InstanceId(1),
        version: 1,
        render: render_id(now_millis(), id),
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

/// A record for an hour, each written later than the last, so the pages written longest ago expire first.
fn record(session: &SessionId, instance: u64, version: u32, state: Bytes, stamp: u64) -> Record {
    static LATER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let later = LATER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Record {
        key: key(session, instance, version),
        state,
        expires: now_millis() + 3_600_000 + later,
        spending: spending(stamp),
    }
}

/// A spending of `stamp`, with a render spent, so it is not the default.
fn spending(stamp: u64) -> Spending {
    Spending {
        stamp,
        next: u32::try_from(stamp).unwrap_or(u32::MAX),
        renders: vec![SpentRender {
            render: stamp << 20,
            of: 1,
            version: 2,
            expires: 4_102_444_800_000,
        }],
        forgotten: None,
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
