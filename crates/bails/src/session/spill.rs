//! The sessions a [`MemorySessionStore`](super::MemorySessionStore) moves to disk when it is full (#569).

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::clock::Instant;

use bytes::Bytes;
use sha2::{Digest, Sha256};

use super::by_expiry::ByExpiry;
use super::{Forgotten, Kept, is_blank, now_millis};
use crate::state::{SealingKey, SessionId, hex, random_bytes};

/// The format of a session's file, its first byte.
const FORMAT: u8 = 1;

/// The format of an encrypted session's file (#1144): its id and the session are each sealed for the file's name.
const SEALED_FORMAT: u8 = 2;

/// The bytes [`SealingKey::seal_at_rest`] adds: the key's id, the nonce and the tag.
const SEAL: usize = 1 + 12 + 16;

/// The bytes of a session's file before its id: the format and when it expires.
const HEAD: usize = 9;

/// How much a [`MemorySessionStore`](super::MemorySessionStore) keeps on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpillLimits {
    /// Bytes of all the sessions' files; those that would expire first go.
    pub bytes: u64,
    /// Sessions; those that would expire first go.
    pub sessions: usize,
}

impl Default for SpillLimits {
    /// 1 GiB and 1 000 000 sessions.
    fn default() -> Self {
        Self {
            bytes: 1024 * 1024 * 1024,
            sessions: 1_000_000,
        }
    }
}

/// The sessions on disk: a file for each, named by a hash of its id, written whole, then renamed into place.
#[derive(Debug)]
pub(super) struct Disk {
    root: PathBuf,
    limits: SpillLimits,
    /// The keys that seal the files; none when they are written as they are.
    keys: Vec<SealingKey>,
    /// The bytes of each session's file.
    files: ByExpiry<u64>,
    bytes: u64,
}

/// What a session's file holds.
struct Spilled {
    id: SessionId,
    expires: u64,
    session: Bytes,
}

impl Disk {
    /// The sessions in the folder `root`, made when it is not there: gives those that expired, removed.
    pub(super) fn open(
        root: PathBuf,
        limits: SpillLimits,
        keys: Vec<SealingKey>,
    ) -> io::Result<(Self, Vec<(SessionId, Forgotten)>)> {
        let mut folder = DirBuilder::new();
        folder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.create(&root)?;
        let mut disk = Self {
            root,
            limits: SpillLimits {
                bytes: limits.bytes,
                sessions: limits.sessions.max(1),
            },
            keys,
            files: ByExpiry::default(),
            bytes: 0,
        };
        let (now, millis) = (Instant::now(), now_millis());
        let mut forgotten = Vec::new();
        for entry in fs::read_dir(&disk.root)? {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_file() || !ours(&entry.file_name().to_string_lossy()) {
                continue;
            }
            let Some(head) = disk.read(&path, false)? else {
                remove(&path)?;
                continue;
            };
            if path != disk.path(&head.id) {
                remove(&path)?;
            } else if let Some(expires) = head
                .expires
                .checked_sub(millis)
                .filter(|left| *left > 0)
                .and_then(|left| now.checked_add(Duration::from_millis(left)))
            {
                let bytes = entry.metadata()?.len();
                disk.bytes += bytes;
                // Its data is not read here, so it counts as one that has some.
                disk.files.insert(head.id, bytes, expires, false);
            } else {
                remove(&path)?;
                forgotten.push((head.id, Forgotten::Expired));
            }
        }
        forgotten.extend(disk.trim(None, now));
        Ok((disk, forgotten))
    }

    /// The sessions it keeps that have not expired.
    pub(super) fn len(&self, now: Instant) -> usize {
        self.files.live(now)
    }

    /// The ids of those that have not expired.
    pub(super) fn living(&self, now: Instant) -> Vec<SessionId> {
        self.files.living(now)
    }

    /// Writes the session of `id` to its file: gives the sessions it forgot to keep within its limits, `id` among
    /// them when it does not fit, or cannot be written.
    pub(super) fn spill(&mut self, id: SessionId, kept: Kept, now: Instant) -> Vec<(SessionId, Forgotten)> {
        let left = u64::try_from(kept.expires.saturating_duration_since(now).as_millis()).unwrap_or(u64::MAX);
        let Ok(length) = u8::try_from(id.as_str().len()) else {
            return vec![(id, Forgotten::Evicted)];
        };
        let path = self.path(&id);
        let mut file = Vec::with_capacity(HEAD + 1 + usize::from(length) + kept.session.len() + 2 * SEAL);
        file.push(if self.keys.is_empty() { FORMAT } else { SEALED_FORMAT });
        file.extend_from_slice(&now_millis().saturating_add(left).to_be_bytes());
        file.push(length);
        match self.keys.first() {
            None => {
                file.extend_from_slice(id.as_str().as_bytes());
                file.extend_from_slice(&kept.session);
            }
            Some(key) => {
                let head: [u8; HEAD] = file[..HEAD].try_into().expect("the head is written");
                let name = name(&path);
                file.extend(key.seal_at_rest(name, &place(b"id", &head), id.as_str().as_bytes()));
                file.extend(key.seal_at_rest(name, &place(b"session", &head), &kept.session));
            }
        }
        let bytes = file.len() as u64;
        if bytes > self.limits.bytes {
            return vec![(id, Forgotten::Evicted)];
        }
        if let Err(error) = write(&self.root, &path, &file) {
            tracing::warn!("a session could not be moved to disk, and is forgotten: {error}");
            return vec![(id, Forgotten::Evicted)];
        }
        self.bytes += bytes;
        self.files
            .insert(id.clone(), bytes, kept.expires, is_blank(&kept.session));
        self.trim(Some(&id), now)
    }

