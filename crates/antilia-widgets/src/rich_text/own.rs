//! The colors, the types of images and the formats of files of an application's own (#1225).

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::io;

use bails::UploadedFile;

use super::RichTextImageDimensions;

/// The longest class of a color.
const MOST_CLASS: usize = 64;

/// A color of the application's own, of the text ([`RichTextColor::Own`](super::RichTextColor::Own)) or behind it
/// ([`RichTextBackground::Own`](super::RichTextBackground::Own)): a class the application's style sheet colors, in the
/// editor, in its menus and in the texts shown, with `color` or with `background-color`.
///
/// ```
/// use antilia_widgets::rich_text::{RichTextColor, RichTextEditorOptions, RichTextOwnColor};
///
/// const NAVY: RichTextColor = RichTextColor::Own(RichTextOwnColor::new("brand-navy", "color-navy"));
///
/// let options = RichTextEditorOptions {
///     colors: vec![NAVY, RichTextColor::Red],
///     ..RichTextEditorOptions::default()
/// };
/// let html = r#"<p><span class="brand-navy">Navy</span></p>"#;
/// assert_eq!(options.policy().clean(html).html.as_str(), html);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RichTextOwnColor {
    class: &'static str,
    text: &'static str,
}

impl RichTextOwnColor {
    /// The color of the class `class`, named in the menu by the text `text`.
    ///
    /// # Panics
    ///
    /// When `class` is not a letter, then letters, digits, `-` and `_`, 64 at most, or starts with `antilia-`, as the
    /// classes of the widgets do.
    pub const fn new(class: &'static str, text: &'static str) -> Self {
        assert!(
            is_class(class.as_bytes()),
            "the class of a color of the application's own is a letter, then letters, digits, - and _, 64 at most, \
             and does not start with antilia-"
        );
        Self { class, text }
    }

    /// Its class.
    pub const fn class(self) -> &'static str {
        self.class
    }

    /// The key of the text naming it.
    pub const fn text(self) -> &'static str {
        self.text
    }
}

const fn is_class(class: &[u8]) -> bool {
    if class.is_empty() || class.len() > MOST_CLASS || !class[0].is_ascii_alphabetic() {
        return false;
    }
    let widgets = b"antilia-";
    let mut same = class.len() >= widgets.len();
    let mut at = 0;
    while at < class.len() {
        if !(class[at].is_ascii_alphanumeric() || class[at] == b'-' || class[at] == b'_') {
            return false;
        }
        if at < widgets.len() && class[at] != widgets[at] {
            same = false;
        }
        at += 1;
    }
    !same
}

/// A type of images of the application's own, told by the first bytes of a file, never by its name:
/// [`RichTextImageType::own`](super::RichTextImageType::own) makes a type of an editor's
/// [`image_types`](super::RichTextUploadOptions::image_types) of it.
///
/// Mind what a browser does with such a file opened by itself: an SVG runs scripts. The [resource of the
/// uploads](super::RichTextFilesExt::rich_text_files) serves every file in a sandbox; an application that serves its
/// images itself must do so too.
///
/// ```
/// use antilia_widgets::rich_text::{RichTextImageFormat, RichTextImageType};
///
/// struct Bmp;
///
/// impl RichTextImageFormat for Bmp {
///     fn mime(&self) -> &'static str {
///         "image/bmp"
///     }
///
///     fn extension(&self) -> &'static str {
///         "bmp"
///     }
///
///     fn name(&self) -> &'static str {
///         "BMP"
///     }
///
///     fn matches(&self, head: &[u8]) -> bool {
///         head.starts_with(b"BM")
///     }
/// }
///
/// assert_eq!(RichTextImageType::own(&Bmp).extension(), "bmp");
/// ```
pub trait RichTextImageFormat: Send + Sync + 'static {
    /// Its media type, `image/bmp`, which its images are served as.
    fn mime(&self) -> &'static str;

    /// The extension of its files, `bmp`.
    fn extension(&self) -> &'static str;

    /// Its name in the messages, `BMP`.
    fn name(&self) -> &'static str;

    /// Whether the image whose first bytes, a megabyte at most, are `head` is of the type.
    fn matches(&self, head: &[u8]) -> bool;

    /// The width and the height of the image whose first bytes are `head`; `None`, as by default, when they do not
    /// tell: an editor with a [limit](super::RichTextUploadOptions::image_max_dimensions) then refuses the image.
    fn dimensions(&self, head: &[u8]) -> Option<RichTextImageDimensions> {
        let _ = head;
        None
    }
}

/// A format of files attached of the application's own, told by the bytes of a file:
/// [`RichTextAttachmentFormat::own`](super::RichTextAttachmentFormat::own) makes a format of an editor's
/// [`attachment_formats`](super::RichTextUploadOptions::attachment_formats) of it. Its links have the class
/// `antilia-attachment-<extension>`, whose `::before` the application's style sheet may name; it says `FILE` otherwise.
pub trait RichTextFileFormat: Send + Sync + 'static {
    /// Its media type, `application/epub+zip`, which its files are served as.
    fn mime(&self) -> &'static str;

    /// The extension of its files, `epub`, which the class of its link in the text names.
    fn extension(&self) -> &'static str;

    /// Its name in the messages, `EPUB`.
    fn name(&self) -> &'static str;

    /// Whether `file`, whose first bytes, 4096 at most, are `head`, is of the format. The rest of the file is there
    /// to read when those leave it open; its name and its type are the browser's, not to be trusted.
    fn matches(&self, head: &[u8], file: &UploadedFile) -> io::Result<bool>;

    /// Whether the bytes of its files have a signature, as those of a PDF do; yes by default. A format without one, a
    /// kind of text, only gets the files of its extension, and those no other format of the editor takes.
    fn has_signature(&self) -> bool {
        true
    }

    /// Whether a browser shows a file of the format, in a sandbox, rather than saving it; no by default. A text shows
    /// as plain text.
    fn is_inline(&self) -> bool {
        false
    }
}

