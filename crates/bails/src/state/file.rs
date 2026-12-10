//! A backing on disk (#568), as Wicket keeps its pages.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::future::ready;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use sha2::{Digest, Sha256};

use super::{
    BackedVersion, Backing, Found, InstanceId, Record, SessionId, Spending, StateKey, hex, now_millis, random_bytes,
};
use crate::{BoxFuture, Error, Result};

/// The format of the files a [`FileBacking`] writes, their first byte.
const FILE_FORMAT: u8 = 1;

/// The name of a page's spending in its folder.
const SPENDING: &str = "spent";

/// How many locks the pages share, each page always the same one.
const LOCKS: usize = 64;

/// How old a file being written is when [`FileBacking::clean_up`] takes it as left by a crash.
const LEFT: Duration = Duration::from_secs(60);

/// How much a [`FileBacking`] keeps on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileLimits {
    /// Bytes of one session; its versions written longest ago go first.
    pub bytes_per_session: u64,
    /// Bytes of all sessions; the sessions written longest ago go first.
    pub bytes: u64,
}

impl Default for FileLimits {
    /// 10 MiB a session, 1 GiB in all.
    fn default() -> Self {
        Self {
            bytes_per_session: 10 * 1024 * 1024,
            bytes: 1024 * 1024 * 1024,
        }
    }
}

/// Keeps the versions of the pages in files (#568), in a folder of the application's: a folder for each session, named
/// by a hash of its id, a folder for each page instance in it, a file for each version and one for the page's
/// spending. Each file is written whole, then renamed into place.
///
/// Bounded in bytes, a session's and all of them; [`clean_up`](Backing::clean_up) removes what expired, and runs when
/// it opens. Its writes and reads are blocking, in the thread that calls them: in the request's, or in
/// [`Queued`](super::Queued)'s writer. For one server: the folder is its own.
#[derive(Debug)]
pub struct FileBacking {
    root: PathBuf,
    limits: FileLimits,
    usage: Mutex<Usage>,
    locks: Box<[Mutex<()>]>,
}

/// The bytes each session takes, and which was written longest ago.
#[derive(Debug, Default)]
struct Usage {
    sessions: HashMap<String, Use>,
    /// The sessions by when they were last written, oldest first.
    used: BTreeMap<u64, String>,
    total: u64,
    clock: u64,
}

#[derive(Debug)]
struct Use {
    bytes: u64,
    used: u64,
}

