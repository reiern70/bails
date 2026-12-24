//! The images and the files users upload into a rich text editor (#422): the stores that keep them and tell the
//! addresses they are served at, what an editor knows of them to delete those taken out of its text, and the resource
//! that serves those the stores keep.

use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use bails::form::FileType;
use bails::{
    Answer, AppBuilder, ComponentPath, Error, ErrorKind, PageContext, Resource, ResourceContext, Result, UploadedFile,
};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use futures_util::stream::{BoxStream, Stream, StreamExt};
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderValue;
use http::header::{CONTENT_SECURITY_POLICY, X_CONTENT_TYPE_OPTIONS};
use scraper::Selector;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::markdown::Kind;
use super::parse::parse;
use super::{
    RichTextFileFormat, RichTextFormat, RichTextImageFormat, RichTextOwnAttachmentFormat, RichTextOwnImageType,
    RichTextState,
};

/// How many of an image's first bytes its type and its size are read from.
pub(super) const HEAD_BYTES: u64 = 1024 * 1024;

/// How many of the first bytes of a file attached a format of the application's own is given.
const FORMAT_HEAD_BYTES: u64 = 4096;

/// How many addresses of each kind an editor knows at most.
const MOST_KNOWN: usize = 512;

/// The longest address an editor knows.
const MOST_ADDRESS: usize = 2048;

/// The longest name of a file a store serves.
const MOST_NAME: usize = 200;

/// How many images kept permanently one search finds, unless the files say another number.
const MOST_FOUND: usize = 24;

/// How long a grant of an upload holds, in seconds.
const GRANT_EXPIRY: u64 = 60 * 60;

/// The type of an image a user uploads, as its bytes tell it, whatever its name says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RichTextImageType {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// GIF, animated or not.
    Gif,
    /// WebP.
    Webp,
    /// AVIF.
    Avif,
    /// One of the application's own, made by [`own`](Self::own), which no serializer writes.
    #[serde(skip)]
    Own(RichTextOwnImageType),
}

impl RichTextImageType {
    /// Every built-in type, in the order the messages name them.
    pub const ALL: [Self; 5] = [Self::Png, Self::Jpeg, Self::Gif, Self::Webp, Self::Avif];

    /// The type `format`, of the application's own.
    ///
    /// # Panics
    ///
    /// When its media type is not `image/` and lowercase letters, digits, `.`, `+` and `-`, 40 at most, or its
    /// extension is not lowercase letters and digits, 10 at most.
    pub fn own(format: &'static dyn RichTextImageFormat) -> Self {
        Self::Own(RichTextOwnImageType::new(format))
    }

    /// Its media type, `image/png`.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
            Self::Own(own) => own.mime(),
        }
    }

    /// The extension of its files, `png`.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Own(own) => own.extension(),
        }
    }

    /// Its name in the messages, `PNG`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Gif => "GIF",
            Self::Webp => "WebP",
            Self::Avif => "AVIF",
            Self::Own(own) => own.name(),
        }
    }

    /// Whether the image whose first bytes are `head` is of the type.
    pub(super) fn matches(self, head: &[u8]) -> bool {
        match self {
            Self::Own(own) => own.matches(head),
            _ => Self::detect(head) == Some(self),
        }
    }

    /// The built-in type `head`, an image's first bytes, shows; `None` for none of these.
    pub fn detect(head: &[u8]) -> Option<Self> {
        if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
            Some(Self::Jpeg)
        } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else if head.get(4..8) == Some(b"ftyp") && matches!(head.get(8..12), Some(b"avif" | b"avis")) {
            Some(Self::Avif)
        } else {
            None
        }
    }

    /// The width and the height of the picture of this type whose first bytes are `head`, read from its header
    /// without decoding it; `None` when the header is not there or broken.
    pub fn dimensions(self, head: &[u8]) -> Option<RichTextImageDimensions> {
        let (width, height) = match self {
            Self::Png => (head.get(12..16) == Some(b"IHDR"))
                .then(|| Some((be32(head, 16)?, be32(head, 20)?)))
                .flatten()?,
            Self::Gif => (u32::from(le16(head, 6)?), u32::from(le16(head, 8)?)),
            Self::Jpeg => jpeg(head)?,
            Self::Webp => webp(head)?,
            Self::Avif => avif(head)?,
            Self::Own(own) => own.dimensions(head).map(|found| (found.width, found.height))?,
        };
        (width > 0 && height > 0).then_some(RichTextImageDimensions { width, height })
    }
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let three = bytes.get(at..at + 3)?;
    Some(u32::from(three[0]) | u32::from(three[1]) << 8 | u32::from(three[2]) << 16)
}

/// The size of a JPEG, from its first frame's header.
fn jpeg(head: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *head.get(at)? != 0xff {
            return None;
        }
        while *head.get(at + 1)? == 0xff {
            at += 1;
        }
        let marker = *head.get(at + 1)?;
        at += 2;
        match marker {
            0x01 | 0xd0..=0xd8 => continue,
            0xd9 | 0xda => return None,
            _ => {}
        }
        let length = usize::from(be16(head, at)?);
        if length < 2 {
            return None;
        }
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            return Some((u32::from(be16(head, at + 5)?), u32::from(be16(head, at + 3)?)));
        }
        at += length;
    }
}

/// The size of a WebP, from its first chunk: lossy, lossless or extended.
fn webp(head: &[u8]) -> Option<(u32, u32)> {
    match head.get(12..16)? {
        b"VP8 " => {
            (head.get(23..26)? == [0x9d, 0x01, 0x2a]).then_some(())?;
            Some((u32::from(le16(head, 26)? & 0x3fff), u32::from(le16(head, 28)? & 0x3fff)))
        }
        b"VP8L" => {
            (*head.get(20)? == 0x2f).then_some(())?;
            let bits = u32::from_le_bytes(head.get(21..25)?.try_into().ok()?);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" => Some((le24(head, 24)? + 1, le24(head, 27)? + 1)),
        _ => None,
    }
}

/// The size of an AVIF, the largest its spatial extents tell: that of the picture, not of a thumbnail.
fn avif(head: &[u8]) -> Option<(u32, u32)> {
    head.windows(4)
        .enumerate()
        .filter(|(_, window)| *window == b"ispe")
        .filter_map(|(at, _)| Some((be32(head, at + 8)?, be32(head, at + 12)?)))
        .max_by_key(|(width, height)| u64::from(*width) * u64::from(*height))
}

/// The width and the height of a picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RichTextImageDimensions {
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

impl RichTextImageDimensions {
    /// `width` by `height`.
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Whether a picture of these dimensions is no wider and no higher than `most`.
    pub fn fits(self, most: Self) -> bool {
        self.width <= most.width && self.height <= most.height
    }
}

impl fmt::Display for RichTextImageDimensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} × {}", self.width, self.height)
    }
}

