//! Resumable uploads (#66): files sent in pieces with the uploader of Advanced Widgets (`resumable-upload.ts`), over
//! the [tus protocol 1.0](https://tus.io/protocols/resumable-upload), which pause, resume and survive a broken
//! connection without starting again.
//!
//! - [`UploadField`] is a form field: the uploader draws it in the browser, and its value is the uploads finished,
//!   a `Vec<`[`Upload`]`>`, which the form's handler takes ([`Uploads::persist`]) or reads ([`Uploads::open`]).
//! - [`Uploads`] is the tus server's side the application sets up: where the pieces are kept, an [`UploadStore`]
//!   ([`DiskStore`] first), how long an upload not finished, or not taken, is kept, and the key its grants are signed
//!   with. [`UploadsExt::uploads`] mounts its resources and puts it into every request's extensions.
//! - When the uploader does not start, the field's file input stays in the form, which sends its files whole with the
//!   submit, as `multipart/form-data`: [`Uploads`] takes them too, as the application's
//!   [`FileParts`](bails::form::FileParts), into the same store and within the same limits.
//!
//! Bails' own file fields, [`FileField`](bails::form::FileField) and [`FilesField`](bails::form::FilesField) (#177),
//! send their files whole with the form, with a bar of how much went ([`UploadProgress`](bails::form::UploadProgress)),
//! and need nothing but Bails: they suit a photo or a few documents. This field suits large files, or users on a poor
//! connection, whose uploads must survive a broken one.
//!
//! ```no_run
//! use bails::{App, Button, Component, Form, Page, PageContext, Result, lens, template};
//! use antilia_widgets::upload::{FileType, Upload, UploadField, Uploads, UploadsExt};
//! use antilia_widgets::WidgetsExt;
//! use serde::{Deserialize, Serialize};
//!
//! // <form bails:id="form"><div bails:id="photos"></div><button bails:id="save">Save</button></form>
//! #[template("tests/templates/photos.html")]
//! struct PhotosView;
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Album {
//!     photos: Vec<Upload>,
//! }
//!
//! struct AlbumPage;
//!
//! impl Page for AlbumPage {
//!     type Params = ();
//!     type State = Album;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
//!         Ok(Album::default())
//!     }
//!
//!     fn build(_album: &Album) -> Box<dyn Component<Album>> {
//!         Box::new(PhotosView {
//!             form: Form::new(photos_view::Form {
//!                 photos: UploadField::new(lens!(Album => photos))
//!                     .required()
//!                     .max_files(5)
//!                     .max_size(20 * 1024 * 1024)
//!                     .types(&[FileType::Jpeg, FileType::Png]),
//!                 save: Button::new(|album: &mut Album, cx| {
//!                     let uploads = cx.extension::<Uploads>().expect("the application has its uploads");
//!                     for photo in album.photos.drain(..) {
//!                         let to = std::path::Path::new("/srv/photos").join(photo.id().as_str());
//!                         uploads.persist(&photo, &to).expect("the photo is kept");
//!                     }
//!                 }),
//!             }),
//!         })
//!     }
//! }
//!
//! let uploads = Uploads::new(antilia_widgets::upload::DiskStore::new("/var/tmp/uploads")?);
//! let app = App::builder().widgets().uploads("/uploads", uploads).mount::<AlbumPage>("/album").build();
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! # The protocol
//!
//! The field writes into its page a grant: its path, its limits and when the grant expires, signed with the uploads'
//! key and the key of the session the page is rendered for, which the page does not hold, in a hidden input before
//! its file input, named after the field with [`GRANT_SUFFIX`]: `photos.grant`. The uploader starts each
//! file with a `POST` to the uploads' path (the creation of tus) with the grant; the server checks it with the
//! request's own session, so a grant copied into another session is refused, and keeps the upload with the session's
//! key and the grant's limits. Then the pieces come by `PATCH` to the upload's URL, `HEAD` tells how far it got after
//! a pause or a broken connection, and `DELETE` cancels it (the termination of tus). Each request must come from the
//! session that made the upload: another session's is told there is no such upload. Requests that change things come
//! from the page's own site with the session's request token, as events do.
//!
//! The limits are checked on every piece: the size the upload said, which may be no larger than the field's largest,
//! and no piece past it; the type, told by the content once its first bytes came ([`FileType`]), and for text by every
//! piece; the number of files, as an upload starts, among those of the session for the field. A file refused is
//! deleted at once. The answers name what was refused in the header `Wicket-Upload-Error`, the uploader's, with the
//! key of its text.
//!
//! On a submit, the field takes the uploads the browser names, each finished, made by the same session for the field
//! itself, and within its limits; any other id, such as one made up, is the field's error.
//!
//! # Files sent whole
//!
//! A form whose uploader did not start sends its files with the submit, after the field's grant (`docs/ajax-protocol.md`
//! of Bails). Each goes into the store as its bytes come, once the request token proved the page and the grant the
//! field: no larger than the field's largest, nor than the application's
//! [file limit](bails::AppBuilder::file_limit), of a type it takes, told by the content as for pieces, and no more
//! files than it takes. The field's value is their ids, as if the uploader had sent them; a file refused is the field's
//! error, and a body broken off keeps none of its files.
//!
//! # Expiry
//!
//! An upload not finished, or finished and not taken by a handler, is deleted [an hour](UploadsBuilder::expiry) after
//! its last piece. The server looks for those at most once a minute, as requests come; [`Uploads::sweep`] does it
//! when the application wants, as from a timer.

mod field;
mod grant;
mod multipart;
mod store;
mod tus;
mod types;

use std::collections::HashSet;
use std::fmt;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use bails::AppBuilder;
use bails::asset::Asset;
use serde::{Deserialize, Serialize};

pub use field::{GRANT_SUFFIX, UploadField, UploaderOptions};
pub use store::{DiskStore, UploadId, UploadRecord, UploadStore};
pub use types::FileType;

use self::grant::Grant;
use crate::{Widget, assets};

/// An upload finished, the value of an [`UploadField`]: what the browser said of the file, and the type its content
/// shows. Its bytes stay in the [`Uploads`]' store until a handler takes them with [`Uploads::persist`], or they
/// expire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Upload {
    id: UploadId,
    name: String,
    content_type: String,
    size: u64,
}

