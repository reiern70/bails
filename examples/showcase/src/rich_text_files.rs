//! The images and the files the rich text editor's article uploads, kept in memory for a day: ten of each kind for a
//! visitor and a hundred in all, the oldest going first, so that the public showcase cannot fill the server. A visitor
//! sees and finds their own alone.

use std::io;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use antilia_widgets::rich_text::{
    RichTextAttachmentFormat, RichTextAttachmentStore, RichTextFiles, RichTextImageDimensions, RichTextImageStore,
    RichTextImageType, RichTextServedFile, RichTextStoredImage,
};
use antilia_widgets::upload::UploadId;
use bails::UploadedFile;

use crate::Kept;

/// Where the files are served.
pub const PATH: &str = "/rich-text-files";

/// The largest image.
pub const IMAGE_MAX_SIZE: u64 = 2 * 1024 * 1024;

/// The widest and the highest image.
pub const IMAGE_MAX_DIMENSIONS: RichTextImageDimensions = RichTextImageDimensions::new(2400, 2400);

/// How many images one drop or choice takes.
pub const IMAGE_MAX_COUNT: u32 = 5;

/// The largest file attached.
pub const ATTACHMENT_MAX_SIZE: u64 = 5 * 1024 * 1024;

/// How many files one drop or choice takes.
pub const ATTACHMENT_MAX_COUNT: u32 = 5;

/// How long a file is kept, permanently or not.
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// How many files are kept in all.
const MAX_FILES: usize = 100;

/// How many files of a kind a visitor keeps.
const MAX_PER_VISITOR: usize = 10;

/// What a file is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Image(RichTextImageType),
    Attachment(RichTextAttachmentFormat),
}

impl Kind {
    fn is_image(self) -> bool {
        matches!(self, Self::Image(_))
    }
}

/// A file kept.
struct KeptFile {
    name: String,
    visitor: String,
    kind: Kind,
    file_name: String,
    bytes: Vec<u8>,
    at: Instant,
    permanent: bool,
}

static FILES: LazyLock<Mutex<Vec<KeptFile>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn files() -> MutexGuard<'static, Vec<KeptFile>> {
    FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The visitor of the request, as the page named them in the session.
fn visitor() -> Option<String> {
    bails::current::request()?
        .session::<Kept>()
        .ok()
        .map(|kept| kept.visitor.clone())
        .filter(|visitor| !visitor.is_empty())
}

fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "the visitor is not known")
}

/// The name an address of the files ends with.
fn name_of(url: &str) -> Option<&str> {
    url.strip_prefix(PATH)?.strip_prefix('/')
}

/// Keeps a file for the visitor, the oldest of theirs and of all going first; answers its address.
fn keep(file: &UploadedFile, kind: Kind, extension: &str) -> io::Result<String> {
    let visitor = visitor().ok_or_else(refused)?;
    let bytes = file.bytes()?;
    let name = format!("{}.{extension}", UploadId::generate());
    let mut kept = files();
    let old = Instant::now().checked_sub(MAX_AGE);
    kept.retain(|each| old.is_none_or(|old| each.at >= old));
    let mine: Vec<usize> = kept
        .iter()
        .enumerate()
        .filter(|(_, each)| each.visitor == visitor && each.kind.is_image() == kind.is_image())
        .map(|(at, _)| at)
        .collect();
    if mine.len() >= MAX_PER_VISITOR {
        kept.remove(mine[0]);
    }
    if kept.len() >= MAX_FILES {
        kept.remove(0);
    }
    kept.push(KeptFile {
        name: name.clone(),
        visitor,
        kind,
        file_name: file.file_name().chars().take(120).collect(),
        bytes,
        at: Instant::now(),
        permanent: false,
    });
    files_of()
        .address_of(&name)
        .ok_or_else(|| io::Error::other("the name of a file is not served"))
}

/// Runs `each` on the visitor's file of `url`, of images or not.
fn with_own<R>(url: &str, image: bool, each: impl FnOnce(&mut Vec<KeptFile>, usize) -> R) -> Option<R> {
    let visitor = visitor()?;
    let name = name_of(url)?;
    let mut kept = files();
    let at = kept
        .iter()
        .position(|file| file.name == name && file.visitor == visitor && file.kind.is_image() == image)?;
    Some(each(&mut kept, at))
}

/// Opens the visitor's file named `name`.
fn open(name: &str, image: bool) -> Option<RichTextServedFile> {
    let visitor = visitor()?;
    let kept = files();
    let file = kept
        .iter()
        .find(|file| file.name == name && file.visitor == visitor && file.kind.is_image() == image)?;
    Some(match file.kind {
        Kind::Image(kind) => RichTextServedFile::image(file.bytes.clone(), kind),
        Kind::Attachment(format) => RichTextServedFile::attachment(file.bytes.clone(), format, &file.file_name),
    })
}

/// The images of the showcase.
struct Images;

impl RichTextImageStore for Images {
    fn store(&self, image: &UploadedFile, kind: RichTextImageType) -> io::Result<String> {
        keep(image, Kind::Image(kind), kind.extension())
    }

    fn delete(&self, url: &str) -> io::Result<()> {
        with_own(url, true, |kept, at| {
            if !kept[at].permanent {
                kept.remove(at);
            }
        });
        Ok(())
    }

    fn may_delete(&self, url: &str) -> io::Result<bool> {
        Ok(with_own(url, true, |_, _| ()).is_some())
    }

    fn store_permanently(&self, url: &str, name: &str) -> io::Result<()> {
        with_own(url, true, |kept, at| {
            kept[at].permanent = true;
            kept[at].file_name = name.chars().take(120).collect();
        })
        .ok_or_else(refused)
    }

    fn is_permanent(&self, url: &str) -> bool {
        with_own(url, true, |kept, at| kept[at].permanent).unwrap_or(false)
    }

    fn find_permanent(&self, query: &str, max: usize) -> io::Result<Vec<RichTextStoredImage>> {
        let Some(visitor) = visitor() else {
            return Ok(Vec::new());
        };
        let query = query.to_lowercase();
        let files_of = files_of();
        Ok(files()
            .iter()
            .rev()
            .filter(|file| file.visitor == visitor && file.permanent && file.kind.is_image())
            .filter(|file| file.file_name.to_lowercase().contains(&query))
            .filter_map(|file| {
                Some(RichTextStoredImage {
                    url: files_of.address_of(&file.name)?,
                    name: file.file_name.clone(),
                })
            })
            .take(max)
            .collect())
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        Ok(open(name, true))
    }
}

/// The files attached of the showcase.
struct Attachments;

impl RichTextAttachmentStore for Attachments {
    fn store(&self, file: &UploadedFile, format: RichTextAttachmentFormat) -> io::Result<String> {
        keep(file, Kind::Attachment(format), format.extension())
    }

    fn delete(&self, url: &str) -> io::Result<()> {
        with_own(url, false, |kept, at| kept.remove(at));
        Ok(())
    }

    fn may_delete(&self, url: &str) -> io::Result<bool> {
        Ok(with_own(url, false, |_, _| ()).is_some())
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        Ok(open(name, false))
    }
}

/// The stores of the showcase's rich text editors, served at [`PATH`].
pub fn files_of() -> RichTextFiles {
    static FILES_OF: LazyLock<RichTextFiles> =
        LazyLock::new(|| RichTextFiles::new(PATH).images(Images).attachments(Attachments));
    FILES_OF.clone()
}

/// A new name of a visitor, for the files they upload.
pub fn new_visitor() -> String {
    UploadId::generate().to_string()
}
