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

#[tokio::test]
async fn a_version_written_before_the_stamps_is_still_read() {
    let folder = Folder::new();
    let session = SessionId::generate();
    {
        let backing = FileBacking::open(folder.path()).unwrap();
        backing.write(record(&session, 1, 1, "old")).await.unwrap();
    }
    let only = |folder: &Path| std::fs::read_dir(folder).unwrap().next().unwrap().unwrap().path();
    let page = only(&only(folder.path()));
    let mut first = vec![1];
    first.extend_from_slice(&(bails_now() + 3_600_000).to_le_bytes());
    first.extend_from_slice(b"old");
    std::fs::write(page.join("v1"), first).unwrap();

    let backing = FileBacking::open(folder.path()).unwrap();

    assert_eq!(
        backing
            .read(&key(&session, 1, 1))
            .await
            .unwrap()
            .version
            .map(|version| version.state),
        Some(Bytes::from_static(b"old"))
    );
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
