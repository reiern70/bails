//! The memory store backed on disk, in the request or through a queue (#568).

use std::path::{Path, PathBuf};
use std::time::Duration;

use bails::state::{
    BackedStore, Backing, FileBacking, FileLimits, InstanceId, MemoryStoreLimits, Queued, Record, RenderKey, SessionId,
    Spend, Spending, StateKey, StateStore, StateToken, TabId, render_id,
};
use bails_test::backings::BackingSuite;
use bails_test::stores::StoreSuite;
use bytes::Bytes;

const HOUR: Duration = Duration::from_secs(3600);

/// A folder of its own in the system's temporary one, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(std::env::temp_dir().join(format!("bails-backed-{name}")))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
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

fn render(session: &SessionId, instance: u64, version: u32, id: u64) -> RenderKey {
    RenderKey {
        session: session.clone(),
        instance: InstanceId(instance),
        version,
        render: render_id(bails_now(), id),
    }
}

fn bails_now() -> u64 {
    u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn record(session: &SessionId, instance: u64, version: u32, state: &'static str) -> Record {
    Record {
        key: key(session, instance, version),
        state: Bytes::from_static(state.as_bytes()),
        expires: bails_now() + 3_600_000,
        spending: Spending::default(),
    }
}

async fn state<S: StateStore>(store: &S, session: &SessionId, token: &StateToken) -> Option<Bytes> {
    store.load(session, token).await.unwrap().map(|stored| stored.state)
}

#[tokio::test]
async fn the_disk_passes_the_backing_suite() {
    let folder = Folder::new();
    let backing = FileBacking::open(folder.path()).unwrap();

    BackingSuite::new(&backing).run().await;
}

#[tokio::test]
async fn the_disk_bounded_in_pages_and_versions_passes_the_backing_suite() {
    let folder = Folder::new();
    let backing = FileBacking::with_limits(
        folder.path(),
        FileLimits {
            pages_per_session: 3,
            versions_per_page: 3,
            ..FileLimits::default()
        },
    )
    .unwrap();

    BackingSuite::new(&backing)
        .versions_per_page(3)
        .pages_per_session(3)
        .run()
        .await;
}

#[tokio::test]
async fn the_disk_through_a_queue_passes_the_backing_suite() {
    let folder = Folder::new();
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 4);
    let writer = tokio::spawn(queued.writer().unwrap());

    BackingSuite::new(&queued).run().await;

    queued.close().await;
    writer.await.unwrap();
}

#[tokio::test]
async fn the_store_backed_on_disk_passes_the_store_suite() {
    let folder = Folder::new();
    let store = BackedStore::new(FileBacking::open(folder.path()).unwrap());

    StoreSuite::new(&store).keeps_versions().run().await;
}

#[tokio::test]
async fn the_store_backed_on_disk_passes_the_store_suite_with_little_memory() {
    let folder = Folder::new();
    let store = BackedStore::new(FileBacking::open(folder.path()).unwrap()).limits(MemoryStoreLimits {
        pages: 2,
        pages_per_session: 1,
        versions_per_page: 1,
        pages_per_tab: usize::MAX,
    });

    StoreSuite::new(&store).keeps_versions().run().await;
}

#[tokio::test]
async fn the_store_backed_through_a_queue_passes_the_store_suite() {
    let folder = Folder::new();
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 8);
    let writer = tokio::spawn(queued.writer().unwrap());
    let store = BackedStore::new(queued.clone()).limits(MemoryStoreLimits {
        pages: 4,
        pages_per_session: 2,
        versions_per_page: 2,
        pages_per_tab: usize::MAX,
    });

    StoreSuite::new(&store).keeps_versions().run().await;

    queued.close().await;
    writer.await.unwrap();
    assert_eq!(queued.pending(), 0);
}

