//! A set of spent renders that several servers share (#198), for a store that keeps the states in the page.

use std::fmt;
use std::time::Duration;

use bytes::Bytes;

use crate::{BoxFuture, Error, ErrorKind, Result};

/// The largest note a [`SpentSet`] keeps whole, in bytes. The application's notes are at most 2 KiB and a few bytes.
pub const SPENT_NOTE_LIMIT: usize = 4096;

/// The newest format of the marks of a [`SpentSet`] (#398): the one Bails spends, unless the application pins the one
/// before with [`AppBuilder::spent_mark_format`](crate::AppBuilder::spent_mark_format). See
/// [rolling deploys](crate::session#rolling-deploys).
///
/// - 1: a render's mark is derived from its session, its page and its id, so two renders of different versions of a
///   page that share an id share it.
/// - 2: from the version it is of too.
pub const SPENT_MARK_FORMAT: u8 = 2;

/// A spent render's mark in a [`SpentSet`]: 32 lowercase hexadecimal digits, which the application derives from the
/// render, its version, its page instance and its session with its secret, so the set learns none of them.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SpentId(String);

impl SpentId {
    /// The mark of `hex`, 32 lowercase hexadecimal digits.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) for anything else, so a set may keep a mark in a column of
    /// exactly 32 characters.
    pub fn new(hex: impl Into<String>) -> Result<Self> {
        let hex = hex.into();
        if hex.len() != 32 || !hex.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(Error::new(
                ErrorKind::Internal,
                "a spent render's mark is 32 lowercase hexadecimal digits",
            ));
        }
        Ok(Self(hex))
    }

    pub(crate) fn from_bytes(bytes: &[u8; 16]) -> Self {
        Self(super::hex(bytes))
    }

    /// The mark, as a set keeps it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SpentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SpentId({})", self.0)
    }
}

impl fmt::Display for SpentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The renders spent (#176), kept where several servers find them (#198), for an application whose
/// [store](crate::StateStore) keeps the states in the page, as a [`SealedStore`](crate::SealedStore) does, and so does
/// not [spend renders](crate::StateStore::spends_renders) itself: [`AppBuilder::spent_set`](crate::AppBuilder::spent_set).
///
/// Without one, each server keeps the renders spent in its own memory, so a double submit whose two requests reach two
/// servers runs twice. With one, the first event of a render marks it in the set, in one step that every server sees,
/// and notes there what it made, so a later event of the render, on any server, runs no handler and goes there.
///
/// The set learns nothing of the pages: a mark is a [`SpentId`], derived with the application's secret, and a note is
/// sealed with it, so the set can neither read a note nor make one that the application takes. Bails' sets: in Redis
/// (`bails-redis`) and in a SQL database (`bails-sqlx`). Each passes the suite in `bails_test::stores`.
pub trait SpentSet: Send + Sync {
    /// Marks `id` spent, for at least `ttl`, in one atomic step that every server sharing the set sees: `true` when
    /// this call marked it, `false` when it was marked already, also by a call at the same time on another server.
    fn spend<'a>(&'a self, id: &'a SpentId, ttl: Duration) -> BoxFuture<'a, Result<bool>>;

    /// Notes `note` with the mark `id`, in place of the note before, for at least `ttl`: never empty, and at most
    /// [`SPENT_NOTE_LIMIT`] bytes. A mark that is gone stays gone.
    fn note<'a>(&'a self, id: &'a SpentId, note: Bytes, ttl: Duration) -> BoxFuture<'a, Result<()>>;

    /// The last note of the mark `id`; `None` while it has none, or when it is gone.
    fn noted<'a>(&'a self, id: &'a SpentId) -> BoxFuture<'a, Result<Option<Bytes>>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_32_lowercase_hexadecimal_digits() {
        let hex = "0123456789abcdef0123456789abcdef";
        assert_eq!(SpentId::new(hex).unwrap().as_str(), hex);
        for wrong in [
            "",
            "0123456789abcdef",
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef0123456789abcdeg",
            "0123456789abcdef0123456789abcdef0",
            "0123456789abcdef0123456789abcde'",
        ] {
            assert_eq!(SpentId::new(wrong).unwrap_err().kind(), ErrorKind::Internal, "{wrong}");
        }
        assert_eq!(SpentId::from_bytes(&[0xab; 16]).as_str(), "ab".repeat(16));
    }
}