/// The format of a file a user attaches to a text, which goes into it as a link: told by its bytes, and within a
/// family of the same bytes, a ZIP or a text, by the extension of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RichTextAttachmentFormat {
    /// PDF.
    Pdf,
    /// A document of Word.
    Docx,
    /// A sheet of Excel.
    Xlsx,
    /// A presentation of PowerPoint.
    Pptx,
    /// A text of OpenDocument.
    Odt,
    /// A sheet of OpenDocument.
    Ods,
    /// A ZIP archive.
    Zip,
    /// Plain text.
    Txt,
    /// Values separated by commas.
    Csv,
    /// Markdown.
    Md,
    /// One of the application's own, made by [`own`](Self::own), which no serializer writes.
    #[serde(skip)]
    Own(RichTextOwnAttachmentFormat),
}

impl RichTextAttachmentFormat {
    /// Every built-in format, in the order the messages name them.
    pub const ALL: [Self; 10] = [
        Self::Pdf,
        Self::Docx,
        Self::Xlsx,
        Self::Pptx,
        Self::Odt,
        Self::Ods,
        Self::Zip,
        Self::Txt,
        Self::Csv,
        Self::Md,
    ];

    /// The format `format`, of the application's own.
    ///
    /// # Panics
    ///
    /// When its media type is not lowercase letters, `/` and lowercase letters, digits, `.`, `+` and `-`, 80 at most,
    /// or its extension is not lowercase letters and digits, 10 at most.
    pub fn own(format: &'static dyn RichTextFileFormat) -> Self {
        Self::Own(RichTextOwnAttachmentFormat::new(format))
    }

    /// The extension of its files, `pdf`, which the class of its link in the text names.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Odt => "odt",
            Self::Ods => "ods",
            Self::Zip => "zip",
            Self::Txt => "txt",
            Self::Csv => "csv",
            Self::Md => "md",
            Self::Own(own) => own.extension(),
        }
    }

    /// Its media type.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Pptx => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            Self::Odt => "application/vnd.oasis.opendocument.text",
            Self::Ods => "application/vnd.oasis.opendocument.spreadsheet",
            Self::Zip => "application/zip",
            Self::Txt => "text/plain",
            Self::Csv => "text/csv",
            Self::Md => "text/markdown",
            Self::Own(own) => own.mime(),
        }
    }

    /// Its name in the messages, `PDF`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Docx => "DOCX",
            Self::Xlsx => "XLSX",
            Self::Pptx => "PPTX",
            Self::Odt => "ODT",
            Self::Ods => "ODS",
            Self::Zip => "ZIP",
            Self::Txt => "TXT",
            Self::Csv => "CSV",
            Self::Md => "MD",
            Self::Own(own) => own.name(),
        }
    }

    /// Whether a browser shows a file of the format rather than saving it: PDF, plain text, and those of the
    /// application's own that say so.
    pub fn is_inline(self) -> bool {
        match self {
            Self::Own(own) => own.is_inline(),
            _ => matches!(self, Self::Pdf | Self::Txt),
        }
    }

    /// The format of `file` among `formats`: the first of the application's own whose signature it has; else the
    /// built-in one its bytes show, but a text goes to the format of the application's own of its extension first; else
    /// the first of the application's own without a signature that takes it.
    pub(super) fn among(formats: &[Self], file: &UploadedFile) -> io::Result<Option<Self>> {
        let own = |signed: bool| {
            formats.iter().filter_map(move |format| match format {
                Self::Own(own) if own.has_signature() == signed => Some(*own),
                _ => None,
            })
        };
        let head = if formats.iter().any(|format| matches!(format, Self::Own(_))) {
            head_of(file, FORMAT_HEAD_BYTES)?
        } else {
            Vec::new()
        };
        for format in own(true) {
            if format.matches(&head, file)? {
                return Ok(Some(Self::Own(format)));
            }
        }
        let built_in = Self::detect(file.file_type(), file.file_name()).filter(|format| formats.contains(format));
        if built_in.is_some() && file.file_type() != Some(FileType::Text) {
            return Ok(built_in);
        }
        let extension = file
            .file_name()
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .unwrap_or_default();
        for format in own(false).filter(|format| format.extension() == extension) {
            if format.matches(&head, file)? {
                return Ok(Some(Self::Own(format)));
            }
        }
        if built_in.is_some() {
            return Ok(built_in);
        }
        for format in own(false).filter(|format| format.extension() != extension) {
            if format.matches(&head, file)? {
                return Ok(Some(Self::Own(format)));
            }
        }
        Ok(None)
    }

    /// The built-in format of a file whose bytes are of `kind`, named `name`; `None` for none of these.
    pub fn detect(kind: Option<FileType>, name: &str) -> Option<Self> {
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .unwrap_or_default();
        match kind? {
            FileType::Pdf => Some(Self::Pdf),
            FileType::Zip => Some(
                [Self::Docx, Self::Xlsx, Self::Pptx, Self::Odt, Self::Ods]
                    .into_iter()
                    .find(|format| format.extension() == extension)
                    .unwrap_or(Self::Zip),
            ),
            FileType::Text => Some(match extension.as_str() {
                "csv" => Self::Csv,
                "md" | "markdown" => Self::Md,
                _ => Self::Txt,
            }),
            _ => None,
        }
    }

    fn served_type(self) -> String {
        if self.mime().starts_with("text/") {
            format!(
                "{}; charset=utf-8",
                if self.is_inline() { "text/plain" } else { self.mime() }
            )
        } else {
            self.mime().to_owned()
        }
    }
}

/// An image kept permanently, as the user finds it to insert: its address and its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichTextStoredImage {
    /// The address it is served at.
    pub url: String,
    /// The name of the file uploaded, which the user finds it by.
    pub name: String,
}

/// The content of a [file served](RichTextServedFile): its bytes, the path of a file on disk, sent in parts and never
/// whole in memory, or a [stream](Self::stream).
pub struct RichTextFileContent(Content);