#[tokio::test]
async fn after_a_restart_the_pages_are_found_and_their_renders_stay_spent() {
    let folder = Folder::new();
    let session = SessionId::generate();
    let spent = render(&session, 1, 1, 7);
    let kept = render(&session, 1, 1, 8);
    {
        let store = BackedStore::new(FileBacking::open(folder.path()).unwrap());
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
        let token = StateToken::new("1.1");
        assert_eq!(store.keep(&kept, &token, HOUR).await.unwrap(), Some(token));
    }

    let store = BackedStore::new(FileBacking::open(folder.path()).unwrap());

    assert_eq!(
        state(&store, &session, &StateToken::new("1.2")).await.as_deref(),
        Some(&b"two"[..])
    );
    assert_eq!(
        store.spend(&spent, HOUR).await.unwrap(),
        Spend::Spent {
            version: 2,
            token: StateToken::new("1.2")
        }
    );
    assert_eq!(
        store.spend(&kept, HOUR).await.unwrap(),
        Spend::Spent {
            version: 1,
            token: StateToken::new("1.1")
        }
    );
    // The number the kept render took is never given again.
    assert_eq!(
        store.spend(&render(&session, 1, 1, 9), HOUR).await.unwrap(),
        Spend::First { version: 4 }
    );
    assert_eq!(
        state(&store, &SessionId::generate(), &StateToken::new("1.2")).await,
        None
    );
}

#[tokio::test]
async fn a_page_memory_let_go_is_read_again_with_its_spent_renders() {
    let folder = Folder::new();
    let store = BackedStore::new(FileBacking::open(folder.path()).unwrap()).limits(MemoryStoreLimits {
        pages: 1,
        pages_per_session: 1,
        versions_per_page: 1,
        pages_per_tab: usize::MAX,
    });
    let session = SessionId::generate();
    let first = render(&session, 1, 1, 1);
    store
        .save(&key(&session, 1, 1), Bytes::from_static(b"one"), HOUR)
        .await
        .unwrap();
    assert_eq!(store.spend(&first, HOUR).await.unwrap(), Spend::First { version: 2 });
    store
        .save(&key(&session, 1, 2), Bytes::from_static(b"two"), HOUR)
        .await
        .unwrap();

    store
        .save(&key(&session, 2, 1), Bytes::from_static(b"other"), HOUR)
        .await
        .unwrap();
    assert_eq!(store.in_memory(), 1);

    assert_eq!(
        state(&store, &session, &StateToken::new("1.1")).await.as_deref(),
        Some(&b"one"[..])
    );
    assert!(matches!(
        store.spend(&first, HOUR).await.unwrap(),
        Spend::Spent { version: 2, .. }
    ));
}

#[tokio::test]
async fn reads_find_the_writes_still_queued() {
    let folder = Folder::new();
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 8);
    let session = SessionId::generate();

    queued.write(record(&session, 1, 1, "queued")).await.unwrap();

    assert_eq!(queued.pending(), 1);
    let found = queued.read(&key(&session, 1, 1)).await.unwrap();
    assert_eq!(found.version.unwrap().state, Bytes::from_static(b"queued"));
    assert!(
        queued
            .backing()
            .read(&key(&session, 1, 1))
            .await
            .unwrap()
            .version
            .is_none()
    );
}

#[tokio::test]
async fn a_full_queue_writes_its_oldest_in_the_caller() {
    let folder = Folder::new();
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 2);
    let session = SessionId::generate();

    for version in 1..=3 {
        queued.write(record(&session, 1, version, "x")).await.unwrap();
    }

    assert_eq!(queued.pending(), 2);
    let backing = queued.backing();
    assert!(backing.read(&key(&session, 1, 1)).await.unwrap().version.is_some());
    assert!(backing.read(&key(&session, 1, 2)).await.unwrap().version.is_none());
    for version in 1..=3 {
        assert!(queued.read(&key(&session, 1, version)).await.unwrap().version.is_some());
    }
}

