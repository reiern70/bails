//! A backing on disk (#568), as Wicket keeps its pages.

use std::collections::{HashMap, HashSet};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::future::ready;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::on_disk::{Sessions, lock};
use super::version_files::{OldPage, read_page};
use super::{
    BackedVersion, Backing, BackingLimits, Found, InstanceId, Record, SessionId, Spending, StateKey, TabId, hex,
    now_millis, random_bytes,
};
use crate::{BoxFuture, Error, Result};

/// The first bytes of a page's file.
const FILE_MAGIC: [u8; 4] = *b"BPF1";

/// The bytes of a record before its head: the lengths of its head, its state and its spending, and their checksum.
const FRAME: usize = 16;

/// What a page's file ends with after its name.
const EXTENSION: &str = "page";

/// The bytes a page's file may hold of records no longer needed before it is written anew without them, or as many as
/// those needed when they are more.
const SLACK: u64 = 16 * 1024;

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
/// by a hash of its id, with a file for each page instance in it (#1679).
///
/// Each version is a record written at the end of its page's file, with the page's spending, its browser tab and which
/// other versions the page keeps. The file is written anew, and renamed into place, once the records it no longer
/// needs take more than 16 KiB and more than the others. The index of the records is in memory: when the backing opens
/// it reads the files, and a record a crash left half written fails its checksum and is dropped. A version it
/// [forgets](Backing::forget) goes from the index at once and from the disk with the page's next write, so a restart
/// before that finds it again.
///
/// Bounded in versions per page, pages per session and bytes, a session's and all of them (#576), so the events of
/// one page never push out the last version of another; and, when set, in pages and bytes per browser tab, so neither
/// do those of one tab push out another's pages. The bytes are those of the records needed.
/// [`clean_up`](Backing::clean_up) removes what expired, and so does opening it, which also writes the pages a version
/// before #1679 left, a file for each of their versions, into files of this form. Its writes and reads are blocking,
/// in the thread that calls them: in the request's, or in [`Queued`](super::Queued)'s writer. For one server: the
/// folder is its own.
#[derive(Debug)]
pub struct FileBacking {
    root: PathBuf,
    limits: FileLimits,
    sessions: Mutex<Sessions<Session>>,
}

/// The pages of a session, each in a file of its folder.
#[derive(Debug)]
struct Session {
    folder: PathBuf,
    /// Whether its folder was removed: a write takes the session anew.
    removed: bool,
    pages: HashMap<u64, Page>,
    /// When its last version was written: see [`Head::written`].
    clock: u64,
}

/// The index of a page's file.
#[derive(Debug)]
struct Page {
    /// The versions kept, by the stamps of their writes, then by when they were written.
    versions: Vec<Entry>,
    /// The last record of the file, whose spending is the page's.
    last: Entry,
    /// The stamp of its spending.
    stamp: u64,
    /// The bytes of its file.
    len: u64,
    /// The browser tab whose event wrote it last (#576).
    tab: Option<String>,
}

/// Where a version's record is, and what the index needs of its head.
#[derive(Clone, Copy, Debug)]
struct Entry {
    version: u32,
    head: u32,
    state: u32,
    spending: u32,
    at: u64,
    expires: u64,
    stamp: u64,
    written: u64,
}

