//! `multipart/form-data` bodies of resources (#178): their text fields, and their files, kept by Bails or given to the
//! application's [`FileParts`] as their bytes come, within bounds of their own.
//!
//! A [`Resource`](crate::Resource), or a component's resource, reads such a body with
//! [`ResourceContext::multipart`](crate::ResourceContext::multipart):
//!
//! ```
//! use bails::multipart::{Files, MultipartLimits};
//! use bails::{Answer, Resource, ResourceBody, ResourceContext, Result};
//! use http::Method;
//!
//! /// Takes up to 3 photos of 5 MiB, with a caption.
//! struct Photos;
//!
//! const LIMITS: MultipartLimits = MultipartLimits::new().files(3).file_size(5 * 1024 * 1024);
//!
//! impl Resource for Photos {
//!     type Params = ();
//!     const METHODS: &'static [Method] = &[Method::POST];
//!     const BODY: ResourceBody = ResourceBody::streamed().limit(16 * 1024 * 1024);
//!
//!     async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
//!         let body = cx.multipart(&LIMITS, Files::Kept).await?;
//!         let caption = body.field("caption").unwrap_or_default();
//!         for photo in body.files("photo") {
//!             // The application names the place itself, never after the browser's name of the file.
//!             # let _ = (caption, photo);
//!         }
//!         Ok(Answer::text(format!("{} photos", body.files("photo").count())))
//!     }
//! }
//! ```
//!
//! # Bounds
//!
//! Everything a body may hold is bounded ([`MultipartLimits`]): its size, the resource's
//! [limit](crate::ResourceBody::limit), counted as the bytes come; its parts; each field and the fields together; its
//! files and each file; the headers of each part; and the names of the files. A body past one is answered with `413`
//! (`ErrorKind::TooLarge`), or `400` (`ErrorKind::BadRequest`) for a name too long, with no file kept. A file larger than
//! [`file_size`](MultipartLimits::file_size), or one the [`FileParts`] refuses, is refused alone: the body goes on, and
//! the others are kept ([`Multipart::refused`]).
//!
//! The parser never holds more than a piece of the body at once: Bails gives it the body in pieces of 8 KiB, one at a
//! time, and the next comes only once the last was taken, so a client that sends faster than the files are written
//! waits, as [`request_body`](crate::request_body) says. The headers of a part may be no larger than
//! [`header_size`](MultipartLimits::header_size), and the body's boundary no longer than the 70 characters of RFC 2046.
//! A part that is a `multipart/mixed` of its own, as RFC 7578 no longer has it, is refused with `400`.
//!
//! # Files
//!
//! With [`Files::Kept`], Bails keeps each file as its bytes come, in memory while it is small
//! ([`upload_memory_limit`](crate::AppBuilder::upload_memory_limit)), else in a temporary file of the
//! [upload directory](crate::AppBuilder::upload_dir), and gives them as [`UploadedFile`]s: they are deleted when the
//! [`Multipart`] drops, unless the resource [persisted](UploadedFile::persist) them. With [`Files::Parts`], each file goes
//! to the application's [`FileParts`] as its bytes come. Either way a file is kept only once the whole body came: a body
//! that breaks off, grows past a bound or stops coming deletes them all.
//!
//! A file's name is what the client says: [`UploadedFile::file_name`] cleans it to be shown, of folders, control
//! characters and the characters that turn the direction of the text, so `invoice\u{202e}txt.exe` shows as
//! `invoicetxt.exe`, not as `invoiceexe.txt`; it is never a path to write to, and is escaped as any text where it is
//! shown. [`FilePart::file_name`] gives it as it came.
//!
//! # Disk
//!
//! Each upload kept on disk takes room in the upload directory until its request ends: many at once can fill it, up
//! to their bodies' limits together. Bound them all with the room they may take at once,
//! [`AppBuilder::upload_room`](crate::AppBuilder::upload_room), and each session's with
//! [`upload_room_per_session`](crate::AppBuilder::upload_room_per_session) (#307): counted as the bytes come, in memory
//! and on disk, and given back when the [`Multipart`] drops, a file is persisted, or the request's future is dropped,
//! as when its client goes away. A body with [`Files::Kept`] past it is refused whole with `503` and `Retry-After`
//! ([`ErrorKind::Unavailable`]), its files deleted, and before any of it is read when its `Content-Length` says its
//! files cannot fit; [`App::upload_room`](crate::App::upload_room) tells what they take. Files given to a
//! [`FileParts`] are the application's to bound. Else, bound them with the resources' limits and the server's number
//! of connections; and give the directory a file system of its own, with room to spare: a full disk refuses the file
//! (`file-no-room`), not the application. On Unix, the directory is readable by the server's user alone (`0700`) and
//! its files too (`0600`); elsewhere they get what the system gives a new file in the upload directory, as the access
//! list Windows inherits from it, so choose one only the server's user can read.

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll};

