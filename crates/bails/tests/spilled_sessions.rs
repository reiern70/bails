//! The memory session store moves the sessions past its limit to disk (#569).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bails::state::SessionId;
use bails::{Forgotten, MemorySessionStore, SessionStore, SpillLimits};
use bails_test::stores::{SessionIdSuite, SessionStoreSuite};
use bytes::Bytes;

const HOUR: Duration = Duration::from_secs(3600);

/// A folder of its own in the system's temporary one, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(std::env::temp_dir().join(format!("bails-spilled-{name}")))
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn files(&self) -> Vec<String> {
        let mut files: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        files
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bytes(text: &str) -> Bytes {
    Bytes::copy_from_slice(text.as_bytes())
}

async fn load(store: &MemorySessionStore, id: &SessionId) -> Option<String> {
    let found = store.load(id, None).await.unwrap()?;
    Some(String::from_utf8(found.to_vec()).unwrap())
}

#[tokio::test]
async fn a_store_that_spills_every_session_passes_the_session_store_suite() {
    let folder = Folder::new();
    let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();

    SessionStoreSuite::new(&store).run().await;
    SessionStoreSuite::new(&store).finding().await;
}

#[tokio::test]
async fn a_store_that_spills_every_session_passes_the_session_id_suite() {
    let folder = Folder::new();
    let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();

    SessionIdSuite::new(Arc::new(store)).run().await;
}

#[tokio::test]
async fn a_full_store_moves_the_session_that_expires_first_to_disk_and_back_at_its_request() {
    let folder = Folder::new();
    let store = MemorySessionStore::with_limit(2).spill(folder.path()).unwrap();
    let ids: Vec<SessionId> = (0..3).map(|_| SessionId::generate()).collect();
    for (at, id) in ids.iter().enumerate() {
        store
            .save(id, bytes(&format!("session {at}")), HOUR * (at as u32 + 1))
            .await
            .unwrap();
    }

    assert_eq!((store.len(), store.spilled()), (3, 1));
    assert_eq!(folder.files().len(), 1);
    assert!(
        !folder.files()[0].contains(ids[0].as_str()),
        "the file is named by a hash of the id"
    );

    assert_eq!(load(&store, &ids[0]).await.as_deref(), Some("session 0"));
    assert_eq!(
        (store.len(), store.spilled()),
        (3, 1),
        "another went to disk in its place"
    );
    assert_eq!(load(&store, &ids[1]).await.as_deref(), Some("session 1"));
    assert_eq!(load(&store, &ids[2]).await.as_deref(), Some("session 2"));
    assert_eq!(store.take_expired(10).await.unwrap(), []);

    store.save(&ids[1], bytes("saved again"), HOUR).await.unwrap();
    assert_eq!(load(&store, &ids[1]).await.as_deref(), Some("saved again"));
    for id in &ids {
        store.remove(id).await.unwrap();
    }
    assert!(store.is_empty());
    assert_eq!(folder.files(), Vec::<String>::new());
}

#[tokio::test]
async fn the_application_takes_a_spilled_session_once() {
    let folder = Folder::new();
    let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();
    let (spilled, kept) = (SessionId::generate(), SessionId::generate());
    store.save(&spilled, bytes("spilled"), HOUR).await.unwrap();
    store.save(&kept, bytes("kept"), HOUR * 2).await.unwrap();

    assert!(store.take(&spilled).await.unwrap());
    assert!(!store.take(&spilled).await.unwrap());
    assert_eq!(load(&store, &spilled).await, None);
    assert_eq!(store.spilled(), 0);
}

#[tokio::test]
async fn the_spilled_sessions_outlive_a_restart_and_those_that_expired_are_told_once() {
    let folder = Folder::new();
    let (expires, lives, in_memory) = (SessionId::generate(), SessionId::generate(), SessionId::generate());
    {
        let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();
        store
            .save(&expires, bytes("expires"), Duration::from_secs(1))
            .await
            .unwrap();
        store.save(&lives, bytes("lives"), HOUR).await.unwrap();
        store.save(&in_memory, bytes("in memory"), HOUR * 2).await.unwrap();
        assert_eq!(store.spilled(), 2);
    }
    tokio::time::sleep(Duration::from_millis(1100)).await;

    let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();

    assert_eq!(store.len(), 1);
    assert_eq!(folder.files().len(), 1, "the expired session's file went");
    assert_eq!(
        store.take_expired(10).await.unwrap(),
        [(expires.clone(), Forgotten::Expired)]
    );
    assert_eq!(store.take_expired(10).await.unwrap(), []);
    assert_eq!(load(&store, &lives).await.as_deref(), Some("lives"));
    assert_eq!(load(&store, &in_memory).await, None, "what was in memory is gone");
    assert_eq!(load(&store, &expires).await, None);
}

#[tokio::test]
async fn a_spilled_session_that_expires_is_told_once() {
    let folder = Folder::new();
    let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();
    let (looked_for, found_late, lives) = (SessionId::generate(), SessionId::generate(), SessionId::generate());
    store
        .save(&looked_for, bytes("x"), Duration::from_secs(1))
        .await
        .unwrap();
    store
        .save(&found_late, bytes("x"), Duration::from_secs(1))
        .await
        .unwrap();
    store.save(&lives, bytes("lives"), HOUR).await.unwrap();
    assert_eq!(store.spilled(), 2);
    tokio::time::sleep(Duration::from_millis(1100)).await;

    assert_eq!(load(&store, &found_late).await, None);
    let mut told = store.take_expired(10).await.unwrap();
    told.sort_by(|one, other| one.0.as_str().cmp(other.0.as_str()));
    let mut expected = vec![(looked_for, Forgotten::Expired), (found_late, Forgotten::Expired)];
    expected.sort_by(|one, other| one.0.as_str().cmp(other.0.as_str()));

    assert_eq!(told, expected);
    assert_eq!(store.take_expired(10).await.unwrap(), []);
    assert_eq!(folder.files(), Vec::<String>::new());
    assert_eq!(load(&store, &lives).await.as_deref(), Some("lives"));
}

#[tokio::test]
async fn past_its_count_of_sessions_the_disk_lets_go_those_that_expire_first() {
    let folder = Folder::new();
    let limits = SpillLimits {
        sessions: 2,
        ..SpillLimits::default()
    };
    let store = MemorySessionStore::with_limit(1)
        .spill_with_limits(folder.path(), limits)
        .unwrap();
    let ids: Vec<SessionId> = (0..4).map(|_| SessionId::generate()).collect();
    for (at, id) in ids.iter().enumerate() {
        store.save(id, bytes("x"), HOUR * (at as u32 + 1)).await.unwrap();
    }

    assert_eq!((store.len(), store.spilled()), (3, 2));
    assert_eq!(
        store.take_expired(10).await.unwrap(),
        [(ids[0].clone(), Forgotten::Evicted)]
    );
    assert_eq!(load(&store, &ids[0]).await, None);
    assert!(load(&store, &ids[1]).await.is_some());
}

#[tokio::test]
async fn past_its_bytes_the_disk_lets_go_those_that_expire_first_and_one_too_large_at_once() {
    let folder = Folder::new();
    let limits = SpillLimits {
        bytes: 200,
        ..SpillLimits::default()
    };
    let store = MemorySessionStore::with_limit(1)
        .spill_with_limits(folder.path(), limits)
        .unwrap();
    let ids: Vec<SessionId> = (0..5).map(|_| SessionId::generate()).collect();
    store.save(&ids[0], bytes(&"x".repeat(300)), HOUR).await.unwrap();
    store.save(&ids[1], bytes(&"x".repeat(50)), HOUR * 2).await.unwrap();
    assert_eq!(
        store.take_expired(10).await.unwrap(),
        [(ids[0].clone(), Forgotten::Evicted)]
    );

    store.save(&ids[2], bytes(&"x".repeat(50)), HOUR * 3).await.unwrap();
    store.save(&ids[3], bytes(&"x".repeat(50)), HOUR * 4).await.unwrap();
    store.save(&ids[4], bytes(&"x".repeat(50)), HOUR * 5).await.unwrap();

    assert_eq!(
        store.take_expired(10).await.unwrap(),
        [(ids[1].clone(), Forgotten::Evicted)]
    );
    assert_eq!(store.spilled(), 2);
    for id in &ids[2..] {
        assert!(load(&store, id).await.is_some());
    }
}

#[tokio::test]
async fn the_store_leaves_the_other_files_of_its_folder_alone() {
    let folder = Folder::new();
    std::fs::create_dir_all(folder.path()).unwrap();
    std::fs::write(folder.path().join("notes.txt"), "mine").unwrap();
    std::fs::write(folder.path().join(format!("s{}", "0".repeat(32))), "not a session").unwrap();
    let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();
    store.save(&SessionId::generate(), bytes("x"), HOUR).await.unwrap();
    store.save(&SessionId::generate(), bytes("x"), HOUR).await.unwrap();

    let files = folder.files();

    assert_eq!(files.len(), 2, "the file that is not a session went: {files:?}");
    assert!(files.contains(&"notes.txt".to_owned()));
    assert_eq!(store.spilled(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn the_folder_and_the_files_are_their_owners_alone() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;

    let store = MemorySessionStore::with_limit(1).spill(folder.path()).unwrap();
    store.save(&SessionId::generate(), bytes("x"), HOUR).await.unwrap();
    store.save(&SessionId::generate(), bytes("x"), HOUR).await.unwrap();

    assert_eq!(mode(folder.path()), 0o700);
    assert_eq!(mode(&folder.path().join(&folder.files()[0])), 0o600);
}