/// The head of a record.
#[derive(Debug, Serialize, Deserialize)]
struct Head {
    version: u32,
    expires: u64,
    /// The stamp of the version's write: higher for a later write of its page.
    stamp: u64,
    /// The stamp of the spending, the highest written to the page.
    spent: u64,
    /// When it was written, in milliseconds since the Unix epoch, but after every other of its session.
    written: u64,
    tab: Option<String>,
    /// The other versions the page keeps.
    kept: Vec<u32>,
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
        let sessions = load(&root)?;
        Ok(Self {
            root,
            limits: FileLimits {
                bytes_per_session: limits.bytes_per_session.min(limits.bytes),
                bytes: limits.bytes,
                pages_per_session: limits.pages_per_session.max(1),
                versions_per_page: limits.versions_per_page.max(1),
                bytes_per_tab: limits.bytes_per_tab,
                pages_per_tab: limits.pages_per_tab.max(1),
            },
            sessions: Mutex::new(sessions),
        })
    }

    /// The folder it keeps the files in.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The bytes of what it keeps, as it counts them; its files may take more, up to twice as many and 16 KiB for each
    /// page.
    pub fn bytes(&self) -> u64 {
        self.sessions().total()
    }

    fn sessions(&self) -> MutexGuard<'_, Sessions<Session>> {
        lock(&self.sessions)
    }

    fn write_now(&self, record: &Record) -> io::Result<()> {
        let name = folder(&record.key.session);
        loop {
            let session = self
                .sessions()
                .get_or_add(&name, || Session::new(self.root.join(&name)));
            let over = {
                let mut written = lock(&session);
                if written.removed {
                    continue;
                }
                let result = written.write(record, &self.limits);
                let total = self.sessions().wrote(&name, &session, written.bytes());
                result?;
                total > self.limits.bytes
            };
            if over {
                self.trim_all(&name);
            }
            return Ok(());
        }
    }

    /// Runs `work` on `session`, unless it keeps nothing of it.
    fn with<T>(&self, session: &SessionId, work: impl FnOnce(&mut Session) -> T) -> Option<T> {
        let name = folder(session);
        let session = self.sessions().get(&name)?;
        let mut found = lock(&session);
        if found.removed {
            return None;
        }
        let before = found.bytes();
        let done = work(&mut found);
        let after = found.bytes();
        if before != after {
            self.sessions().resize(&name, &session, after);
        }
        Some(done)
    }

    /// Removes the folder of `session`, held as `locked`, and forgets it: a write takes a new one.
    fn remove(&self, name: &str, session: &Arc<Mutex<Session>>, locked: &mut Session) -> io::Result<()> {
        let result = if locked.removed {
            Ok(())
        } else {
            locked.removed = true;
            remove_folder(&locked.folder)
        };
        self.sessions().forget(name, session);
        result
    }

    fn remove_now(&self, session: &SessionId) -> io::Result<()> {
        let name = folder(session);
        let found = self.sessions().get(&name);
        found.map_or(Ok(()), |session| self.remove(&name, &session, &mut lock(&session)))
    }

    /// Removes the sessions written longest ago, but `newest`, until all are within their limit.
    fn trim_all(&self, newest: &str) {
        loop {
            let (name, session) = {
                let sessions = self.sessions();
                if sessions.total() <= self.limits.bytes {
                    return;
                }
                let Some(oldest) = sessions.oldest(newest) else {
                    return;
                };
                oldest
            };
            if let Err(error) = self.remove(&name, &session, &mut lock(&session)) {
                tracing::warn!("the files of a session were not removed: {error}");
            }
        }
    }

    /// Removes the versions that expired, the pages left with none and the sessions left with none.
    fn clean_up_now(&self) -> io::Result<()> {
        let now = now_millis();
        let sessions = self.sessions().all();
        for (name, session) in sessions {
            let mut locked = lock(&session);
            locked.expire(now)?;
            if locked.pages.is_empty() {
                self.remove(&name, &session, &mut locked)?;
            } else {
                self.sessions().resize(&name, &session, locked.bytes());
            }
        }
        Ok(())
    }
}

/// The sessions whose folders are in `root`, without what expired.
fn load(root: &Path) -> io::Result<Sessions<Session>> {
    let now = now_millis();
    let mut found = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.len() != 32 || !name.bytes().all(|byte| byte.is_ascii_hexdigit()) || !entry.file_type()?.is_dir() {
            continue;
        }
        let mut session = Session::load(entry.path())?;
        session.expire(now)?;
        if session.pages.is_empty() {
            remove_folder(&session.folder)?;
        } else {
            found.push((session.clock, name, session));
        }
    }
    found.sort_by_key(|(written, _, _)| *written);
    let mut sessions = Sessions::default();
    for (_, name, session) in found {
        let bytes = session.bytes();
        sessions.add(name, session, bytes);
    }
    Ok(sessions)
}

