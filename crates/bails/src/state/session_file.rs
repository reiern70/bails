//! A backing on disk that keeps the pages of a session in one file (#575), as Wicket's disk store does.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File};
use std::future::ready;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::Bytes;

use super::file::{failed, folder, make_root, private_file};
use super::{
    BackedVersion, Backing, FileLimits, Found, InstanceId, Record, SessionId, Spending, StateKey, TabId, now_millis,
};
use crate::{BoxFuture, Result};

/// The first bytes of a session's file.
const FILE_MAGIC: [u8; 4] = *b"BSF1";

/// The first bytes of a record.
const RECORD_MAGIC: [u8; 4] = *b"BSR1";

/// The bytes of a file's head: its magic, where its records are and their checksum.
const FILE_HEAD: usize = 36;

/// Where the records of a file start.
const START: u64 = 64;

/// The bytes of a record's head, before its browser tab, its spending and its state.
const RECORD_HEAD: usize = 64;

/// Keeps the versions of the pages of each session in one file (#575), as Wicket's disk store does: a ring of at most
/// [`bytes_per_session`](FileLimits::bytes_per_session) bytes, in a folder of the application's, named by a hash of
/// the session's id.
///
/// Each version is a record written after the last, with its page's spending and the browser tab whose event wrote it
/// (#576); a full ring starts over at its beginning and overwrites the records written longest ago, whatever their
/// page or tab, unlike [`FileBacking`](super::FileBacking), which keeps the last version of each page apart. The index
/// of the records is in memory: when the backing opens, it reads the files and checks each record's checksums, so a
/// record a crash left half written is dropped. Bounded in pages per session, versions per page, pages and bytes per
/// browser tab and bytes of all sessions as [`FileBacking`](super::FileBacking) is: the versions it lets go of by
/// these limits are no longer found, but their records keep their room in the ring until it overwrites them, so the
/// bytes of a tab bound what it keeps, not what its events overwrite of another tab's. A version it
/// [forgets](Backing::forget) goes from the index alone: its record keeps its room, and a restart finds it again until
/// the ring overwrites it. [`clean_up`](Backing::clean_up) removes the files whose versions all expired. The folder
/// and the files are their owner's alone. Its writes and reads are blocking, in the thread that calls them. For one
/// server: the folder is its own.
#[derive(Debug)]
pub struct SessionFileBacking {
    root: PathBuf,
    limits: FileLimits,
    sessions: Mutex<Sessions>,
}

/// The sessions' files, the bytes each takes, and which was written longest ago.
#[derive(Debug, Default)]
struct Sessions {
    files: HashMap<String, Slot>,
    /// The sessions by when they were last written, oldest first.
    used: BTreeMap<u64, String>,
    total: u64,
    clock: u64,
}

#[derive(Debug)]
struct Slot {
    ring: Arc<Mutex<Ring>>,
    bytes: u64,
    used: u64,
}

/// A session's file and the index of its records.
#[derive(Debug)]
struct Ring {
    path: PathBuf,
    /// Whether its file was removed: a write takes the session's file again.
    removed: bool,
    len: u64,
    bounds: Bounds,
    /// The sequence number of the last record written.
    seq: u64,
    /// The records in the file, the one written longest ago first.
    records: VecDeque<Entry>,
    /// The sequence number of each version kept, by its page and number.
    keys: HashMap<(u64, u32), u64>,
    pages: HashMap<u64, Page>,
}

/// Where the records of a file are: from `tail` to `end`, then from [`START`] to `head` when the ring started over;
/// from `tail` to `head` when `end` is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    tail: u64,
    end: u64,
    head: u64,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    seq: u64,
    at: u64,
    size: u64,
    instance: u64,
    version: u32,
    expires: u64,
    /// Whether it is the version of its key kept.
    live: bool,
}

#[derive(Debug, Default)]
struct Page {
    /// The versions kept, with the sequence numbers of their records, the one written longest ago first.
    versions: Vec<(u32, u64)>,
    /// The sequence number of its last record, which holds its spending.
    last: u64,
    /// The stamp of its spending.
    stamp: u64,
    /// The bytes of the records of its versions kept.
    bytes: u64,
    /// The browser tab whose event wrote it last (#576).
    tab: Option<String>,
}

