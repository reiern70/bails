//! The states and the sessions encrypted on disk (#1144).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bails::state::{
    Backing, EncryptedBacking, FileBacking, InstanceId, Record, SealingKey, SessionFileBacking, SessionId, Spending,
    StateKey,
};
use bails::{MemorySessionStore, SessionStore, SpillLimits};
use bails_test::backings::BackingSuite;
use bails_test::stores::SessionStoreSuite;
use bytes::Bytes;

const HOUR: Duration = Duration::from_secs(3600);
const SECRET: &str = "the customer's account";

/// A folder of its own in the system's temporary one, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(std::env::temp_dir().join(format!("bails-encrypted-{name}")))
    }

    /// Every file in it, however deep.
    fn files(&self) -> Vec<PathBuf> {
        fn add(folder: &Path, files: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, files);
                } else {
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        add(&self.0, &mut files);
        files
    }

    fn holds(&self, text: &str) -> bool {
        self.files().iter().any(|file| {
            let bytes = fs::read(file).unwrap();
            bytes.windows(text.len()).any(|window| window == text.as_bytes())
        })
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn keys(ids: &[u8]) -> Vec<SealingKey> {
    ids.iter().map(|id| SealingKey::new(*id, [*id; 32])).collect()
}

fn record(session: &SessionId, instance: u64, version: u32) -> Record {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    Record {
        key: StateKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version,
            tab: None,
        },
        state: Bytes::from_static(SECRET.as_bytes()),
        expires: u64::try_from((now + HOUR).as_millis()).unwrap(),
        spending: Spending::default(),
    }
}

async fn state(backing: &impl Backing, key: &StateKey) -> Option<Bytes> {
    backing.read(key).await.unwrap().version.map(|version| version.state)
}

#[tokio::test]
async fn both_disk_backings_pass_the_backing_suite_encrypted() {
    let (files, rings) = (Folder::new(), Folder::new());
    let backing = EncryptedBacking::new(FileBacking::open(&files.0).unwrap(), keys(&[1]));
    BackingSuite::new(&backing).run().await;
    let backing = EncryptedBacking::new(SessionFileBacking::open(&rings.0).unwrap(), keys(&[1]));
    BackingSuite::new(&backing).run().await;
}

#[tokio::test]
async fn a_state_opens_only_with_its_key_as_its_own_version() {
    let folder = Folder::new();
    let open = |ids: &[u8]| EncryptedBacking::new(FileBacking::open(&folder.0).unwrap(), keys(ids));
    let (one, other) = (SessionId::generate(), SessionId::generate());
    let written = record(&one, 7, 1);
    open(&[1]).write(written.clone()).await.unwrap();
    assert!(!folder.holds(SECRET));

    assert_eq!(state(&open(&[1]), &written.key).await, Some(written.state.clone()));
    let rotated = open(&[2, 1]);
    assert_eq!(state(&rotated, &written.key).await, Some(written.state.clone()));
    assert_eq!(rotated.pages(&one).await.unwrap().len(), 1);
    let gone = open(&[2]);
    assert_eq!(state(&gone, &written.key).await, None);
    assert!(gone.read(&written.key).await.unwrap().spending.is_some());
    assert!(gone.pages(&one).await.unwrap().is_empty());

    // The bytes of one version, put where another is.
    let plain = FileBacking::open(&folder.0).unwrap();
    let sealed = state(&plain, &written.key).await.unwrap();
    for moved in [record(&one, 7, 2), record(&one, 8, 1), record(&other, 7, 1)] {
        let key = moved.key.clone();
        plain
            .write(Record {
                state: sealed.clone(),
                ..moved
            })
            .await
            .unwrap();
        assert_eq!(state(&open(&[1]), &key).await, None, "{key:?}");
    }
    // A state written without encryption.
    let unsealed = record(&other, 9, 1);
    plain.write(unsealed.clone()).await.unwrap();
    assert_eq!(state(&open(&[1]), &unsealed.key).await, None);
}

#[test]
#[should_panic(expected = "sealing needs a key")]
fn encryption_needs_a_key() {
    let folder = Folder::new();
    let _ = EncryptedBacking::new(FileBacking::open(&folder.0).unwrap(), Vec::new());
}

fn spilling(folder: &Folder, ids: &[u8]) -> MemorySessionStore {
    MemorySessionStore::with_limit(1)
        .spill_encrypted(&folder.0, SpillLimits::default(), keys(ids))
        .unwrap()
}

#[tokio::test]
async fn the_session_store_passes_its_suite_encrypted() {
    let folder = Folder::new();
    SessionStoreSuite::new(&spilling(&folder, &[1])).run().await;
}

/// A store whose session, given back, was moved to disk by a second one.
async fn spilled(folder: &Folder) -> SessionId {
    let store = spilling(folder, &[1]);
    let (first, second) = (SessionId::generate(), SessionId::generate());
    let secret = Bytes::from_static(SECRET.as_bytes());
    store.save(&first, secret.clone(), HOUR).await.unwrap();
    store.save(&second, secret, HOUR * 2).await.unwrap();
    assert_eq!(store.spilled(), 1);
    first
}

#[tokio::test]
async fn a_spilled_session_and_its_id_are_read_with_the_keys_alone() {
    let folder = Folder::new();
    let id = spilled(&folder).await;
    assert!(!folder.holds(SECRET));
    assert!(!folder.holds(id.as_str()));

    let rotated = spilling(&folder, &[2, 1]);
    assert_eq!(rotated.spilled(), 1);
    let found = rotated.load(&id, None).await.unwrap();
    assert_eq!(found.as_deref(), Some(SECRET.as_bytes()));
}

#[tokio::test]
async fn a_spilled_session_that_does_not_open_is_removed() {
    let gone = Folder::new();
    spilled(&gone).await;
    assert_eq!(spilling(&gone, &[2]).spilled(), 0);
    assert!(gone.files().is_empty());

    let plain = Folder::new();
    spilled(&plain).await;
    let store = MemorySessionStore::with_limit(1).spill(&plain.0).unwrap();
    assert_eq!(store.spilled(), 0);

    let changed = Folder::new();
    let id = spilled(&changed).await;
    let file = changed.files().remove(0);
    let mut bytes = fs::read(&file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&file, bytes).unwrap();
    let store = spilling(&changed, &[1]);
    assert_eq!(store.load(&id, None).await.unwrap(), None);
}