#[tokio::test]
async fn removing_a_session_drops_its_queued_writes() {
    let folder = Folder::new();
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 8);
    let (ana, luis) = (SessionId::generate(), SessionId::generate());
    queued.backing().write(record(&ana, 1, 1, "written")).await.unwrap();
    queued.write(record(&ana, 1, 2, "queued")).await.unwrap();
    queued.write(record(&luis, 1, 1, "luis")).await.unwrap();

    queued.remove_session(&ana).await.unwrap();

    assert!(queued.read(&key(&ana, 1, 1)).await.unwrap().version.is_none());
    assert!(queued.read(&key(&ana, 1, 2)).await.unwrap().version.is_none());
    // The removal waits in the queue, after what was queued before it.
    assert_eq!(queued.pending(), 2);

    queued.flush().await;

    assert_eq!(queued.pending(), 0);
    assert!(queued.backing().read(&key(&ana, 1, 1)).await.unwrap().version.is_none());
    assert!(
        queued
            .backing()
            .read(&key(&luis, 1, 1))
            .await
            .unwrap()
            .version
            .is_some()
    );
}

#[tokio::test]
async fn closing_the_queue_writes_what_is_pending_and_ends_the_writer() {
    let folder = Folder::new();
    let session = SessionId::generate();
    {
        let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 8);
        let writer = queued.writer().unwrap();
        assert!(queued.writer().is_none());
        let store = BackedStore::new(queued.clone());
        store
            .save(&key(&session, 1, 1), Bytes::from_static(b"one"), HOUR)
            .await
            .unwrap();

        queued.close().await;
        writer.await;

        // Closed, it writes in the caller.
        store
            .save(&key(&session, 1, 2), Bytes::from_static(b"two"), HOUR)
            .await
            .unwrap();
        assert_eq!(queued.pending(), 0);
    }

    let store = BackedStore::new(FileBacking::open(folder.path()).unwrap());
    assert_eq!(
        state(&store, &session, &StateToken::new("1.1")).await.as_deref(),
        Some(&b"one"[..])
    );
    assert_eq!(
        state(&store, &session, &StateToken::new("1.2")).await.as_deref(),
        Some(&b"two"[..])
    );
}

#[tokio::test]
async fn a_session_past_its_bytes_loses_its_oldest_versions() {
    let folder = Folder::new();
    let backing = FileBacking::with_limits(
        folder.path(),
        FileLimits {
            bytes_per_session: 1000,
            bytes: 1_000_000,
            ..FileLimits::default()
        },
    )
    .unwrap();
    let session = SessionId::generate();
    let big = |version| Record {
        state: Bytes::from(vec![b'x'; 300]),
        ..record(&session, 1, version, "")
    };

    for version in 1..=4 {
        backing.write(big(version)).await.unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }

    assert!(backing.bytes() <= 1000, "{} bytes", backing.bytes());
    assert!(backing.read(&key(&session, 1, 1)).await.unwrap().version.is_none());
    assert!(backing.read(&key(&session, 1, 4)).await.unwrap().version.is_some());
    assert!(backing.read(&key(&session, 1, 4)).await.unwrap().spending.is_some());
}

#[tokio::test]
async fn the_events_of_one_page_never_push_out_the_last_version_of_another() {
    let folder = Folder::new();
    let backing = FileBacking::with_limits(
        folder.path(),
        FileLimits {
            bytes_per_session: 1000,
            bytes: 1_000_000,
            ..FileLimits::default()
        },
    )
    .unwrap();
    let session = SessionId::generate();
    let big = |instance, version| Record {
        state: Bytes::from(vec![b'x'; 300]),
        spending: Spending {
            stamp: u64::from(version),
            ..Spending::default()
        },
        ..record(&session, instance, version, "")
    };

    backing.write(big(1, 1)).await.unwrap();
    for version in 1..=10 {
        backing.write(big(2, version)).await.unwrap();
    }

    assert!(backing.bytes() <= 1000, "{} bytes", backing.bytes());
    assert!(backing.read(&key(&session, 1, 1)).await.unwrap().version.is_some());
    assert!(backing.read(&key(&session, 2, 10)).await.unwrap().version.is_some());
    assert!(backing.read(&key(&session, 2, 1)).await.unwrap().version.is_none());
}

