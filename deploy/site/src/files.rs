//! The files the album and the claims keep (#200): each visitor's in a folder of its own, with a limit of bytes, and
//! deleted with the visitor, a limit of folders at once; the pieces of the album's uploads, of every visitor, with a
//! limit in all; and the forms that bring files whole, a few at once, as their files wait on disk while their requests
//! last.
//!
//! Everything is under one folder, the root: `BAILS_SITE_FILES`, a volume in the container, on the instance's disk
//! rather than in its memory; else a new folder of the system's temporary one, deleted with the site.
//!
//! ```text
//! <root>/album/incoming/          the album's uploads, every visitor's, in a BoundedStore: their pieces, and the
//!                                 files of a form sent whole
//! <root>/album/spool/             where Bails keeps any other file a form brings while its request lasts
//! <root>/album/visitors/<key>/    a visitor's photos and notes, under their uploads' ids
//! <root>/claims/spool/            where Bails keeps a claim's files while its request lasts
//! <root>/claims/visitors/<key>/   a visitor's claims' files, under the handler's own names
//! ```
//!
//! The site names every folder and file there itself: a visitor's folder by 32 hexadecimal digits from the operating
//! system's CSPRNG, never the visitor's own number, and the files by the uploads' ids or the claims' numbers; nothing a
//! request brings names a path. Nothing there is served: the pages list what was kept from their state.
//!
//! At every start the site empties `album` and `claims` under the root, and nothing else there: what they held belonged
//! to visitors and sessions that are gone, which are kept in memory. A visitor's folder is deleted when the visitor is
//! forgotten ([`Visitors`](crate::visitors::Visitors)) and the last of its requests running ended.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use antilia_widgets::upload::{DiskStore, UploadId, UploadRecord, UploadStore};
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::header::{CONTENT_TYPE, RETRY_AFTER};
use http::{Extensions, HeaderValue, Method, StatusCode};
use tokio::sync::Semaphore;

use crate::visitors::random_key;

/// The folder the site keeps its files in, made ready at start.
#[derive(Debug)]
pub struct Root {
    path: PathBuf,
    /// Whether the site made it, in the system's temporary folder, and deletes it when it goes.
    temporary: bool,
}

impl Root {
    /// The folder at `path`, made when it is not there. An error when it is a symbolic link, which the site does not
    /// follow, or no folder.
    pub fn at(path: &Path) -> io::Result<Root> {
        match fs::symlink_metadata(path) {
            Ok(found) if found.file_type().is_symlink() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the folder of the files is a symbolic link: name the folder itself",
                ));
            }
            Ok(found) if !found.is_dir() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the folder of the files is no folder",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir_all(path)?,
            Err(error) => return Err(error),
        }
        Ok(Root {
            path: fs::canonicalize(path)?,
            temporary: false,
        })
    }

    /// A new folder in the system's temporary one, deleted when the site goes: for a developer's computer and the
    /// tests.
    pub fn temporary() -> io::Result<Root> {
        let path = std::env::temp_dir().join(format!("bails-site-{}", random_key()));
        new_folder(&path)?;
        Ok(Root {
            path: fs::canonicalize(&path)?,
            temporary: true,
        })
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The folder of the example `name`, `<root>/<name>`, emptied of what a run before left, with the folders
    /// `parts` in it, empty. A symbolic link there is removed, never followed.
    pub fn example(&self, name: &str, parts: &[&str]) -> io::Result<PathBuf> {
        let folder = self.path.join(name);
        remove(&folder)?;
        new_folder(&folder)?;
        for part in parts {
            new_folder(&folder.join(part))?;
        }
        Ok(folder)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        if self.temporary
            && let Err(error) = fs::remove_dir_all(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!("bails-site: the temporary folder of the files could not be deleted: {error}");
        }
    }
}

