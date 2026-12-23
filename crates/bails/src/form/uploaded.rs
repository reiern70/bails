//! The files Bails' own file fields take (#177): kept as their bytes come, in memory while they are small and else in
//! a temporary file of a private directory, for the request that brought them alone.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::room::{Reservation, Room};
use super::{FileType, ValidationError};
use crate::SessionKey;
use crate::state::{hex, random_bytes};

/// The keys of the messages of the file fields' refusals.
pub(crate) mod keys {
    /// A file larger than its field takes: `$file`, `$size`.
    pub(crate) const TOO_LARGE: &str = "file-too-large";
    /// Files larger together than their field takes: `$size`.
    pub(crate) const TOO_LARGE_TOGETHER: &str = "files-too-large";
    /// More files than the field takes: `$count`.
    pub(crate) const TOO_MANY: &str = "too-many-files";
    /// A file of a type its field does not take: `$file`.
    pub(crate) const WRONG_TYPE: &str = "file-wrong-type";
    /// A file the page sent without its field's grant, as an old page's.
    pub(crate) const GRANT: &str = "file-grant";
    /// No room on the server for the file: its disk is full, or the files kept at once take the room the application
    /// gives them (#307).
    pub(crate) const NO_ROOM: &str = "file-no-room";
}

/// The longest a file's name is shown, in characters.
const MAX_NAME: usize = 255;

/// The prefix of the names of the directories Bails keeps the files in, one per application, inside its
/// [upload directory](crate::AppBuilder::upload_dir).
pub(crate) const DIR_PREFIX: &str = "bails-uploads-";

/// How old a directory of Bails' own, of an application that ended without deleting it, is before another one deletes
/// it.
const ABANDONED: Duration = Duration::from_secs(24 * 60 * 60);

/// A file a [`FileField`](super::FileField) or a [`FilesField`](super::FilesField) took, or a resource's
/// [multipart body](crate::ResourceContext::multipart) brought (#178): what the browser said of it, what its bytes
/// show, and its bytes, for the request that brought it.
///
/// Its bytes are kept while the request is handled: in memory when the file is small
/// ([`upload_memory_limit`](crate::AppBuilder::upload_memory_limit)), else in a temporary file of a directory of Bails'
/// own, readable by the server's user alone. When the request ends, however it ends, they are deleted, unless a
/// handler [persisted](Self::persist) the file first; a handle kept past the request, in the page's state or anywhere
/// else, keeps what was said of the file, and reading its bytes is an error. Until then they count against the
/// [room](crate::AppBuilder::upload_room) the application gives the files kept at once, when it gives one (#307). So
/// a handler that keeps a file moves it where the application keeps its files, or into its database.
///
/// The browser's name and type of the file are what the user's browser says, never what the file is: the name is
/// shown cleaned ([`file_name`](Self::file_name)), and the type that counts is the one the bytes show
/// ([`file_type`](Self::file_type)).
///
/// Clones are handles of the same file. In the page's state it is stored as what was said of it, without its bytes.
#[derive(Clone)]
pub struct UploadedFile {
    inner: Arc<Held>,
}

struct Held {
    name: String,
    client_type: Option<String>,
    file_type: Option<FileType>,
    size: u64,
    content: Mutex<Content>,
}

/// Where the bytes of a file are, with the room they take (#307), given back as they go.
enum Content {
    Memory {
        bytes: Vec<u8>,
        _room: Reservation,
    },
    Disk {
        file: TempFile,
        _room: Reservation,
    },
    /// A handler moved it away.
    Persisted,
    /// Its request ended.
    Gone,
}

impl UploadedFile {
    /// The file's name, as the browser told it, cleaned to be shown: without its folders, characters that control
    /// the terminal or the direction of the text, or spaces around it, at most 255 characters, and never empty
    /// (`file`). Still the user's text: never a path to write to, and escaped as any text where it is shown.
    pub fn file_name(&self) -> &str {
        &self.inner.name
    }

    /// The file's content type as the browser told it, lowercased, when it looks like one; never proof of what the
    /// file is: [`file_type`](Self::file_type) is.
    pub fn client_type(&self) -> Option<&str> {
        self.inner.client_type.as_deref()
    }

    /// The kind of file its bytes show ([`FileType`]): `None` when they show none of the kinds.
    pub fn file_type(&self) -> Option<FileType> {
        self.inner.file_type
    }

    /// Its size, in bytes.
    pub fn size(&self) -> u64 {
        self.inner.size
    }