/// A version of 300 bytes of `instance`, written by an event of browser tab `tab`, or of none.
fn big(session: &SessionId, instance: u64, version: u32, tab: Option<&str>) -> Record {
    let mut record = Record {
        state: Bytes::from(vec![b'x'; 300]),
        spending: Spending {
            stamp: u64::from(version),
            ..Spending::default()
        },
        ..record(session, instance, version, "")
    };
    record.key.tab = tab.map(|tab| TabId::parse(tab).unwrap());
    record
}

#[tokio::test]
async fn the_events_of_one_tab_push_out_none_of_another_tabs_versions() {
    let folder = Folder::new();
    let backing = FileBacking::with_limits(
        folder.path(),
        FileLimits {
            bytes_per_session: 4000,
            bytes_per_tab: 1000,
            bytes: 1_000_000,
            ..FileLimits::default()
        },
    )
    .unwrap();
    let session = SessionId::generate();

    backing.write(big(&session, 1, 1, Some("a"))).await.unwrap();
    backing.write(big(&session, 1, 2, Some("a"))).await.unwrap();
    for version in 1..=10 {
        backing.write(big(&session, 2, version, Some("b"))).await.unwrap();
    }

    assert!(backing.bytes() <= 2000, "{} bytes", backing.bytes());
    assert!(
        backing.read(&key(&session, 1, 1)).await.unwrap().version.is_some(),
        "the quiet tab keeps its back"
    );
    assert!(backing.read(&key(&session, 2, 10)).await.unwrap().version.is_some());
    assert!(
        backing.read(&key(&session, 2, 1)).await.unwrap().version.is_none(),
        "the busy tab lost its oldest"
    );
}

#[tokio::test]
async fn a_tab_that_opens_many_pages_pushes_out_its_own_even_after_a_restart() {
    let folder = Folder::new();
    let limits = FileLimits {
        pages_per_tab: 2,
        ..FileLimits::default()
    };
    let session = SessionId::generate();
    {
        let backing = FileBacking::with_limits(folder.path(), limits).unwrap();
        backing.write(big(&session, 1, 1, Some("a"))).await.unwrap();
        for instance in 2..=4 {
            std::thread::sleep(Duration::from_millis(10));
            backing.write(big(&session, instance, 1, Some("b"))).await.unwrap();
        }
        // An event that brings no tab leaves the page in its own.
        backing.write(big(&session, 1, 2, None)).await.unwrap();

        assert!(backing.read(&key(&session, 1, 1)).await.unwrap().version.is_some());
        assert!(backing.read(&key(&session, 2, 1)).await.unwrap().version.is_none());
        assert!(backing.read(&key(&session, 3, 1)).await.unwrap().version.is_some());
    }

    let backing = FileBacking::with_limits(folder.path(), limits).unwrap();
    std::thread::sleep(Duration::from_millis(10));
    backing.write(big(&session, 5, 1, Some("b"))).await.unwrap();

    assert!(
        backing.read(&key(&session, 1, 2)).await.unwrap().version.is_some(),
        "tab a's page stays"
    );
    assert!(
        backing.read(&key(&session, 3, 1)).await.unwrap().version.is_none(),
        "tab b's oldest went"
    );
    assert!(backing.read(&key(&session, 4, 1)).await.unwrap().version.is_some());
    assert!(backing.read(&key(&session, 5, 1)).await.unwrap().version.is_some());
}

/// The only entry of `folder`.
fn only(folder: &Path) -> PathBuf {
    let mut entries = std::fs::read_dir(folder).unwrap();
    let entry = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none(), "more than one entry in {}", folder.display());
    entry
}

