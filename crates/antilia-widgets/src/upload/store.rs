//! Where the uploads are kept while they come and until a handler takes them: the [`UploadStore`] trait, and
//! [`DiskStore`], which keeps them in a folder.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::FileType;

/// The id of an upload: 32 lower-case hexadecimal digits, 128 random bits, the last segment of its URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UploadId(String);

impl UploadId {
    /// A new, random id.
    pub fn generate() -> Self {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).expect("the operating system gives random bytes");
        Self(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// The id `text`, when it is one: 32 lower-case hexadecimal digits, so it can name a file.
    pub fn parse(text: &str) -> Option<Self> {
        let valid = text.len() == 32 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        valid.then(|| Self(text.to_owned()))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for UploadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a store keeps of an upload besides its bytes: whose it is, what it may be, and how far it got.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadRecord {
    /// The upload's id.
    pub id: UploadId,
    /// The key of the session that made it ([`SessionKey`](bails::SessionKey)), the only one that may go on with it,
    /// read it, or give it to a form, but for an upload of an [owner](Self::owner), whose sessions all may.
    pub session: String,
    /// The owner its field named ([`UploadField::owner`](super::UploadField::owner)); `None` for its session.
    #[serde(default)]
    pub owner: Option<String>,
    /// The path of the upload field it was made for, which alone takes it on a submit, with the fields of its
    /// context.
    pub field: String,
    /// The context of the application's own its field named ([`UploadField::context`](super::UploadField::context)),
    /// whose fields go on with it and take it; `None` for none.
    #[serde(default)]
    pub context: Option<String>,
    /// The file's name, as the browser told it, without its folders.
    pub name: String,
    /// The file's content type, as the browser told it; the one its content shows, once it is known.
    pub content_type: String,
    /// The file's content type as the browser told it, which the file chosen again has to have to go on with it.
    #[serde(default)]
    pub told_type: String,
    /// When the file was last changed, as the browser told it, in milliseconds since 1970; zero when it did not.
    #[serde(default)]
    pub modified: u64,
    /// The file's size, in bytes.
    pub length: u64,
    /// The bytes received.
    pub offset: u64,
    /// The largest the file may be, from the field's grant.
    pub max_size: u64,
    /// The types the file may be of, checked by its content; any when empty.
    pub types: Vec<FileType>,
    /// The type its content shows, once its first bytes came ([`typed`](Self::typed)); `None` for none the field
    /// knows. For text, every piece so far was.
    pub detected: Option<FileType>,
    /// Whether its first bytes came, so [`detected`](Self::detected) tells its type.
    pub typed: bool,
    /// When it was made, in seconds since 1970.
    pub created: u64,
    /// When bytes last came, or it was made, in seconds since 1970: it expires that long after.
    pub touched: u64,
}

impl UploadRecord {
    /// Whether all its bytes came.
    pub fn is_finished(&self) -> bool {
        self.offset == self.length
    }

    /// Its size, or its largest while a form sends it whole.
    pub(crate) fn reserved(&self) -> u64 {
        self.length.min(self.max_size)
    }
}

/// Where uploads are kept while their pieces come (#66): each upload's bytes and its [`UploadRecord`]. The tus
/// server writes through it, the upload field reads the records of the uploads a form sends, and a handler takes the
/// finished ones with [`Uploads::persist`](super::Uploads::persist) or reads them with
/// [`Uploads::open`](super::Uploads::open).
///
/// Its methods block, as files do: a store over a network keeps them short, or hands the work to a thread of its own.
/// [`DiskStore`] keeps them in a folder.
pub trait UploadStore: Send + Sync + 'static {
    /// Keeps a new upload, of no bytes yet.
    fn create(&self, record: &UploadRecord) -> io::Result<()>;

    /// The record of upload `id`; `None` when there is none.
    fn record(&self, id: &UploadId) -> io::Result<Option<UploadRecord>>;

    /// Keeps `record` in place of the upload's record.
    fn update(&self, record: &UploadRecord) -> io::Result<()>;

    /// Writes `bytes` into the upload's bytes at `offset`, dropping what came after it.
    fn write(&self, id: &UploadId, offset: u64, bytes: &[u8]) -> io::Result<()>;

    /// Reads up to `len` of the upload's bytes from `offset`.
    fn read(&self, id: &UploadId, offset: u64, len: usize) -> io::Result<Vec<u8>>;

    /// Opens the upload's bytes, to read them all.
    fn open(&self, id: &UploadId) -> io::Result<Box<dyn Read + Send>>;

    /// Moves the upload's bytes to the file `to`, and forgets the upload.
    fn persist(&self, id: &UploadId, to: &Path) -> io::Result<()>;

    /// Forgets the upload and its bytes; nothing when there is no such upload.
    fn delete(&self, id: &UploadId) -> io::Result<()>;

    /// The records of all uploads kept.
    fn records(&self) -> io::Result<Vec<UploadRecord>>;

    /// The bytes free where the uploads are kept, of which
    /// [`min_free_space`](super::UploadsBuilder::min_free_space) stay free; `None`, the default, when the store
    /// cannot tell. A store around another passes its answer on.
    fn free_space(&self) -> io::Result<Option<u64>> {
        Ok(None)
    }
}

/// An [`UploadStore`] in a folder: each upload's bytes in a file named after its id, and its record beside it, as
/// JSON, in `<id>.json`. The folder is made when it is not there.
#[derive(Debug)]
pub struct DiskStore {
    folder: PathBuf,
}

impl DiskStore {
    /// A store in `folder`, which it makes when it is not there.
    pub fn new(folder: impl Into<PathBuf>) -> io::Result<Self> {
        let folder = folder.into();
        fs::create_dir_all(&folder)?;
        Ok(Self { folder })
    }

    /// The folder it keeps the uploads in.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn data(&self, id: &UploadId) -> PathBuf {
        self.folder.join(id.as_str())
    }

    fn info(&self, id: &UploadId) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }

    /// Writes `record` into a file beside its own, and puts it in place, so a reader never finds half of it.
    fn save(&self, record: &UploadRecord) -> io::Result<()> {
        let json = serde_json::to_vec(record).map_err(io::Error::other)?;
        let next = self.folder.join(format!("{}.json.next", record.id));
        fs::write(&next, json)?;
        fs::rename(next, self.info(&record.id))
    }

    fn found(&self, id: &UploadId) -> io::Result<()> {
        if self.info(id).exists() {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("there is no upload {id}"),
            ))
        }
    }
}

impl UploadStore for DiskStore {
    fn create(&self, record: &UploadRecord) -> io::Result<()> {
        File::create(self.data(&record.id))?;
        self.save(record)
    }

    fn record(&self, id: &UploadId) -> io::Result<Option<UploadRecord>> {
        match fs::read(self.info(id)) {
            Ok(json) => serde_json::from_slice(&json).map(Some).map_err(io::Error::other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn update(&self, record: &UploadRecord) -> io::Result<()> {
        self.found(&record.id)?;
        self.save(record)
    }

    fn write(&self, id: &UploadId, offset: u64, bytes: &[u8]) -> io::Result<()> {
        self.found(id)?;
        let mut file = OpenOptions::new().write(true).open(self.data(id))?;
        file.set_len(offset)?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)?;
        file.sync_data()
    }

    fn read(&self, id: &UploadId, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let mut file = File::open(self.data(id))?;
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::with_capacity(len);
        file.take(len as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn open(&self, id: &UploadId) -> io::Result<Box<dyn Read + Send>> {
        Ok(Box::new(File::open(self.data(id))?))
    }

    fn persist(&self, id: &UploadId, to: &Path) -> io::Result<()> {
        self.found(id)?;
        let from = self.data(id);
        if fs::rename(&from, to).is_err() {
            // Another file system: copied, then the store's copy goes.
            fs::copy(&from, to)?;
            fs::remove_file(&from)?;
        }
        fs::remove_file(self.info(id))
    }

    fn delete(&self, id: &UploadId) -> io::Result<()> {
        for path in [self.info(id), self.data(id)] {
            match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    fn records(&self) -> io::Result<Vec<UploadRecord>> {
        let mut records = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let name = entry?.file_name();
            let id = name
                .to_str()
                .and_then(|name| name.strip_suffix(".json"))
                .and_then(UploadId::parse);
            if let Some(record) = id.map(|id| self.record(&id)).transpose()?.flatten() {
                records.push(record);
            }
        }
        Ok(records)
    }

    fn free_space(&self) -> io::Result<Option<u64>> {
        fs4::available_space(&self.folder).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_32_lower_case_hexadecimal_digits() {
        let id = UploadId::generate();
        assert_eq!(UploadId::parse(id.as_str()), Some(id.clone()));
        assert_ne!(UploadId::generate(), id);
        for wrong in [
            "",
            "../etc/passwd",
            "0123456789ABCDEF0123456789abcdef",
            "0123456789abcdef",
        ] {
            assert_eq!(UploadId::parse(wrong), None, "{wrong}");
        }
    }
}