    /// Its bytes; an error once its request ended, or once it was [persisted](Self::persist).
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(usize::try_from(self.inner.size).unwrap_or_default());
        self.reader()?.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// A reader of its bytes, from the first; an error once its request ended, or once it was
    /// [persisted](Self::persist).
    pub fn reader(&self) -> io::Result<Box<dyn Read + Send>> {
        match &*self.inner.content() {
            Content::Memory { bytes, .. } => Ok(Box::new(Cursor::new(bytes.clone()))),
            Content::Disk { file, .. } => Ok(Box::new(File::open(&file.path)?)),
            content => Err(content.unavailable()),
        }
    }

    /// Moves the file to `to`, the place the application chose, so it outlives the request. It never replaces a file
    /// there: an error of kind [`AlreadyExists`](io::ErrorKind::AlreadyExists) then. Its bytes are no longer the
    /// handle's to read, nor count against the [room](crate::AppBuilder::upload_room) of the files Bails keeps. The
    /// application makes `to` itself, never from the browser's name of the file.
    pub fn persist(&self, to: impl AsRef<Path>) -> io::Result<()> {
        let to = to.as_ref();
        let mut content = self.inner.content();
        match &*content {
            Content::Memory { bytes, .. } => write_new(to, &mut Cursor::new(bytes))?,
            Content::Disk { file, .. } => file.persist(to)?,
            content => return Err(content.unavailable()),
        }
        *content = Content::Persisted;
        Ok(())
    }

    /// Frees its bytes: its request ended.
    fn discard(&self) {
        let mut content = self.inner.content();
        if matches!(*content, Content::Memory { .. } | Content::Disk { .. }) {
            // A temporary file is deleted as it drops, then the room it took is given back.
            *content = Content::Gone;
        }
    }
}

impl Held {
    fn content(&self) -> std::sync::MutexGuard<'_, Content> {
        self.content.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Content {
    fn unavailable(&self) -> io::Error {
        match self {
            Content::Persisted => io::Error::new(io::ErrorKind::NotFound, "the uploaded file was persisted already"),
            _ => io::Error::new(
                io::ErrorKind::NotFound,
                "the uploaded file was deleted when its request ended: persist it in the handler that takes it",
            ),
        }
    }
}

impl fmt::Debug for UploadedFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UploadedFile")
            .field("file_name", &self.inner.name)
            .field("client_type", &self.inner.client_type)
            .field("file_type", &self.inner.file_type)
            .field("size", &self.inner.size)
            .finish_non_exhaustive()
    }
}

/// What the page's state keeps of an uploaded file: what was said of it, not its bytes.
#[derive(Serialize, Deserialize)]
#[serde(rename = "UploadedFile")]
struct Said {
    name: String,
    client_type: Option<String>,
    file_type: Option<FileType>,
    size: u64,
}

impl Serialize for UploadedFile {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Said {
            name: self.inner.name.clone(),
            client_type: self.inner.client_type.clone(),
            file_type: self.inner.file_type,
            size: self.inner.size,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for UploadedFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let said = Said::deserialize(deserializer)?;
        Ok(Self {
            inner: Arc::new(Held {
                name: display_name(&said.name),
                client_type: said.client_type.as_deref().and_then(client_type),
                file_type: said.file_type,
                size: said.size,
                content: Mutex::new(Content::Gone),
            }),
        })
    }
}

/// The files a request brought for Bails' file fields, each under the id its field reads as its input. They are
/// deleted when the last clone drops, with the request's event, however its request ends: answered, refused, broken
/// off, panicked or dropped.
#[derive(Clone, Default)]
pub(crate) struct UploadedFiles(Arc<Registry>);

#[derive(Default)]
struct Registry {
    files: Vec<(String, UploadedFile)>,
}

impl Drop for Registry {
    fn drop(&mut self) {
        for (_, file) in &self.files {
            file.discard();
        }
    }
}

impl UploadedFiles {
    /// The files, each with its id.
    pub(crate) fn new(files: Vec<(String, UploadedFile)>) -> Self {
        Self(Arc::new(Registry { files }))
    }

    /// The file of id `id`, which a field reads as its input.
    pub(crate) fn get(&self, id: &str) -> Option<&UploadedFile> {
        self.0.files.iter().find(|(made, _)| made == id).map(|(_, file)| file)
    }

    /// The files, each with its id.
    pub(crate) fn all(&self) -> &[(String, UploadedFile)] {
        &self.0.files
    }
}