/// Removes what is at `path`: a folder with all it holds, without following a symbolic link in it, or a file or a
/// link; nothing when nothing is there.
fn remove(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Makes the folder `path`, which must not be there, readable by the server's user alone on Unix.
fn new_folder(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// The visitors' folders of an example, `<root>/<example>/visitors`, each with a limit of bytes, and a limit of folders
/// at once: those of the visitors kept, and those of visitors gone whose requests still run, which hold their folders.
/// A folder past it keeps nothing, so that the files on disk stay within the limit of folders times their bytes, even
/// when one client makes new visitors and holds requests of those it pushed out.
#[derive(Clone, Debug)]
pub struct VisitorFolders {
    folder: PathBuf,
    limit: u64,
    most: usize,
    /// How many folders are there.
    live: Arc<AtomicUsize>,
    /// The root, which a temporary one keeps while the folders are in use.
    root: Arc<Root>,
}

/// A visitor's new folder.
#[derive(Debug)]
pub struct Made {
    /// Where it is.
    pub path: PathBuf,
    /// The most bytes it may hold: none past the limit of folders.
    pub limit: u64,
    /// What deletes it once it goes.
    pub keep: Arc<Keep>,
}

impl VisitorFolders {
    /// The folders in `folder`, under `root`, each of `limit` bytes at most, and `most` of them that hold any.
    pub fn new(root: Arc<Root>, folder: PathBuf, limit: u64, most: usize) -> Self {
        Self {
            folder,
            limit,
            most,
            live: Arc::default(),
            root,
        }
    }

    /// A new visitor's folder, named by 32 random hexadecimal digits, and what deletes it once it goes; with no byte
    /// when there are as many folders as the limit says already. A folder that could not be made is not there, so its
    /// visitor keeps nothing and its pages say why.
    pub fn make(&self) -> Made {
        let path = self.folder.join(random_key());
        if let Err(error) = new_folder(&path) {
            eprintln!("bails-site: a visitor's folder could not be made: {error}");
        }
        let others = self.live.fetch_add(1, Ordering::SeqCst);
        Made {
            path: path.clone(),
            limit: if others < self.most { self.limit } else { 0 },
            keep: Arc::new(Keep {
                path,
                live: Arc::clone(&self.live),
                _root: Arc::clone(&self.root),
            }),
        }
    }
}

/// A visitor's folder, which it deletes when it goes: when the visitor is forgotten, and the last of its requests that
/// held it ended, so that no handler moves a file into a folder going away.
#[derive(Debug)]
pub struct Keep {
    path: PathBuf,
    /// The count of the folders there, which it leaves.
    live: Arc<AtomicUsize>,
    _root: Arc<Root>,
}

impl Keep {
    /// Where the folder is.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Keep {
    fn drop(&mut self) {
        let path = std::mem::take(&mut self.path);
        let live = Arc::clone(&self.live);
        let delete = move || {
            if let Err(error) = remove(&path) {
                eprintln!("bails-site: a visitor's folder could not be deleted: {error}");
            }
            live.fetch_sub(1, Ordering::SeqCst);
        };
        // Off the runtime's threads when there is one: the folder may hold some megabytes.
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(delete)),
            Err(_) => delete(),
        }
    }
}

/// What a visitor of the album or the claims brings to each of its requests: the example's folder, `F`, and what
/// keeps it while the request runs.
#[derive(Clone, Debug)]
pub struct Visit<F> {
    /// The example's folder, which its handler finds in the request's extensions.
    pub folder: F,
    /// What deletes the folder once nothing holds it.
    pub keep: Arc<Keep>,
}

/// Puts a visitor's folder into a request's extensions, and what keeps it there while the request runs.
pub fn put<F: Clone + Send + Sync + 'static>(visit: Visit<F>, extensions: &mut Extensions) {
    extensions.insert(visit.folder);
    extensions.insert(visit.keep);
}

/// What each upload takes on disk besides its bytes, counted against a [`BoundedStore`]'s limit: its record, and a
/// block of the file system each for it and its bytes' file.
pub const UPLOAD_OVERHEAD: u64 = 8 * 1024;

/// A [`DiskStore`] whose uploads may take a limited number of bytes together, their [overhead](UPLOAD_OVERHEAD)
/// counted: a new upload, or a piece, past it is refused as [`StorageFull`](io::ErrorKind::StorageFull), which the
/// uploader shows as no room for the file. The bytes count from when they are written until the upload is moved into
/// a folder or deleted, as when it expires; the store starts empty, as the site empties its folder at start.
pub struct BoundedStore {
    inner: DiskStore,
    most: u64,
    counted: Mutex<Counted>,
}