enum Content {
    Bytes(Vec<u8>),
    File(PathBuf),
    Stream(BoxStream<'static, io::Result<Bytes>>),
}

impl RichTextFileContent {
    /// The parts `stream` gives, sent as they come, as from a store of files elsewhere.
    pub fn stream(stream: impl Stream<Item = io::Result<Bytes>> + Send + 'static) -> Self {
        Self(Content::Stream(stream.boxed()))
    }
}

impl From<Vec<u8>> for RichTextFileContent {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Content::Bytes(bytes))
    }
}

impl From<PathBuf> for RichTextFileContent {
    fn from(path: PathBuf) -> Self {
        Self(Content::File(path))
    }
}

impl fmt::Debug for RichTextFileContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Content::Bytes(bytes) => write!(f, "{} bytes", bytes.len()),
            Content::File(path) => path.fmt(f),
            Content::Stream(_) => f.write_str("a stream"),
        }
    }
}

/// An image or a file a store opened for [the resource of the uploads](RichTextFilesExt::rich_text_files) to serve.
#[derive(Debug)]
pub struct RichTextServedFile {
    content: RichTextFileContent,
    content_type: String,
    download: Option<String>,
    modified: Option<SystemTime>,
}

impl RichTextServedFile {
    /// An image, served as the type it was found to be as it was uploaded.
    pub fn image(content: impl Into<RichTextFileContent>, kind: RichTextImageType) -> Self {
        Self {
            content: content.into(),
            content_type: kind.mime().to_owned(),
            download: None,
            modified: None,
        }
    }

    /// A file attached, served as the format it was found to be as it was uploaded: shown by the browser when it is
    /// [one it shows](RichTextAttachmentFormat::is_inline), saved as `name` otherwise.
    pub fn attachment(
        content: impl Into<RichTextFileContent>,
        format: RichTextAttachmentFormat,
        name: impl Into<String>,
    ) -> Self {
        Self {
            content: content.into(),
            content_type: format.served_type(),
            download: (!format.is_inline()).then(|| name.into()),
            modified: None,
        }
    }

    /// The same file, last changed at `time`, which spares the browser a copy it has; that of the file on disk by
    /// default.
    pub fn modified(mut self, time: SystemTime) -> Self {
        self.modified = Some(time);
        self
    }

    /// The answer serving it; `None` when its file is not on disk.
    fn answer(self) -> io::Result<Option<Answer>> {
        let mut modified = self.modified;
        let answer = match self.content.0 {
            Content::Bytes(bytes) => Answer::bytes(&self.content_type, bytes),
            Content::File(path) => {
                let found = match std::fs::metadata(&path) {
                    Ok(found) => found,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                    Err(error) => return Err(error),
                };
                modified = modified.or_else(|| found.modified().ok());
                Answer::file(&self.content_type, path)
            }
            Content::Stream(stream) => Answer::stream(&self.content_type, stream),
        };
        let answer = match modified {
            Some(time) => answer.last_modified(time),
            None => answer,
        };
        Ok(Some(match &self.download {
            Some(name) => answer.download(name),
            None => answer,
        }))
    }
}

/// What a [scanner](RichTextUploadScanner) scans: an image, of the type its bytes say, or a file attached, of the
/// format its name and type say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RichTextUploadKind {
    /// An image.
    Image(RichTextImageType),
    /// A file attached.
    Attachment(RichTextAttachmentFormat),
}

/// What a [scanner](RichTextUploadScanner) says of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RichTextScan {
    /// The store may keep it.
    Clean,
    /// The store may not: the message telling the user why, in their language.
    Refused(String),
}

/// Scans each image and file a user uploads into a rich text editor, checked already by its bytes, type, size and
/// dimensions, before its store keeps it: an antivirus, or the application's own rules. A refusal is answered as the
/// editor's own refusals are, its message shown to the user; a file the scanner could not scan is refused too.
///
/// ```
/// use std::io;
///
/// use antilia_widgets::rich_text::{RichTextScan, RichTextUploadKind, RichTextUploadScanner};
/// use bails::{Language, UploadedFile};
///
/// struct NoEicar;
///
/// impl RichTextUploadScanner for NoEicar {
///     fn scan(&self, file: &UploadedFile, _kind: RichTextUploadKind, _language: &Language) -> io::Result<RichTextScan> {
///         let found = file.bytes()?.windows(5).any(|window| window == b"EICAR");
///         Ok(if found { RichTextScan::Refused("A virus.".to_owned()) } else { RichTextScan::Clean })
///     }
/// }
/// ```
pub trait RichTextUploadScanner: Send + Sync + 'static {
    /// Scans `file`, of `kind`, uploaded by a user reading `language`. Its name and its type are the browser's, not
    /// to be trusted.
    fn scan(
        &self,
        file: &UploadedFile,
        kind: RichTextUploadKind,
        language: &bails::Language,
    ) -> io::Result<RichTextScan>;
}

/// A [scanner](RichTextUploadScanner) of the options of an editor, the same as another when it is the same one.
#[derive(Clone)]
pub struct RichTextScanner(pub Arc<dyn RichTextUploadScanner>);

impl RichTextScanner {
    /// The scanner `scanner`.
    pub fn new(scanner: impl RichTextUploadScanner) -> Self {
        Self(Arc::new(scanner))
    }
}

impl fmt::Debug for RichTextScanner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RichTextScanner")
    }
}

impl PartialEq for RichTextScanner {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for RichTextScanner {}

/// Keeps the images users upload into rich text editors, and tells the address each is served at, which the image of
/// the text takes: in a folder, a database or a store of files, served by [the resource of the
/// uploads](RichTextFilesExt::rich_text_files) or by the application's own. It deletes those the users took out of
/// their texts, if it wants to: the editor tells it which, at once or once the text is saved, as its
/// [deletion](super::RichTextUploadOptions::image_deletion) says.
///
/// Who the user is, for a store that keeps the images of each apart, is the request's: [`bails::current`].
pub trait RichTextImageStore: Send + Sync + 'static {
    /// Keeps an image a user uploaded, checked already: of a type the editor takes as its bytes say, no larger and
    /// no wider or higher than it takes. Its name and its type are the browser's, not to be trusted. Answers the
    /// address it is served at, one the editor's cleaning takes, [safe](super::is_safe_url) and of the site unless
    /// the editor takes images of other sites.
    /// The address is a new one for each image, never one of another before, as the browser keeps what it was served
    /// there.
    fn store(&self, image: &UploadedFile, kind: RichTextImageType) -> io::Result<String>;