impl PartialEq for UploadedFiles {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for UploadedFiles {}

impl fmt::Debug for UploadedFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.files.iter().map(|(_, file)| file))
            .finish()
    }
}

/// What a file field takes, which its grant carries, so the files' bytes are refused as they come (#177): the largest
/// file, the most files, the largest together, in bytes, and the kinds of files, as a set of bits; none or 0 for no
/// limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileLimits {
    pub(crate) max_size: Option<u64>,
    pub(crate) max_files: Option<u32>,
    pub(crate) max_total: Option<u64>,
    pub(crate) types: u8,
}

/// The format of the limits in a grant, which its MAC covers (#281): a change to them needs a new one.
const LIMITS_FORMAT: &str = "v1-";

impl FileLimits {
    /// The limits as the grant holds them: `v1-<size>-<files>-<total>-<types>`, in decimal, 0 for none.
    pub(crate) fn encode(&self) -> String {
        format!(
            "{LIMITS_FORMAT}{}-{}-{}-{}",
            self.max_size.unwrap_or(0),
            self.max_files.unwrap_or(0),
            self.max_total.unwrap_or(0),
            self.types
        )
    }

    /// The limits `text` holds, as [`encode`](Self::encode) writes them, or without a format, as the versions before
    /// #281 did; `None` for another format.
    pub(crate) fn decode(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix(LIMITS_FORMAT).unwrap_or(text).split('-');
        let mut next = || parts.next().and_then(|part| part.parse::<u64>().ok());
        let some = |value: u64| (value > 0).then_some(value);
        let limits = Self {
            max_size: some(next()?),
            max_files: some(next()?).map(u32::try_from).transpose().ok()?,
            max_total: some(next()?),
            types: u8::try_from(next()?).ok()?,
        };
        parts.next().is_none().then_some(limits)
    }

    /// The kinds of files taken; all when empty.
    pub(crate) fn types(&self) -> Vec<FileType> {
        FileType::of_bits(self.types)
    }

    /// Whether a file whose bytes show `kind` is taken.
    pub(crate) fn takes(&self, kind: Option<FileType>) -> bool {
        self.types == 0 || kind.is_some_and(|kind| self.types & kind.bit() != 0)
    }
}

/// Where the file fields' files are kept while their requests are handled: in memory up to `memory` bytes each, else
/// in a directory of Bails' own inside `base`, made at the first file, readable by the server's user alone, and
/// deleted with the application; within the room the application gives them, when it does (#307).
pub(crate) struct TempStore {
    base: PathBuf,
    memory: usize,
    /// The directory of Bails' own the files are kept in, once made.
    dir: Mutex<Option<PathBuf>>,
    room: Option<Arc<Room>>,
}

impl TempStore {
    pub(crate) fn new(base: PathBuf, memory: usize) -> Self {
        Self {
            base,
            memory,
            dir: Mutex::new(None),
            room: None,
        }
    }

    /// The same store, whose files take no more than `room` at once.
    pub(crate) fn with_room(mut self, room: Option<Room>) -> Self {
        self.room = room.map(Arc::new);
        self
    }

    /// The room its files take, when the application bounds it.
    pub(crate) fn room(&self) -> Option<&Room> {
        self.room.as_deref()
    }

    /// The largest a file kept in memory is, in bytes.
    pub(crate) fn memory(&self) -> usize {
        self.memory
    }