use bytes::Bytes;
use futures_util::Stream;
use http::header::CONTENT_TYPE;
use http::{Extensions, HeaderMap};

pub use crate::form::room::UploadRoom;
use crate::form::{FileLimits, FilePart, FileParts, FileSink, Spool, Stop, TempStore, UploadedFiles, ValidationError};
use crate::request_body::BodyStream;
use crate::{Error, ErrorKind, Result, SessionKey, UploadedFile};

/// The longest a body's boundary may be, as RFC 2046 says: 70 characters.
pub(crate) const MAX_BOUNDARY: usize = 70;

/// The most bytes the parser takes at once.
const PIECE: usize = 8 * 1024;

/// What a [`ResourceContext::multipart`](crate::ResourceContext::multipart) body may hold, besides its size, which the
/// resource's [limit](crate::ResourceBody::limit) bounds. Built in a `const`:
///
/// ```
/// use bails::multipart::MultipartLimits;
///
/// const LIMITS: MultipartLimits = MultipartLimits::new().files(1).file_size(1024 * 1024);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultipartLimits {
    parts: usize,
    field_size: usize,
    fields_size: usize,
    files: usize,
    file_size: Option<u64>,
    header_size: usize,
    file_name: usize,
}

impl MultipartLimits {
    /// The defaults: 100 parts, fields of 64 KiB, 1 MiB of fields together, 10 files of any size within the body's
    /// limit, 8 KiB of headers a part, and file names of 1 KiB as they come.
    pub const fn new() -> Self {
        Self {
            parts: 100,
            field_size: 64 * 1024,
            fields_size: 1024 * 1024,
            files: 10,
            file_size: None,
            header_size: 8 * 1024,
            file_name: 1024,
        }
    }

    /// The most parts the body may have, fields and files; past them, `413`.
    pub const fn parts(mut self, count: usize) -> Self {
        self.parts = count;
        self
    }

    /// The largest a field may be, in bytes; past it, `413`.
    pub const fn field_size(mut self, bytes: usize) -> Self {
        self.field_size = bytes;
        self
    }

    /// The largest the fields may be together, in bytes; past it, `413`.
    pub const fn fields_size(mut self, bytes: usize) -> Self {
        self.fields_size = bytes;
        self
    }

    /// The most files the body may have, those refused too; past them, `413`. 0 takes none.
    pub const fn files(mut self, count: usize) -> Self {
        self.files = count;
        self
    }

    /// The largest a file may be, in bytes: a larger one is refused alone (`file-too-large`), and the others are kept.
    /// The body's limit alone by default.
    pub const fn file_size(mut self, bytes: u64) -> Self {
        self.file_size = Some(bytes);
        self
    }

    /// The largest the headers of a part may be, in bytes; past it, `413`.
    pub const fn header_size(mut self, bytes: usize) -> Self {
        self.header_size = bytes;
        self
    }

    /// The longest a file's name may be, in bytes, as it comes; past it, `400`.
    pub const fn file_name(mut self, bytes: usize) -> Self {
        self.file_name = bytes;
        self
    }
}

impl Default for MultipartLimits {
    fn default() -> Self {
        Self::new()
    }
}

/// What becomes of the files of a [`ResourceContext::multipart`](crate::ResourceContext::multipart) body.
#[derive(Clone, Copy)]
pub enum Files<'a> {
    /// Bails keeps them, as its file fields do, and gives them as [`UploadedFile`]s:
    /// [`Multipart::files`].
    Kept,
    /// Each goes to the application's [`FileParts`] as its bytes come, which says where; the field of each file the
    /// sink finished has the text it gave among the [fields](Multipart::fields).
    Parts(&'a dyn FileParts),
}