impl FileBacking {
    /// The backing in the folder `root`, made when it is not there, with the [default limits](FileLimits::default);
    /// what expired in it is removed.
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        Self::with_limits(root, FileLimits::default())
    }

    /// The backing in the folder `root`, with `limits`; a session's at most all's.
    pub fn with_limits(root: impl Into<PathBuf>, limits: FileLimits) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        let backing = Self {
            root,
            limits: FileLimits {
                bytes_per_session: limits.bytes_per_session.min(limits.bytes),
                bytes: limits.bytes,
            },
            usage: Mutex::default(),
            locks: (0..LOCKS).map(|_| Mutex::new(())).collect(),
        };
        backing.scan(Duration::ZERO)?;
        Ok(backing)
    }

    /// The folder it keeps the files in.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The bytes its files take, as it counts them.
    pub fn bytes(&self) -> u64 {
        self.usage().total
    }

    fn usage(&self) -> MutexGuard<'_, Usage> {
        self.usage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock of the page in `folder`.
    fn lock(&self, folder: &Path) -> MutexGuard<'_, ()> {
        let digest = Sha256::digest(folder.as_os_str().as_encoded_bytes());
        let at = usize::from(digest[0]) % self.locks.len();
        self.locks[at].lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn page(&self, session: &str, instance: InstanceId) -> PathBuf {
        self.root.join(session).join(format!("{:016x}", instance.0))
    }

    fn write_now(&self, record: &Record) -> io::Result<()> {
        let session = folder(&record.key.session);
        let page = self.page(&session, record.key.instance);
        let version = page.join(format!("v{}", record.key.version));
        let mut grown = 0i64;
        {
            let _lock = self.lock(&page);
            // Never the root again: a backing whose folder went writes nothing.
            make_folder(page.parent().expect("a page is in its session's folder"))?;
            make_folder(&page)?;
            let mut bytes = Vec::with_capacity(9 + record.state.len());
            bytes.push(FILE_FORMAT);
            bytes.extend_from_slice(&record.expires.to_le_bytes());
            bytes.extend_from_slice(&record.state);
            grown += replace(&page, &version, &bytes)?;
            let spending = page.join(SPENDING);
            let written = read_spending(&spending)?;
            if written.is_none_or(|written| written.stamp <= record.spending.stamp) {
                let mut bytes = vec![FILE_FORMAT];
                bytes = postcard::to_extend(&record.spending, bytes).map_err(io::Error::other)?;
                grown += replace(&page, &spending, &bytes)?;
            }
        }
        let (over_session, over_all) = {
            let mut usage = self.usage();
            let used = usage.tick();
            let previous = match usage.sessions.get_mut(&session) {
                Some(found) => {
                    found.bytes = found.bytes.saturating_add_signed(grown);
                    Some(std::mem::replace(&mut found.used, used))
                }
                None => {
                    usage.sessions.insert(
                        session.clone(),
                        Use {
                            bytes: u64::try_from(grown).unwrap_or(0),
                            used,
                        },
                    );
                    None
                }
            };
            if let Some(previous) = previous {
                usage.used.remove(&previous);
            }
            usage.used.insert(used, session.clone());
            usage.total = usage.total.saturating_add_signed(grown);
            (
                usage.sessions[&session].bytes > self.limits.bytes_per_session,
                usage.total > self.limits.bytes,
            )
        };
        if over_session {
            self.trim_session(&session, &version)?;
        }
        if over_all {
            self.trim_all(&session);
        }
        Ok(())
    }

    /// Removes the versions of `session` written longest ago, but `newest`, until it is within its limit.
    fn trim_session(&self, session: &str, newest: &Path) -> io::Result<()> {
        let mut versions = Vec::new();
        let mut bytes = 0;
        for page in folders(&self.root.join(session))? {
            for (path, name, metadata) in files(&page)? {
                bytes += metadata.len();
                if name.starts_with('v') && path != newest {
                    versions.push((metadata.modified()?, path, metadata.len()));
                }
            }
        }
        versions.sort();
        let mut emptied = Vec::new();
        for (_, path, len) in versions {
            if bytes <= self.limits.bytes_per_session {
                break;
            }
            if remove(&path)? {
                bytes -= len;
                emptied.extend(path.parent().map(Path::to_path_buf));
            }
        }
        emptied.dedup();
        for page in emptied {
            bytes -= self.remove_if_empty(&page)?;
        }
        let mut usage = self.usage();
        if let Some(found) = usage.sessions.get_mut(session) {
            let before = std::mem::replace(&mut found.bytes, bytes);
            usage.total = usage.total.saturating_sub(before).saturating_add(bytes);
        }
        Ok(())
    }

    /// Removes the sessions written longest ago, but `newest`, until all are within their limit.
    fn trim_all(&self, newest: &str) {
        loop {
            let oldest = {
                let mut usage = self.usage();
                if usage.total <= self.limits.bytes {
                    return;
                }
                let Some(oldest) = usage.used.values().find(|session| *session != newest).cloned() else {
                    return;
                };
                usage.forget(&oldest);
                oldest
            };
            if let Err(error) = remove_folder(&self.root.join(oldest)) {
                tracing::warn!("the files of a session were not removed: {error}");
            }
        }
    }

    /// Removes the page in `folder` when it keeps no version: gives the bytes it took.
    fn remove_if_empty(&self, folder: &Path) -> io::Result<u64> {
        let _lock = self.lock(folder);
        let files = match files(folder) {
            Ok(files) => files,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error),
        };
        if files.iter().any(|(_, name, _)| name.starts_with('v')) {
            return Ok(0);
        }
        remove_folder(folder)?;
        Ok(files.iter().map(|(_, _, metadata)| metadata.len()).sum())
    }

    fn read_now(&self, key: &StateKey) -> io::Result<Found> {
        let page = self.page(&folder(&key.session), key.instance);
        let _lock = self.lock(&page);
        let version = match fs::read(page.join(format!("v{}", key.version))) {
            Ok(bytes) => {
                let (expires, state) = version(&bytes)?;
                (expires > now_millis()).then(|| BackedVersion {
                    state: Bytes::copy_from_slice(state),
                    expires,
                })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        Ok(Found {
            version,
            spending: read_spending(&page.join(SPENDING))?,
        })
    }

    fn remove_now(&self, session: &SessionId) -> io::Result<()> {
        let session = folder(session);
        self.usage().forget(&session);
        remove_folder(&self.root.join(session))
    }

    /// Removes the versions that expired, the pages left with none, the sessions left with none, and the files being
    /// written older than `left`; counts what stays.
    fn scan(&self, left: Duration) -> io::Result<()> {
        let now = now_millis();
        let mut sessions = Vec::new();
        for session in folders(&self.root)? {
            let mut bytes = 0;
            let mut newest = SystemTime::UNIX_EPOCH;
            for page in folders(&session)? {
                let _lock = self.lock(&page);
                let mut kept = 0;
                let mut versions = 0;
                for (path, name, metadata) in files(&page)? {
                    if name.starts_with('t') {
                        if metadata.modified()?.elapsed().unwrap_or_default() >= left {
                            remove(&path)?;
                        }
                    } else if name.starts_with('v') {
                        if expires(&path)?.is_none_or(|expires| expires <= now) {
                            remove(&path)?;
                        } else {
                            versions += 1;
                            kept += metadata.len();
                            newest = newest.max(metadata.modified()?);
                        }
                    } else {
                        kept += metadata.len();
                    }
                }
                if versions == 0 {
                    remove_folder(&page)?;
                } else {
                    bytes += kept;
                }
            }
            let Some(name) = session.file_name().and_then(|name| name.to_str()).map(str::to_owned) else {
                continue;
            };
            if bytes == 0 {
                // A write that just made it keeps it.
                let _ = fs::remove_dir(&session);
            } else {
                sessions.push((newest, name, bytes));
            }
        }
        sessions.sort();
        let mut usage = Usage::default();
        for (_, name, bytes) in sessions {
            let used = usage.tick();
            usage.used.insert(used, name.clone());
            usage.sessions.insert(name, Use { bytes, used });
            usage.total += bytes;
        }
        *self.usage() = usage;
        Ok(())
    }
}

impl Usage {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn forget(&mut self, session: &str) {
        if let Some(found) = self.sessions.remove(session) {
            self.used.remove(&found.used);
            self.total = self.total.saturating_sub(found.bytes);
        }
    }
}

/// The name of the folder of `session`: a hash of its id, so no id is ever a path.
fn folder(session: &SessionId) -> String {
    hex(&Sha256::digest(session.as_str().as_bytes())[..16])
}

/// Writes `bytes` to `path` whole, through a file in `folder` renamed into place: gives how many bytes more it takes.
fn replace(folder: &Path, path: &Path, bytes: &[u8]) -> io::Result<i64> {
    let before = match fs::metadata(path) {
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error),
    };
    let temporary = folder.join(format!("t{}", hex(&random_bytes::<8>())));
    fs::write(&temporary, bytes)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    let after = bytes.len() as u64;
    Ok(i64::try_from(after).unwrap_or(i64::MAX) - i64::try_from(before).unwrap_or(i64::MAX))
}