    /// A new temporary file in the directory of Bails' own, made at the first file, after deleting those an
    /// application of the same user left behind more than a day ago. Another application, or another server of this
    /// one, deletes this one too when no file came for a day: then the next file makes a new one.
    fn create(&self) -> io::Result<TempFile> {
        let mut dir = self.dir.lock().unwrap_or_else(PoisonError::into_inner);
        let mut remade = false;
        loop {
            let current = match &*dir {
                Some(current) => current,
                None => dir.insert(make_dir(&self.base)?),
            };
            let path = current.join(format!("{}.part", hex(&random_bytes::<16>())));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            match options.open(&path) {
                Ok(file) => return Ok(TempFile { path, file: Some(file) }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound && !remade => {
                    tracing::info!(
                        "the directory of uploaded files {} is gone; a new one is made",
                        current.display()
                    );
                    *dir = None;
                    remade = true;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// A spool for a file part, whose browser told its name `name` and its type `told`, which takes a file no
    /// larger than `max_size` of the kinds of `limits`, in the room of the request's `session`, `None` without one.
    pub(crate) fn spool(
        &self,
        name: &str,
        told: Option<&str>,
        max_size: u64,
        limits: FileLimits,
        session: Option<&SessionKey>,
    ) -> Spool<'_> {
        let reservation = match &self.room {
            Some(room) => room.reserve(session),
            None => Reservation::unbounded(),
        };
        Spool {
            store: self,
            name: display_name(name),
            client_type: told.and_then(client_type),
            max_size,
            limits,
            memory: Vec::new(),
            file: None,
            size: 0,
            head: Vec::new(),
            detected: None,
            typed: false,
            tail: Vec::new(),
            reservation,
        }
    }
}

impl Drop for TempStore {
    fn drop(&mut self) {
        if let Some(dir) = self.dir.get_mut().unwrap_or_else(PoisonError::into_inner).take()
            && let Err(error) = fs::remove_dir_all(&dir)
        {
            tracing::warn!(
                "the directory of uploaded files {} could not be deleted: {error}",
                dir.display()
            );
        }
    }
}

/// Makes the directory of Bails' own inside `base`, readable by the server's user alone, under a random name; then
/// deletes the directories of Bails' own that an application of the same user left behind more than a day ago.
fn make_dir(base: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(base)?;
    let dir = loop {
        let dir = base.join(format!("{DIR_PREFIX}{}", hex(&random_bytes::<12>())));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&dir) {
            Ok(()) => break dir,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    };
    let own = fs::symlink_metadata(&dir)?;
    sweep(base, &dir, &own, crate::clock::system_now());
    Ok(dir)
}

/// Deletes the directories in `base` that Bails made, `own` aside: its owner's as `owned`, last changed more than a day
/// before `now`. Nothing else in `base` is touched.
pub(crate) fn sweep(base: &Path, own: &Path, owned: &fs::Metadata, now: SystemTime) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(DIR_PREFIX));
        if !ours || path == own {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        let old = metadata
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > ABANDONED);
        if metadata.is_dir() && same_owner(&metadata, owned) && old {
            match fs::remove_dir_all(&path) {
                Ok(()) => tracing::info!("deleted {}, which an application left behind", path.display()),
                Err(error) => tracing::warn!("cannot delete {}: {error}", path.display()),
            }
        }
    }
}

#[cfg(unix)]
fn same_owner(metadata: &fs::Metadata, owned: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.uid() == owned.uid()
}

/// Elsewhere the temporary directory is the user's own.
#[cfg(not(unix))]
fn same_owner(_metadata: &fs::Metadata, _owned: &fs::Metadata) -> bool {
    true
}

/// A temporary file, deleted as it drops.
struct TempFile {
    path: PathBuf,
    /// Open while its bytes are written.
    file: Option<File>,
}

impl TempFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        match &mut self.file {
            Some(file) => file.write_all(bytes),
            None => Err(io::Error::other("the temporary file is closed")),
        }
    }

    /// Moves it to `to`: a link there, which never replaces a file, else, as across file systems, a copy into a new
    /// file.
    fn persist(&self, to: &Path) -> io::Result<()> {
        match fs::hard_link(&self.path, to) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(error),
            Err(_) => write_new(to, &mut File::open(&self.path)?)?,
        }
        if let Err(error) = fs::remove_file(&self.path) {
            tracing::warn!("a persisted upload's temporary file could not be deleted: {error}");
        }
        Ok(())
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        self.file = None;
        if let Err(error) = fs::remove_file(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!("an uploaded file could not be deleted: {error}");
        }
    }
}

/// Writes what `from` reads into a new file at `to`, which must not be there; a file it began is deleted when it fails.
fn write_new(to: &Path, from: &mut dyn Read) -> io::Result<()> {
    let written = {
        let mut file = OpenOptions::new().write(true).create_new(true).open(to)?;
        io::copy(from, &mut file).and_then(|_| file.flush())
    };
    if let Err(error) = written {
        let _ = fs::remove_file(to);
        return Err(error);
    }
    Ok(())
}

/// Why a file's bytes go no further: its field refuses it, the files kept at once take the room the application gives
/// them (#307), or the server cannot keep it.
pub(crate) enum Stop {
    Refused(ValidationError),
    NoRoom,
    Failed(io::Error),
}