/// The bytes of a version's file as Bails wrote them before #1679: of format 2, with `stamp`, or of format 1.
fn old_version(expires: u64, stamp: Option<u64>, state: &str) -> Vec<u8> {
    let mut bytes = vec![if stamp.is_some() { 2 } else { 1 }];
    bytes.extend_from_slice(&expires.to_le_bytes());
    bytes.extend(stamp.into_iter().flat_map(u64::to_le_bytes));
    bytes.extend_from_slice(state.as_bytes());
    bytes
}

#[tokio::test]
async fn the_pages_in_a_file_for_each_version_are_still_read() {
    let folder = Folder::new();
    let session = SessionId::generate();
    {
        let backing = FileBacking::open(folder.path()).unwrap();
        backing.write(record(&session, 9, 1, "new")).await.unwrap();
    }
    let later = bails_now() + 3_600_000;
    let page = |instance: u64| {
        let page = only_folder(folder.path()).join(format!("{instance:016x}"));
        std::fs::create_dir(&page).unwrap();
        page
    };
    let stamped = page(1);
    std::fs::write(stamped.join("v1"), old_version(later, Some(1), "one")).unwrap();
    std::fs::write(stamped.join("v2"), old_version(bails_now() - 1, Some(2), "expired")).unwrap();
    std::fs::write(stamped.join("v3"), old_version(later, Some(3), "three")).unwrap();
    std::fs::write(stamped.join("tcrash"), b"half").unwrap();
    std::fs::write(stamped.join("browser-tab"), b"a").unwrap();
    let spending = Spending {
        stamp: 4,
        next: 7,
        ..Spending::default()
    };
    std::fs::write(stamped.join("spent"), spending.to_bytes()).unwrap();
    let first = page(2);
    std::fs::write(first.join("v1"), old_version(later, None, "first")).unwrap();

    for opened in ["at once", "again"] {
        let backing = FileBacking::open(folder.path()).unwrap();
        for (instance, version, state) in [
            (1, 1, Some("one")),
            (1, 2, None),
            (1, 3, Some("three")),
            (2, 1, Some("first")),
            (9, 1, Some("new")),
        ] {
            let found = backing.read(&key(&session, instance, version)).await.unwrap();
            assert_eq!(
                found.version.map(|version| version.state),
                state.map(|state| Bytes::from_static(state.as_bytes())),
                "version {version} of page {instance}, opened {opened}"
            );
            if instance == 1 {
                assert_eq!(found.spending.as_ref(), Some(&spending));
            }
        }
        let tabs: Vec<_> = backing.pages(&session).await.unwrap();
        assert!(
            tabs.iter()
                .filter(|record| record.key.instance == InstanceId(1))
                .all(|record| record.key.tab == TabId::parse("a"))
        );
        let entries = std::fs::read_dir(only_folder(folder.path())).unwrap();
        assert!(entries.flatten().all(|entry| entry.path().is_file()));
    }
}

/// The only session's folder in `folder`.
fn only_folder(folder: &Path) -> PathBuf {
    let session = only(folder);
    assert!(session.is_dir());
    session
}

#[tokio::test]
async fn a_page_is_one_file_that_stays_small_however_often_it_is_written() {
    let folder = Folder::new();
    let backing = FileBacking::open(folder.path()).unwrap();
    let session = SessionId::generate();
    let written = |version: u32| Record {
        state: Bytes::from(vec![b'x'; 1000]),
        spending: Spending {
            stamp: u64::from(version),
            next: version,
            ..Spending::default()
        },
        ..record(&session, 1, version, "")
    };

    backing.write(written(1)).await.unwrap();
    for version in 2..=500 {
        backing.write(written(version)).await.unwrap();
        if version > 2 {
            backing.forget(&key(&session, 1, version - 1)).await.unwrap();
        }
        let file = std::fs::metadata(only(&only(folder.path()))).unwrap().len();
        assert!(file < 20 * 1024, "{file} bytes after version {version}");
    }
    let kept = backing.bytes();
    assert!(kept < 2300, "{kept} bytes");
    drop(backing);

    let backing = FileBacking::open(folder.path()).unwrap();
    for version in [1, 500] {
        assert!(
            backing
                .read(&key(&session, 1, version))
                .await
                .unwrap()
                .version
                .is_some()
        );
    }
    assert!(backing.read(&key(&session, 1, 498)).await.unwrap().version.is_none());
    assert_eq!(
        backing
            .read(&key(&session, 1, 1))
            .await
            .unwrap()
            .spending
            .map(|spending| spending.next),
        Some(500)
    );
}