/// When the version a file keeps expires, and its state.
fn version(bytes: &[u8]) -> io::Result<(u64, &[u8])> {
    match bytes {
        [FILE_FORMAT, rest @ ..] if rest.len() >= 8 => {
            let (expires, state) = rest.split_at(8);
            Ok((u64::from_le_bytes(expires.try_into().expect("eight bytes")), state))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a version's file is of no known format",
        )),
    }
}

/// When the version of the file at `path` expires: `None` when its format is unknown.
fn expires(path: &Path) -> io::Result<Option<u64>> {
    let mut head = [0; 9];
    match fs::File::open(path)?.read_exact(&mut head) {
        Ok(()) => Ok(version(&head).ok().map(|(expires, _)| expires)),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_spending(path: &Path) -> io::Result<Option<Spending>> {
    match fs::read(path) {
        Ok(bytes) => match bytes.split_first() {
            Some((&FILE_FORMAT, rest)) => postcard::from_bytes(rest).map(Some).map_err(io::Error::other),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a page's spending is of no known format",
            )),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The folders in `folder`; none when it is not there.
fn folders(folder: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(entries(folder)?
        .into_iter()
        .filter(|(_, _, metadata)| metadata.is_dir())
        .map(|(path, _, _)| path)
        .collect())
}

/// The files in `folder`, with their names and metadata; none when it is not there.
fn files(folder: &Path) -> io::Result<Vec<(PathBuf, String, fs::Metadata)>> {
    Ok(entries(folder)?
        .into_iter()
        .filter(|(_, _, metadata)| metadata.is_file())
        .collect())
}

fn entries(folder: &Path) -> io::Result<Vec<(PathBuf, String, fs::Metadata)>> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found = Vec::new();
    for entry in read {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        match entry.metadata() {
            Ok(metadata) => found.push((entry.path(), name, metadata)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(found)
}

/// Removes the file at `path`: `false` when it was gone.
fn remove(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn make_folder(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(()),
    }
}

fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn failed(doing: &'static str) -> impl FnOnce(io::Error) -> Error {
    move |error| Error::internal(doing, error)
}

impl Backing for FileBacking {
    fn write(&self, record: Record) -> BoxFuture<'_, Result<()>> {
        Box::pin(ready(
            self.write_now(&record)
                .map_err(failed("cannot write a page's version to disk")),
        ))
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<Found>> {
        Box::pin(ready(
            self.read_now(key)
                .map_err(failed("cannot read a page's version from disk")),
        ))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(
            self.remove_now(session)
                .map_err(failed("cannot remove a session's pages from disk")),
        ))
    }

    fn clean_up(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(ready(
            self.scan(LEFT).map_err(failed("cannot clean up the pages on disk")),
        ))
    }
}