impl Session {
    fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            removed: false,
            pages: HashMap::new(),
            clock: 0,
        }
    }

    /// The session whose files are in `folder`; what is being written there was left by a crash, and goes.
    fn load(folder: PathBuf) -> io::Result<Self> {
        let mut session = Self::new(folder);
        let mut old = Vec::new();
        for entry in fs::read_dir(&session.folder)? {
            let entry = entry?;
            let path = entry.path();
            let instance = path
                .file_stem()
                .and_then(|name| name.to_str())
                .and_then(|name| u64::from_str_radix(name, 16).ok());
            if entry.file_type()?.is_dir() {
                old.extend(instance.map(|instance| (instance, path)));
                continue;
            }
            let is_page = path.extension().is_some_and(|extension| extension == EXTENSION);
            let page = match instance {
                Some(instance) if is_page => Page::load(&path)?.map(|page| (instance, page)),
                _ => None,
            };
            match page {
                Some((instance, page)) => {
                    session.clock = session.clock.max(page.last.written);
                    session.pages.insert(instance, page);
                }
                None => remove(&path)?,
            }
        }
        for (instance, path) in old {
            // A crash may have left the folder of a page written again already.
            if !session.pages.contains_key(&instance) {
                session.adopt(instance, read_page(&path)?)?;
            }
            remove_folder(&path)?;
        }
        Ok(session)
    }

    /// Writes the versions of `old` in the file of the page `instance`.
    fn adopt(&mut self, instance: u64, old: OldPage) -> io::Result<()> {
        let spending = old.spending.to_bytes();
        for version in old.versions {
            let head = Head {
                version: version.version,
                expires: version.expires,
                stamp: version.stamp,
                spent: old.spending.stamp,
                written: version.written,
                tab: old.tab.clone(),
                kept: Vec::new(),
            };
            self.append(instance, head, &version.state, &spending, usize::MAX)?;
            self.clock = self.clock.max(version.written);
        }
        Ok(())
    }

    fn path(&self, instance: u64) -> PathBuf {
        self.folder.join(format!("{instance:016x}.{EXTENSION}"))
    }

    fn bytes(&self) -> u64 {
        self.pages.values().map(Page::bytes).sum()
    }

    fn write(&mut self, record: &Record, limits: &FileLimits) -> io::Result<()> {
        let instance = record.key.instance.0;
        let mut spending = None;
        let mut spent = record.spending.stamp;
        if let Some(page) = self.pages.get(&instance).filter(|page| page.stamp > spent) {
            spending = page.spending(&self.path(instance))?;
            if spending.is_some() {
                spent = page.stamp;
            }
        }
        let known = self.pages.get(&instance).and_then(|page| page.tab.as_ref());
        self.clock = now_millis().max(self.clock + 1);
        let head = Head {
            version: record.key.version,
            expires: record.expires,
            stamp: record.spending.stamp,
            spent,
            written: self.clock,
            tab: record
                .key
                .tab
                .as_ref()
                .map(|tab| tab.as_str().to_owned())
                .or_else(|| known.cloned()),
            kept: Vec::new(),
        };
        let spending = spending.unwrap_or_else(|| record.spending.to_bytes());
        self.append(instance, head, &record.state, &spending, limits.versions_per_page)?;
        self.trim(instance, limits)
    }

    /// Writes a version at the end of the file of the page `instance`, which then keeps at most `most` versions; or
    /// writes the file anew, with those kept alone, when too much of it is no longer needed.
    fn append(&mut self, instance: u64, mut head: Head, state: &[u8], spending: &[u8], most: usize) -> io::Result<()> {
        let path = self.path(instance);
        let known = self.pages.get(&instance);
        let mut kept: Vec<Entry> = known.map(|page| page.versions.clone()).unwrap_or_default();
        kept.retain(|entry| entry.version != head.version);
        kept.drain(..(kept.len() + 1).saturating_sub(most));
        head.kept = kept.iter().map(|entry| entry.version).collect();

        let mut bytes = Vec::with_capacity(FRAME + 128 + state.len() + spending.len());
        let mut entry = push(&mut bytes, &head, state, spending)?;
        let needed = kept.iter().map(Entry::bytes).sum::<u64>() + entry.size();
        let end = known.map(|page| page.len);
        entry.at = match end {
            Some(end) if end + entry.size() - needed <= needed.max(SLACK) && write_end(&path, end, &bytes)? => end,
            _ => {
                let (mut whole, moved) = rewrite(&path, &kept, None)?;
                kept = moved;
                let at = whole.len() as u64;
                whole.append(&mut bytes);
                self.replace(&path, &whole, end.is_none())?;
                at
            }
        };
        let place = kept.partition_point(|other| other.order() <= entry.order());
        // Exactly: there is an index for each page on disk.
        kept.reserve_exact(1);
        kept.insert(place, entry);
        self.pages.insert(
            instance,
            Page {
                versions: kept,
                last: entry,
                stamp: head.spent,
                len: entry.at + entry.size(),
                tab: head.tab,
            },
        );
        Ok(())
    }

    /// Writes `bytes` to `path` whole: a `new` file at once, as one that is not whole counts for nothing, another through
    /// a file renamed into place.
    fn replace(&self, path: &Path, bytes: &[u8], new: bool) -> io::Result<()> {
        let written = if new {
            path.to_owned()
        } else {
            self.folder.join(format!("t{}", hex(&random_bytes::<8>())))
        };
        let create = || private_file().write(true).create(true).truncate(true).open(&written);
        let result = create()
            .or_else(|error| {
                if error.kind() != io::ErrorKind::NotFound {
                    return Err(error);
                }
                // Never the root again: a backing whose folder went writes nothing.
                make_folder(&self.folder)?;
                create()
            })
            .and_then(|mut file| file.write_all(bytes))
            .and_then(|()| if new { Ok(()) } else { fs::rename(&written, path) });
        if result.is_err() {
            let _ = fs::remove_file(&written);
        }
        result
    }

    /// Lets go of pages and versions until the session is within `limits`, but of the last version of `newest`.
    fn trim(&mut self, newest: u64, limits: &FileLimits) -> io::Result<()> {
        let tab = self.pages.get(&newest).and_then(|page| page.tab.clone());
        if limits.pages_per_tab < limits.pages_per_session {
            self.trim_pages(newest, Some(&tab), limits.pages_per_tab)?;
        }
        self.trim_pages(newest, None, limits.pages_per_session)?;
        if limits.bytes_per_tab < limits.bytes_per_session {
            self.trim_bytes(newest, Some(&tab), limits.bytes_per_tab)?;
        }
        self.trim_bytes(newest, None, limits.bytes_per_session)
    }

    /// The pages of browser tab `tab`, or all.
    fn pages_of(&self, tab: Option<&Option<String>>) -> impl Iterator<Item = (u64, &Page)> {
        self.pages
            .iter()
            .filter(move |(_, page)| tab.is_none_or(|tab| page.tab == *tab))
            .map(|(instance, page)| (*instance, page))
    }

    /// The pages of browser tab `tab`, or all, but `newest`, the one written longest ago first.
    fn oldest_pages(&self, newest: u64, tab: Option<&Option<String>>) -> Vec<u64> {
        let mut pages: Vec<_> = self
            .pages_of(tab)
            .filter(|(instance, _)| *instance != newest)
            .map(|(instance, page)| (page.last.written, instance))
            .collect();
        pages.sort_unstable();
        pages.into_iter().map(|(_, instance)| instance).collect()
    }

    fn trim_pages(&mut self, newest: u64, tab: Option<&Option<String>>, most: usize) -> io::Result<()> {
        if self.pages.len() <= most {
            return Ok(());
        }
        let past = self.pages_of(tab).count().saturating_sub(most);
        for instance in self.oldest_pages(newest, tab).into_iter().take(past) {
            self.remove_page(instance)?;
        }
        Ok(())
    }

    /// Lets go of the versions written longest ago but each page's last, then of the pages written longest ago.
    fn trim_bytes(&mut self, newest: u64, tab: Option<&Option<String>>, most: u64) -> io::Result<()> {
        let mut bytes: u64 = self.pages_of(tab).map(|(_, page)| page.bytes()).sum();
        if bytes <= most {
            return Ok(());
        }
        let mut older = Vec::new();
        for (instance, page) in self.pages_of(tab) {
            let last = page.versions.iter().map(|entry| entry.written).max();
            older.extend(
                page.versions
                    .iter()
                    .filter(|entry| Some(entry.written) != last)
                    .map(|entry| (entry.written, instance, entry.version)),
            );
        }
        older.sort_unstable();
        let mut trimmed = HashSet::new();
        for (_, instance, version) in older {
            if bytes <= most {
                break;
            }
            if let Some(page) = self.pages.get_mut(&instance) {
                bytes = bytes.saturating_sub(page.forget(version));
                trimmed.insert(instance);
            }
        }
        for instance in self.oldest_pages(newest, tab) {
            if bytes <= most {
                break;
            }
            bytes = bytes.saturating_sub(self.pages.get(&instance).map_or(0, Page::bytes));
            self.remove_page(instance)?;
        }
        trimmed.into_iter().try_for_each(|instance| self.shrink(instance))
    }

    /// Writes the file of the page `instance` anew when too much of it is no longer needed.
    fn shrink(&mut self, instance: u64) -> io::Result<()> {
        let path = self.path(instance);
        let Some(page) = self.pages.get(&instance) else {
            return Ok(());
        };
        let mut kept = page.versions.clone();
        let forgotten = !page.keeps_last();
        if forgotten {
            kept.push(page.last);
        }
        let needed = kept.iter().map(Entry::bytes).sum::<u64>() + u64::from(page.last.spending);
        if page.len.saturating_sub(needed) <= needed.max(SLACK) {
            return Ok(());
        }
        let (bytes, mut moved) = rewrite(&path, &kept, Some(page.last.at))?;
        let Some(last) = moved.iter().max_by_key(|entry| entry.at).copied() else {
            return Ok(());
        };
        // Without its last record the page has no spending: it stays as it is.
        if last.written != page.last.written {
            return Ok(());
        }
        if forgotten {
            moved.retain(|entry| entry.at != last.at);
        }
        self.replace(&path, &bytes, false)?;
        if let Some(page) = self.pages.get_mut(&instance) {
            page.versions = moved;
            page.last = last;
            page.len = bytes.len() as u64;
        }
        Ok(())
    }

    fn remove_page(&mut self, instance: u64) -> io::Result<()> {
        self.pages.remove(&instance);
        remove(&self.path(instance))
    }

    /// Lets go of the versions that expired by `now`, and removes the pages left with none.
    fn expire(&mut self, now: u64) -> io::Result<()> {
        let mut expired = Vec::new();
        for (instance, page) in &mut self.pages {
            let before = page.versions.len();
            page.versions.retain(|entry| entry.expires > now);
            if page.versions.len() < before || page.versions.is_empty() {
                expired.push((*instance, page.versions.is_empty()));
            }
        }
        for (instance, gone) in expired {
            if gone {
                self.remove_page(instance)?;
            } else {
                self.shrink(instance)?;
            }
        }
        Ok(())
    }

    fn read(&self, key: &StateKey) -> io::Result<Found> {
        let Some(page) = self.pages.get(&key.instance.0) else {
            return Ok(Found::default());
        };
        let Some(mut file) = open(&self.path(key.instance.0))? else {
            return Ok(Found::default());
        };
        let entry = page
            .versions
            .iter()
            .find(|entry| entry.version == key.version && entry.expires > now_millis());
        let mut found = Found::default();
        let last = read_at(&mut file, &page.last)?;
        let (state, spending) = whole(&last)?;
        found.spending = Some(read_spending(spending)?);
        if let Some(entry) = entry {
            let state = if entry.at == page.last.at {
                Bytes::copy_from_slice(state)
            } else {
                Bytes::copy_from_slice(whole(&read_at(&mut file, entry)?)?.0)
            };
            found.version = Some(BackedVersion {
                state,
                expires: entry.expires,
            });
        }
        Ok(found)
    }

    /// Every version that did not expire, each page's in the order of the stamps of their writes (#578).
    fn records(&self, session: &SessionId) -> io::Result<Vec<Record>> {
        let now = now_millis();
        let mut records = Vec::new();
        for (instance, page) in &self.pages {
            let Some(mut file) = open(&self.path(*instance))? else {
                continue;
            };
            let spending = read_spending(whole(&read_at(&mut file, &page.last)?)?.1)?;
            let tab = page.tab.as_deref().and_then(TabId::parse);
            let first = records.len();
            for entry in page.versions.iter().filter(|entry| entry.expires > now) {
                records.push(Record {
                    key: StateKey {
                        session: session.clone(),
                        instance: InstanceId(*instance),
                        version: entry.version,
                        tab: tab.clone(),
                    },
                    state: Bytes::copy_from_slice(whole(&read_at(&mut file, entry)?)?.0),
                    expires: entry.expires,
                    spending: Spending {
                        stamp: entry.stamp,
                        ..spending.clone()
                    },
                });
            }
            records[first..].sort_by_key(|record| (record.spending.stamp, record.key.version));
        }
        Ok(records)
    }
}