/// A file part of a file field coming: its bytes kept in memory, then in a temporary file once they are more than
/// the store keeps in memory, its kind told by its first bytes, and refused as soon as it is larger than its field
/// takes, shows a kind it does not take, or passes the room left (#307). Dropped, it deletes what it kept, then gives
/// back the room it took.
pub(crate) struct Spool<'s> {
    store: &'s TempStore,
    name: String,
    client_type: Option<String>,
    max_size: u64,
    limits: FileLimits,
    memory: Vec<u8>,
    file: Option<TempFile>,
    size: u64,
    /// Its first bytes, until they tell its kind.
    head: Vec<u8>,
    detected: Option<FileType>,
    typed: bool,
    /// The last bytes of a text, up to 3, so a character cut between two pieces is whole.
    tail: Vec<u8>,
    /// The room its bytes take; after `file`, so it is given back once the file is deleted.
    reservation: Reservation,
}

impl Spool<'_> {
    /// Takes the next bytes of the file.
    pub(crate) fn write(&mut self, bytes: &[u8]) -> Result<(), Stop> {
        self.size += bytes.len() as u64;
        if self.size > self.max_size {
            return Err(Stop::Refused(
                ValidationError::new(keys::TOO_LARGE)
                    .with("file", self.name.as_str())
                    .with("size", human_size(self.max_size)),
            ));
        }
        self.check(bytes, false)?;
        self.reservation.grow(bytes.len() as u64).map_err(|_| Stop::NoRoom)?;
        if let Some(file) = &mut self.file {
            return file.write(bytes).map_err(stop);
        }
        if self.memory.len() + bytes.len() <= self.store.memory() {
            self.memory.extend_from_slice(bytes);
            return Ok(());
        }
        let mut file = self.store.create().map_err(stop)?;
        file.write(&self.memory).map_err(stop)?;
        file.write(bytes).map_err(stop)?;
        self.memory = Vec::new();
        self.file = Some(file);
        Ok(())
    }

    /// The file's bytes ended: its kind is told, when too few came for it before.
    pub(crate) fn end(&mut self) -> Result<(), Stop> {
        self.check(&[], true)?;
        if let Some(file) = &mut self.file {
            file.file.take().map_or(Ok(()), |mut open| open.flush()).map_err(stop)?;
        }
        Ok(())
    }

    /// The whole body came: the file, kept for the request.
    pub(crate) fn finish(mut self) -> UploadedFile {
        let room = std::mem::replace(&mut self.reservation, Reservation::unbounded());
        let content = match self.file.take() {
            Some(file) => Content::Disk { file, _room: room },
            None => Content::Memory {
                bytes: std::mem::take(&mut self.memory),
                _room: room,
            },
        };
        UploadedFile {
            inner: Arc::new(Held {
                name: std::mem::take(&mut self.name),
                client_type: self.client_type.take(),
                file_type: self.detected,
                size: self.size,
                content: Mutex::new(content),
            }),
        }
    }

    /// Tells the file's kind once its first bytes came, then checks each piece of a text: `bytes` came after those
    /// before, and `last` when no more come. A refusal when the field does not take the kind the file shows.
    fn check(&mut self, bytes: &[u8], last: bool) -> Result<(), Stop> {
        const TAIL: usize = 3;
        let mut piece = bytes;
        if !self.typed {
            let needed = FileType::SIGNATURE_LEN - self.head.len();
            let (head, rest) = piece.split_at(needed.min(piece.len()));
            self.head.extend_from_slice(head);
            piece = rest;
            if self.head.len() < FileType::SIGNATURE_LEN && !last {
                return Ok(());
            }
            self.detected = FileType::detect(&self.head, last);
            self.typed = true;
            self.tail = self.head[self.head.len().saturating_sub(TAIL)..].to_vec();
        }
        if self.detected == Some(FileType::Text) {
            if FileType::is_text_piece(&self.tail, piece, last) {
                self.tail.extend_from_slice(piece);
                self.tail.drain(..self.tail.len().saturating_sub(TAIL));
            } else {
                self.detected = None;
            }
        }
        if !self.limits.takes(self.detected) {
            return Err(Stop::Refused(
                ValidationError::new(keys::WRONG_TYPE).with("file", self.name.as_str()),
            ));
        }
        Ok(())
    }
}

/// What a failure to keep a file's bytes stops: its field, when the server has no room; else the request.
fn stop(error: io::Error) -> Stop {
    if error.kind() == io::ErrorKind::StorageFull {
        Stop::Refused(ValidationError::new(keys::NO_ROOM))
    } else {
        Stop::Failed(error)
    }
}