    /// Deletes an image a user took out of a text, if the store wants to: it may be in another text still. Only the
    /// addresses this store answered for the uploads of the page come here, and those of the text the editor was first
    /// shown with that the user [may delete](Self::may_delete); never one [kept permanently](Self::is_permanent). Does
    /// nothing by default.
    fn delete(&self, url: &str) -> io::Result<()> {
        let _ = url;
        Ok(())
    }

    /// Whether the user of the request may delete the image of `url`, which a text saved before held and they took out:
    /// one they uploaded, or one uploaded into a text they may write. That the text held it says nothing of whose it
    /// is, as a user may write the address of anyone's image into a text of their own, and `url` may be no address of
    /// the store at all. No by default, which keeps the images of texts saved before; those uploaded since the text was
    /// last saved are deleted unasked.
    ///
    /// ```
    /// # use std::io;
    /// # use antilia_widgets::rich_text::{RichTextImageStore, RichTextImageType};
    /// # struct Images;
    /// # impl Images {
    /// #     fn owner_of(&self, _url: &str) -> io::Result<Option<String>> { Ok(None) }
    /// # }
    /// # fn user() -> Option<String> { None }
    /// impl RichTextImageStore for Images {
    ///     fn may_delete(&self, url: &str) -> io::Result<bool> {
    ///         let owner = self.owner_of(url)?;
    ///         Ok(owner.is_some() && owner == user())
    ///     }
    /// #   fn store(&self, _: &bails::UploadedFile, _: RichTextImageType) -> io::Result<String> { Ok(String::new()) }
    ///     // …
    /// }
    /// ```
    fn may_delete(&self, url: &str) -> io::Result<bool> {
        let _ = url;
        Ok(false)
    }

    /// Keeps an image uploaded on the page permanently, as the user ticked it, named as the file the browser sent:
    /// among those [`find_permanent`](Self::find_permanent) finds, and never deleted. Not supported by default.
    fn store_permanently(&self, url: &str, name: &str) -> io::Result<()> {
        let _ = (url, name);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the store keeps no images permanently",
        ))
    }

    /// Whether the store keeps the image of `url` permanently, which no editor deletes; no by default.
    fn is_permanent(&self, url: &str) -> bool {
        let _ = url;
        false
    }

    /// The images kept permanently the user of the request may insert, whose names hold `query`, at most `max`, in
    /// the order the list shows them; none by default.
    fn find_permanent(&self, query: &str, max: usize) -> io::Result<Vec<RichTextStoredImage>> {
        let _ = (query, max);
        Ok(Vec::new())
    }

    /// Opens, for the resource of the uploads, the image whose address it answered ends with `name`, when the user of
    /// the request may see it; none by default, for an application that serves its images itself.
    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        let _ = name;
        Ok(None)
    }
}

/// Keeps the files users attach to the texts of rich text editors, which go into the texts as links, and tells the
/// address each is served at, as [`RichTextImageStore`] does the images.
pub trait RichTextAttachmentStore: Send + Sync + 'static {
    /// Keeps a file a user attached, checked already: of a format the editor takes, no larger than it takes. Its
    /// name and its type are the browser's, not to be trusted. Answers the address it is served at, a new one for each
    /// file, as the browser keeps what it was served there.
    fn store(&self, file: &UploadedFile, format: RichTextAttachmentFormat) -> io::Result<String>;

    /// Deletes a file a user took out of a text, if the store wants to; only those uploaded on the page come here, and
    /// those of the text the editor was first shown with that the user [may delete](Self::may_delete).
    fn delete(&self, url: &str) -> io::Result<()> {
        let _ = url;
        Ok(())
    }

    /// Whether the user of the request may delete the file of `url`, which a text saved before held and they took out,
    /// as [`RichTextImageStore::may_delete`] says of an image; no by default. In Markdown, any link of the text may
    /// come here.
    fn may_delete(&self, url: &str) -> io::Result<bool> {
        let _ = url;
        Ok(false)
    }

    /// Whether `url`, the address of a link of a text in Markdown, which keeps a file attached as a plain link, is
    /// one the store answered: the editor shows it as a file again. No by default, which does for the addresses
    /// [the resource of the uploads](RichTextFiles::address_of) serves: the editor knows those.
    fn is_stored(&self, url: &str) -> bool {
        let _ = url;
        false
    }

    /// Opens, for the resource of the uploads, the file whose address it answered ends with `name`, when the user of
    /// the request may see it; none by default.
    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        let _ = name;
        Ok(None)
    }
}