impl fmt::Debug for Files<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Files::Kept => f.write_str("Kept"),
            Files::Parts(_) => f.write_str("Parts(..)"),
        }
    }
}

/// What a `multipart/form-data` body brought (#178): its fields, its files, and the files refused. The files kept are
/// deleted when it drops, unless the resource [persisted](UploadedFile::persist) them.
pub struct Multipart {
    fields: Vec<(String, String)>,
    files: UploadedFiles,
    refused: Vec<(String, ValidationError)>,
}

impl Multipart {
    /// The fields, by their names, in the order they came; with [`Files::Parts`], the field of each file kept too, with
    /// the text its sink gave.
    pub fn fields(&self) -> &[(String, String)] {
        &self.fields
    }

    /// The value of the first field named `name`.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    }

    /// The files of the field `name` Bails kept, with [`Files::Kept`], in the order they came.
    pub fn files<'m>(&'m self, name: &'m str) -> impl Iterator<Item = &'m UploadedFile> + 'm {
        self.files
            .all()
            .iter()
            .filter(move |(field, _)| field == name)
            .map(|(_, file)| file)
    }

    /// The first file of the field `name` Bails kept.
    pub fn file(&self, name: &str) -> Option<&UploadedFile> {
        self.files
            .all()
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, file)| file)
    }

    /// Every file Bails kept, with its field's name, in the order they came.
    pub fn all_files(&self) -> &[(String, UploadedFile)] {
        self.files.all()
    }

    /// The files refused, by their fields' names, each with why: larger than [`file_size`](MultipartLimits::file_size)
    /// allows, refused by the [`FileParts`] or its sink, or with no room on the server.
    pub fn refused(&self) -> &[(String, ValidationError)] {
        &self.refused
    }
}

impl fmt::Debug for Multipart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Multipart")
            .field("fields", &self.fields.iter().map(|(name, _)| name).collect::<Vec<_>>())
            .field("files", &self.files)
            .field("refused", &self.refused)
            .finish()
    }
}

/// The boundary of a body whose `headers` say it is `multipart/form-data`; `None` when they say it is something else.
/// An error of kind [`BadRequest`](ErrorKind::BadRequest) when they say it is, without a boundary, or with one longer
/// than RFC 2046's 70 characters.
pub(crate) fn boundary(headers: &HeaderMap) -> Result<Option<String>> {
    let Some(kind) = headers.get(CONTENT_TYPE).and_then(|kind| kind.to_str().ok()) else {
        return Ok(None);
    };
    match multer::parse_boundary(kind) {
        Ok(boundary) if (1..=MAX_BOUNDARY).contains(&boundary.len()) => Ok(Some(boundary)),
        Ok(_) => Err(Error::new(
            ErrorKind::BadRequest,
            format!("the body's boundary is longer than the {MAX_BOUNDARY} characters RFC 2046 allows, or empty"),
        )),
        Err(multer::Error::NoBoundary) => Err(Error::new(
            ErrorKind::BadRequest,
            "the `multipart/form-data` body has no boundary",
        )),
        Err(_) => Ok(None),
    }
}

/// The bounds the parser keeps to, whoever reads the body.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) parts: usize,
    pub(crate) header_size: usize,
    pub(crate) file_name: usize,
}

/// Reads a `multipart/form-data` body part by part, within [`Bounds`]. Each part is read to its end before the next
/// is asked for.
pub(crate) struct Reader {
    parts: multer::Multipart<'static>,
    watch: Arc<Watch>,
    bounds: Bounds,
    count: usize,
}

/// What the parser pulls while it looks for the headers of the next part.
struct Watch {
    heads: AtomicBool,
    pulled: AtomicUsize,
    most: usize,
}