/// The bytes a [`BoundedStore`] counts: each upload's, and all.
#[derive(Default)]
struct Counted {
    sizes: HashMap<UploadId, u64>,
    total: u64,
}

impl BoundedStore {
    /// `inner`, whose uploads may take `most` bytes together.
    pub fn new(inner: DiskStore, most: u64) -> Self {
        Self {
            inner,
            most,
            counted: Mutex::default(),
        }
    }

    /// The bytes its uploads take now, their overhead counted.
    pub fn used(&self) -> u64 {
        self.lock().total
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Counted> {
        self.counted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Counts `size` bytes for upload `id` in place of what it had, when they fit; gives what it had.
    fn reserve(&self, id: &UploadId, size: u64) -> io::Result<Option<u64>> {
        let mut counted = self.lock();
        let before = counted.sizes.get(id).copied();
        let total = counted.total - before.map_or(0, |before| before + UPLOAD_OVERHEAD) + size + UPLOAD_OVERHEAD;
        if total > self.most {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "the uploads have no room left",
            ));
        }
        counted.total = total;
        counted.sizes.insert(id.clone(), size);
        Ok(before)
    }

    /// Counts what upload `id` had again, `before`, or nothing for it.
    fn restore(&self, id: &UploadId, before: Option<u64>) {
        let mut counted = self.lock();
        if let Some(size) = counted.sizes.remove(id) {
            counted.total -= size + UPLOAD_OVERHEAD;
        }
        if let Some(before) = before {
            counted.total += before + UPLOAD_OVERHEAD;
            counted.sizes.insert(id.clone(), before);
        }
    }
}

impl UploadStore for BoundedStore {
    fn create(&self, record: &UploadRecord) -> io::Result<()> {
        let before = self.reserve(&record.id, 0)?;
        self.inner
            .create(record)
            .inspect_err(|_| self.restore(&record.id, before))
    }

    fn record(&self, id: &UploadId) -> io::Result<Option<UploadRecord>> {
        self.inner.record(id)
    }

    fn update(&self, record: &UploadRecord) -> io::Result<()> {
        self.inner.update(record)
    }

    fn write(&self, id: &UploadId, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let before = self.reserve(id, offset.saturating_add(bytes.len() as u64))?;
        self.inner
            .write(id, offset, bytes)
            .inspect_err(|_| self.restore(id, before))
    }

    fn read(&self, id: &UploadId, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        self.inner.read(id, offset, len)
    }

    fn open(&self, id: &UploadId) -> io::Result<Box<dyn Read + Send>> {
        self.inner.open(id)
    }

    fn persist(&self, id: &UploadId, to: &Path) -> io::Result<()> {
        self.inner.persist(id, to)?;
        self.restore(id, None);
        Ok(())
    }

    fn delete(&self, id: &UploadId) -> io::Result<()> {
        self.inner.delete(id)?;
        self.restore(id, None);
        Ok(())
    }

    fn records(&self) -> io::Result<Vec<UploadRecord>> {
        self.inner.records()
    }

    fn free_space(&self) -> io::Result<Option<u64>> {
        self.inner.free_space()
    }
}

/// The middleware that lets a limited number of forms with files, `multipart/form-data`, in at once, whose files wait
/// on disk while their requests last; another is answered `503 Service Unavailable`, to try again in a few seconds.
pub async fn gate(State(open): State<Arc<Semaphore>>, request: Request, next: Next) -> Response {
    if !brings_files(&request) {
        return next.run(request).await;
    }
    let Ok(_admitted) = open.try_acquire() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (RETRY_AFTER, HeaderValue::from_static("5")),
                (CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8")),
            ],
            "Too many files are being sent: try again in a few seconds.\n",
        )
            .into_response();
    };
    next.run(request).await
}