type ReadCheck = Arc<dyn Fn(&str, &PageContext<'_>) -> bool + Send + Sync>;
type UploadCheck = Arc<dyn Fn(&PageContext<'_>) -> bool + Send + Sync>;

/// The stores of the images and of the files of an application's rich text editors, which the editors upload into
/// ([`RichTextEditor::files`](super::RichTextEditor::files)), and the path they are served at below, `<path>/<name>`,
/// once [mounted](RichTextFilesExt::rich_text_files).
#[derive(Clone)]
pub struct RichTextFiles {
    path: Arc<str>,
    images: Option<Arc<dyn RichTextImageStore>>,
    attachments: Option<Arc<dyn RichTextAttachmentStore>>,
    base_url: Option<Arc<str>>,
    read_check: Option<ReadCheck>,
    upload_check: Option<UploadCheck>,
    max_found: usize,
}

impl RichTextFiles {
    /// No stores yet, served below `path`, such as `/rich-text-files`.
    ///
    /// # Panics
    ///
    /// When `path` does not start with `/`, ends with one, or holds other than lowercase letters, digits, `-`, `_`
    /// and `/`.
    pub fn new(path: &str) -> Self {
        assert!(
            path.len() > 1
                && path.starts_with('/')
                && !path.ends_with('/')
                && path
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_/".contains(&byte)),
            "the files of rich text editors are served below a plain path, not `{path}`"
        );
        Self {
            path: path.into(),
            images: None,
            attachments: None,
            base_url: None,
            read_check: None,
            upload_check: None,
            max_found: MOST_FOUND,
        }
    }

    /// The same, the addresses of the files starting with `url` in place of the [path](Self::path):
    /// `https://files.example.com/rich-text-files`, a domain of their own that serves the same resource. An editor
    /// takes images of it only with [images from other sites](super::RichTextEditorOptions::images_from_other_sites).
    ///
    /// # Panics
    ///
    /// When `url` is no plain `http` or `https` address: one without a host, or with a user, a query or a fragment.
    pub fn base_url(mut self, url: &str) -> Self {
        let url = url.trim_end_matches('/');
        let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
        assert!(
            rest.is_some_and(|rest| {
                !rest.is_empty()
                    && !rest.starts_with([':', '/'])
                    && rest
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-._~:/[]%".contains(&byte))
            }),
            "the files of rich text editors are served at a plain address, not `{url}`"
        );
        self.base_url = Some(url.into());
        self
    }

    /// The same, serving a file only when `check` says the user of the request may see the file of that name, besides
    /// what the store opens; anyone with its address may otherwise. A file refused is not found, and the browser asks
    /// again each time it shows one it has.
    pub fn read_check(mut self, check: impl Fn(&str, &PageContext<'_>) -> bool + Send + Sync + 'static) -> Self {
        self.read_check = Some(Arc::new(check));
        self
    }

    /// The same, whose user uploads, deletes what they take out of a text, keeps images permanently and finds them only
    /// when `check` says the user of the request may; every user of an editor may otherwise.
    /// [`saved`](Self::saved), which the application calls, asks no check.
    pub fn upload_check(mut self, check: impl Fn(&PageContext<'_>) -> bool + Send + Sync + 'static) -> Self {
        self.upload_check = Some(Arc::new(check));
        self
    }

    /// The same, a search of the images kept permanently finding at most `max`, at least one; 24 by default.
    pub fn max_found(mut self, max: usize) -> Self {
        self.max_found = max.max(1);
        self
    }

    pub(super) fn most_found(&self) -> usize {
        self.max_found
    }

    pub(super) fn may_upload(&self, cx: &PageContext<'_>) -> bool {
        self.upload_check.as_ref().is_none_or(|check| check(cx))
    }

    /// The same, keeping the images in `store`.
    pub fn images(mut self, store: impl RichTextImageStore) -> Self {
        self.images = Some(Arc::new(store));
        self
    }

    /// The same, keeping the files attached in `store`.
    pub fn attachments(mut self, store: impl RichTextAttachmentStore) -> Self {
        self.attachments = Some(Arc::new(store));
        self
    }

    /// The path the files are served below.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The store of the images, if any.
    pub fn image_store(&self) -> Option<&dyn RichTextImageStore> {
        self.images.as_deref()
    }

    /// The store of the files attached, if any.
    pub fn attachment_store(&self) -> Option<&dyn RichTextAttachmentStore> {
        self.attachments.as_deref()
    }

    /// The address the resource of the uploads serves the file named `name` at, `<path>/<name>`, or below the
    /// [base address](Self::base_url); `None` for a name it does not take: empty, longer than 200 bytes, or of other than letters, digits, `-`, `_` and `.`, or one
    /// starting with a dot.
    pub fn address_of(&self, name: &str) -> Option<String> {
        is_served_name(name).then(|| format!("{}/{name}", self.root()))
    }

    /// The name of the file served at `url`, an [address](Self::address_of) of these files; `None` for any other.
    pub fn name_of<'a>(&self, url: &'a str) -> Option<&'a str> {
        url.strip_prefix(self.root())?
            .strip_prefix('/')
            .filter(|name| is_served_name(name))
    }

    pub(super) fn is_attachment(&self, url: &str) -> bool {
        self.name_of(url).is_some() || self.attachments.as_ref().is_some_and(|store| store.is_stored(url))
    }

    fn root(&self) -> &str {
        self.base_url.as_deref().unwrap_or(&self.path)
    }

    /// Deletes, once `text` is saved, what the editor of `state` holds no longer: the images and the files the user
    /// took out of it since it was last saved, and those uploaded since that it does not hold; but those kept
    /// permanently, and those of the text it was shown with the store does not say the user [may
    /// delete](RichTextImageStore::may_delete). Call it once the text is saved, in the handler that saves it.
    pub fn saved(&self, text: &str, state: &mut RichTextState) {
        let held = Addresses::of(text, state.uploads.format);
        let uploads = &mut state.uploads;
        let images = uploads.images.saved(&held.images);
        let attachments = uploads.attachments.saved(&held.attachments);
        self.delete_images(&images);
        self.delete_attachments(&attachments);
    }

    pub(super) fn delete_images(&self, gone: &[GoneFile]) {
        let Some(store) = &self.images else {
            return;
        };
        for GoneFile { url, .. } in gone
            .iter()
            .filter(|file| !store.is_permanent(&file.url) && file.may_go(|url| store.may_delete(url)))
        {
            if let Err(error) = store.delete(url) {
                tracing::warn!("an image taken out of a rich text was not deleted: {error}");
            }
        }
    }

    pub(super) fn delete_attachments(&self, gone: &[GoneFile]) {
        let Some(store) = &self.attachments else {
            return;
        };
        for GoneFile { url, .. } in gone.iter().filter(|file| file.may_go(|url| store.may_delete(url))) {
            if let Err(error) = store.delete(url) {
                tracing::warn!("a file taken out of a rich text was not deleted: {error}");
            }
        }
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        if let Some(store) = &self.images
            && let Some(file) = store.open(name)?
        {
            return Ok(Some(file));
        }
        match &self.attachments {
            Some(store) => store.open(name),
            None => Ok(None),
        }
    }
}

impl fmt::Debug for RichTextFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RichTextFiles")
            .field("path", &self.path)
            .field("images", &self.images.is_some())
            .field("attachments", &self.attachments.is_some())
            .field("base_url", &self.base_url)
            .field("read_check", &self.read_check.is_some())
            .field("upload_check", &self.upload_check.is_some())
            .field("max_found", &self.max_found)
            .finish()
    }
}

fn is_served_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MOST_NAME
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

/// Mounts the resource of the uploads of rich text editors in an application.
pub trait RichTextFilesExt {
    /// Serves the images and the files the stores of `files` keep, by `GET` at `<path>/<name>`, as each store
    /// [opens](RichTextImageStore::open) them for the user of the request; and puts `files` into every request's
    /// extensions.
    ///
    /// # Panics
    ///
    /// As [`AppBuilder::mount_resource`]: when a page or a resource is mounted at the path, or the files are mounted
    /// already.
    fn rich_text_files(self, files: RichTextFiles) -> Self;
}

impl RichTextFilesExt for AppBuilder {
    fn rich_text_files(self, files: RichTextFiles) -> Self {
        let path = format!("{}/{{name}}", files.path());
        self.extension(files).mount_resource::<Served>(&path)
    }
}

