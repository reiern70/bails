//! A backing on disk (#568), as Wicket keeps its pages.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, DirBuilder, OpenOptions};
use std::future::ready;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use sha2::{Digest, Sha256};

use super::{
    BackedVersion, Backing, BackingLimits, Found, InstanceId, Record, SessionId, Spending, StateKey, TabId, hex,
    now_millis, random_bytes,
};
use crate::{BoxFuture, Error, Result};

/// The format of the files a [`FileBacking`] writes, their first byte: with the stamp of the version's write (#576).
const FILE_FORMAT: u8 = 2;

/// The format of the files written before #576, still read: without the stamp.
const FIRST_FORMAT: u8 = 1;

/// The bytes of a version's file before its state.
const HEAD: usize = 17;

/// The name of a page's spending in its folder.
const SPENDING: &str = "spent";

/// The name of the file in a page's folder that holds the id of the browser tab whose event wrote it last (#576).
const TAB: &str = "browser-tab";

/// How many locks the pages share, each page always the same one.
const LOCKS: usize = 64;

/// How old a file being written is when [`FileBacking::clean_up`] takes it as left by a crash.
const LEFT: Duration = Duration::from_secs(60);

/// How much a [`FileBacking`] keeps on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileLimits {
    /// Bytes of one session (#576): the versions written longest ago go first but each page's last, then the pages
    /// written longest ago.
    pub bytes_per_session: u64,
    /// Bytes of all sessions; the sessions written longest ago go first.
    pub bytes: u64,
    /// Page instances of one session; those written longest ago go first.
    pub pages_per_session: usize,
    /// Versions of one page instance; those written longest ago go first.
    pub versions_per_page: usize,
    /// Bytes of one browser tab of a session (#576), with
    /// [`AppBuilder::state_per_tab`](crate::AppBuilder::state_per_tab): as for the session's, but of the tab's pages
    /// alone, before the session's. A page is the tab's whose event wrote it last, and the pages no tab's event wrote
    /// yet are one tab more. Unbounded by default; set it below `bytes_per_session`, so a tab's events push out its own
    /// versions.
    pub bytes_per_tab: u64,
    /// Page instances of one browser tab of a session (#576), as for `bytes_per_tab`; those written longest ago go
    /// first. Unbounded by default; set it below `pages_per_session`, so a tab that opens many pages pushes out its own.
    pub pages_per_tab: usize,
}

impl Default for FileLimits {
    /// 10 MiB a session, 1 GiB in all, the pages and versions of [`BackingLimits::default`], and no limits per tab.
    fn default() -> Self {
        let pages = BackingLimits::default();
        Self {
            bytes_per_session: 10 * 1024 * 1024,
            bytes: 1024 * 1024 * 1024,
            pages_per_session: pages.pages_per_session,
            versions_per_page: pages.versions_per_page,
            bytes_per_tab: u64::MAX,
            pages_per_tab: usize::MAX,
        }
    }
}

/// Keeps the versions of the pages in files (#568), in a folder of the application's: a folder for each session, named
/// by a hash of its id, a folder for each page instance in it, a file for each version, one for the page's spending,
/// and one for its browser tab, once an event of a tab wrote it. Each file is written whole, then renamed into place.
///
/// Bounded in versions per page, pages per session and bytes, a session's and all of them (#576), so the events of
/// one page never push out the last version of another; and, when set, in pages and bytes per browser tab, so neither
/// do those of one tab push out another's pages; [`clean_up`](Backing::clean_up) removes what expired, and runs when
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

#[derive(Debug, Default)]
struct Use {
    bytes: u64,
    used: u64,
    /// Its pages, by the name of their folder.
    pages: HashMap<String, PageUse>,
}

/// What a page takes, and when it was last written.
#[derive(Clone, Debug, Default)]
struct PageUse {
    used: u64,
    bytes: u64,
    /// The browser tab whose event wrote it last (#576).
    tab: Option<String>,
}

/// What the head of a version's file holds.
#[derive(Clone, Copy, Debug)]
struct Head {
    expires: u64,
    /// The stamp of its write: higher for a later write of its page.
    stamp: u64,
}

