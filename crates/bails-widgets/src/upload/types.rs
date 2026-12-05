//! The kinds of files an upload field takes, told by their content, not by their names: Bails' own
//! [`FileType`](bails::form::FileType), which its file fields take too (#177).

pub use bails::form::FileType;

/// How many of a file's first bytes the signatures are read from.
pub(crate) const SIGNATURE_LEN: u64 = FileType::SIGNATURE_LEN as u64;

/// The kind `head`, a file's first bytes, shows: see [`FileType::detect`].
pub(crate) fn detect(head: &[u8], whole: bool) -> Option<FileType> {
    FileType::detect(head, whole)
}

/// Whether `piece` goes on a text: see [`FileType::is_text_piece`].
pub(crate) fn is_text(before: &[u8], piece: &[u8], last: bool) -> bool {
    FileType::is_text_piece(before, piece, last)
}