/// The parameters of a file served: its name.
#[derive(Serialize, Deserialize)]
struct ServedName {
    name: String,
}

/// The resource of the uploads.
struct Served;

impl Resource for Served {
    type Params = ServedName;

    /// The texts keep the URLs, which must outlast the application's secrets.
    const SEALABLE: bool = false;

    async fn respond(params: ServedName, cx: &ResourceContext<'_>) -> Result<Answer> {
        let files = cx
            .extension::<RichTextFiles>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the files of rich text editors are not there"))?;
        let missing = || Error::new(ErrorKind::NotFound, "no such file of a rich text");
        let refused = |check: &ReadCheck| !check(&params.name, &cx.page_context());
        if !is_served_name(&params.name) || files.read_check.as_ref().is_some_and(refused) {
            return Err(missing());
        }
        let answer = files
            .open(&params.name)
            .and_then(|file| file.map_or(Ok(None), RichTextServedFile::answer))
            .map_err(|error| Error::internal("cannot open a file of a rich text", error))?
            .ok_or_else(missing)?;
        // A copy the browser has must not outlast what the check says.
        let cache = if files.read_check.is_some() {
            "private, no-cache"
        } else {
            "private, max-age=3600"
        };
        Ok(answer
            .cache_control(cache)
            .header(CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox"))
            .header(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
    }
}

/// Reads the first bytes of an upload, at most `most`.
pub(super) fn head_of(file: &UploadedFile, most: u64) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    file.reader()?.take(most).read_to_end(&mut head)?;
    Ok(head)
}

/// The addresses of the images and of the files attached a text holds.
#[derive(Debug, Default)]
pub(super) struct Addresses {
    pub(super) images: BTreeSet<String>,
    pub(super) attachments: BTreeSet<String>,
}

impl Addresses {
    /// The addresses of the images and the files of `text`: in Markdown, where a file is a plain link, those of its
    /// links.
    pub(super) fn of(text: &str, format: RichTextFormat) -> Self {
        match format {
            RichTextFormat::Html => Self::of_html(text),
            RichTextFormat::Markdown => Self::of_markdown(text),
            RichTextFormat::Json => Self::of_json(text),
        }
    }

    fn of_json(json: &str) -> Self {
        fn walk(node: &serde_json::Value, depth: usize, addresses: &mut Addresses) {
            let Some(node) = node.as_object() else { return };
            let attribute = |attributes: Option<&serde_json::Value>, name: &str| {
                attributes
                    .and_then(|attributes| attributes.get(name))
                    .and_then(serde_json::Value::as_str)
                    .filter(|url| url.len() <= MOST_ADDRESS)
                    .map(str::to_owned)
            };
            if node.get("type").and_then(serde_json::Value::as_str) == Some("image")
                && let Some(src) = attribute(node.get("attrs"), "src")
                && addresses.images.len() < MOST_KNOWN
            {
                addresses.images.insert(src);
            }
            for mark in node
                .get("marks")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
            {
                let attributes = mark.get("attrs");
                let attachment = attributes
                    .and_then(|attributes| attributes.get("class"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|class| class.split(' ').any(|each| each == "antilia-attachment"));
                if attachment
                    && mark.get("type").and_then(serde_json::Value::as_str) == Some("link")
                    && let Some(href) = attribute(attributes, "href")
                    && addresses.attachments.len() < MOST_KNOWN
                {
                    addresses.attachments.insert(href);
                }
            }
            if depth < 128 {
                for child in node
                    .get("content")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    walk(child, depth + 1, addresses);
                }
            }
        }
        let mut addresses = Self::default();
        if let Ok(document) = serde_json::from_str::<serde_json::Value>(json) {
            walk(&document, 0, &mut addresses);
        }
        addresses
    }

    fn of_markdown(markdown: &str) -> Self {
        let mut addresses = Self::default();
        for found in super::markdown::destinations(markdown) {
            if found.long {
                continue;
            }
            let known = match found.kind {
                Kind::Image => &mut addresses.images,
                Kind::Link => &mut addresses.attachments,
                Kind::Definition | Kind::Autolink => continue,
            };
            if known.len() < MOST_KNOWN && found.address.len() <= MOST_ADDRESS {
                known.insert(found.address);
            }
        }
        addresses
    }

    fn of_html(html: &str) -> Self {
        static IMAGES: OnceLock<Selector> = OnceLock::new();
        static ATTACHMENTS: OnceLock<Selector> = OnceLock::new();
        let images = IMAGES.get_or_init(|| Selector::parse("img[src]").expect("a selector"));
        let attachments =
            ATTACHMENTS.get_or_init(|| Selector::parse("a.antilia-attachment[href]").expect("a selector"));
        let document = parse(html).html;
        let collect = |selector: &Selector, attribute: &str| {
            document
                .select(selector)
                .filter_map(|element| element.value().attr(attribute))
                .filter(|url| url.len() <= MOST_ADDRESS)
                .take(MOST_KNOWN)
                .map(str::to_owned)
                .collect()
        };
        Self {
            images: collect(images, "src"),
            attachments: collect(attachments, "href"),
        }
    }
}

/// What a [`RichTextEditor`](super::RichTextEditor) with a [store](super::RichTextEditor::files) announces to the page
/// once the user took images, or files attached, out of its text, or dropped them before they went into it: those the
/// editor knows, of the text it was shown with and uploaded since. What a form's post alone took out is not announced.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RichTextFilesRemoved {
    /// The path of the editor.
    pub editor: ComponentPath,
    /// The addresses taken out.
    pub urls: Vec<String>,
    /// Whether they are files attached rather than images.
    pub attachments: bool,
    /// Whether the store was asked to delete them already, but the images kept permanently and those it does not say
    /// the user [may delete](RichTextImageStore::may_delete), which may be anyone's; else they go once the text
    /// is [saved](RichTextFiles::saved) without them.
    pub deleted: bool,
}

/// An image or a file taken out of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GoneFile {
    pub(super) url: String,
    /// Whether it was uploaded on the page since the text was last saved, by the user then, as its grant told.
    pub(super) uploaded: bool,
}

impl GoneFile {
    /// Whether its user may have it deleted: one they uploaded, or one the store `says` they may. The text it was in
    /// does not tell, as they may have written the address of another's there before (#1661).
    fn may_go(&self, says: impl FnOnce(&str) -> io::Result<bool>) -> bool {
        self.uploaded
            || says(&self.url).unwrap_or_else(|error| {
                tracing::warn!("whether a file taken out of a rich text may be deleted is not known: {error}");
                false
            })
    }
}