impl Page {
    /// The page whose file is at `path`: `None` when it holds no whole record.
    fn load(path: &Path) -> io::Result<Option<Self>> {
        let bytes = fs::read(path)?;
        if !bytes.starts_with(&FILE_MAGIC) {
            return Ok(None);
        }
        let mut page: Option<Self> = None;
        let mut at = FILE_MAGIC.len();
        while let Some((head, entry)) = parse(&bytes[at..]) {
            let entry = Entry { at: at as u64, ..entry };
            at += FRAME + (entry.head + entry.state + entry.spending) as usize;
            let mut versions = page.map(|page| page.versions).unwrap_or_default();
            versions.retain(|other| other.version != entry.version && head.kept.contains(&other.version));
            let place = versions.partition_point(|other| other.order() <= entry.order());
            versions.insert(place, entry);
            page = Some(Self {
                versions,
                last: entry,
                stamp: head.spent,
                len: at as u64,
                tab: head.tab.filter(|tab| TabId::parse(tab).is_some()),
            });
        }
        if page.is_some() && at < bytes.len() {
            private_file().write(true).open(path)?.set_len(at as u64)?;
        }
        Ok(page)
    }

    /// The bytes its file needs: of its versions, and of its last record, which holds its spending.
    fn bytes(&self) -> u64 {
        let versions: u64 = self.versions.iter().map(Entry::bytes).sum();
        let last = if self.keeps_last() { 0 } else { FRAME as u64 };
        versions + last + u64::from(self.last.spending)
    }