/// What the head of a record holds.
#[derive(Clone, Copy, Debug)]
struct Head {
    seq: u64,
    instance: u64,
    version: u32,
    expires: u64,
    stamp: u64,
    spending: u32,
    state: u32,
    spending_sum: u32,
    state_sum: u32,
    /// The bytes of the id of the browser tab whose event wrote it (#576), none when none did.
    tab: u8,
}

impl SessionFileBacking {
    /// The backing in the folder `root`, made when it is not there, with the [default limits](FileLimits::default);
    /// what expired in it is removed.
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        Self::with_limits(root, FileLimits::default())
    }

    /// The backing in the folder `root`, with `limits`: a session's bytes at most all's.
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
            sessions: Mutex::default(),
        };
        backing.load()?;
        Ok(backing)
    }

    /// The folder it keeps the files in.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The bytes its files take, as it counts them.
    pub fn bytes(&self) -> u64 {
        self.sessions().total
    }

    fn sessions(&self) -> MutexGuard<'_, Sessions> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The ring of the session whose file is `name`, made when it has none.
    fn ring(&self, name: &str) -> Arc<Mutex<Ring>> {
        let mut sessions = self.sessions();
        let sessions = &mut *sessions;
        if let Some(slot) = sessions.files.get(name) {
            return Arc::clone(&slot.ring);
        }
        let ring = Arc::new(Mutex::new(Ring::new(self.root.join(name))));
        sessions.clock += 1;
        sessions.used.insert(sessions.clock, name.to_owned());
        sessions.files.insert(
            name.to_owned(),
            Slot {
                ring: Arc::clone(&ring),
                bytes: 0,
                used: sessions.clock,
            },
        );
        ring
    }

    fn found(&self, name: &str) -> Option<Arc<Mutex<Ring>>> {
        self.sessions().files.get(name).map(|slot| Arc::clone(&slot.ring))
    }

    fn write_now(&self, record: &Record) -> io::Result<()> {
        let name = folder(&record.key.session);
        loop {
            let ring = self.ring(&name);
            let over = {
                let mut written = lock(&ring);
                if written.removed {
                    continue;
                }
                written.write(record, &self.limits)?;
                self.sessions().wrote(&name, &ring, written.len) > self.limits.bytes
            };
            if over {
                self.trim_all(&name);
            }
            return Ok(());
        }
    }

    fn read_now(&self, key: &StateKey) -> io::Result<Found> {
        let Some(ring) = self.found(&folder(&key.session)) else {
            return Ok(Found::default());
        };
        let ring = lock(&ring);
        if ring.removed {
            return Ok(Found::default());
        }
        ring.read(key)
    }

    fn forget_now(&self, key: &StateKey) {
        if let Some(ring) = self.found(&folder(&key.session)) {
            lock(&ring).forget(key.instance.0, key.version);
        }
    }

    fn pages_now(&self, session: &SessionId) -> io::Result<Vec<Record>> {
        let Some(ring) = self.found(&folder(session)) else {
            return Ok(Vec::new());
        };
        let ring = lock(&ring);
        if ring.removed {
            return Ok(Vec::new());
        }
        ring.pages(session)
    }

    fn remove_now(&self, session: &SessionId) -> io::Result<()> {
        let name = folder(session);
        match self.found(&name) {
            Some(ring) => self.remove_ring(&name, &ring),
            None => Ok(()),
        }
    }

    /// Removes the file of `ring`, the session's whose file is `name`, and forgets it.
    fn remove_ring(&self, name: &str, ring: &Arc<Mutex<Ring>>) -> io::Result<()> {
        self.remove_locked(name, ring, &mut lock(ring))
    }

    /// Removes the file of `ring`, held as `locked`, and forgets it: a write takes a new one.
    fn remove_locked(&self, name: &str, ring: &Arc<Mutex<Ring>>, locked: &mut Ring) -> io::Result<()> {
        let result = if locked.removed {
            Ok(())
        } else {
            locked.removed = true;
            remove(&locked.path)
        };
        self.sessions().forget(name, ring);
        result
    }

    /// Removes the sessions written longest ago, but `newest`, until all are within their limit.
    fn trim_all(&self, newest: &str) {
        loop {
            let (name, ring) = {
                let sessions = self.sessions();
                if sessions.total <= self.limits.bytes {
                    return;
                }
                let Some(name) = sessions.used.values().find(|name| *name != newest) else {
                    return;
                };
                (name.clone(), Arc::clone(&sessions.files[name].ring))
            };
            if let Err(error) = self.remove_ring(&name, &ring) {
                tracing::warn!("the file of a session was not removed: {error}");
            }
        }
    }

    /// Lets go of the versions that expired, and removes the files left with none.
    fn clean_up_now(&self) -> io::Result<()> {
        let now = now_millis();
        let rings: Vec<_> = self
            .sessions()
            .files
            .iter()
            .map(|(name, slot)| (name.clone(), Arc::clone(&slot.ring)))
            .collect();
        for (name, ring) in rings {
            let mut locked = lock(&ring);
            locked.prune(now);
            if locked.pages.is_empty() {
                self.remove_locked(&name, &ring, &mut locked)?;
            }
        }
        Ok(())
    }

    /// Reads the files in the folder: indexes the records whole and not expired, and removes the files left with none.
    fn load(&self) -> io::Result<()> {
        let now = now_millis();
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let metadata = entry.metadata()?;
            if !metadata.is_file() || name.len() != 32 || !name.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                continue;
            }
            let path = entry.path();
            let bytes = fs::read(&path)?;
            match Ring::load(path.clone(), &bytes, &self.limits, now) {
                Some(ring) => found.push((metadata.modified()?, name, ring)),
                None => {
                    remove(&path)?;
                }
            }
        }
        found.sort_by_key(|(modified, _, _)| *modified);
        let mut sessions = Sessions::default();
        for (_, name, ring) in found {
            sessions.clock += 1;
            sessions.total += ring.len;
            sessions.used.insert(sessions.clock, name.clone());
            sessions.files.insert(
                name,
                Slot {
                    bytes: ring.len,
                    ring: Arc::new(Mutex::new(ring)),
                    used: sessions.clock,
                },
            );
        }
        *self.sessions() = sessions;
        Ok(())
    }
}

