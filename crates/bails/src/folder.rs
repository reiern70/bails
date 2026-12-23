//! The files of a folder, served by the rest of a path (#1129), as Wicket's `FileSystemResourceReference`: [`Folder`].

use std::path::{Component as Part, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails_template::assets::content_type as asset_content_type;

use crate::{Answer, ContentHash, Error, ErrorKind, Result};

/// The content type of a file whose extension names no other: bytes, which a browser saves.
const UNKNOWN_TYPE: &str = "application/octet-stream";

/// The content types of the extensions a folder's files have, besides those of the assets.
const CONTENT_TYPES: [(&str, &str); 19] = [
    ("htm", "text/html; charset=utf-8"),
    ("html", "text/html; charset=utf-8"),
    ("csv", "text/csv; charset=utf-8"),
    ("md", "text/markdown; charset=utf-8"),
    ("xml", "application/xml"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("gz", "application/gzip"),
    ("bmp", "image/bmp"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("mp3", "audio/mpeg"),
    ("ogg", "audio/ogg"),
    ("wav", "audio/wav"),
    ("m4a", "audio/mp4"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
    ("ics", "text/calendar; charset=utf-8"),
];

/// The first second HTTP's dates cannot write, that of the year 10 000.
const YEAR_10_000: Duration = Duration::from_secs(253_402_300_800);

/// A folder whose files a [`Resource`](crate::Resource) serves by the rest of its path, `/files/{path*}` (#1129), as
/// Wicket's `FileSystemResourceReference`.
///
/// Only a file below the folder is served: a path with `..`, an absolute one, one through a symbolic link that leaves
/// the folder, and one of a hidden file, whose name or folder starts with a dot, also when a symbolic link of another
/// name leads to it (#1316), are not found, as a missing file is.
/// The content type is that of the extension.
///
/// A browser shows a file as a page of the application, so an `.html` or an `.svg` from the users runs its scripts as
/// the application's: answer such files with [`Answer::download`].
///
/// ```
/// use bails::folder::Folder;
/// use bails::{Answer, Resource, ResourceContext, Result};
///
/// #[derive(serde::Serialize, serde::Deserialize)]
/// struct FilePath {
///     path: String,
/// }
///
/// /// Mounted at `/files/{path*}`.
/// struct Files;
///
/// impl Resource for Files {
///     type Params = FilePath;
///
///     async fn respond(params: FilePath, _cx: &ResourceContext<'_>) -> Result<Answer> {
///         Folder::new("/srv/files").answer(&params.path)
///     }
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Folder {
    root: PathBuf,
    hidden: bool,
}

impl Folder {
    /// The folder at `root`, which may be a symbolic link itself.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            hidden: false,
        }
    }

    /// The same folder, whose hidden files are found too: those whose name, or a folder's on the way, starts with a
    /// dot. A volume Kubernetes mounts from a ConfigMap needs it, as its files are symbolic links into a hidden folder.
    pub fn with_hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// The file at `path`, its segments separated by `/`, below the folder, as the file system names it without
    /// symbolic links. An error of kind [`NotFound`](ErrorKind::NotFound), a `404`, when there is no such file, and of
    /// kind [`Internal`](ErrorKind::Internal) when the folder itself cannot be read.
    pub fn find(&self, path: &str) -> Result<PathBuf> {
        let not_found = || Error::new(ErrorKind::NotFound, format!("no file `{}`", path.escape_debug()));
        if !path.split('/').all(|part| self.admits(part)) {
            return Err(not_found());
        }
        let root = self
            .root
            .canonicalize()
            .map_err(|error| Error::internal(format!("cannot read the folder `{}`", self.root.display()), error))?;
        let found = root
            .join(path)
            .canonicalize()
            .map_err(|error| not_found().with_source(error))?;
        // Never opens what is no file, as a pipe, which would wait for its writer.
        let below = found
            .strip_prefix(&root)
            .is_ok_and(|below| self.hidden || !is_hidden(below));
        if below && found.is_file() {
            Ok(found)
        } else {
            Err(not_found())
        }
    }

    /// The answer with the file at `path`, [found](Self::find) below the folder: its content type that of its
    /// extension, and the date it changed as its validator, so a browser that has it is answered `304 Not Modified`.
    pub fn answer(&self, path: &str) -> Result<Answer> {
        let found = self.find(path)?;
        // The name asked for says the type, not that of a file a symbolic link leads to.
        let answer = Answer::file(content_type(path), &found);
        let changed = found.metadata().and_then(|file| file.modified()).ok();
        Ok(match changed.filter(is_http_date) {
            Some(changed) => answer.last_modified(changed),
            None => answer,
        })
    }

    /// The hash of the file at `path`, [found](Self::find) below the folder, for a resource's
    /// [`content_hash`](crate::Resource::content_hash) (#1576); `None` when there is none, or it cannot be read.
    pub fn content_hash(&self, path: &str) -> Option<ContentHash> {
        ContentHash::of_file(self.find(path).ok()?).ok()
    }

    /// Whether `part`, a segment of a path, names a file or a folder in the one before it, and nothing else.
    fn admits(&self, part: &str) -> bool {
        let mut parts = Path::new(part).components();
        let plain = matches!((parts.next(), parts.next()), (Some(Part::Normal(name)), None) if name == part);
        plain && !part.contains(['\\', '\0', ':']) && (self.hidden || !part.starts_with('.'))
    }
}

/// Whether a name on `path` starts with a dot.
fn is_hidden(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."))
}

/// Whether HTTP can write `time` as a date.
fn is_http_date(time: &SystemTime) -> bool {
    time.duration_since(UNIX_EPOCH).is_ok_and(|since| since < YEAR_10_000)
}

/// The content type of the file at `path`, by its extension.
fn content_type(path: &str) -> &'static str {
    let Some(extension) = Path::new(path).extension().and_then(|extension| extension.to_str()) else {
        return UNKNOWN_TYPE;
    };
    let own = CONTENT_TYPES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(extension))
        .map(|(_, content_type)| *content_type);
    own.or_else(|| asset_content_type(extension)).unwrap_or(UNKNOWN_TYPE)
}