impl Upload {
    /// The upload's id, in the store.
    pub fn id(&self) -> &UploadId {
        &self.id
    }

    /// The file's name, as the browser told it, without its folders; never empty.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's content type: the one its content shows, as `image/png`, else the one the browser told.
    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    /// The file's size, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    fn of(record: &UploadRecord) -> Self {
        Self {
            id: record.id.clone(),
            name: record.name.clone(),
            content_type: record.content_type.clone(),
            size: record.length,
        }
    }
}

/// The application's resumable uploads: where they are kept, for how long, and the key their grants are signed with.
/// See the [module](self).
///
/// It is also the application's [`FileParts`](bails::form::FileParts), which takes the files of the upload fields
/// a form sends whole, as [`UploadsExt::uploads`] sets it up.
///
/// Clones share everything, as the requests' extensions need.
#[derive(Clone)]
pub struct Uploads {
    inner: Arc<Inner>,
}

struct Inner {
    store: Box<dyn UploadStore>,
    key: [u8; 32],
    expiry: Duration,
    grant_expiry: Duration,
    chunk_size: u64,
    max_unfinished: usize,
    /// The uploads a request is writing or deleting now: another one waits.
    busy: Mutex<HashSet<UploadId>>,
    /// When the expired uploads were last looked for, in seconds since 1970.
    swept: AtomicU64,
}

impl fmt::Debug for Uploads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Uploads")
            .field("expiry", &self.inner.expiry)
            .field("chunk_size", &self.inner.chunk_size)
            .finish_non_exhaustive()
    }
}

/// How often the expired uploads are looked for, as requests come.
const SWEEP_INTERVAL: u64 = 60;

impl Uploads {
    /// The uploads kept in `store`, with the defaults of [`UploadsBuilder`].
    pub fn new(store: impl UploadStore) -> Self {
        Self::builder(store).build()
    }

    /// Starts building the uploads kept in `store`.
    pub fn builder(store: impl UploadStore) -> UploadsBuilder {
        UploadsBuilder {
            store: Box::new(store),
            key: None,
            expiry: Duration::from_secs(60 * 60),
            grant_expiry: Duration::from_secs(12 * 60 * 60),
            chunk_size: 1024 * 1024,
            max_unfinished: 10,
        }
    }

    /// The store the uploads are kept in.
    pub fn store(&self) -> &dyn UploadStore {
        self.inner.store.as_ref()
    }