impl Sessions {
    /// Counts the `len` bytes of the file of `ring`, written now: gives the bytes of all.
    fn wrote(&mut self, name: &str, ring: &Arc<Mutex<Ring>>, len: u64) -> u64 {
        self.clock += 1;
        if let Some(slot) = self.files.get_mut(name).filter(|slot| Arc::ptr_eq(&slot.ring, ring)) {
            self.total = self.total.saturating_sub(slot.bytes).saturating_add(len);
            slot.bytes = len;
            self.used.remove(&slot.used);
            slot.used = self.clock;
            self.used.insert(self.clock, name.to_owned());
        }
        self.total
    }

    fn forget(&mut self, name: &str, ring: &Arc<Mutex<Ring>>) {
        if self.files.get(name).is_some_and(|slot| Arc::ptr_eq(&slot.ring, ring)) {
            let slot = self.files.remove(name).expect("the slot was just found");
            self.used.remove(&slot.used);
            self.total = self.total.saturating_sub(slot.bytes);
        }
    }
}

impl Ring {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            removed: false,
            len: 0,
            bounds: Bounds {
                tail: START,
                end: 0,
                head: START,
            },
            seq: 0,
            records: VecDeque::new(),
            keys: HashMap::new(),
            pages: HashMap::new(),
        }
    }

    /// The ring the file at `path` holds, as `bytes`; `None` when it holds no version kept.
    fn load(path: PathBuf, bytes: &[u8], limits: &FileLimits, now: u64) -> Option<Self> {
        let bounds = Bounds::parse(bytes)?;
        let mut ring = Self::new(path);
        ring.len = bytes.len() as u64;
        let (end, head) = if bounds.end == 0 {
            (0, ring.replay(bytes, bounds.tail, bounds.head, limits))
        } else {
            let end = ring.replay(bytes, bounds.tail, bounds.end, limits);
            let wrapped = !ring.records.is_empty();
            let head = ring.replay(bytes, START, bounds.head, limits);
            (if wrapped { end } else { 0 }, head)
        };
        ring.bounds = Bounds {
            tail: ring.records.front().map_or(START, |entry| entry.at),
            end,
            head,
        };
        ring.prune(now);
        (!ring.pages.is_empty()).then_some(ring)
    }

    /// Indexes the records whole in `bytes` from `from` to `to`, each written after the last: gives where the last
    /// ends.
    fn replay(&mut self, bytes: &[u8], from: u64, to: u64, limits: &FileLimits) -> u64 {
        let mut at = from;
        while at < to {
            let Some(record) = usize::try_from(at).ok().and_then(|at| bytes.get(at..)) else {
                break;
            };
            let Some(head) = Head::parse(record) else {
                break;
            };
            let size = head.size();
            if at + size > to || head.seq <= self.seq || !head.whole(record) {
                break;
            }
            self.seq = head.seq;
            self.add(head.entry(at), head.stamp, head.tab(record), limits);
            at += size;
        }
        at
    }

    fn position(&self, seq: u64) -> Option<usize> {
        self.records.binary_search_by_key(&seq, |entry| entry.seq).ok()
    }

    fn entry(&self, seq: u64) -> io::Result<Entry> {
        self.position(seq)
            .map(|at| self.records[at])
            .ok_or_else(|| invalid("a record the index names is not in its session's file"))
    }

    /// Marks the record `seq` as no version kept.
    fn kill(&mut self, seq: u64) {
        if let Some(at) = self.position(seq) {
            let entry = &mut self.records[at];
            if entry.live {
                entry.live = false;
                if let Some(page) = self.pages.get_mut(&entry.instance) {
                    page.bytes = page.bytes.saturating_sub(entry.size);
                }
            }
        }
    }

    /// Lets go of the version `version` of the page `instance`, kept in the record `seq`.
    fn let_go(&mut self, instance: u64, version: u32, seq: u64) {
        if self.keys.get(&(instance, version)) == Some(&seq) {
            self.keys.remove(&(instance, version));
        }
        if let Some(page) = self.pages.get_mut(&instance) {
            page.versions.retain(|(_, kept)| *kept != seq);
        }
        self.kill(seq);
    }

    /// Lets go of the version `version` of the page `instance`, when it keeps it.
    fn forget(&mut self, instance: u64, version: u32) {
        if let Some(&seq) = self.keys.get(&(instance, version)) {
            self.let_go(instance, version, seq);
        }
    }

    /// Indexes `entry`, written last, of a page whose spending is of `stamp`, by an event of browser tab `tab` or of
    /// none, which leaves the page in its tab; lets go of the versions and the pages past their limits.
    fn add(&mut self, entry: Entry, stamp: u64, tab: Option<&str>, limits: &FileLimits) {
        let key = (entry.instance, entry.version);
        if let Some(replaced) = self.keys.insert(key, entry.seq) {
            self.kill(replaced);
        }
        self.records.push_back(entry);
        let page = self.pages.entry(entry.instance).or_default();
        page.versions.retain(|(version, _)| *version != entry.version);
        page.versions.push((entry.version, entry.seq));
        page.last = entry.seq;
        page.stamp = page.stamp.max(stamp);
        page.bytes += entry.size;
        if let Some(tab) = tab.filter(|tab| page.tab.as_deref() != Some(*tab)) {
            page.tab = Some(tab.to_owned());
        }
        let tab = page.tab.clone();
        let past = page.versions.len().saturating_sub(limits.versions_per_page);
        let stale: Vec<_> = page.versions.drain(..past).collect();
        for (version, seq) in stale {
            self.let_go(entry.instance, version, seq);
        }
        self.trim_pages(entry.instance, Some(&tab), limits.pages_per_tab);
        self.trim_pages(entry.instance, None, limits.pages_per_session);
        if limits.bytes_per_tab < limits.bytes_per_session {
            self.trim_tab(entry.instance, &tab, limits.bytes_per_tab);
        }
    }

    /// Lets go of the pages of browser tab `tab`, or of all, written longest ago but `newest`, past `limit`.
    fn trim_pages(&mut self, newest: u64, tab: Option<&Option<String>>, limit: usize) {
        loop {
            let of_tab = |page: &Page| tab.is_none_or(|tab| page.tab == *tab);
            if self.pages.values().filter(|page| of_tab(page)).count() <= limit {
                return;
            }
            let Some(oldest) = self
                .pages
                .iter()
                .filter(|(instance, page)| **instance != newest && of_tab(page))
                .min_by_key(|(_, page)| page.last)
                .map(|(instance, _)| *instance)
            else {
                return;
            };
            self.drop_page(oldest);
        }
    }

    /// Lets go of versions of the pages of browser tab `tab` until they are within `limit` bytes: those written
    /// longest ago but each page's last, then the pages written longest ago but `newest`.
    fn trim_tab(&mut self, newest: u64, tab: &Option<String>, limit: u64) {
        let of_tab: Vec<u64> = self
            .pages
            .iter()
            .filter(|(_, page)| page.tab == *tab)
            .map(|(instance, _)| *instance)
            .collect();
        let mut bytes: u64 = of_tab.iter().map(|instance| self.pages[instance].bytes).sum();
        if bytes <= limit {
            return;
        }
        let mut older: Vec<(u64, u64, u32)> = of_tab
            .iter()
            .flat_map(|instance| {
                let versions = &self.pages[instance].versions;
                versions[..versions.len().saturating_sub(1)]
                    .iter()
                    .map(|(version, seq)| (*seq, *instance, *version))
            })
            .collect();
        older.sort_unstable();
        for (seq, instance, version) in older {
            if bytes <= limit {
                return;
            }
            let size = self.position(seq).map_or(0, |at| self.records[at].size);
            self.let_go(instance, version, seq);
            bytes = bytes.saturating_sub(size);
        }
        let mut pages: Vec<(u64, u64)> = of_tab
            .into_iter()
            .filter(|instance| *instance != newest)
            .map(|instance| (self.pages[&instance].last, instance))
            .collect();
        pages.sort_unstable();
        for (_, instance) in pages {
            if bytes <= limit {
                return;
            }
            bytes = bytes.saturating_sub(self.pages[&instance].bytes);
            self.drop_page(instance);
        }
    }

    fn drop_page(&mut self, instance: u64) {
        if let Some(page) = self.pages.remove(&instance) {
            for (version, seq) in page.versions {
                self.keys.remove(&(instance, version));
                self.kill(seq);
            }
        }
    }

    /// Lets go of the record written longest ago, and of its page when it was its last.
    fn pop(&mut self) {
        let Some(entry) = self.records.pop_front() else {
            return;
        };
        if entry.live {
            let key = (entry.instance, entry.version);
            if self.keys.get(&key) == Some(&entry.seq) {
                self.keys.remove(&key);
            }
            if let Some(page) = self.pages.get_mut(&entry.instance) {
                page.versions.retain(|(_, seq)| *seq != entry.seq);
                page.bytes = page.bytes.saturating_sub(entry.size);
            }
        }
        if self
            .pages
            .get(&entry.instance)
            .is_some_and(|page| page.last == entry.seq)
        {
            self.drop_page(entry.instance);
        }
    }

    /// Lets go of the versions expired at `now`, and of the pages left with none.
    fn prune(&mut self, now: u64) {
        let expired: Vec<_> = self
            .records
            .iter()
            .filter(|entry| entry.live && entry.expires <= now)
            .map(|entry| (entry.instance, entry.version, entry.seq))
            .collect();
        for (instance, version, seq) in expired {
            self.let_go(instance, version, seq);
        }
        let empty: Vec<_> = self
            .pages
            .iter()
            .filter(|(_, page)| page.versions.is_empty())
            .map(|(instance, _)| *instance)
            .collect();
        for instance in empty {
            self.pages.remove(&instance);
        }
    }

    /// Makes room for a record of `size` bytes in a ring of `capacity`, letting go of the records it overwrites: gives
    /// where it goes.
    fn place(&mut self, size: u64, capacity: u64) -> u64 {
        if self.records.is_empty() {
            self.bounds = Bounds {
                tail: START,
                end: 0,
                head: START,
            };
        }
        let Bounds { mut end, mut head, .. } = self.bounds;
        if head + size > capacity && head > START {
            if end != 0 {
                while self.records.front().is_some_and(|entry| entry.at >= head) {
                    self.pop();
                }
            }
            end = head;
            head = START;
        }
        if end != 0 {
            while self
                .records
                .front()
                .is_some_and(|entry| entry.at >= head && entry.at < head + size)
            {
                self.pop();
            }
            if !self.records.front().is_some_and(|entry| entry.at >= head) {
                end = 0;
            }
        }
        self.bounds = Bounds {
            tail: self.records.front().map_or(head, |entry| entry.at),
            end,
            head: head + size,
        };
        head
    }

    fn write(&mut self, record: &Record, limits: &FileLimits) -> io::Result<()> {
        let mut file = private_file()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.path)?;
        let best = self
            .pages
            .get(&record.key.instance.0)
            .filter(|page| page.stamp > record.spending.stamp)
            .map(|page| (page.last, page.stamp));
        let (spending, stamp) = match best {
            Some((last, stamp)) => (self.spending(&mut file, last)?, stamp),
            None => (record.spending.to_bytes(), record.spending.stamp),
        };
        let seq = self.seq + 1;
        let tab = record.key.tab.as_ref().map(TabId::as_str);
        let tab_bytes = tab.unwrap_or_default().as_bytes();
        let head = Head {
            seq,
            instance: record.key.instance.0,
            version: record.key.version,
            expires: record.expires,
            stamp,
            spending: length(spending.len())?,
            state: length(record.state.len())?,
            spending_sum: crc32fast::hash(&spending),
            state_sum: crc32fast::hash(&record.state),
            tab: u8::try_from(tab_bytes.len()).map_err(|_| invalid("a browser tab's id is too long"))?,
        };
        let mut bytes = Vec::with_capacity(RECORD_HEAD + tab_bytes.len() + spending.len() + record.state.len());
        head.write(&mut bytes, tab_bytes);
        bytes.extend_from_slice(&spending);
        bytes.extend_from_slice(&record.state);
        let size = bytes.len() as u64;
        let at = self.place(size, limits.bytes_per_session);
        // The head first: a record it names that a crash left half written fails its checksums.
        let written = write_at(&mut file, 0, &self.bounds.to_bytes()).and_then(|()| write_at(&mut file, at, &bytes));
        if let Err(error) = written {
            // The next record goes where this one failed, so none follows bytes that are not whole.
            self.bounds.head = at;
            return Err(error);
        }
        self.seq = seq;
        self.len = self.len.max(at + size);
        let furthest = if self.bounds.end == 0 {
            self.bounds.head
        } else {
            self.bounds.end
        };
        let len = furthest.max(limits.bytes_per_session);
        if self.len > len {
            file.set_len(len)?;
            self.len = len;
        }
        self.add(head.entry(at), stamp, tab, limits);
        Ok(())
    }

    fn read(&self, key: &StateKey) -> io::Result<Found> {
        let Some(page) = self.pages.get(&key.instance.0) else {
            return Ok(Found::default());
        };
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Found::default()),
            Err(error) => return Err(error),
        };
        let mut spending = None;
        let mut version = None;
        if let Some(seq) = self.keys.get(&(key.instance.0, key.version)) {
            let entry = self.entry(*seq)?;
            if entry.expires > now_millis() {
                let bytes = read_at(&mut file, entry.at, entry.size)?;
                let head = Head::parse(&bytes)
                    .filter(|head| head.whole(&bytes))
                    .ok_or_else(|| invalid("a version in a session's file is not whole"))?;
                let (spent, state) = bytes[head.body()..].split_at(head.spending as usize);
                if *seq == page.last {
                    spending = Some(Spending::from_bytes(spent).map_err(invalid)?);
                }
                version = Some(BackedVersion {
                    state: Bytes::copy_from_slice(state),
                    expires: entry.expires,
                });
            }
        }
        let spending = match spending {
            Some(spending) => spending,
            None => Spending::from_bytes(&self.spending(&mut file, page.last)?).map_err(invalid)?,
        };
        Ok(Found {
            version,
            spending: Some(spending),
        })
    }

    /// Every version kept that did not expire, of `session`'s, each page's in the order they were written (#578).
    fn pages(&self, session: &SessionId) -> io::Result<Vec<Record>> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let now = now_millis();
        let mut instances: Vec<u64> = self.pages.keys().copied().collect();
        instances.sort_unstable();
        let mut records = Vec::new();
        for instance in instances {
            let page = &self.pages[&instance];
            let spending = Spending::from_bytes(&self.spending(&mut file, page.last)?).map_err(invalid)?;
            let tab = page.tab.as_deref().and_then(TabId::parse);
            for (version, seq) in &page.versions {
                let entry = self.entry(*seq)?;
                if entry.expires <= now {
                    continue;
                }
                let bytes = read_at(&mut file, entry.at, entry.size)?;
                let head = Head::parse(&bytes)
                    .filter(|head| head.whole(&bytes))
                    .ok_or_else(|| invalid("a version in a session's file is not whole"))?;
                let state = &bytes[head.body() + head.spending as usize..];
                records.push(Record {
                    key: StateKey {
                        session: session.clone(),
                        instance: InstanceId(instance),
                        version: *version,
                        tab: tab.clone(),
                    },
                    state: Bytes::copy_from_slice(state),
                    expires: entry.expires,
                    spending: Spending {
                        stamp: head.stamp,
                        ..spending.clone()
                    },
                });
            }
        }
        Ok(records)
    }

    /// The bytes of the spending the record `seq` holds.
    fn spending(&self, file: &mut File, seq: u64) -> io::Result<Vec<u8>> {
        let entry = self.entry(seq)?;
        let bytes = read_at(file, entry.at, entry.size.min((RECORD_HEAD + TabId::MAX_LEN) as u64))?;
        let head = Head::parse(&bytes).ok_or_else(|| invalid("a record in a session's file is not whole"))?;
        let spending = read_at(file, entry.at + head.body() as u64, u64::from(head.spending))?;
        if crc32fast::hash(&spending) != head.spending_sum {
            return Err(invalid("a page's spending in a session's file is not whole"));
        }
        Ok(spending)
    }
}

