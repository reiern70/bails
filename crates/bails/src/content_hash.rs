//! The hash of a file's content that a resource's URL holds (#1576): [`ContentHash`].

use std::collections::HashMap;
use std::fmt;
use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

/// How many files' hashes are remembered; all are forgotten past it.
const MOST_FILES: usize = 10_000;

/// How long ago a file must have changed for its hash to be remembered: a change right after another may leave the same
/// time.
const SETTLED: Duration = Duration::from_secs(2);

/// The hash of a [`Resource`](crate::Resource)'s content, which its URLs hold when
/// [`Resource::content_hash`](crate::Resource::content_hash) gives it (#1576): the first 64 bits of its SHA-256, shown
/// as 16 hexadecimal digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 8]);

impl ContentHash {
    /// The hash of `content`. It reads all of it, so keep the hash of a content that stays the same, as in a
    /// `LazyLock`.
    pub fn of(content: impl AsRef<[u8]>) -> Self {
        Self::first(Sha256::digest(content))
    }

    /// The hash of the content of the file at `path`, read in parts on the caller's thread; read again only once the
    /// file changed, as its time and its length say.
    pub fn of_file(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let stamp = Stamp::of(&std::fs::metadata(path)?);
        Self::of_file_at(path, &stamp)?.ok_or_else(|| io::Error::other("the file changed while it was read"))
    }

    /// The hash of the file at `path` while it is as `stamp` says; `None` when it is another by now.
    pub(crate) fn of_file_at(path: &Path, stamp: &Stamp) -> io::Result<Option<Self>> {
        let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((of, hash)) = known().get(path)
            && of == stamp
        {
            return Ok(Some(*hash));
        }
        let mut file = File::open(path)?;
        let mut digest = Sha256::new();
        let mut part = vec![0; 64 * 1024];
        loop {
            match file.read(&mut part) {
                Ok(0) => break,
                Ok(read) => digest.update(&part[..read]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        if Stamp::of(&file.metadata()?) != *stamp {
            return Ok(None);
        }
        let hash = Self::first(digest.finalize());
        if stamp.is_settled() {
            let mut known = known();
            if known.len() >= MOST_FILES {
                known.clear();
            }
            known.insert(path.to_owned(), (*stamp, hash));
        }
        Ok(Some(hash))
    }

    fn first(digest: impl AsRef<[u8]>) -> Self {
        let mut first = [0; 8];
        first.copy_from_slice(&digest.as_ref()[..8]);
        Self(first)
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// The hashes of the files read, each with what the file was then.
static KNOWN: LazyLock<Mutex<HashMap<PathBuf, (Stamp, ContentHash)>>> = LazyLock::new(Mutex::default);

/// What tells a file from itself after a change, without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    modified: Option<SystemTime>,
    length: u64,
    /// Its inode and the time its inode changed, which a copy that keeps the file's time changes; zeros elsewhere.
    inode: (u64, i64, i64),
}

impl Stamp {
    pub(crate) fn of(file: &Metadata) -> Self {
        #[cfg(unix)]
        let inode = {
            use std::os::unix::fs::MetadataExt;
            (file.ino(), file.ctime(), file.ctime_nsec())
        };
        #[cfg(not(unix))]
        let inode = (0, 0, 0);
        Self {
            modified: file.modified().ok(),
            length: file.len(),
            inode,
        }
    }

    /// Whether the file changed long enough ago that another change shows in its time.
    fn is_settled(&self) -> bool {
        self.modified
            .and_then(|modified| crate::clock::system_now().duration_since(modified).ok())
            .is_some_and(|age| age >= SETTLED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_hash_is_that_of_its_content_and_follows_it() {
        let path = std::env::temp_dir().join(format!("bails-content-hash-{}", std::process::id()));
        let old = SystemTime::now() - Duration::from_secs(3600);
        for content in ["one", "two"] {
            std::fs::write(&path, content).unwrap();
            // The time and the length are the same for both.
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old)
                .unwrap();
            if cfg!(unix) {
                assert_eq!(ContentHash::of_file(&path).unwrap(), ContentHash::of(content));
                assert_eq!(ContentHash::of_file(&path).unwrap(), ContentHash::of(content));
            }
            // The clock of an inode's time ticks every few milliseconds.
            std::thread::sleep(Duration::from_millis(30));
        }
        std::fs::remove_file(&path).unwrap();
        assert!(ContentHash::of_file(&path).is_err());
    }

    #[test]
    fn it_shows_as_the_hash_of_an_asset_does() {
        assert_eq!(ContentHash::of("abc").to_string(), "ba7816bf8f01cfea");
    }
}