#[tokio::test]
async fn a_record_a_crash_left_half_written_is_dropped_and_the_page_goes_on() {
    let folder = Folder::new();
    let session = SessionId::generate();
    {
        let backing = FileBacking::open(folder.path()).unwrap();
        backing.write(record(&session, 1, 1, "one")).await.unwrap();
        backing.write(record(&session, 1, 2, "two")).await.unwrap();
        backing.write(record(&session, 2, 1, "gone")).await.unwrap();
    }
    let page = |instance: u64| only_folder(folder.path()).join(format!("{instance:016x}.page"));
    let whole = std::fs::read(page(1)).unwrap();
    std::fs::write(page(1), &whole[..whole.len() - 1]).unwrap();
    std::fs::write(page(2), b"BPF1half").unwrap();
    std::fs::write(only_folder(folder.path()).join("tcrash"), b"half").unwrap();

    let state = async |backing: &FileBacking, instance, version| {
        let found = backing.read(&key(&session, instance, version)).await.unwrap();
        found.version.map(|version| version.state)
    };
    {
        let backing = FileBacking::open(folder.path()).unwrap();
        assert_eq!(state(&backing, 1, 1).await, Some(Bytes::from_static(b"one")));
        assert_eq!(state(&backing, 1, 2).await, None);
        assert_eq!(state(&backing, 2, 1).await, None);
        assert_eq!(only(&only_folder(folder.path())), page(1));
        backing.write(record(&session, 1, 3, "three")).await.unwrap();
    }
    let backing = FileBacking::open(folder.path()).unwrap();
    assert_eq!(state(&backing, 1, 1).await, Some(Bytes::from_static(b"one")));
    assert_eq!(state(&backing, 1, 3).await, Some(Bytes::from_static(b"three")));
}

#[tokio::test]
async fn a_backing_whose_files_went_writes_them_again_but_never_its_own_folder() {
    let folder = Folder::new();
    let backing = FileBacking::open(folder.path()).unwrap();
    let session = SessionId::generate();
    backing.write(record(&session, 1, 1, "one")).await.unwrap();

    std::fs::remove_dir_all(only_folder(folder.path())).unwrap();
    assert!(backing.read(&key(&session, 1, 1)).await.unwrap().version.is_none());
    backing.write(record(&session, 1, 2, "two")).await.unwrap();
    assert!(backing.read(&key(&session, 1, 2)).await.unwrap().version.is_some());
    assert!(backing.read(&key(&session, 1, 1)).await.unwrap().version.is_none());

    std::fs::remove_dir_all(folder.path()).unwrap();
    assert!(backing.write(record(&session, 1, 3, "three")).await.is_err());
    assert!(!folder.path().exists());
}

