//! The backing that keeps the pages of a session in one file (#575).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bails::state::{
    BackedStore, Backing, FileLimits, InstanceId, Queued, Record, RenderKey, SessionFileBacking, SessionId, Spend,
    Spending, SpentRender, StateKey, StateStore, StateToken, TabId, render_id,
};
use bails_test::backings::{BackingSuite, backed_store_suite};
use bytes::Bytes;

const HOUR: Duration = Duration::from_secs(3600);

/// A folder of its own in the system's temporary one, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(std::env::temp_dir().join(format!("bails-session-file-{name}")))
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn files(&self) -> Vec<PathBuf> {
        fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn now() -> u64 {
    u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn key(session: &SessionId, instance: u64, version: u32) -> StateKey {
    StateKey {
        session: session.clone(),
        instance: InstanceId(instance),
        version,
        tab: None,
    }
}

fn record(session: &SessionId, instance: u64, version: u32, state: Bytes, stamp: u64) -> Record {
    Record {
        key: key(session, instance, version),
        state,
        expires: now() + 3_600_000,
        spending: Spending {
            stamp,
            next: version,
            renders: vec![SpentRender {
                render: stamp,
                of: 1,
                version,
                expires: now() + 3_600_000,
            }],
            forgotten: None,
        },
    }
}

async fn state(backing: &SessionFileBacking, session: &SessionId, instance: u64, version: u32) -> Option<Bytes> {
    backing
        .read(&key(session, instance, version))
        .await
        .unwrap()
        .version
        .map(|version| version.state)
}

fn limits(bytes_per_session: u64, bytes: u64) -> FileLimits {
    FileLimits {
        bytes_per_session,
        bytes,
        ..FileLimits::default()
    }
}

#[tokio::test]
async fn passes_the_backing_suite() {
    let folder = Folder::new();
    let backing = SessionFileBacking::open(folder.path()).unwrap();

    BackingSuite::new(&backing).run().await;
}

#[tokio::test]
async fn bounded_in_pages_and_versions_passes_the_backing_suite() {
    let folder = Folder::new();
    let backing = SessionFileBacking::with_limits(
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
async fn through_a_queue_passes_the_backing_suite() {
    let folder = Folder::new();
    let queued = Queued::new(SessionFileBacking::open(folder.path()).unwrap(), 4);
    let writer = tokio::spawn(queued.writer().unwrap());

    BackingSuite::new(&queued).run().await;

    queued.close().await;
    writer.await.unwrap();
}

#[tokio::test]
async fn the_store_in_front_passes_the_store_suite() {
    let folder = Folder::new();

    backed_store_suite(Arc::new(SessionFileBacking::open(folder.path()).unwrap())).await;
}

#[tokio::test]
async fn after_a_restart_the_pages_are_found_and_their_renders_stay_spent() {
    let folder = Folder::new();
    let session = SessionId::generate();
    let spent = RenderKey {
        session: session.clone(),
        instance: InstanceId(1),
        version: 1,
        render: render_id(now(), 7),
    };
    {
        let store = BackedStore::new(SessionFileBacking::open(folder.path()).unwrap());
        store
            .save(&key(&session, 1, 1), Bytes::from_static(b"one"), HOUR)
            .await
            .unwrap();
        assert_eq!(store.spend(&spent, HOUR).await.unwrap(), Spend::First { version: 2 });
        store
            .save(&key(&session, 1, 2), Bytes::from_static(b"two"), HOUR)
            .await
            .unwrap();
    }

    let store = BackedStore::new(SessionFileBacking::open(folder.path()).unwrap());

    let loaded = store.load(&session, &StateToken::new("1.2")).await.unwrap();
    assert_eq!(loaded.map(|stored| stored.state).as_deref(), Some(&b"two"[..]));
    assert_eq!(
        store.spend(&spent, HOUR).await.unwrap(),
        Spend::Spent {
            version: 2,
            token: StateToken::new("1.2")
        }
    );
}

#[tokio::test]
async fn a_newer_spending_outlives_an_older_one_written_later_across_a_restart() {
    let folder = Folder::new();
    let session = SessionId::generate();
    {
        let backing = SessionFileBacking::open(folder.path()).unwrap();
        backing
            .write(record(&session, 1, 2, Bytes::from_static(b"two"), 2))
            .await
            .unwrap();
        backing
            .write(record(&session, 1, 1, Bytes::from_static(b"one"), 1))
            .await
            .unwrap();
    }

    let backing = SessionFileBacking::open(folder.path()).unwrap();

    let found = backing.read(&key(&session, 1, 1)).await.unwrap();
    assert_eq!(found.version.map(|version| version.state).as_deref(), Some(&b"one"[..]));
    assert_eq!(found.spending.map(|spending| spending.stamp), Some(2));
}

#[tokio::test]
async fn a_full_file_starts_over_and_lets_go_of_the_versions_written_longest_ago() {
    let folder = Folder::new();
    let backing = SessionFileBacking::with_limits(folder.path(), limits(16 * 1024, 1024 * 1024)).unwrap();
    let session = SessionId::generate();
    let state = Bytes::from(vec![7u8; 1000]);

    for version in 1..=40 {
        let instance = u64::from(version % 2) + 1;
        backing
            .write(record(&session, instance, version, state.clone(), u64::from(version)))
            .await
            .unwrap();
    }

    let mut kept = Vec::new();
    for version in 1..=40 {
        let instance = u64::from(version % 2) + 1;
        if self::state(&backing, &session, instance, version).await.is_some() {
            kept.push(version);
        }
    }
    assert!(kept.len() >= 10 && kept.len() < 16, "kept {kept:?}");
    assert_eq!(*kept.last().unwrap(), 40);
    assert!(kept.windows(2).all(|pair| pair[1] == pair[0] + 1), "kept {kept:?}");
    let [file] = &folder.files()[..] else {
        panic!("a session has one file");
    };
    assert!(fs::metadata(file).unwrap().len() <= 16 * 1024);
    assert_eq!(backing.bytes(), fs::metadata(file).unwrap().len());

    let reopened = SessionFileBacking::with_limits(folder.path(), limits(16 * 1024, 1024 * 1024)).unwrap();
    for version in 1..=40 {
        let instance = u64::from(version % 2) + 1;
        assert_eq!(
            self::state(&reopened, &session, instance, version).await.is_some(),
            kept.contains(&version),
            "version {version} after a restart"
        );
    }
}

#[tokio::test]
async fn a_version_larger_than_the_file_is_kept_until_the_next() {
    let folder = Folder::new();
    let backing = SessionFileBacking::with_limits(folder.path(), limits(4 * 1024, 1024 * 1024)).unwrap();
    let session = SessionId::generate();
    let large = Bytes::from(vec![1u8; 10 * 1024]);

    backing.write(record(&session, 1, 1, large.clone(), 1)).await.unwrap();
    assert_eq!(state(&backing, &session, 1, 1).await, Some(large));

    backing
        .write(record(&session, 1, 2, Bytes::from_static(b"small"), 2))
        .await
        .unwrap();
    assert_eq!(state(&backing, &session, 1, 1).await, None);
    assert_eq!(state(&backing, &session, 1, 2).await.as_deref(), Some(&b"small"[..]));
    assert!(backing.bytes() <= 4 * 1024);
}

#[tokio::test]
async fn a_version_a_crash_left_half_written_is_dropped_when_it_opens() {
    let folder = Folder::new();
    let session = SessionId::generate();
    {
        let backing = SessionFileBacking::open(folder.path()).unwrap();
        for version in 1..=3 {
            backing
                .write(record(
                    &session,
                    1,
                    version,
                    Bytes::from(vec![3u8; 500]),
                    u64::from(version),
                ))
                .await
                .unwrap();
        }
    }
    let [file] = &folder.files()[..] else {
        panic!("a session has one file");
    };
    let len = fs::metadata(file).unwrap().len();
    fs::OpenOptions::new()
        .write(true)
        .open(file)
        .unwrap()
        .set_len(len - 100)
        .unwrap();

    let backing = SessionFileBacking::open(folder.path()).unwrap();

    assert!(state(&backing, &session, 1, 1).await.is_some());
    let found = backing.read(&key(&session, 1, 2)).await.unwrap();
    assert!(found.version.is_some());
    assert_eq!(found.spending.map(|spending| spending.stamp), Some(2));
    assert_eq!(state(&backing, &session, 1, 3).await, None);

    backing
        .write(record(&session, 1, 4, Bytes::from_static(b"four"), 4))
        .await
        .unwrap();
    let reopened = SessionFileBacking::open(folder.path()).unwrap();
    assert!(state(&reopened, &session, 1, 2).await.is_some());
    assert_eq!(state(&reopened, &session, 1, 4).await.as_deref(), Some(&b"four"[..]));
}

#[tokio::test]
async fn a_file_whose_head_is_not_whole_is_removed_when_it_opens() {
    let folder = Folder::new();
    let session = SessionId::generate();
    {
        let backing = SessionFileBacking::open(folder.path()).unwrap();
        backing
            .write(record(&session, 1, 1, Bytes::from_static(b"one"), 1))
            .await
            .unwrap();
    }
    let [file] = &folder.files()[..] else {
        panic!("a session has one file");
    };
    let mut bytes = fs::read(file).unwrap();
    bytes[10] ^= 0xff;
    fs::write(file, bytes).unwrap();

    let backing = SessionFileBacking::open(folder.path()).unwrap();

    assert_eq!(state(&backing, &session, 1, 1).await, None);
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn past_all_their_bytes_the_sessions_written_longest_ago_go() {
    let folder = Folder::new();
    let backing = SessionFileBacking::with_limits(folder.path(), limits(4 * 1024, 5 * 1024)).unwrap();
    let sessions: Vec<_> = (0..3).map(|_| SessionId::generate()).collect();

    for session in &sessions {
        backing
            .write(record(session, 1, 1, Bytes::from(vec![5u8; 2000]), 1))
            .await
            .unwrap();
    }

    assert_eq!(state(&backing, &sessions[0], 1, 1).await, None);
    assert!(state(&backing, &sessions[1], 1, 1).await.is_some());
    assert!(state(&backing, &sessions[2], 1, 1).await.is_some());
    assert_eq!(folder.files().len(), 2);
    assert!(backing.bytes() <= 5 * 1024);
}

#[tokio::test]
async fn cleaning_up_removes_the_files_whose_versions_expired_and_none_is_named_after_a_session() {
    let folder = Folder::new();
    let backing = SessionFileBacking::open(folder.path()).unwrap();
    let (gone, kept) = (SessionId::generate(), SessionId::generate());
    let mut short = record(&gone, 1, 1, Bytes::from_static(b"short"), 1);
    short.expires = now() + 200;
    backing.write(short).await.unwrap();
    backing
        .write(record(&kept, 1, 1, Bytes::from_static(b"long"), 1))
        .await
        .unwrap();
    assert_eq!(folder.files().len(), 2);
    for file in folder.files() {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!name.contains(gone.as_str()) && !name.contains(kept.as_str()));
    }

    tokio::time::sleep(Duration::from_millis(300)).await;
    backing.clean_up().await.unwrap();

    assert_eq!(folder.files().len(), 1);
    assert_eq!(backing.read(&key(&gone, 1, 1)).await.unwrap(), Default::default());
    assert!(state(&backing, &kept, 1, 1).await.is_some());
}

#[tokio::test]
async fn removing_a_session_removes_its_file_and_a_write_after_takes_a_new_one() {
    let folder = Folder::new();
    let backing = SessionFileBacking::open(folder.path()).unwrap();
    let session = SessionId::generate();
    backing
        .write(record(&session, 1, 1, Bytes::from_static(b"one"), 1))
        .await
        .unwrap();

    backing.remove_session(&session).await.unwrap();

    assert!(folder.files().is_empty());
    assert_eq!(backing.bytes(), 0);
    backing
        .write(record(&session, 2, 1, Bytes::from_static(b"two"), 1))
        .await
        .unwrap();
    assert_eq!(state(&backing, &session, 1, 1).await, None);
    assert_eq!(state(&backing, &session, 2, 1).await.as_deref(), Some(&b"two"[..]));
    assert_eq!(folder.files().len(), 1);
}

/// A version of 300 bytes of `instance`, written by an event of browser tab `tab`, or of none.
fn big(session: &SessionId, instance: u64, version: u32, tab: Option<&str>) -> Record {
    let mut record = record(
        session,
        instance,
        version,
        Bytes::from(vec![b'x'; 300]),
        u64::from(version),
    );
    record.key.tab = tab.map(|tab| TabId::parse(tab).unwrap());
    record
}

#[tokio::test]
async fn a_tab_keeps_within_its_bytes_and_another_tabs_versions_stay() {
    let folder = Folder::new();
    let backing = SessionFileBacking::with_limits(
        folder.path(),
        FileLimits {
            bytes_per_session: 64 * 1024,
            bytes_per_tab: 1500,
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

    assert!(
        state(&backing, &session, 1, 1).await.is_some(),
        "the quiet tab keeps its back"
    );
    assert!(state(&backing, &session, 2, 10).await.is_some());
    assert!(
        state(&backing, &session, 2, 1).await.is_none(),
        "the busy tab lost its oldest"
    );
    let kept = {
        let mut kept = 0;
        for version in 1..=10 {
            kept += usize::from(state(&backing, &session, 2, version).await.is_some());
        }
        kept
    };
    assert!((2..=4).contains(&kept), "the busy tab kept {kept} versions");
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
        let backing = SessionFileBacking::with_limits(folder.path(), limits).unwrap();
        backing.write(big(&session, 1, 1, Some("a"))).await.unwrap();
        for instance in 2..=4 {
            backing.write(big(&session, instance, 1, Some("b"))).await.unwrap();
        }
        // An event that brings no tab leaves the page in its own.
        backing.write(big(&session, 1, 2, None)).await.unwrap();

        assert!(state(&backing, &session, 1, 1).await.is_some());
        assert!(state(&backing, &session, 2, 1).await.is_none());
        assert!(state(&backing, &session, 3, 1).await.is_some());
    }

    let backing = SessionFileBacking::with_limits(folder.path(), limits).unwrap();
    backing.write(big(&session, 5, 1, Some("b"))).await.unwrap();

    assert!(state(&backing, &session, 1, 2).await.is_some(), "tab a's page stays");
    assert!(state(&backing, &session, 3, 1).await.is_none(), "tab b's oldest went");
    assert!(state(&backing, &session, 4, 1).await.is_some());
    assert!(state(&backing, &session, 5, 1).await.is_some());
}

#[cfg(unix)]
#[tokio::test]
async fn the_folders_and_the_files_are_their_owners_alone() {
    use bails::state::FileBacking;
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let session = SessionId::generate();

    let folder = Folder::new();
    let backing = SessionFileBacking::open(folder.path()).unwrap();
    backing.write(big(&session, 1, 1, Some("a"))).await.unwrap();
    assert_eq!(mode(folder.path()), 0o700);
    assert_eq!(mode(&folder.files()[0]), 0o600);

    let folder = Folder::new();
    let backing = FileBacking::open(folder.path()).unwrap();
    backing.write(big(&session, 1, 1, Some("a"))).await.unwrap();
    assert_eq!(mode(folder.path()), 0o700);
    let mut seen = 0;
    let mut pending = vec![folder.path().to_owned()];
    while let Some(path) = pending.pop() {
        for entry in fs::read_dir(&path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                assert_eq!(mode(&path), 0o700, "{}", path.display());
                pending.push(path);
            } else {
                assert_eq!(mode(&path), 0o600, "{}", path.display());
            }
            seen += 1;
        }
    }
    assert_eq!(seen, 2, "the session's folder and the page's file");
}

#[tokio::test]
async fn a_version_forgotten_gives_back_its_place_among_its_pages_versions() {
    let folder = Folder::new();
    let backing = SessionFileBacking::with_limits(
        folder.path(),
        FileLimits {
            versions_per_page: 3,
            ..FileLimits::default()
        },
    )
    .unwrap();
    let session = SessionId::generate();
    for version in 1..=3 {
        backing
            .write(record(
                &session,
                1,
                version,
                Bytes::from_static(b"kept"),
                u64::from(version),
            ))
            .await
            .unwrap();
    }

    backing.forget(&key(&session, 1, 3)).await.unwrap();
    backing
        .write(record(&session, 1, 4, Bytes::from_static(b"kept"), 4))
        .await
        .unwrap();

    for (version, kept) in [(1, true), (2, true), (3, false), (4, true)] {
        assert_eq!(
            state(&backing, &session, 1, version).await.is_some(),
            kept,
            "version {version}"
        );
    }
}