impl Bounds {
    fn to_bytes(self) -> [u8; FILE_HEAD] {
        let mut bytes = [0; FILE_HEAD];
        bytes[..4].copy_from_slice(&FILE_MAGIC);
        bytes[8..16].copy_from_slice(&self.tail.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.end.to_le_bytes());
        bytes[24..32].copy_from_slice(&self.head.to_le_bytes());
        let sum = crc32fast::hash(&bytes[..32]);
        bytes[32..].copy_from_slice(&sum.to_le_bytes());
        bytes
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let head = bytes.get(..FILE_HEAD)?;
        (head[..4] == FILE_MAGIC && crc32fast::hash(&head[..32]) == u32_at(head, 32)).then(|| Self {
            tail: u64_at(head, 8),
            end: u64_at(head, 16),
            head: u64_at(head, 24),
        })
    }
}

impl Head {
    fn size(&self) -> u64 {
        self.body() as u64 + u64::from(self.spending) + u64::from(self.state)
    }

    /// Where its spending starts, after the head and the browser tab.
    fn body(&self) -> usize {
        RECORD_HEAD + usize::from(self.tab)
    }

    /// The browser tab `record`, which starts with this head, names.
    fn tab<'r>(&self, record: &'r [u8]) -> Option<&'r str> {
        (self.tab > 0)
            .then(|| record.get(RECORD_HEAD..self.body()))
            .flatten()
            .and_then(|tab| std::str::from_utf8(tab).ok())
    }

    fn entry(&self, at: u64) -> Entry {
        Entry {
            seq: self.seq,
            at,
            size: self.size(),
            instance: self.instance,
            version: self.version,
            expires: self.expires,
            live: true,
        }
    }

    /// Writes the head, then `tab`, whose bytes it counts, to `bytes`.
    fn write(&self, bytes: &mut Vec<u8>, tab: &[u8]) {
        let from = bytes.len();
        bytes.extend_from_slice(&RECORD_MAGIC);
        bytes.extend_from_slice(&self.seq.to_le_bytes());
        bytes.extend_from_slice(&self.instance.to_le_bytes());
        bytes.extend_from_slice(&self.version.to_le_bytes());
        bytes.extend_from_slice(&self.expires.to_le_bytes());
        bytes.extend_from_slice(&self.stamp.to_le_bytes());
        bytes.extend_from_slice(&self.spending.to_le_bytes());
        bytes.extend_from_slice(&self.state.to_le_bytes());
        bytes.extend_from_slice(&self.spending_sum.to_le_bytes());
        bytes.extend_from_slice(&self.state_sum.to_le_bytes());
        bytes.extend_from_slice(&[self.tab, 0, 0, 0]);
        let mut sum = crc32fast::Hasher::new();
        sum.update(&bytes[from..]);
        sum.update(tab);
        bytes.extend_from_slice(&sum.finalize().to_le_bytes());
        bytes.extend_from_slice(tab);
    }

    /// The head `bytes` start with, unless its checksum, which counts the browser tab after it, fails.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let head = bytes.get(..RECORD_HEAD)?;
        let tab = bytes.get(RECORD_HEAD..RECORD_HEAD + usize::from(head[56]))?;
        let mut sum = crc32fast::Hasher::new();
        sum.update(&head[..60]);
        sum.update(tab);
        (head[..4] == RECORD_MAGIC && sum.finalize() == u32_at(head, 60)).then(|| Self {
            seq: u64_at(head, 4),
            instance: u64_at(head, 12),
            version: u32_at(head, 20),
            expires: u64_at(head, 24),
            stamp: u64_at(head, 32),
            spending: u32_at(head, 40),
            state: u32_at(head, 44),
            spending_sum: u32_at(head, 48),
            state_sum: u32_at(head, 52),
            tab: head[56],
        })
    }

    /// Whether `record`, which starts with this head, holds its spending and its state whole.
    fn whole(&self, record: &[u8]) -> bool {
        let spending = self.body() + self.spending as usize;
        let state = spending + self.state as usize;
        record
            .get(self.body()..spending)
            .is_some_and(|bytes| crc32fast::hash(bytes) == self.spending_sum)
            && record
                .get(spending..state)
                .is_some_and(|bytes| crc32fast::hash(bytes) == self.state_sum)
    }
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

