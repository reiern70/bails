//! The kinds of files an upload field takes, told by their content, not by their names.

use serde::{Deserialize, Serialize};

/// A kind of file, which an upload field may take ([`UploadField::types`](super::UploadField::types)): told by the
/// file's first bytes, its signature, or, for text, by all its bytes being UTF-8 without a NUL. Its name or the type
/// the browser says do not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileType {
    /// A PNG image: `\x89PNG\r\n\x1a\n`.
    Png,
    /// A JPEG image: `\xff\xd8\xff`.
    Jpeg,
    /// A GIF image: `GIF87a` or `GIF89a`.
    Gif,
    /// A WebP image: `RIFF`, four bytes, `WEBP`.
    Webp,
    /// A PDF document: `%PDF-`.
    Pdf,
    /// A ZIP archive, and the documents that are ZIP archives, as those of office suites: `PK\3\4`, or `PK\5\6` when
    /// it is empty.
    Zip,
    /// Text: UTF-8 without a NUL, as plain text, CSV, Markdown or JSON.
    Text,
}

/// How many of a file's first bytes the signatures are read from.
pub(crate) const SIGNATURE_LEN: u64 = 16;

impl FileType {
    /// All the kinds, signatures first, in the order they are told.
    pub const ALL: [FileType; 7] = [
        FileType::Png,
        FileType::Jpeg,
        FileType::Gif,
        FileType::Webp,
        FileType::Pdf,
        FileType::Zip,
        FileType::Text,
    ];

    /// Its content type: `image/png`.
    pub fn mime(self) -> &'static str {
        match self {
            FileType::Png => "image/png",
            FileType::Jpeg => "image/jpeg",
            FileType::Gif => "image/gif",
            FileType::Webp => "image/webp",
            FileType::Pdf => "application/pdf",
            FileType::Zip => "application/zip",
            FileType::Text => "text/plain",
        }
    }

    /// What the file dialog offers for it, as an input's `accept` says: its content type and its usual extensions.
    pub fn accept(self) -> &'static str {
        match self {
            FileType::Png => "image/png,.png",
            FileType::Jpeg => "image/jpeg,.jpg,.jpeg",
            FileType::Gif => "image/gif,.gif",
            FileType::Webp => "image/webp,.webp",
            FileType::Pdf => "application/pdf,.pdf",
            FileType::Zip => "application/zip,.zip",
            FileType::Text => "text/*,.txt,.csv,.md,.json",
        }
    }

    /// Whether `head`, a file's first bytes, starts with its signature; never for text, which has none.
    fn signed(self, head: &[u8]) -> bool {
        match self {
            FileType::Png => head.starts_with(b"\x89PNG\r\n\x1a\n"),
            FileType::Jpeg => head.starts_with(b"\xff\xd8\xff"),
            FileType::Gif => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
            FileType::Webp => head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP",
            FileType::Pdf => head.starts_with(b"%PDF-"),
            FileType::Zip => head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06"),
            FileType::Text => false,
        }
    }
}

/// The kind `head`, a file's first bytes, shows: the kind whose signature it starts with, else text when it is
/// text so far; `None` for neither. `whole` when `head` is the whole file, so a character it cuts is no text.
pub(crate) fn detect(head: &[u8], whole: bool) -> Option<FileType> {
    FileType::ALL
        .into_iter()
        .find(|kind| kind.signed(head))
        .or_else(|| is_text(&[], head, whole).then_some(FileType::Text))
}

/// Whether `piece` goes on a text: UTF-8 without a NUL. `before` holds the bytes just before it, up to 3, so a
/// character cut between two pieces is whole; `last` when nothing comes after it, so a character it cuts is no text.
pub(crate) fn is_text(before: &[u8], piece: &[u8], last: bool) -> bool {
    if piece.contains(&0) {
        return false;
    }
    // The continuation bytes that start `before` end a character that began earlier, and was checked then.
    let start = before
        .iter()
        .position(|byte| byte & 0xc0 != 0x80)
        .unwrap_or(before.len());
    let bytes = [&before[start..], piece].concat();
    match std::str::from_utf8(&bytes) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none() && !last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_told_by_its_first_bytes_not_its_name() {
        assert_eq!(detect(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", false), Some(FileType::Png));
        assert_eq!(detect(b"\xff\xd8\xff\xe0\0\x10JFIF", false), Some(FileType::Jpeg));
        assert_eq!(detect(b"GIF89a\x01\0\x01\0", false), Some(FileType::Gif));
        assert_eq!(detect(b"RIFF\x24\0\0\0WEBPVP8 ", false), Some(FileType::Webp));
        assert_eq!(detect(b"%PDF-1.7\n", false), Some(FileType::Pdf));
        assert_eq!(detect(b"PK\x03\x04\x14\0\x06\0", false), Some(FileType::Zip));
        assert_eq!(detect("name,total\nAna,3\n".as_bytes(), true), Some(FileType::Text));
        assert_eq!(detect(b"MZ\x90\0\x03\0\0\0", false), None, "a program");
        assert_eq!(detect(b"RIFF\x24\0\0\0WAVEfmt ", false), None, "a sound");
        assert_eq!(detect(b"", true), Some(FileType::Text), "an empty file");
    }

    #[test]
    fn text_is_utf_8_without_a_nul_whatever_cuts_it_into_pieces() {
        let text = "Año 2026: 💶 3".as_bytes();
        for cut in 0..=text.len() {
            let (first, second) = text.split_at(cut);
            let before = &first[first.len().saturating_sub(3)..];
            assert!(is_text(&[], first, false), "{cut}");
            assert!(is_text(before, second, true), "{cut}");
        }
        assert!(
            !is_text(&[], &text[..text.len() - 3], true),
            "a character cut at the end"
        );
        assert!(!is_text(&[], b"a\0b", false));
        assert!(!is_text(&[], b"\xff\xfe", false));
        assert!(!is_text(b"ab", b"\xa9", false), "a continuation byte without its start");
    }
}