impl Reader {
    pub(crate) fn new(body: BodyStream, boundary: String, bounds: Bounds) -> Self {
        // The boundary line, padding and the start of the part's bytes, in the last piece, come with the headers.
        let most = bounds
            .header_size
            .saturating_add(PIECE)
            .saturating_add(MAX_BOUNDARY + 8);
        let watch = Arc::new(Watch {
            heads: AtomicBool::new(false),
            pulled: AtomicUsize::new(0),
            most,
        });
        let stream = Pieces {
            body,
            rest: Bytes::new(),
            gave: false,
            watch: watch.clone(),
            header_size: bounds.header_size,
        };
        // The body stream counts its bytes against its limit; the parser, nothing.
        let constraints = multer::Constraints::new().size_limit(multer::SizeLimit::new().whole_stream(u64::MAX));
        Self {
            parts: multer::Multipart::with_constraints(stream, boundary, constraints),
            watch,
            bounds,
            count: 0,
        }
    }

    /// The next part; `None` once the body ended.
    pub(crate) async fn next(&mut self) -> Result<Option<Part>> {
        self.watch.pulled.store(0, Ordering::Relaxed);
        self.watch.heads.store(true, Ordering::Relaxed);
        let next = self.parts.next_field().await;
        self.watch.heads.store(false, Ordering::Relaxed);
        let Some(field) = next.map_err(malformed)? else {
            return Ok(None);
        };
        self.count += 1;
        if self.count > self.bounds.parts {
            return Err(Error::new(
                ErrorKind::TooLarge,
                format!("the body has more than {} parts", self.bounds.parts),
            ));
        }
        // The parser read them within the guard; they are counted as they are, a line each.
        let headers: usize = field
            .headers()
            .iter()
            .map(|(name, value)| name.as_str().len() + value.len() + 4)
            .sum();
        if headers > self.bounds.header_size {
            return Err(Error::new(
                ErrorKind::TooLarge,
                format!(
                    "the headers of a part of the body are larger than {} bytes",
                    self.bounds.header_size
                ),
            ));
        }
        if field.content_type().is_some_and(|kind| kind.type_() == "multipart") {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "a part of the body is a multipart body of its own, which RFC 7578 no longer has",
            ));
        }
        let name = field
            .name()
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "a part of the body has no name"))?
            .to_owned();
        let file_name = field.file_name().map(str::to_owned);
        if file_name
            .as_ref()
            .is_some_and(|file| file.len() > self.bounds.file_name)
        {
            return Err(Error::new(
                ErrorKind::BadRequest,
                format!("a file's name is longer than {} bytes", self.bounds.file_name),
            ));
        }
        let content_type = field.content_type().map(ToString::to_string);
        Ok(Some(Part {
            field,
            name,
            file_name,
            content_type,
        }))
    }
}

/// A part of a `multipart/form-data` body.
pub(crate) struct Part {
    field: multer::Field<'static>,
    pub(crate) name: String,
    /// The file's name, as it came, for a file.
    pub(crate) file_name: Option<String>,
    pub(crate) content_type: Option<String>,
}

impl Part {
    /// The next bytes of the part; `None` once it ended.
    pub(crate) async fn chunk(&mut self) -> Result<Option<Bytes>> {
        self.field.chunk().await.map_err(malformed)
    }

    /// The first bytes of a file, past empty pieces; `None` when it has none.
    pub(crate) async fn first(&mut self) -> Result<Option<Bytes>> {
        loop {
            match self.chunk().await? {
                Some(bytes) if bytes.is_empty() => {}
                first => return Ok(first),
            }
        }
    }
}

/// The body in pieces of [`PIECE`] bytes at most, one each time the parser asks: it asks again at once, so it takes
/// another only once it handled the last, and holds no more than a piece besides what it keeps of a part. While it
/// looks for a part's headers, what it pulls is counted, and past [`Watch::most`] the body fails.
struct Pieces {
    body: BodyStream,
    rest: Bytes,
    gave: bool,
    watch: Arc<Watch>,
    header_size: usize,
}