    /// Whether the version of its last record was not forgotten.
    fn keeps_last(&self) -> bool {
        self.versions.iter().any(|entry| entry.at == self.last.at)
    }

    /// The bytes of its spending, from its file at `path`; `None` when that is gone.
    fn spending(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        let Some(mut file) = open(path)? else {
            return Ok(None);
        };
        Ok(Some(whole(&read_at(&mut file, &self.last)?)?.1.to_vec()))
    }

    /// Lets go of `version`: gives the bytes it took.
    fn forget(&mut self, version: u32) -> u64 {
        let before = self.bytes();
        self.versions.retain(|entry| entry.version != version);
        before.saturating_sub(self.bytes())
    }
}

impl Entry {
    /// The bytes of its record but its spending, which only a page's last record needs.
    fn bytes(&self) -> u64 {
        FRAME as u64 + u64::from(self.head) + u64::from(self.state)
    }

    /// The bytes of its record.
    fn size(&self) -> u64 {
        self.bytes() + u64::from(self.spending)
    }

    fn order(&self) -> (u64, u64) {
        (self.stamp, self.written)
    }
}

/// Adds a record to `bytes`: gives its entry, as if they started the file.
fn push(bytes: &mut Vec<u8>, head: &Head, state: &[u8], spending: &[u8]) -> io::Result<Entry> {
    let entry = Entry {
        version: head.version,
        head: 0,
        state: length(state)?,
        spending: length(spending)?,
        at: bytes.len() as u64,
        expires: head.expires,
        stamp: head.stamp,
        written: head.written,
    };
    let head = postcard::to_extend(head, Vec::new()).map_err(invalid)?;
    push_raw(bytes, &head, state, spending)?;
    Ok(Entry {
        head: length(&head)?,
        ..entry
    })
}