#[tokio::test]
async fn a_version_forgotten_while_queued_is_never_written_when_a_later_one_is() {
    let folder = Folder::new();
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 8);
    let session = SessionId::generate();
    let tabbed = |version| {
        let mut record = big(&session, 1, version, Some("a"));
        record.spending.next = version;
        record
    };

    queued.write(tabbed(1)).await.unwrap();
    queued.write(tabbed(2)).await.unwrap();
    queued.forget(&key(&session, 1, 1)).await.unwrap();
    assert_eq!(queued.pending(), 2, "the first write stayed");
    queued.forget(&key(&session, 1, 2)).await.unwrap();
    assert_eq!(queued.pending(), 3, "the write that holds the page's spending went");
    assert!(queued.read(&key(&session, 1, 1)).await.unwrap().version.is_none());

    // A write that brings no tab cannot stand for one that does.
    queued.write(big(&session, 1, 3, None)).await.unwrap();
    queued.forget(&key(&session, 1, 2)).await.unwrap();
    assert_eq!(queued.pending(), 5);

    queued.flush().await;
    let found = queued.backing().read(&key(&session, 1, 3)).await.unwrap();
    assert!(found.version.is_some());
    let pages = queued.backing().pages(&session).await.unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].key.tab, TabId::parse("a"));
}

#[tokio::test]
async fn past_all_their_bytes_the_sessions_written_longest_ago_go() {
    let folder = Folder::new();
    let backing = FileBacking::with_limits(
        folder.path(),
        FileLimits {
            bytes_per_session: 1000,
            bytes: 1000,
            ..FileLimits::default()
        },
    )
    .unwrap();
    let sessions: Vec<SessionId> = (0..3).map(|_| SessionId::generate()).collect();

    for session in &sessions {
        backing
            .write(Record {
                state: Bytes::from(vec![b'x'; 400]),
                ..record(session, 1, 1, "")
            })
            .await
            .unwrap();
    }

    assert!(backing.bytes() <= 1000, "{} bytes", backing.bytes());
    assert!(backing.read(&key(&sessions[0], 1, 1)).await.unwrap().version.is_none());
    assert!(backing.read(&key(&sessions[2], 1, 1)).await.unwrap().version.is_some());
}

#[tokio::test]
async fn cleaning_up_removes_what_expired_and_no_file_is_named_after_a_session() {
    let folder = Folder::new();
    let backing = FileBacking::open(folder.path()).unwrap();
    let session = SessionId::new("ana/../../etc");
    backing
        .write(Record {
            expires: bails_now() - 1,
            ..record(&session, 1, 1, "old")
        })
        .await
        .unwrap();
    backing.write(record(&session, 2, 1, "new")).await.unwrap();
    let before = backing.bytes();

    assert!(backing.read(&key(&session, 1, 1)).await.unwrap().version.is_none());
    backing.clean_up().await.unwrap();

    assert!(backing.bytes() < before);
    assert!(backing.read(&key(&session, 1, 1)).await.unwrap().spending.is_none());
    assert!(backing.read(&key(&session, 2, 1)).await.unwrap().version.is_some());
    let names: Vec<String> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 1);
    assert!(names[0].chars().all(|c| c.is_ascii_hexdigit()), "{names:?}");

    backing.remove_session(&session).await.unwrap();
    assert_eq!(backing.bytes(), 0);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn a_token_that_names_nothing_lets_no_page_go() {
    let folder = Folder::new();
    let store = BackedStore::new(FileBacking::open(folder.path()).unwrap()).limits(MemoryStoreLimits {
        pages: 4,
        pages_per_session: 4,
        versions_per_page: 1,
        pages_per_tab: usize::MAX,
    });
    let session = SessionId::generate();
    store
        .save(&key(&session, 1, 1), Bytes::from_static(b"one"), HOUR)
        .await
        .unwrap();

    for instance in 2..10 {
        assert_eq!(
            state(&store, &session, &StateToken::new(format!("{instance}.1"))).await,
            None
        );
    }

    assert_eq!(store.in_memory(), 1);
    assert_eq!(
        state(&store, &session, &StateToken::new("1.1")).await.as_deref(),
        Some(&b"one"[..])
    );
}