/// The images or the files of an editor's text the server may delete, as its deletion says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RichTextKnownFiles {
    /// Those of the text the editor was first shown with, deleted only if the store says the user
    /// [may](RichTextImageStore::may_delete), and those uploaded on the page: no others are deleted.
    pub known: BTreeSet<String>,
    /// Those uploaded on the page since the text was last saved.
    pub uploaded: BTreeSet<String>,
    /// Those taken out of the text since it was last saved, which go once it is saved.
    pub removed: BTreeSet<String>,
}

impl RichTextKnownFiles {
    fn know(&mut self, url: &str) -> bool {
        if self.known.contains(url) {
            return true;
        }
        if self.known.len() >= MOST_KNOWN || url.len() > MOST_ADDRESS {
            return false;
        }
        self.known.insert(url.to_owned())
    }

    /// Takes in a change of the text from `before` to `after`: answers those it took out the editor knows, which the
    /// caller deletes `at_once`, or else keeps them to go once it is saved; those back in it stay.
    pub(super) fn changed(
        &mut self,
        before: &BTreeSet<String>,
        after: &BTreeSet<String>,
        at_once: bool,
    ) -> Vec<GoneFile> {
        let gone: Vec<GoneFile> = before
            .difference(after)
            .filter(|url| self.known.contains(*url))
            .map(|url| self.gone(url))
            .collect();
        self.removed.retain(|url| !after.contains(url));
        if at_once {
            for GoneFile { url, .. } in &gone {
                self.uploaded.remove(url);
                self.known.remove(url);
            }
        } else {
            for GoneFile { url, .. } in &gone {
                if self.removed.len() < MOST_KNOWN {
                    self.removed.insert(url.clone());
                }
            }
        }
        gone
    }

    fn gone(&self, url: &str) -> GoneFile {
        GoneFile {
            url: url.to_owned(),
            uploaded: self.uploaded.contains(url),
        }
    }

    /// Takes in an upload of the page; answers whether it is known.
    pub(super) fn uploaded(&mut self, url: &str) -> bool {
        if !self.know(url) {
            return false;
        }
        if self.uploaded.len() < MOST_KNOWN {
            self.uploaded.insert(url.to_owned());
        }
        true
    }

    /// Forgets an upload the user dropped before it went into the text.
    pub(super) fn dropped(&mut self, url: &str) {
        self.uploaded.remove(url);
        self.known.remove(url);
    }

    /// Answers what goes once the text holding `held` is saved, and starts over.
    fn saved(&mut self, held: &BTreeSet<String>) -> Vec<GoneFile> {
        let gone: Vec<GoneFile> = self
            .removed
            .iter()
            .chain(self.uploaded.iter())
            .filter(|url| !held.contains(*url))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|url| self.gone(url))
            .collect();
        for GoneFile { url, .. } in &gone {
            self.known.remove(url);
        }
        self.removed.clear();
        self.uploaded.clear();
        gone
    }
}

/// The images and the files of an editor's text the server may delete.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RichTextUploads {
    /// The images.
    pub images: RichTextKnownFiles,
    /// The files attached.
    pub attachments: RichTextKnownFiles,
    /// Whether those of the text the editor was first shown with are known.
    pub seen: bool,
    /// The format of the editor's text, which tells what of it is an image or a file.
    pub format: RichTextFormat,
}

impl RichTextUploads {
    /// Knows those of the text `before` the first change, the text the editor was shown with.
    pub(super) fn see(&mut self, before: &Addresses) {
        if self.seen {
            return;
        }
        for url in &before.images {
            self.images.know(url);
        }
        for url in &before.attachments {
            self.attachments.know(url);
        }
        self.seen = true;
    }

    /// Forgets those taken out of a text the page replaced, and those of the text it was shown with.
    pub(super) fn forget(&mut self) {
        self.images.removed.clear();
        self.attachments.removed.clear();
        self.seen = false;
    }
}

/// What a grant of an upload holds: the editor's path, the address the store answered, the name of the file, whether
/// it is a file attached, and when it expires.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Grant {
    pub(super) editor: String,
    pub(super) url: String,
    pub(super) name: String,
    pub(super) attachment: bool,
    pub(super) expires: u64,
}

type HmacSha256 = Hmac<Sha256>;

/// The key grants are sealed with, this process's own.
fn grant_key() -> &'static [u8; 32] {
    static KEY: OnceLock<[u8; 32]> = OnceLock::new();
    KEY.get_or_init(|| {
        let mut key = [0; 32];
        getrandom::fill(&mut key).expect("the system gives random bytes");
        key
    })
}

fn mac(session: &str, json: &[u8]) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(grant_key()).expect("HMAC takes keys of any length");
    mac.update(b"antilia rich text upload\0");
    mac.update(session.as_bytes());
    mac.update(b"\0");
    mac.update(json);
    mac
}

impl Grant {
    pub(super) fn new(editor: String, url: String, name: &str, attachment: bool) -> Self {
        Self {
            editor,
            url,
            name: name.chars().take(MOST_NAME).collect(),
            attachment,
            expires: crate::upload::now().saturating_add(GRANT_EXPIRY),
        }
    }

    pub(super) fn seal(&self, session: &str) -> String {
        let json = serde_json::to_vec(self).expect("a grant is JSON");
        let tag = mac(session, &json).finalize().into_bytes();
        format!("{}.{}", URL_SAFE_NO_PAD.encode(&json), URL_SAFE_NO_PAD.encode(tag))
    }