fn push_raw(bytes: &mut Vec<u8>, head: &[u8], state: &[u8], spending: &[u8]) -> io::Result<()> {
    let mut lengths = [0; 12];
    lengths[..4].copy_from_slice(&length(head)?.to_le_bytes());
    lengths[4..8].copy_from_slice(&length(state)?.to_le_bytes());
    lengths[8..].copy_from_slice(&length(spending)?.to_le_bytes());
    let mut sum = crc32fast::Hasher::new();
    for part in [&lengths[..], head, state, spending] {
        sum.update(part);
    }
    bytes.extend_from_slice(&lengths);
    bytes.extend_from_slice(&sum.finalize().to_le_bytes());
    bytes.extend_from_slice(head);
    bytes.extend_from_slice(state);
    bytes.extend_from_slice(spending);
    Ok(())
}

fn length(bytes: &[u8]) -> io::Result<u32> {
    u32::try_from(bytes.len()).map_err(|_| invalid("a version of 4 GiB or more is not kept"))
}

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

/// The parts of the record `bytes` start with, its head, its state and its spending, unless its checksum fails.
fn parts(bytes: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let number = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (head, state, spending) = (number(0)? as usize, number(4)? as usize, number(8)? as usize);
    let sum = number(12)?;
    let size = head.checked_add(state)?.checked_add(spending)?;
    let body = bytes[FRAME..].get(..size)?;
    let mut found = crc32fast::Hasher::new();
    found.update(&bytes[..12]);
    found.update(body);
    if found.finalize() != sum {
        return None;
    }
    let (head, rest) = body.split_at(head);
    let (state, spending) = rest.split_at(state);
    Some((head, state, spending))
}