    /// Takes the session of `id` back from its file: `None` when it keeps none, `Some(Err(why))` when it keeps one it
    /// forgot, `why`.
    pub(super) fn load(&mut self, id: &SessionId, now: Instant) -> io::Result<Option<Result<Kept, Forgotten>>> {
        let Some((_, expires)) = self.files.get(id) else {
            return Ok(None);
        };
        let path = self.path(id);
        if expires <= now {
            self.discard(id);
            return Ok(Some(Err(Forgotten::Expired)));
        }
        let found = self.read(&path, true)?.filter(|spilled| spilled.id == *id);
        self.take(id)?;
        Ok(Some(match found {
            Some(spilled) => Ok(Kept {
                session: spilled.session,
                expires,
            }),
            None => Err(Forgotten::Evicted),
        }))
    }

    /// Removes the file of `id`: gives when it expires, `None` when it keeps none.
    pub(super) fn take(&mut self, id: &SessionId) -> io::Result<Option<Instant>> {
        if self.files.get(id).is_none() {
            return Ok(None);
        }
        remove(&self.path(id))?;
        Ok(self.forget(id))
    }

    /// Removes up to `limit` of the sessions that expired.
    pub(super) fn take_expired(&mut self, limit: usize, now: Instant) -> Vec<SessionId> {
        let expired = self.files.expired(now, limit);
        for id in &expired {
            self.discard(id);
        }
        expired
    }

    /// Removes the sessions that expired, then those that would expire first but `kept`, while it keeps more than its
    /// limits: gives them.
    fn trim(&mut self, kept: Option<&SessionId>, now: Instant) -> Vec<(SessionId, Forgotten)> {
        let mut forgotten = Vec::new();
        if self.over() {
            for id in self.take_expired(usize::MAX, now) {
                forgotten.push((id, Forgotten::Expired));
            }
        }
        while self.over() {
            let Some(first) = self.files.first(self.limits.sessions, kept).or(kept).cloned() else {
                break;
            };
            self.discard(&first);
            forgotten.push((first, Forgotten::Evicted));
        }
        forgotten
    }

    fn over(&self) -> bool {
        self.files.len() > self.limits.sessions || self.bytes > self.limits.bytes
    }

    /// Removes the file of `id`, whatever comes of it: one left on disk is removed when the store opens again.
    fn discard(&mut self, id: &SessionId) {
        if let Err(error) = remove(&self.path(id)) {
            tracing::warn!("a session's file could not be removed from disk: {error}");
        }
        self.forget(id);
    }

    fn forget(&mut self, id: &SessionId) -> Option<Instant> {
        let (bytes, expires) = self.files.remove(id)?;
        self.bytes = self.bytes.saturating_sub(bytes);
        Some(expires)
    }

    /// The session's file at `path`, with the session when it is to be read `whole`: `None` when it is not one, of the
    /// format it writes.
    fn read(&self, path: &Path, whole: bool) -> io::Result<Option<Spilled>> {
        let seal = if self.keys.is_empty() { 0 } else { SEAL };
        let limit = if whole {
            u64::MAX
        } else {
            (HEAD + 1 + usize::from(u8::MAX) + seal) as u64
        };
        let mut bytes = Vec::new();
        match File::open(path) {
            Ok(file) => file.take(limit).read_to_end(&mut bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        Ok(self.parse(path, bytes, whole))
    }

    fn parse(&self, path: &Path, bytes: Vec<u8>, whole: bool) -> Option<Spilled> {
        let (head, rest) = bytes.split_first_chunk::<HEAD>()?;
        let (length, rest) = rest.split_first()?;
        let length = usize::from(*length);
        let expires = u64::from_be_bytes(head[1..].try_into().expect("8 bytes"));
        let (id, session) = match (head[0], self.keys.is_empty()) {
            (FORMAT, true) => {
                let id = rest.get(..length)?.to_vec();
                (id, Bytes::from(bytes).slice(HEAD + 1 + length..))
            }
            (SEALED_FORMAT, false) => {
                let (id, session) = rest.split_at_checked(length + SEAL)?;
                let open = |what: &[u8], sealed: &[u8]| {
                    SealingKey::open_at_rest(&self.keys, name(path), &place(what, head), sealed)
                };
                let session = if whole { open(b"session", session)? } else { Vec::new() };
                (open(b"id", id)?, Bytes::from(session))
            }
            _ => return None,
        };
        Some(Spilled {
            id: SessionId::new(String::from_utf8(id).ok()?),
            expires,
            session,
        })
    }

    /// The file of `id`: a hash of it, so no id is ever a path.
    fn path(&self, id: &SessionId) -> PathBuf {
        self.root
            .join(format!("s{}", hex(&Sha256::digest(id.as_str().as_bytes())[..16])))
    }
}

/// Whether `name` is of a file it writes, a session's or one being written, so a folder it shares keeps the others.
fn ours(name: &str) -> bool {
    let digits = |name: &str, length: usize| name.len() == length && name.bytes().all(|byte| byte.is_ascii_hexdigit());
    name.strip_prefix('s').is_some_and(|name| digits(name, 32))
        || name.strip_prefix('t').is_some_and(|name| digits(name, 16))
}

/// The name of the file at `path`, which its keys are made for.
fn name(path: &Path) -> &str {
    path.file_name().and_then(|name| name.to_str()).unwrap_or_default()
}

/// What binds a sealed part of a file to what it is and to the file's `head`, its format and when it expires.
fn place(what: &[u8], head: &[u8; HEAD]) -> Vec<u8> {
    [what, head].concat()
}

/// Writes `bytes` to `path` whole, through a file in `folder` renamed into place.
fn write(folder: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = folder.join(format!("t{}", hex(&random_bytes::<8>())));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|()| fs::rename(&temporary, path));
    written.inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

/// Removes the file at `path`, when it is there.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