/// Whether the request is a form that may bring files: a `POST` of `multipart/form-data`.
fn brings_files(request: &Request) -> bool {
    request.method() == Method::POST
        && request
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok())
            .is_some_and(|kind| {
                kind.trim_start()
                    .get(..19)
                    .is_some_and(|start| start.eq_ignore_ascii_case("multipart/form-data"))
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &UploadId) -> UploadRecord {
        UploadRecord {
            id: id.clone(),
            session: "s".into(),
            owner: None,
            field: "page:form:photos".into(),
            context: None,
            name: "a.png".into(),
            content_type: "image/png".into(),
            told_type: "image/png".into(),
            modified: 0,
            length: 30,
            offset: 0,
            max_size: 30,
            types: Vec::new(),
            detected: None,
            typed: false,
            created: 0,
            touched: 0,
        }
    }

    #[test]
    fn a_bounded_store_refuses_what_passes_its_limit_and_frees_what_goes() {
        let root = Root::temporary().unwrap();
        let store = BoundedStore::new(
            DiskStore::new(root.path().join("incoming")).unwrap(),
            2 * UPLOAD_OVERHEAD + 30,
        );
        let (one, two, three) = (UploadId::generate(), UploadId::generate(), UploadId::generate());
        store.create(&record(&one)).unwrap();
        store.write(&one, 0, &[1; 10]).unwrap();
        store.create(&record(&two)).unwrap();
        store.write(&two, 0, &[2; 20]).unwrap();
        assert_eq!(store.used(), 2 * UPLOAD_OVERHEAD + 30);
        let full = store.write(&two, 20, &[2]).unwrap_err();
        assert_eq!(full.kind(), io::ErrorKind::StorageFull);
        assert_eq!(
            store.create(&record(&three)).unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        // A piece written again from an offset counts the upload's new size.
        store.write(&two, 5, &[2; 5]).unwrap();
        assert_eq!(store.used(), 2 * UPLOAD_OVERHEAD + 20);
        store.delete(&one).unwrap();
        store.persist(&two, &root.path().join("kept")).unwrap();
        assert_eq!(store.used(), 0);
        store.create(&record(&three)).unwrap();
    }

    #[test]
    fn the_root_refuses_a_symbolic_link_and_an_example_is_emptied() {
        let root = Root::temporary().unwrap();
        #[cfg(unix)]
        {
            let link = root.path().join("link");
            std::os::unix::fs::symlink(root.path(), &link).unwrap();
            assert_eq!(Root::at(&link).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        }
        let album = root.example("album", &["visitors"]).unwrap();
        fs::write(album.join("visitors").join("left"), b"from a run before").unwrap();
        let outside = root.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("kept"), b"not the site's").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, album.join("visitors").join("away")).unwrap();
        let album = root.example("album", &["visitors"]).unwrap();
        assert_eq!(fs::read_dir(album.join("visitors")).unwrap().count(), 0);
        assert!(outside.join("kept").exists(), "a link is removed, never followed");
    }

    #[tokio::test]
    async fn a_visitors_folder_goes_with_the_last_that_held_it() {
        let root = Arc::new(Root::temporary().unwrap());
        let folder = root.example("claims", &["visitors"]).unwrap().join("visitors");
        let folders = VisitorFolders::new(Arc::clone(&root), folder, 100, 8);
        let Made { path, limit, keep } = folders.make();
        assert_eq!(limit, 100);
        assert!(path.is_dir());
        assert_eq!(path.file_name().unwrap().len(), 32);
        fs::write(path.join("claim-1-0.png"), b"png").unwrap();
        let request = Arc::clone(&keep);
        drop(keep);
        assert!(path.is_dir(), "a request still holds it");
        drop(request);
        for _ in 0..100 {
            if !path.exists() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the folder was not deleted");
    }

    #[tokio::test]
    async fn a_folder_past_the_limit_of_folders_keeps_nothing_until_one_went() {
        let root = Arc::new(Root::temporary().unwrap());
        let folder = root.example("album", &["visitors"]).unwrap().join("visitors");
        let folders = VisitorFolders::new(Arc::clone(&root), folder, 100, 2);
        let (one, two) = (folders.make(), folders.make());
        assert_eq!((one.limit, two.limit), (100, 100));
        let three = folders.make();
        assert_eq!(three.limit, 0);
        assert!(three.path.is_dir());
        drop(three);
        drop(one);
        for _ in 0..100 {
            if folders.make().limit == 100 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the folders that went still count");
    }
}