fn length(len: usize) -> io::Result<u32> {
    u32::try_from(len).map_err(|_| invalid("a version of 4 GiB or more is not kept"))
}

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

fn lock(ring: &Mutex<Ring>) -> MutexGuard<'_, Ring> {
    ring.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write_at(file: &mut File, at: u64, bytes: &[u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(at))?;
    file.write_all(bytes)
}

fn read_at(file: &mut File, at: u64, len: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    file.take(len).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

impl Backing for SessionFileBacking {
    fn write(&self, record: Record) -> BoxFuture<'_, Result<()>> {
        Box::pin(ready(
            self.write_now(&record)
                .map_err(failed("cannot write a page's version to a session's file")),
        ))
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<Found>> {
        Box::pin(ready(
            self.read_now(key)
                .map_err(failed("cannot read a page's version from a session's file")),
        ))
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.forget_now(key);
        Box::pin(ready(Ok(())))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(
            self.remove_now(session)
                .map_err(failed("cannot remove a session's file")),
        ))
    }

    fn clean_up(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(ready(
            self.clean_up_now()
                .map_err(failed("cannot clean up the sessions' files")),
        ))
    }

    fn lists_pages(&self) -> bool {
        true
    }

    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<Vec<Record>>> {
        Box::pin(ready(
            self.pages_now(session)
                .map_err(failed("cannot read a session's pages from its file")),
        ))
    }
}