/// A file's name as the browser told it, cleaned to be shown: its last part after a `/` or a `\`, without the
/// characters that control the terminal or the direction of the text, nor spaces around it, at most 255 characters;
/// `file` when nothing is left, or only `.` or `..`.
pub(crate) fn display_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c))
        .take(MAX_NAME)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() || clean == "." || clean == ".." {
        "file".to_owned()
    } else {
        clean.to_owned()
    }
}

/// The characters that change the direction of the text around them, which a name could use to show another
/// extension than its own.
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{061c}')
}

/// A file's type as the browser told it, lowercased, when it looks like one: a type and a subtype of visible ASCII,
/// with parameters perhaps.
pub(crate) fn client_type(told: &str) -> Option<String> {
    let valid = told.len() <= MAX_NAME
        && told
            .split(';')
            .next()
            .and_then(|kind| kind.trim().split_once('/'))
            .is_some_and(|(kind, sub)| !kind.is_empty() && !sub.is_empty())
        && told.bytes().all(|byte| byte.is_ascii_graphic() || byte == b' ');
    valid.then(|| told.to_ascii_lowercase())
}

/// A size in bytes as people read it: `512 B`, `1.5 KB`, `20 MB`.
pub(crate) fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 || size >= 10.0 || size.fract() == 0.0 {
        format!("{} {}", size.round(), UNITS[unit])
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own for a test, deleted at its end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("bails-test-{}", hex(&random_bytes::<8>())));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn files(&self) -> Vec<PathBuf> {
            let mut found = Vec::new();
            let mut dirs = vec![self.0.clone()];
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir).unwrap().flatten() {
                    if entry.file_type().unwrap().is_dir() {
                        dirs.push(entry.path());
                    } else {
                        found.push(entry.path());
                    }
                }
            }
            found
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn spooled(store: &TempStore, limits: FileLimits, pieces: &[&[u8]]) -> Result<UploadedFile, String> {
        let max_size = limits.max_size.unwrap_or(u64::MAX);
        let mut spool = store.spool("a.bin", Some("Image/PNG"), max_size, limits, None);
        let refused = |stop: Stop| match stop {
            Stop::Refused(error) => error.key().unwrap_or_default().to_owned(),
            Stop::NoRoom => "no room".to_owned(),
            Stop::Failed(error) => error.to_string(),
        };
        for piece in pieces {
            spool.write(piece).map_err(refused)?;
        }
        spool.end().map_err(refused)?;
        Ok(spool.finish())
    }

    #[test]
    fn the_files_kept_take_their_room_in_memory_and_on_disk_until_they_go() {
        let scratch = Scratch::new();
        let store = TempStore::new(scratch.0.clone(), 8).with_room(Some(Room::new(Some(20), None)));
        let kept = || store.room().unwrap().snapshot().kept();

        let small = spooled(&store, FileLimits::default(), &[b"abc", b"de"]).unwrap();
        let large = spooled(&store, FileLimits::default(), &[b"abcdef", b"ghij"]).unwrap();
        assert_eq!(kept(), 15, "in memory and on disk");
        assert_eq!(
            spooled(&store, FileLimits::default(), &[b"abcd", b"ef"]).unwrap_err(),
            "no room"
        );
        assert_eq!(kept(), 15, "a file refused gives back what it took");
        assert_eq!(scratch.files().len(), 1, "and leaves nothing on disk");

        large.persist(scratch.0.join("kept")).unwrap();
        assert_eq!(kept(), 5, "a file persisted is no longer the store's");
        let files = UploadedFiles::new(vec![("small".to_owned(), small)]);
        drop(files);
        assert_eq!(kept(), 0, "nor one whose request ended");
        assert_eq!(store.room().unwrap().snapshot().refused(), 1);
    }

    #[test]
    fn a_small_file_stays_in_memory_and_a_larger_one_goes_into_a_private_file() {
        let scratch = Scratch::new();
        let store = TempStore::new(scratch.0.clone(), 8);

        let small = spooled(&store, FileLimits::default(), &[b"abc", b"de"]).unwrap();
        assert_eq!(small.bytes().unwrap(), b"abcde");
        assert!(scratch.files().is_empty(), "nothing on disk");

        let large = spooled(&store, FileLimits::default(), &[b"abcdef", b"ghij"]).unwrap();
        let files = scratch.files();
        assert_eq!(files.len(), 1);
        assert_eq!(large.bytes().unwrap(), b"abcdefghij");
        assert_eq!(large.size(), 10);
        assert_eq!(large.client_type(), Some("image/png"));
        assert_eq!(large.file_type(), Some(FileType::Text));
        let dir = files[0].parent().unwrap();
        assert!(dir.file_name().unwrap().to_str().unwrap().starts_with(DIR_PREFIX));
        assert!(files[0].extension().is_some_and(|extension| extension == "part"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&files[0]).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::metadata(dir).unwrap().permissions().mode() & 0o777, 0o700);
        }

        let files = UploadedFiles::new(vec![("a".into(), small.clone()), ("b".into(), large.clone())]);
        drop(files);
        assert!(scratch.files().is_empty(), "the request ended");
        assert!(large.bytes().is_err() && small.bytes().is_err());
        assert_eq!(large.size(), 10, "what was said of it stays");

        drop(store);
        assert!(
            fs::read_dir(&scratch.0).unwrap().next().is_none(),
            "the directory went with the store"
        );
    }

    #[test]
    fn a_directory_another_application_swept_is_made_again() {
        let scratch = Scratch::new();
        let store = TempStore::new(scratch.0.clone(), 0);
        let first = spooled(&store, FileLimits::default(), &[b"first"]).unwrap();
        let swept = scratch.files()[0].parent().unwrap().to_owned();
        drop(first);
        fs::remove_dir_all(&swept).unwrap();

        let second = spooled(&store, FileLimits::default(), &[b"second"]).unwrap();
        assert_eq!(second.bytes().unwrap(), b"second");
        let files = scratch.files();
        assert_eq!(files.len(), 1);
        let dir = files[0].parent().unwrap().to_owned();
        assert_ne!(dir, swept, "under a new random name");
        assert!(dir.file_name().unwrap().to_str().unwrap().starts_with(DIR_PREFIX));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }

        drop(second);
        drop(store);
        assert!(
            fs::read_dir(&scratch.0).unwrap().next().is_none(),
            "the new directory went with the store"
        );
    }

    #[test]
    fn a_file_is_refused_as_its_bytes_come_and_leaves_nothing() {
        let scratch = Scratch::new();
        let store = TempStore::new(scratch.0.clone(), 0);
        let limits = FileLimits {
            max_size: Some(5),
            ..FileLimits::default()
        };

        assert_eq!(spooled(&store, limits, &[b"abc", b"def"]).unwrap_err(), keys::TOO_LARGE);
        assert!(scratch.files().is_empty());

        let png = FileLimits {
            types: FileType::Png.bit(),
            ..FileLimits::default()
        };
        assert_eq!(
            spooled(&store, png, &[b"GIF89a\x01\0\x01\0\0\0\0\0\0\0\0"]).unwrap_err(),
            keys::WRONG_TYPE
        );
        assert_eq!(
            spooled(&store, png, &[b"\x89PN"]).unwrap_err(),
            keys::WRONG_TYPE,
            "too short"
        );
        let file = spooled(&store, png, &[b"\x89PNG\r\n", b"\x1a\n\0\0\0\rIHDR", b"rest"]).unwrap();
        assert_eq!(file.file_type(), Some(FileType::Png));

        let text = FileLimits {
            types: FileType::Text.bit(),
            ..FileLimits::default()
        };
        assert_eq!(
            spooled(&store, text, &[b"plain text, long enough", b"\0 then a NUL"]).unwrap_err(),
            keys::WRONG_TYPE
        );
        drop(file);
        assert!(scratch.files().is_empty());
    }

    #[test]
    fn a_persisted_file_moves_and_never_replaces_another() {
        let scratch = Scratch::new();
        let store = TempStore::new(scratch.0.join("uploads"), 4);
        let kept = scratch.0.join("kept");
        fs::create_dir(&kept).unwrap();

        let large = spooled(&store, FileLimits::default(), &[b"0123456789"]).unwrap();
        let small = spooled(&store, FileLimits::default(), &[b"01"]).unwrap();
        large.persist(kept.join("large")).unwrap();
        small.persist(kept.join("small")).unwrap();
        assert_eq!(fs::read(kept.join("large")).unwrap(), b"0123456789");
        assert_eq!(fs::read(kept.join("small")).unwrap(), b"01");
        assert!(large.bytes().is_err(), "no longer the handle's");
        assert!(large.persist(kept.join("again")).is_err());

        let other = spooled(&store, FileLimits::default(), &[b"another file"]).unwrap();
        let error = other.persist(kept.join("large")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(kept.join("large")).unwrap(), b"0123456789", "not replaced");
        assert_eq!(other.bytes().unwrap(), b"another file", "still the handle's");

        drop(UploadedFiles::new(vec![
            ("l".into(), large),
            ("s".into(), small),
            ("o".into(), other),
        ]));
        let left: Vec<PathBuf> = scratch.files();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(left.iter().all(|path| path.starts_with(&kept)));
    }

    #[test]
    fn the_state_keeps_what_was_said_of_a_file_not_its_bytes() {
        let store = TempStore::new(std::env::temp_dir(), 64);
        let file = spooled(&store, FileLimits::default(), &[b"%PDF-1.7\nrest of it"]).unwrap();
        let json = serde_json::to_string(&file).unwrap();
        assert_eq!(
            json,
            r#"{"name":"a.bin","client_type":"image/png","file_type":"pdf","size":19}"#
        );
        let back: UploadedFile = serde_json::from_str(&json).unwrap();
        assert_eq!(back.file_name(), "a.bin");
        assert_eq!(back.file_type(), Some(FileType::Pdf));
        assert!(back.bytes().is_err());

        let forged: UploadedFile =
            serde_json::from_str(r#"{"name":"../x\u0007","client_type":"no type","file_type":null,"size":1}"#).unwrap();
        assert_eq!(forged.file_name(), "x");
        assert_eq!(forged.client_type(), None);
    }

    #[test]
    fn only_old_directories_of_bails_own_are_swept() {
        let scratch = Scratch::new();
        let base = &scratch.0;
        let own = base.join(format!("{DIR_PREFIX}own"));
        let old = base.join(format!("{DIR_PREFIX}old"));
        let other = base.join("someone-elses");
        for dir in [&own, &old, &other] {
            fs::create_dir(dir).unwrap();
            fs::write(dir.join("f"), b"x").unwrap();
        }
        fs::write(base.join(format!("{DIR_PREFIX}file")), b"x").unwrap();
        let owned = fs::symlink_metadata(&own).unwrap();

        sweep(base, &own, &owned, crate::clock::system_now());
        assert!(old.exists(), "not old yet");

        sweep(
            base,
            &own,
            &owned,
            crate::clock::system_now() + ABANDONED + Duration::from_secs(60),
        );
        assert!(!old.exists());
        assert!(own.exists() && other.exists() && base.join(format!("{DIR_PREFIX}file")).exists());
    }

    #[test]
    fn names_are_cleaned_to_be_shown_and_types_kept_when_they_look_like_types() {
        assert_eq!(display_name("C:\\Users\\ana\\photo.png"), "photo.png");
        assert_eq!(display_name("../../etc/passwd"), "passwd");
        assert_eq!(display_name(" a\u{0}b\u{202e}gnp.exe "), "abgnp.exe");
        assert_eq!(display_name(".."), "file");
        assert_eq!(display_name(""), "file");
        assert_eq!(display_name(&"x".repeat(300)).len(), 255);
        assert_eq!(
            client_type("Text/CSV; charset=UTF-8").as_deref(),
            Some("text/csv; charset=utf-8")
        );
        assert_eq!(client_type("png"), None);
        assert_eq!(client_type("a/b\r\nX: y"), None);
        assert_eq!(client_type(""), None);
    }

    #[test]
    fn limits_travel_as_text() {
        let limits = FileLimits {
            max_size: Some(2 * 1024 * 1024),
            max_files: Some(3),
            max_total: None,
            types: FileType::Png.bit() | FileType::Jpeg.bit(),
        };
        assert_eq!(limits.encode(), "v1-2097152-3-0-3");
        assert_eq!(FileLimits::decode(&limits.encode()), Some(limits));
        assert_eq!(FileLimits::decode("2097152-3-0-3"), Some(limits), "before the formats");
        assert_eq!(FileLimits::decode("v2-2097152-3-0-3"), None, "a newer format");
        assert_eq!(FileLimits::decode("v1-v1-2097152-3-0-3"), None);
        assert_eq!(FileLimits::decode("1-2-3"), None);
        assert_eq!(FileLimits::decode("1-2-3-4-5"), None);
        assert_eq!(FileLimits::decode("1-2-3-256"), None);
        assert_eq!(FileLimits::decode("-1-2-3-4"), None);
        assert!(limits.takes(Some(FileType::Png)) && !limits.takes(Some(FileType::Gif)) && !limits.takes(None));
        assert!(FileLimits::default().takes(None));
    }

    #[test]
    fn sizes_read_as_people_read_them() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(20 * 1024 * 1024), "20 MB");
    }
}