impl Stream for Pieces {
    type Item = Result<Bytes>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.gave {
            // The parser handles the piece it took before it gets another.
            this.gave = false;
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        if this.rest.is_empty() {
            match Pin::new(&mut this.body).poll_next(cx) {
                Poll::Ready(Some(Ok(bytes))) => this.rest = bytes,
                other => return other,
            }
        }
        let piece = this.rest.split_to(this.rest.len().min(PIECE));
        if this.watch.heads.load(Ordering::Relaxed) {
            let pulled = this.watch.pulled.fetch_add(piece.len(), Ordering::Relaxed) + piece.len();
            if pulled > this.watch.most {
                return Poll::Ready(Some(Err(Error::new(
                    ErrorKind::TooLarge,
                    format!(
                        "the headers of a part of the body are larger than {} bytes",
                        this.header_size
                    ),
                ))));
            }
        }
        this.gave = true;
        Poll::Ready(Some(Ok(piece)))
    }
}

/// A body that is no `multipart/form-data`, or broke a bound, or broke off: the body stream's own error, when it is.
pub(crate) fn malformed(error: multer::Error) -> Error {
    match error {
        multer::Error::StreamReadFailed(source) => match source.downcast::<Error>() {
            Ok(error) => *error,
            Err(source) => {
                Error::new(ErrorKind::BadRequest, "cannot read the request's multipart body").with_source(source)
            }
        },
        error => Error::new(ErrorKind::BadRequest, "cannot read the request's multipart body").with_source(error),
    }
}

/// Where the bytes of a file go.
enum Sink<'s> {
    Application(Box<dyn FileSink>),
    Kept(Box<Spool<'s>>),
    Nowhere,
}