#[tokio::test]
async fn a_page_memory_let_go_while_its_write_is_queued_is_found_in_the_queue() {
    let folder = Folder::new();
    // No writer runs: every write stays in the queue.
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 64);
    let store = BackedStore::new(queued.clone()).limits(MemoryStoreLimits {
        pages: 1,
        pages_per_session: 1,
        versions_per_page: 1,
        pages_per_tab: usize::MAX,
    });
    let session = SessionId::generate();
    let first = render(&session, 1, 1, 1);
    store
        .save(&key(&session, 1, 1), Bytes::from_static(b"one"), HOUR)
        .await
        .unwrap();
    assert_eq!(store.spend(&first, HOUR).await.unwrap(), Spend::First { version: 2 });
    store
        .save(&key(&session, 1, 2), Bytes::from_static(b"two"), HOUR)
        .await
        .unwrap();
    store
        .save(&key(&session, 2, 1), Bytes::from_static(b"other"), HOUR)
        .await
        .unwrap();

    assert!(queued.pending() >= 3);
    assert!(
        queued
            .backing()
            .read(&key(&session, 1, 1))
            .await
            .unwrap()
            .version
            .is_none()
    );
    assert_eq!(
        state(&store, &session, &StateToken::new("1.1")).await.as_deref(),
        Some(&b"one"[..])
    );
    assert_eq!(
        store.spend(&first, HOUR).await.unwrap(),
        Spend::Spent {
            version: 2,
            token: StateToken::new("1.2")
        }
    );
    assert_eq!(
        state(&store, &session, &StateToken::new("1.2")).await.as_deref(),
        Some(&b"two"[..])
    );
}

#[tokio::test]
async fn a_version_forgotten_gives_back_its_place_among_its_pages_versions_and_its_bytes() {
    let folder = Folder::new();
    let backing = FileBacking::with_limits(
        folder.path(),
        FileLimits {
            versions_per_page: 3,
            ..FileLimits::default()
        },
    )
    .unwrap();
    let session = SessionId::generate();
    for version in 1..=3 {
        backing.write(record(&session, 1, version, "kept")).await.unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }

    let before = backing.bytes();
    backing.forget(&key(&session, 1, 3)).await.unwrap();
    assert!(backing.bytes() < before, "{} bytes, {before} before", backing.bytes());
    backing.write(record(&session, 1, 4, "kept")).await.unwrap();

    for (version, kept) in [(1, true), (2, true), (3, false), (4, true)] {
        let found = backing.read(&key(&session, 1, version)).await.unwrap();
        assert_eq!(found.version.is_some(), kept, "version {version}");
        assert!(found.spending.is_some(), "version {version}");
    }
}

#[tokio::test]
async fn a_version_forgotten_while_queued_is_not_found_unless_written_again() {
    let folder = Folder::new();
    let queued = Queued::new(FileBacking::open(folder.path()).unwrap(), 8);
    let session = SessionId::generate();
    queued.backing().write(record(&session, 1, 1, "written")).await.unwrap();

    queued.write(record(&session, 1, 2, "queued")).await.unwrap();
    queued.forget(&key(&session, 1, 1)).await.unwrap();
    queued.forget(&key(&session, 1, 2)).await.unwrap();
    queued.write(record(&session, 1, 3, "queued")).await.unwrap();
    queued.forget(&key(&session, 1, 3)).await.unwrap();
    queued.write(record(&session, 1, 3, "again")).await.unwrap();

    let read = async |backing: &dyn Backing, version| {
        backing
            .read(&key(&session, 1, version))
            .await
            .unwrap()
            .version
            .map(|version| version.state)
    };
    let again = Some(Bytes::from_static(b"again"));
    assert_eq!(
        read(&queued, 1).await,
        None,
        "a version forgotten in the queue was found"
    );
    assert_eq!(
        read(&queued, 2).await,
        None,
        "a version written then forgotten in the queue was found"
    );
    assert_eq!(
        read(&queued, 3).await,
        again,
        "a version forgotten then written again in the queue was not found"
    );

    queued.flush().await;
    assert_eq!(queued.pending(), 0);
    let backing = queued.backing();
    assert_eq!((read(backing, 1).await, read(backing, 2).await), (None, None));
    assert_eq!(read(backing, 3).await, again);
}