    /// Reads the bytes of `upload`. An error when the store has no such upload finished.
    pub fn open(&self, upload: &Upload) -> io::Result<Box<dyn Read + Send>> {
        self.finished(upload)?;
        self.inner.store.open(&upload.id)
    }

    /// Moves the bytes of `upload` to the file `to`, where the application keeps them, and forgets the upload. An
    /// error when the store has no such upload finished.
    pub fn persist(&self, upload: &Upload, to: &Path) -> io::Result<()> {
        self.finished(upload)?;
        let _busy = self.lock(&upload.id).ok_or_else(|| busy(&upload.id))?;
        self.inner.store.persist(&upload.id, to)
    }

    /// Forgets `upload` and its bytes, as a handler does with one it does not keep.
    pub fn delete(&self, upload: &Upload) -> io::Result<()> {
        let _busy = self.lock(&upload.id).ok_or_else(|| busy(&upload.id))?;
        self.inner.store.delete(&upload.id)
    }

    /// Deletes the uploads that expired: those not finished, or finished and not taken, whose last piece came longer
    /// ago than the [expiry](UploadsBuilder::expiry). Gives how many it deleted. Requests do it too, at most once a
    /// minute.
    pub fn sweep(&self) -> io::Result<usize> {
        let now = now();
        self.inner.swept.store(now, Ordering::Relaxed);
        let mut deleted = 0;
        for record in self.inner.store.records()? {
            if self.expired(&record, now)
                && let Some(_busy) = self.lock(&record.id)
            {
                self.inner.store.delete(&record.id)?;
                deleted += 1;
            }
        }
        Ok(deleted)
    }

    /// Sweeps when the last sweep was a minute ago or more; what fails is left for the next.
    pub(crate) fn sweep_now_and_then(&self) {
        let last = self.inner.swept.load(Ordering::Relaxed);
        if now().saturating_sub(last) >= SWEEP_INTERVAL
            && let Err(error) = self.sweep()
        {
            tracing::warn!("the expired uploads could not be deleted: {error}");
        }
    }

    /// Whether `record` expired at `now`, in seconds since 1970.
    pub(crate) fn expired(&self, record: &UploadRecord, now: u64) -> bool {
        record.touched.saturating_add(self.inner.expiry.as_secs()) <= now
    }

    /// Marks upload `id` as in use, until the guard goes; `None` while another request uses it.
    pub(crate) fn lock(&self, id: &UploadId) -> Option<Busy> {
        let mut busy = self.inner.busy.lock().unwrap_or_else(PoisonError::into_inner);
        busy.insert(id.clone()).then(|| Busy {
            uploads: self.clone(),
            id: id.clone(),
        })
    }

    /// Whether the session `session` may start one more upload with `grant` at `now`: `None` when it may; else the
    /// key of the refusal's text, the field's files at most or the session's uploads unfinished at once at most, and
    /// that number.
    pub(crate) fn admit(&self, session: &str, grant: &Grant, now: u64) -> io::Result<Option<(&'static str, usize)>> {
        let records = self.store().records()?;
        let mine: Vec<&UploadRecord> = records
            .iter()
            .filter(|record| record.session == session && !self.expired(record, now))
            .collect();
        if mine.iter().filter(|record| record.field == grant.field).count() >= grant.max_files {
            return Ok(Some((tus::keys::TOO_MANY, grant.max_files)));
        }
        if mine.iter().filter(|record| !record.is_finished()).count() >= self.max_unfinished() {
            return Ok(Some((tus::keys::TOO_MANY_AT_ONCE, self.max_unfinished())));
        }
        Ok(None)
    }

    pub(crate) fn key(&self) -> &[u8; 32] {
        &self.inner.key
    }

    pub(crate) fn grant_expiry(&self) -> Duration {
        self.inner.grant_expiry
    }

    pub(crate) fn chunk_size(&self) -> u64 {
        self.inner.chunk_size
    }

    pub(crate) fn max_unfinished(&self) -> usize {
        self.inner.max_unfinished
    }

    /// The record of `upload`, when the store has it finished.
    fn finished(&self, upload: &Upload) -> io::Result<UploadRecord> {
        self.inner
            .store
            .record(&upload.id)?
            .filter(UploadRecord::is_finished)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("there is no upload {} finished", upload.id),
                )
            })
    }
}