/// A type or a format of the application's own, the same as another of the same media type, extension and name.
struct Own<T: ?Sized + 'static> {
    mime: &'static str,
    extension: &'static str,
    name: &'static str,
    by: &'static T,
}

impl<T: ?Sized> Own<T> {
    fn new(mime: &'static str, extension: &'static str, name: &'static str, by: &'static T) -> Self {
        assert!(
            (1..=10).contains(&extension.len())
                && extension
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()),
            "the extension of a format of the application's own is lowercase letters and digits, 10 at most: \
             {extension:?}"
        );
        Self {
            mime,
            extension,
            name,
            by,
        }
    }

    fn key(&self) -> (&'static str, &'static str, &'static str) {
        (self.mime, self.extension, self.name)
    }
}

impl<T: ?Sized> Clone for Own<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for Own<T> {}

impl<T: ?Sized> PartialEq for Own<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl<T: ?Sized> Eq for Own<T> {}

impl<T: ?Sized> PartialOrd for Own<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: ?Sized> Ord for Own<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

impl<T: ?Sized> Hash for Own<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl<T: ?Sized> fmt::Debug for Own<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// Whether `mime` is a media type of `kind`, or of any kind, its subtype of `most` characters at most.
fn is_mime(mime: &str, kind: Option<&str>, most: usize) -> bool {
    mime.split_once('/').is_some_and(|(found, subtype)| {
        kind.map_or_else(
            || !found.is_empty() && found.bytes().all(|byte| byte.is_ascii_lowercase()),
            |kind| kind == found,
        ) && (1..=most).contains(&subtype.len())
            && subtype
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b".+-".contains(&byte))
    })
}

/// A [type of images](RichTextImageFormat) of the application's own, checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RichTextOwnImageType(Own<dyn RichTextImageFormat>);

impl RichTextOwnImageType {
    pub(super) fn new(format: &'static dyn RichTextImageFormat) -> Self {
        let mime = format.mime();
        assert!(
            is_mime(mime, Some("image"), 40),
            "the media type of a type of images of the application's own is image/ and lowercase letters, digits, \
             ., + and -, 40 at most: {mime:?}"
        );
        Self(Own::new(mime, format.extension(), format.name(), format))
    }

    pub(super) fn mime(self) -> &'static str {
        self.0.mime
    }

    pub(super) fn extension(self) -> &'static str {
        self.0.extension
    }

    pub(super) fn name(self) -> &'static str {
        self.0.name
    }

    pub(super) fn matches(self, head: &[u8]) -> bool {
        self.0.by.matches(head)
    }

    pub(super) fn dimensions(self, head: &[u8]) -> Option<RichTextImageDimensions> {
        self.0.by.dimensions(head)
    }
}

/// A [format of files attached](RichTextFileFormat) of the application's own, checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RichTextOwnAttachmentFormat(Own<dyn RichTextFileFormat>);

impl RichTextOwnAttachmentFormat {
    pub(super) fn new(format: &'static dyn RichTextFileFormat) -> Self {
        let mime = format.mime();
        assert!(
            is_mime(mime, None, 80),
            "the media type of a format of the application's own is lowercase letters, / and lowercase letters, \
             digits, ., + and -, 80 at most: {mime:?}"
        );
        Self(Own::new(mime, format.extension(), format.name(), format))
    }

    pub(super) fn mime(self) -> &'static str {
        self.0.mime
    }

    pub(super) fn extension(self) -> &'static str {
        self.0.extension
    }

    pub(super) fn name(self) -> &'static str {
        self.0.name
    }

    pub(super) fn is_inline(self) -> bool {
        self.0.by.is_inline()
    }

    pub(super) fn has_signature(self) -> bool {
        self.0.by.has_signature()
    }

    pub(super) fn matches(self, head: &[u8], file: &UploadedFile) -> io::Result<bool> {
        self.0.by.matches(head, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_is_plain_and_none_of_the_widgets() {
        for class in ["brand-navy", "b", "Brand_2", "antilia", "antiliaNavy"] {
            assert!(is_class(class.as_bytes()), "{class}");
        }
        let long = "a".repeat(65);
        for class in ["", "2b", "-b", "a b", "a\"b", "é", "antilia-", "antilia-mention", &long] {
            assert!(!is_class(class.as_bytes()), "{class}");
        }
    }

    #[test]
    fn a_media_type_is_plain() {
        assert!(is_mime("image/svg+xml", Some("image"), 40));
        assert!(is_mime("application/vnd.acme-plan", None, 80));
        for mime in [
            "image/",
            "image",
            "/bmp",
            "image/b mp",
            "image/bmp,.exe",
            "image/bmp; a=b",
            "image/a/b",
        ] {
            assert!(!is_mime(mime, None, 80), "{mime}");
        }
        assert!(!is_mime("text/html", Some("image"), 40));
    }
}