/// The head of the record `bytes` start with and its entry, as if they started the file; `None` when it is not whole.
fn parse(bytes: &[u8]) -> Option<(Head, Entry)> {
    let (head, state, spending) = parts(bytes)?;
    let read: Head = postcard::from_bytes(head).ok()?;
    let entry = Entry {
        version: read.version,
        head: length(head).ok()?,
        state: length(state).ok()?,
        spending: length(spending).ok()?,
        at: 0,
        expires: read.expires,
        stamp: read.stamp,
        written: read.written,
    };
    Some((read, entry))
}

/// The state and the spending of the record `bytes` are.
fn whole(bytes: &[u8]) -> io::Result<(&[u8], &[u8])> {
    parts(bytes)
        .map(|(_, state, spending)| (state, spending))
        .ok_or_else(|| invalid("a version's record on disk is not whole"))
}

/// A page's file with the records `kept` of the one at `path` alone, and their entries there: each without its
/// spending, but the one at `last`, when there is one. Those that file no longer holds whole are left out.
fn rewrite(path: &Path, kept: &[Entry], last: Option<u64>) -> io::Result<(Vec<u8>, Vec<Entry>)> {
    let mut bytes = FILE_MAGIC.to_vec();
    let mut moved = Vec::with_capacity(kept.len());
    let Some(mut file) = open(path)? else {
        return Ok((bytes, moved));
    };
    let mut kept = kept.to_vec();
    kept.sort_unstable_by_key(|entry| entry.at);
    for entry in kept {
        let record = match read_at(&mut file, &entry) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => continue,
            record => record?,
        };
        let Some((head, state, spending)) = parts(&record) else {
            continue;
        };
        let spending = if last == Some(entry.at) { spending } else { &[] };
        moved.push(Entry {
            at: bytes.len() as u64,
            spending: length(spending)?,
            ..entry
        });
        push_raw(&mut bytes, head, state, spending)?;
    }
    moved.sort_by_key(Entry::order);
    Ok((bytes, moved))
}

/// Writes `bytes` at `at`, the end of the file at `path`: `false` when the file is gone.
fn write_end(path: &Path, at: u64, bytes: &[u8]) -> io::Result<bool> {
    let mut file = match private_file().write(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    file.seek(SeekFrom::Start(at))?;
    file.write_all(bytes)?;
    Ok(true)
}

/// The file at `path`, to read; `None` when it is gone.
fn open(path: &Path) -> io::Result<Option<File>> {
    match File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The bytes of the record of `entry`.
fn read_at(file: &mut File, entry: &Entry) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; usize::try_from(entry.size()).map_err(invalid)?];
    file.seek(SeekFrom::Start(entry.at))?;
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_spending(bytes: &[u8]) -> io::Result<Spending> {
    Spending::from_bytes(bytes).map_err(invalid)
}

/// The name of the folder of `session`: a hash of its id, so no id is ever a path.
pub(super) fn folder(session: &SessionId) -> String {
    hex(&Sha256::digest(session.as_str().as_bytes())[..16])
}

/// Removes the file at `path`, unless it is gone.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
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
            self.with(&key.session, |session| session.read(key))
                .unwrap_or_else(|| Ok(Found::default()))
                .map_err(failed("cannot read a page's version from disk")),
        ))
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.with(&key.session, |session| {
            if let Some(page) = session.pages.get_mut(&key.instance.0) {
                page.forget(key.version);
            }
        });
        Box::pin(ready(Ok(())))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(
            self.remove_now(session)
                .map_err(failed("cannot remove a session's pages from disk")),
        ))
    }

    fn clean_up(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(ready(
            self.clean_up_now().map_err(failed("cannot clean up the pages on disk")),
        ))
    }

    fn lists_pages(&self) -> bool {
        true
    }

    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<Vec<Record>>> {
        Box::pin(ready(
            self.with(session, |found| found.records(session))
                .unwrap_or_else(|| Ok(Vec::new()))
                .map_err(failed("cannot read a session's pages from disk")),
        ))
    }
}