/// Builds [`Uploads`].
pub struct UploadsBuilder {
    store: Box<dyn UploadStore>,
    key: Option<[u8; 32]>,
    expiry: Duration,
    grant_expiry: Duration,
    chunk_size: u64,
    max_unfinished: usize,
}

impl fmt::Debug for UploadsBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UploadsBuilder").finish_non_exhaustive()
    }
}

impl UploadsBuilder {
    /// The key the grants of the fields are signed with: 32 bytes kept out of the code and the repository. By default
    /// a random one, which suits one server; servers behind a load balancer need the same key, and a store they share.
    pub fn key(mut self, key: [u8; 32]) -> Self {
        self.key = Some(key);
        self
    }

    /// How long an upload is kept after its last piece came, unless a handler takes it: one hour by default.
    pub fn expiry(mut self, expiry: Duration) -> Self {
        self.expiry = expiry;
        self
    }

    /// How long the grant of a page's field lets uploads start: 12 hours by default, a session's longest. A page older
    /// than that is to be loaded again.
    pub fn grant_expiry(mut self, expiry: Duration) -> Self {
        self.grant_expiry = expiry;
        self
    }

    /// The bytes the uploader sends at most in one piece: 1 MiB by default. The application's
    /// [body limit](bails::AppBuilder::body_limit), 1 MiB by default too, must not be smaller.
    pub fn chunk_size(mut self, bytes: u64) -> Self {
        self.chunk_size = bytes.max(1);
        self
    }

    /// How many uploads a session may have unfinished at once, whatever its fields: 10 by default.
    pub fn max_unfinished(mut self, uploads: usize) -> Self {
        self.max_unfinished = uploads;
        self
    }

    /// The uploads.
    pub fn build(self) -> Uploads {
        let key = self.key.unwrap_or_else(|| {
            let mut key = [0; 32];
            getrandom::fill(&mut key).expect("the operating system gives random bytes");
            key
        });
        Uploads {
            inner: Arc::new(Inner {
                store: self.store,
                key,
                expiry: self.expiry,
                grant_expiry: self.grant_expiry,
                chunk_size: self.chunk_size,
                max_unfinished: self.max_unfinished,
                busy: Mutex::new(HashSet::new()),
                swept: AtomicU64::new(0),
            }),
        }
    }
}

/// An upload in use by a request, until it goes.
pub(crate) struct Busy {
    uploads: Uploads,
    id: UploadId,
}

impl Drop for Busy {
    fn drop(&mut self) {
        let mut busy = self.uploads.inner.busy.lock().unwrap_or_else(PoisonError::into_inner);
        busy.remove(&self.id);
    }
}

fn busy(id: &UploadId) -> io::Error {
    io::Error::new(io::ErrorKind::WouldBlock, format!("the upload {id} is in use"))
}

/// The seconds since 1970.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Mounts the resumable uploads in an application.
pub trait UploadsExt {
    /// Mounts the tus server of `uploads` at `path`, such as `/uploads`, where uploads start, and below it, at
    /// `<path>/{id}`, where their pieces go; puts `uploads` into every request's extensions, where the fields and the
    /// handlers find them ([`EventContext::extension`](bails::EventContext::extension)); and makes them the
    /// application's [`FileParts`](bails::form::FileParts), which take the files forms send whole.
    ///
    /// # Panics
    ///
    /// As [`AppBuilder::mount_resource`]: when the path is malformed, or a page or a resource is mounted there, or the
    /// uploads are mounted already; and as [`AppBuilder::file_parts`], when the application has its `FileParts`
    /// already.
    fn uploads(self, path: &str, uploads: Uploads) -> Self;
}

impl UploadsExt for AppBuilder {
    fn uploads(self, path: &str, uploads: Uploads) -> Self {
        self.extension(uploads.clone())
            .file_parts(uploads)
            .mount_resource::<tus::Start>(path)
            .mount_resource::<tus::Piece>(&format!("{path}/{{id}}"))
    }
}

/// The uploader of Advanced Widgets, which draws an [`UploadField`] in the browser.
#[derive(Debug)]
pub struct Uploader;

impl Widget for Uploader {
    const NAME: &'static str = "uploader";
    type Options = UploaderOptions;

    fn script() -> &'static Asset {
        &assets::UPLOADER_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::UPLOADER_CSS]
    }
}