impl FileBacking {
    /// The backing in the folder `root`, made when it is not there, with the [default limits](FileLimits::default);
    /// what expired in it is removed.
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        Self::with_limits(root, FileLimits::default())
    }

    /// The backing in the folder `root`, with `limits`: a session's bytes at most all's, at least a page and a
    /// version.
    pub fn with_limits(root: impl Into<PathBuf>, limits: FileLimits) -> io::Result<Self> {
        let root = root.into();
        make_root(&root)?;
        let backing = Self {
            root,
            limits: FileLimits {
                bytes_per_session: limits.bytes_per_session.min(limits.bytes),
                bytes: limits.bytes,
                pages_per_session: limits.pages_per_session.max(1),
                versions_per_page: limits.versions_per_page.max(1),
                bytes_per_tab: limits.bytes_per_tab,
                pages_per_tab: limits.pages_per_tab.max(1),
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
            let mut bytes = Vec::with_capacity(HEAD + record.state.len());
            bytes.push(FILE_FORMAT);
            bytes.extend_from_slice(&record.expires.to_le_bytes());
            bytes.extend_from_slice(&record.spending.stamp.to_le_bytes());
            bytes.extend_from_slice(&record.state);
            grown += replace(&page, &version, &bytes)?;
            let spending = page.join(SPENDING);
            let written = read_spending(&spending)?;
            if written.is_none_or(|written| written.stamp <= record.spending.stamp) {
                grown += replace(&page, &spending, &record.spending.to_bytes())?;
            }
            if let Some(tab) = &record.key.tab {
                let path = page.join(TAB);
                if read_tab(&path)?.as_deref() != Some(tab.as_str()) {
                    grown += replace(&page, &path, tab.as_str().as_bytes())?;
                }
            }
            grown -= i64::try_from(self.trim_page(&page, &version)?).unwrap_or(i64::MAX);
        }
        let tab = record.key.tab.as_ref().map(|tab| tab.as_str().to_owned());
        let (stale, tab) = self.usage().wrote(&session, &name(&page), grown, tab, &self.limits);
        for stale in stale {
            let freed = self.remove_page(&page.with_file_name(stale))?;
            self.usage().shrink(&session, freed);
        }
        let (over_tab, over_session, over_all) = {
            let usage = self.usage();
            let found = usage.sessions.get(&session);
            (
                self.limits.bytes_per_tab < self.limits.bytes_per_session
                    && found.is_some_and(|found| found.tab_bytes(&tab) > self.limits.bytes_per_tab),
                found.is_some_and(|found| found.bytes > self.limits.bytes_per_session),
                usage.total > self.limits.bytes,
            )
        };
        if over_tab {
            self.trim_session(&session, Some(&tab), &version)?;
        }
        if over_session {
            self.trim_session(&session, None, &version)?;
        }
        if over_all {
            self.trim_all(&session);
        }
        Ok(())
    }

    /// Removes the versions of the page in `folder` written longest ago, but `newest`, past its limit: gives the bytes
    /// they took. Called with the page's lock.
    fn trim_page(&self, folder: &Path, newest: &Path) -> io::Result<u64> {
        let others: Vec<_> = files(folder)?
            .into_iter()
            .filter(|(path, file, _)| file.starts_with('v') && path != newest)
            .collect();
        let past = (others.len() + 1).saturating_sub(self.limits.versions_per_page);
        if past == 0 {
            return Ok(0);
        }
        let mut versions = Vec::with_capacity(others.len());
        for (path, _, metadata) in others {
            versions.push((written(&path, &metadata)?, path, metadata.len()));
        }
        versions.sort();
        let mut freed = 0;
        for (_, path, len) in versions.into_iter().take(past) {
            if remove(&path)? {
                freed += len;
            }
        }
        Ok(freed)
    }

    /// Removes versions of `session`, or of its pages of browser tab `tab` alone (#576), until they are within their
    /// limit: those written longest ago but each page's last and `newest`, then the pages written longest ago but
    /// `newest`'s.
    fn trim_session(&self, session: &str, tab: Option<&Option<String>>, newest: &Path) -> io::Result<()> {
        let limit = match tab {
            Some(_) => self.limits.bytes_per_tab,
            None => self.limits.bytes_per_session,
        };
        let written_pages = self
            .usage()
            .sessions
            .get(session)
            .map(|found| found.pages.clone())
            .unwrap_or_default();
        let mut bytes = 0;
        let mut sizes = HashMap::new();
        let mut older = Vec::new();
        let mut pages = Vec::new();
        for page in folders(&self.root.join(session))? {
            let page_name = name(&page);
            let known = written_pages.get(&page_name);
            if tab.is_some_and(|tab| known.is_none_or(|known| known.tab != *tab)) {
                continue;
            }
            let lock = self.lock(&page);
            let mut size = 0;
            let mut versions = Vec::new();
            for (path, file, metadata) in files(&page)? {
                size += metadata.len();
                if file.starts_with('v') {
                    versions.push((metadata.modified()?, path, metadata.len()));
                }
            }
            if let Some(last) = last(&versions, newest)? {
                versions.swap_remove(last);
            }
            drop(lock);
            bytes += size;
            older.extend(
                versions
                    .into_iter()
                    .map(|(at, path, len)| (at, path, len, page_name.clone())),
            );
            if Some(page.as_path()) != newest.parent() {
                pages.push((known.map_or(0, |known| known.used), page));
            }
            sizes.insert(page_name, size);
        }
        older.sort();
        for (_, path, len, page) in older {
            if bytes <= limit {
                break;
            }
            if remove(&path)? {
                bytes -= len;
                sizes.entry(page).and_modify(|size| *size = size.saturating_sub(len));
            }
        }
        pages.sort();
        for (_, page) in pages {
            if bytes <= limit {
                break;
            }
            bytes = bytes.saturating_sub(self.remove_page(&page)?);
            sizes.remove(&name(&page));
        }
        let mut usage = self.usage();
        let usage = &mut *usage;
        if let Some(found) = usage.sessions.get_mut(session) {
            let before = found.bytes;
            let mut after = before;
            if tab.is_none() {
                after = bytes;
            }
            found.pages.retain(|page, known| {
                if tab.is_some_and(|tab| known.tab != *tab) {
                    return true;
                }
                let size = sizes.get(page).copied();
                if tab.is_some() {
                    after = after.saturating_sub(known.bytes).saturating_add(size.unwrap_or(0));
                }
                if let Some(size) = size {
                    known.bytes = size;
                }
                size.is_some()
            });
            found.bytes = after;
            usage.total = usage.total.saturating_sub(before).saturating_add(after);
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

    /// Removes the page in `folder`: gives the bytes it took.
    fn remove_page(&self, folder: &Path) -> io::Result<u64> {
        let _lock = self.lock(folder);
        let bytes = files(folder)?.iter().map(|(_, _, metadata)| metadata.len()).sum();
        remove_folder(folder)?;
        Ok(bytes)
    }

    fn read_now(&self, key: &StateKey) -> io::Result<Found> {
        let page = self.page(&folder(&key.session), key.instance);
        let _lock = self.lock(&page);
        let version = match fs::read(page.join(format!("v{}", key.version))) {
            Ok(bytes) => {
                let (head, state) = version(&bytes)?;
                (head.expires > now_millis()).then(|| BackedVersion {
                    state: Bytes::copy_from_slice(state),
                    expires: head.expires,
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

    fn forget_now(&self, key: &StateKey) -> io::Result<()> {
        let session = folder(&key.session);
        let page = self.page(&session, key.instance);
        let path = page.join(format!("v{}", key.version));
        let freed = {
            let _lock = self.lock(&page);
            match fs::metadata(&path) {
                Ok(metadata) if remove(&path)? => metadata.len(),
                Ok(_) => 0,
                Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
                Err(error) => return Err(error),
            }
        };
        self.usage().forgot(&session, &name(&page), freed);
        Ok(())
    }

    /// Every version of `session` that did not expire, each page's in the order of the stamps of their writes (#578).
    fn pages_now(&self, session: &SessionId) -> io::Result<Vec<Record>> {
        let now = now_millis();
        let mut records = Vec::new();
        for page in folders(&self.root.join(folder(session)))? {
            let Ok(instance) = u64::from_str_radix(&name(&page), 16) else {
                continue;
            };
            let _lock = self.lock(&page);
            let Some(spending) = read_spending(&page.join(SPENDING))? else {
                continue;
            };
            let tab = read_tab(&page.join(TAB))?.and_then(|tab| TabId::parse(&tab));
            let mut versions = Vec::new();
            for (path, file, _) in files(&page)? {
                let Some(number) = file.strip_prefix('v').and_then(|number| number.parse::<u32>().ok()) else {
                    continue;
                };
                let bytes = match fs::read(&path) {
                    Ok(bytes) => bytes,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                };
                let (head, state) = version(&bytes)?;
                if head.expires <= now {
                    continue;
                }
                versions.push(Record {
                    key: StateKey {
                        session: session.clone(),
                        instance: InstanceId(instance),
                        version: number,
                        tab: tab.clone(),
                    },
                    state: Bytes::copy_from_slice(state),
                    expires: head.expires,
                    spending: Spending {
                        stamp: head.stamp,
                        ..spending.clone()
                    },
                });
            }
            versions.sort_by_key(|record| (record.spending.stamp, record.key.version));
            records.extend(versions);
        }
        Ok(records)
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
        let mut pages = Vec::new();
        for session in folders(&self.root)? {
            let mut bytes = 0;
            for page in folders(&session)? {
                let _lock = self.lock(&page);
                let mut kept = 0;
                let mut versions = 0;
                let mut newest = SystemTime::UNIX_EPOCH;
                let mut tab = None;
                for (path, file, metadata) in files(&page)? {
                    if file.starts_with('t') {
                        if metadata.modified()?.elapsed().unwrap_or_default() >= left {
                            remove(&path)?;
                        }
                    } else if file.starts_with('v') {
                        if head(&path)?.is_none_or(|head| head.expires <= now) {
                            remove(&path)?;
                        } else {
                            versions += 1;
                            kept += metadata.len();
                            newest = newest.max(metadata.modified()?);
                        }
                    } else {
                        if file == TAB {
                            tab = read_tab(&path)?;
                        }
                        kept += metadata.len();
                    }
                }
                if versions == 0 {
                    remove_folder(&page)?;
                } else {
                    bytes += kept;
                    pages.push((newest, name(&session), name(&page), kept, tab));
                }
            }
            if bytes == 0 {
                // A write that just made it keeps it.
                let _ = fs::remove_dir(&session);
            }
        }
        pages.sort();
        let mut usage = Usage::default();
        let unbounded = FileLimits {
            pages_per_session: usize::MAX,
            pages_per_tab: usize::MAX,
            ..self.limits
        };
        for (_, session, page, bytes, tab) in pages {
            usage.wrote(
                &session,
                &page,
                i64::try_from(bytes).unwrap_or(i64::MAX),
                tab,
                &unbounded,
            );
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

    /// Counts a write of `grown` bytes to `page` of `session`, by browser tab `tab`, or by none, which leaves the page
    /// in its tab (#576): gives the pages written longest ago past the `limits` of the page's tab, then of the session,
    /// forgotten, and the page's tab.
    fn wrote(
        &mut self,
        session: &str,
        page: &str,
        grown: i64,
        tab: Option<String>,
        limits: &FileLimits,
    ) -> (Vec<String>, Option<String>) {
        let used = self.tick();
        let found = self.sessions.entry(session.to_owned()).or_default();
        found.bytes = found.bytes.saturating_add_signed(grown);
        let previous = std::mem::replace(&mut found.used, used);
        let written = found.pages.entry(page.to_owned()).or_default();
        written.used = used;
        written.bytes = written.bytes.saturating_add_signed(grown);
        if tab.is_some() {
            written.tab = tab;
        }
        let tab = written.tab.clone();
        let mut stale = found.stale(page, Some(&tab), limits.pages_per_tab);
        stale.extend(found.stale(page, None, limits.pages_per_session));
        self.used.remove(&previous);
        self.used.insert(used, session.to_owned());
        self.total = self.total.saturating_add_signed(grown);
        (stale, tab)
    }

    /// Counts `freed` bytes of `session` gone.
    fn shrink(&mut self, session: &str, freed: u64) {
        if let Some(found) = self.sessions.get_mut(session) {
            found.bytes = found.bytes.saturating_sub(freed);
            self.total = self.total.saturating_sub(freed);
        }
    }

    /// Counts `freed` bytes of `page` of `session` gone.
    fn forgot(&mut self, session: &str, page: &str, freed: u64) {
        if let Some(found) = self.sessions.get_mut(session) {
            if let Some(page) = found.pages.get_mut(page) {
                page.bytes = page.bytes.saturating_sub(freed);
            }
            found.bytes = found.bytes.saturating_sub(freed);
            self.total = self.total.saturating_sub(freed);
        }
    }

    fn forget(&mut self, session: &str) {
        if let Some(found) = self.sessions.remove(session) {
            self.used.remove(&found.used);
            self.total = self.total.saturating_sub(found.bytes);
        }
    }
}

impl Use {
    /// Forgets the pages of browser tab `tab`, or of all, written longest ago but `page`, past `limit`: gives them.
    fn stale(&mut self, page: &str, tab: Option<&Option<String>>, limit: usize) -> Vec<String> {
        if self.pages.len() <= limit {
            return Vec::new();
        }
        let mut written: Vec<(u64, String)> = self
            .pages
            .iter()
            .filter(|(_, known)| tab.is_none_or(|tab| known.tab == *tab))
            .map(|(name, known)| (known.used, name.clone()))
            .collect();
        if written.len() <= limit {
            return Vec::new();
        }
        let past = written.len() - limit;
        written.retain(|(_, name)| name != page);
        written.sort();
        written.truncate(past);
        written
            .into_iter()
            .map(|(_, name)| {
                self.pages.remove(&name);
                name
            })
            .collect()
    }

    /// The bytes of its pages of browser tab `tab`.
    fn tab_bytes(&self, tab: &Option<String>) -> u64 {
        self.pages
            .values()
            .filter(|known| known.tab == *tab)
            .map(|known| known.bytes)
            .sum()
    }
}

/// The name of the file or folder at `path`.
fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The name of the folder of `session`: a hash of its id, so no id is ever a path.
pub(super) fn folder(session: &SessionId) -> String {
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
    let written = private_file()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|()| fs::rename(&temporary, path));
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    let after = bytes.len() as u64;
    Ok(i64::try_from(after).unwrap_or(i64::MAX) - i64::try_from(before).unwrap_or(i64::MAX))
}

/// What the head of a version's file holds, and its state.
fn version(bytes: &[u8]) -> io::Result<(Head, &[u8])> {
    let number = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().expect("eight bytes"));
    match bytes {
        [FILE_FORMAT, rest @ ..] if rest.len() >= HEAD - 1 => {
            let (expires, rest) = rest.split_at(8);
            let (stamp, state) = rest.split_at(8);
            Ok((
                Head {
                    expires: number(expires),
                    stamp: number(stamp),
                },
                state,
            ))
        }
        [FIRST_FORMAT, rest @ ..] if rest.len() >= 8 => {
            let (expires, state) = rest.split_at(8);
            Ok((
                Head {
                    expires: number(expires),
                    stamp: 0,
                },
                state,
            ))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a version's file is of no known format",
        )),
    }
}

/// The head of the version's file at `path`: `None` when its format is unknown or it is gone.
fn head(path: &Path) -> io::Result<Option<Head>> {
    let mut head = Vec::with_capacity(HEAD);
    match fs::File::open(path) {
        Ok(file) => file.take(HEAD as u64).read_to_end(&mut head)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(version(&head).ok().map(|(head, _)| head))
}

/// Which of a page's `versions`, by when each was written, is its last: `newest`, else the one written last, by time,
/// then by the stamp of its write.
fn last(versions: &[(SystemTime, PathBuf, u64)], newest: &Path) -> io::Result<Option<usize>> {
    if let Some(at) = versions.iter().position(|(_, path, _)| path == newest) {
        return Ok(Some(at));
    }
    let Some(latest) = versions.iter().map(|(modified, _, _)| *modified).max() else {
        return Ok(None);
    };
    let tied: Vec<usize> = (0..versions.len()).filter(|at| versions[*at].0 == latest).collect();
    if let [only] = tied[..] {
        return Ok(Some(only));
    }
    let mut last = None;
    for at in tied {
        let stamp = head(&versions[at].1)?.map_or(0, |head| head.stamp);
        if last.is_none_or(|(_, highest)| stamp >= highest) {
            last = Some((at, stamp));
        }
    }
    Ok(last.map(|(at, _)| at))
}

/// When the version's file at `path` was written: the stamp of its write, then its time.
fn written(path: &Path, metadata: &fs::Metadata) -> io::Result<(u64, SystemTime)> {
    Ok((head(path)?.map_or(0, |head| head.stamp), metadata.modified()?))
}

fn read_spending(path: &Path) -> io::Result<Option<Spending>> {
    match fs::read(path) {
        Ok(bytes) => Spending::from_bytes(&bytes)
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The browser tab the file at `path` names (#576); none when it is not there, or names none.
fn read_tab(path: &Path) -> io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok().filter(|tab| TabId::parse(tab).is_some())),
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
    match private_folder().create(path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(()),
    }
}

/// Makes the folder `path`, and those it is in, for its owner alone.
pub(super) fn make_root(path: &Path) -> io::Result<()> {
    private_folder().recursive(true).create(path)
}

fn private_folder() -> DirBuilder {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut folder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder
}

/// Options that make a file for its owner alone.
pub(super) fn private_file() -> OpenOptions {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(super) fn failed(doing: &'static str) -> impl FnOnce(io::Error) -> Error {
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

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(
            self.forget_now(key)
                .map_err(failed("cannot remove a page's version from disk")),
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

    fn lists_pages(&self) -> bool {
        true
    }

    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<Vec<Record>>> {
        Box::pin(ready(
            self.pages_now(session)
                .map_err(failed("cannot read a session's pages from disk")),
        ))
    }
}