    /// The grant `sealed` holds, when this process sealed it for `session` and `editor`, and it has not expired.
    pub(super) fn open(sealed: &str, session: &str, editor: &str) -> Option<Self> {
        let (json, tag) = sealed.split_once('.')?;
        let json = URL_SAFE_NO_PAD.decode(json).ok()?;
        let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
        mac(session, &json).verify_slice(&tag).ok()?;
        serde_json::from_slice::<Self>(&json)
            .ok()
            .filter(|grant| grant.editor == editor && grant.expires >= crate::upload::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_size_of_each_type() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(640u32.to_be_bytes());
        png.extend(480u32.to_be_bytes());
        assert_eq!(RichTextImageType::detect(&png), Some(RichTextImageType::Png));
        assert_eq!(
            RichTextImageType::Png.dimensions(&png),
            Some(RichTextImageDimensions::new(640, 480))
        );
        let gif = b"GIF89a\x20\x03\x58\x02";
        assert_eq!(
            RichTextImageType::Gif.dimensions(gif),
            Some(RichTextImageDimensions::new(800, 600))
        );
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xff, 0xc2, 0x00, 0x0b, 0x08, 0x01, 0x2c, 0x01, 0x90,
        ];
        assert_eq!(RichTextImageType::detect(&jpeg), Some(RichTextImageType::Jpeg));
        assert_eq!(
            RichTextImageType::Jpeg.dimensions(&jpeg),
            Some(RichTextImageDimensions::new(400, 300))
        );
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0".to_vec();
        webp.extend([0x1f, 0x03, 0x00, 0x57, 0x02, 0x00]);
        assert_eq!(
            RichTextImageType::Webp.dimensions(&webp),
            Some(RichTextImageDimensions::new(800, 600))
        );
        let mut avif = b"\0\0\0\x1cftypavif".to_vec();
        avif.extend(b"\0\0\0\x14ispe\0\0\0\0");
        avif.extend(2000u32.to_be_bytes());
        avif.extend(1000u32.to_be_bytes());
        assert_eq!(RichTextImageType::detect(&avif), Some(RichTextImageType::Avif));
        assert_eq!(
            RichTextImageType::Avif.dimensions(&avif),
            Some(RichTextImageDimensions::new(2000, 1000))
        );
        assert_eq!(RichTextImageType::detect(b"<svg"), None);
    }

    #[test]
    fn tells_formats_within_their_families() {
        assert_eq!(
            RichTextAttachmentFormat::detect(Some(FileType::Zip), "Report.DOCX"),
            Some(RichTextAttachmentFormat::Docx)
        );
        assert_eq!(
            RichTextAttachmentFormat::detect(Some(FileType::Zip), "report.pdf"),
            Some(RichTextAttachmentFormat::Zip)
        );
        assert_eq!(
            RichTextAttachmentFormat::detect(Some(FileType::Text), "a.csv"),
            Some(RichTextAttachmentFormat::Csv)
        );
        assert_eq!(RichTextAttachmentFormat::detect(Some(FileType::Png), "a.pdf"), None);
    }

    #[test]
    fn grants_hold_for_their_session_and_editor() {
        let grant = Grant::new("body".into(), "/files/a.png".into(), "a.png", false);
        let sealed = grant.seal("session");
        assert!(Grant::open(&sealed, "session", "body").is_some());
        assert!(Grant::open(&sealed, "other", "body").is_none());
        assert!(Grant::open(&sealed, "session", "other").is_none());
        assert!(Grant::open(&sealed.replace('.', "x."), "session", "body").is_none());
    }

    #[test]
    fn deletes_only_what_it_knows() {
        let mut files = RichTextKnownFiles::default();
        files.know("/shown.png");
        files.uploaded("/new.png");
        let before: BTreeSet<String> = ["/shown.png", "/new.png", "/made-up.png"].map(String::from).into();
        let after = BTreeSet::new();
        let gone = |url: &str, uploaded| GoneFile {
            url: url.to_owned(),
            uploaded,
        };
        assert_eq!(
            files.changed(&before, &after, false),
            [gone("/new.png", true), gone("/shown.png", false)]
        );
        assert_eq!(files.removed.len(), 2);
        let back: BTreeSet<String> = ["/shown.png".to_owned()].into();
        files.changed(&after, &back, false);
        assert_eq!(files.saved(&back), [gone("/new.png", true)]);
        assert!(files.removed.is_empty() && files.uploaded.is_empty());
        assert_eq!(
            files.changed(&back, &BTreeSet::new(), true),
            [gone("/shown.png", false)]
        );
    }

    #[test]
    fn a_base_address_takes_the_place_of_the_path() {
        let files = RichTextFiles::new("/files");
        assert_eq!(files.address_of("a.png").as_deref(), Some("/files/a.png"));
        assert_eq!(files.name_of("/files/a.png"), Some("a.png"));
        let files = files.base_url("https://files.example.com/texts/");
        let address = files.address_of("a.png").unwrap();
        assert_eq!(address, "https://files.example.com/texts/a.png");
        assert_eq!(files.name_of(&address), Some("a.png"));
        for other in [
            "/files/a.png",
            "https://files.example.com/textsa.png",
            "https://files.example.com/texts/",
            "https://files.example.com/texts/a/b",
        ] {
            assert_eq!(files.name_of(other), None, "{other}");
        }
        for wrong in [
            "",
            "/files",
            "javascript:x",
            "https://",
            "https://a@b",
            "https://a?b",
            "https://a b",
        ] {
            assert!(
                std::panic::catch_unwind(|| RichTextFiles::new("/files").base_url(wrong)).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn finds_the_addresses_of_a_text() {
        let found = Addresses::of(
            "<p><img src=\"/a.png\"><a href=\"/b.pdf\" class=\"antilia-attachment antilia-attachment-pdf\">b</a>\
             <a href=\"/c\">c</a></p>",
            RichTextFormat::Html,
        );
        assert_eq!(found.images, ["/a.png".to_owned()].into());
        assert_eq!(found.attachments, ["/b.pdf".to_owned()].into());
    }

    #[test]
    fn finds_the_addresses_of_markdown() {
        let found = Addresses::of(
            "![a](/a.png) [b](/b.pdf) <https://c.org> [d]: /d.png `![e](/e.png)`",
            RichTextFormat::Markdown,
        );
        assert_eq!(found.images, ["/a.png".to_owned(), "/e.png".to_owned()].into());
        assert_eq!(found.attachments, ["/b.pdf".to_owned()].into());
    }

    #[test]
    fn finds_the_addresses_of_json() {
        let found = Addresses::of(
            r#"{"type":"doc","content":[{"type":"image","attrs":{"src":"/a.png"}},{"type":"paragraph","content":[
            {"type":"text","text":"b","marks":[{"type":"link","attrs":{"href":"/b.pdf","class":"antilia-attachment antilia-attachment-pdf"}}]},
            {"type":"text","text":"c","marks":[{"type":"link","attrs":{"href":"/c"}}]}]}]}"#,
            RichTextFormat::Json,
        );
        assert_eq!(found.images, ["/a.png".to_owned()].into());
        assert_eq!(found.attachments, ["/b.pdf".to_owned()].into());
    }
}