/// Reads the `multipart/form-data` body `body`, of boundary `boundary`, of a resource, within `limits`, its files as
/// `files` says: in `store`, or to the application's sinks, which hear of the request's `session`, when it has one,
/// and its `extensions`.
pub(crate) async fn read(
    body: BodyStream,
    boundary: String,
    limits: &MultipartLimits,
    files: Files<'_>,
    store: &TempStore,
    session: Option<&SessionKey>,
    extensions: &Extensions,
) -> Result<Multipart> {
    let bounds = Bounds {
        parts: limits.parts,
        header_size: limits.header_size,
        file_name: limits.file_name,
    };
    if let (Files::Kept, Some(room), Some(declared)) = (&files, store.room(), body.declared()) {
        // A body whose length says its files cannot fit in the room left is refused before any of it is read.
        let fields = limits.fields_size as u64;
        if !room.fits(
            session,
            files_at_least(declared, fields, limits.parts, limits.header_size),
        ) {
            room.refused();
            return Err(no_room());
        }
    }
    let mut reader = Reader::new(body, boundary, bounds);
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut refused: Vec<(String, ValidationError)> = Vec::new();
    let mut pending: Vec<(usize, Box<dyn FileSink>)> = Vec::new();
    let mut spooled: Vec<(String, Box<Spool<'_>>)> = Vec::new();
    let mut text = 0usize;
    let mut count = 0usize;

    while let Some(mut part) = reader.next().await? {
        let Some(file_name) = part.file_name.take() else {
            let mut value = Vec::new();
            while let Some(chunk) = part.chunk().await? {
                text += chunk.len();
                if value.len() + chunk.len() > limits.field_size {
                    return Err(Error::new(
                        ErrorKind::TooLarge,
                        format!("a field of the body is larger than {} bytes", limits.field_size),
                    ));
                }
                if text > limits.fields_size {
                    return Err(Error::new(
                        ErrorKind::TooLarge,
                        format!("the fields of the body are larger than {} bytes", limits.fields_size),
                    ));
                }
                value.extend_from_slice(&chunk);
            }
            let value = String::from_utf8(value)
                .map_err(|_| Error::new(ErrorKind::BadRequest, "a field of the body is not UTF-8"))?;
            fields.push((part.name, value));
            continue;
        };
        let first = part.first().await?;
        if first.is_none() && file_name.is_empty() {
            // A file input with no file chosen.
            continue;
        }
        count += 1;
        if count > limits.files {
            return Err(Error::new(
                ErrorKind::TooLarge,
                format!("the body has more than {} files", limits.files),
            ));
        }
        let name = part.name.clone();
        let mut sink = match files {
            Files::Kept => Sink::Kept(Box::new(store.spool(
                &file_name,
                part.content_type.as_deref(),
                limits.file_size.unwrap_or(u64::MAX),
                FileLimits::default(),
                session,
            ))),
            Files::Parts(handler) => {
                let started = handler.start(&FilePart {
                    name: &name,
                    file_name: &file_name,
                    content_type: part.content_type.as_deref(),
                    fields: &fields,
                    session,
                    extensions,
                });
                match started {
                    Ok(sink) => Sink::Application(sink),
                    Err(error) => {
                        refused.push((name.clone(), error));
                        Sink::Nowhere
                    }
                }
            }
        };
        let mut chunk = first;
        while let Some(bytes) = chunk {
            let stopped = match &mut sink {
                Sink::Application(writing) => writing.write(&bytes).map_err(Stop::Refused),
                Sink::Kept(spool) => spool.write(&bytes),
                Sink::Nowhere => Ok(()),
            };
            if let Err(stop) = stopped {
                refused.push((name.clone(), refusal(stop)?));
                sink = Sink::Nowhere;
            }
            chunk = part.chunk().await?;
        }
        match sink {
            Sink::Application(mut sink) => match sink.end() {
                Ok(()) => {
                    fields.push((name, String::new()));
                    pending.push((fields.len() - 1, sink));
                }
                Err(error) => refused.push((name, error)),
            },
            Sink::Kept(mut spool) => match spool.end() {
                Ok(()) => spooled.push((name, spool)),
                Err(stop) => refused.push((name, refusal(stop)?)),
            },
            Sink::Nowhere => {}
        }
    }

    for (at, sink) in pending {
        fields[at].1 = sink
            .finish()
            .map_err(|error| Error::internal("a file of the body could not be kept", error))?;
    }
    let kept = spooled
        .into_iter()
        .map(|(name, spool)| (name, (*spool).finish()))
        .collect();
    Ok(Multipart {
        fields,
        files: UploadedFiles::new(kept),
        refused,
    })
}

/// Why a file goes no further: its refusal; the room of the files kept at once full (#307), or a failure of the
/// server, fails the request.
fn refusal(stop: Stop) -> Result<ValidationError> {
    match stop {
        Stop::Refused(error) => Ok(error),
        Stop::NoRoom => Err(no_room()),
        Stop::Failed(error) => Err(Error::internal("a file of the body could not be kept", error)),
    }
}

/// The error of a body whose files the room left cannot keep now (#307): `503`, to try again later.
fn no_room() -> Error {
    Error::new(
        ErrorKind::Unavailable,
        "no room is left now for the files of the body (AppBuilder::upload_room)",
    )
}

/// The fewest bytes of files a body that says it has `declared` bytes brings, when its fields take at most `fields`
/// bytes together, and it has at most `parts` parts of headers of at most `header_size` bytes each: what the rest of it
/// cannot take (#307). A body whose length is true, with nothing after its last boundary, is so never refused when its
/// files fit; one that sends more than it said fails as it comes.
pub(crate) fn files_at_least(declared: u64, fields: u64, parts: usize, header_size: usize) -> u64 {
    // Each part's boundary line and headers, and the piece the parser looks through for them; and the last boundary.
    let part = (header_size + MAX_BOUNDARY + 8) as u64;
    let others = fields
        .saturating_add((parts as u64).saturating_add(1).saturating_mul(part))
        .saturating_add(PIECE as u64);
    declared.saturating_sub(others)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(kind: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, kind.parse().unwrap());
        headers
    }

    #[test]
    fn a_boundary_is_no_longer_than_rfc_2046_allows() {
        let longest = "b".repeat(MAX_BOUNDARY);
        let kind = format!("multipart/form-data; boundary={longest}");
        assert_eq!(boundary(&headers(&kind)).unwrap(), Some(longest));

        let kind = format!("multipart/form-data; boundary={}", "b".repeat(MAX_BOUNDARY + 1));
        assert_eq!(boundary(&headers(&kind)).unwrap_err().kind(), ErrorKind::BadRequest);
        assert_eq!(
            boundary(&headers("multipart/form-data")).unwrap_err().kind(),
            ErrorKind::BadRequest
        );
        assert_eq!(boundary(&headers("application/json")).unwrap(), None);
        assert_eq!(boundary(&HeaderMap::new()).unwrap(), None);
    }
}
