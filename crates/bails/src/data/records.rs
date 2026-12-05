//! Records that are written as well as read (#155): a [`DataProvider`] that also gives one record with its version,
//! and inserts, updates and deletes records, refusing to overwrite a record written since its version was read.

use std::future::Future;

use serde::{Deserialize, Serialize};

use super::DataProvider;
use crate::{Keyed, PageContext, Result};

/// The key of the rows of `P`.
pub type KeyOf<P> = <<P as DataProvider>::Row as Keyed>::Key;

/// A record as its [`Records`] hold it, with the version it has there: what an update or a delete of it gives back,
/// so that it is refused when the record was written since.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Versioned<R> {
    /// The record.
    pub record: R,
    /// Its version, which each write of the record changes.
    pub version: u64,
}

/// What came of an update or a delete of [`Records`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[must_use = "a write that was refused wrote nothing, and the user is told"]
pub enum Written {
    /// The record was written: updated, or deleted.
    Done,
    /// Nothing was written: the record was written since the version given, by someone else, say.
    Changed,
    /// Nothing was written: there is no record with the key, as one deleted since, or the user may not see it. The
    /// two are one answer, so that it tells nothing of the records the user may not see.
    Gone,
}

/// Records of one type that a screen lists, searches, creates, edits and deletes, such as the CRUD panel of
/// `bails-widgets` (#155): a [`DataProvider`], which lists and counts them a page at a time, sorted and filtered, and
/// finds one by its key, and which also gives one with its version, inserts one, and updates and deletes one at the
/// version it was read at.
///
/// # Versions
///
/// Each record has a version, a number the records change with each write of it, such as a column `version` that an
/// update increments (the `@Version` of JPA). [`get`](Self::get) gives it with the record, and an
/// [`update`](Self::update) or a [`delete`](Self::delete) gives it back: when the record was written since, it is
/// refused with [`Written::Changed`] and writes nothing. So a user never overwrites what another wrote after the record
/// was opened (optimistic locking).
///
/// # Scope
///
/// Every method keeps to the records the user may see, whatever its key: the same scope for
/// [`count`](DataProvider::count), [`rows`](DataProvider::rows), [`row`](DataProvider::row) and [`get`](Self::get),
/// and for [`update`](Self::update) and [`delete`](Self::delete), which never trust a key because `get` gave it once.
/// A record out of the scope is not there: `get` gives `None`, and an update or a delete is [`Written::Gone`], as for
/// a key no record has. An insert of a record out of the scope is refused with an error, or puts the record into it,
/// as a column that tells the record's owner set from the request.
///
/// The scope comes from the request's [`PageContext`]: the user in its session, or a tenant the application put into
/// its extensions.
///
/// ```
/// use bails::data::{DataProvider, Query, Records, Versioned, Written};
/// use bails::{Keyed, PageContext, Result};
///
/// #[derive(Clone)]
/// struct Note {
///     id: u64,
///     text: String,
/// }
///
/// impl Keyed for Note {
///     type Key = u64;
///
///     fn key(&self) -> u64 {
///         self.id
///     }
/// }
///
/// struct Notes;
///
/// impl DataProvider for Notes {
///     type Row = Note;
///     type Filter = String;
///     # async fn count(&self, _: &String, _: &PageContext<'_>) -> Result<u64> { Ok(0) }
///     # async fn rows(&self, _: &Query<'_, String>, _: &PageContext<'_>) -> Result<Vec<Note>> { Ok(vec![]) }
///     # async fn row(&self, _: &u64, _: &PageContext<'_>) -> Result<Option<Note>> { Ok(None) }
///     // count, rows and row read the database, keeping to the user's notes.
/// }
///
/// impl Records for Notes {
///     # async fn get(&self, _: &u64, _: &PageContext<'_>) -> Result<Option<Versioned<Note>>> { Ok(None) }
///     # async fn insert(&self, _: &Note, _: &PageContext<'_>) -> Result<u64> { Ok(1) }
///     # async fn update(&self, _: &u64, _: u64, _: &Note, _: &PageContext<'_>) -> Result<Written> { Ok(Written::Done) }
///     # async fn delete(&self, _: &u64, _: u64, _: &PageContext<'_>) -> Result<Written> { Ok(Written::Done) }
///     // get, insert, update and delete write the database, keeping to the user's notes:
///     // UPDATE note SET text = $1, version = version + 1 WHERE id = $2 AND version = $3 AND owner = $4
/// }
/// ```
///
/// [`MemoryRecords`](super::MemoryRecords) holds records in memory, for tests and examples, and `bails-sqlx` has
/// records in one table of a SQL database.
pub trait Records: DataProvider {
    /// The record whose key is `key`, with its version; `None` when there is none, or the user may not see it.
    fn get(
        &self,
        key: &KeyOf<Self>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Versioned<Self::Row>>>> + Send;

    /// Inserts `record`, as a new one, and gives its key, which the records choose, as a database's sequence does:
    /// the key `record` has is not read. An error when the record cannot be inserted, as one out of the user's scope.
    fn insert(&self, record: &Self::Row, cx: &PageContext<'_>) -> impl Future<Output = Result<KeyOf<Self>>> + Send;

    /// Writes `record` over the record whose key is `key`, when it still has `version`, and changes its version:
    /// [`Written::Done`]. [`Written::Changed`] when the record has another version, and [`Written::Gone`] when there
    /// is none, or the user may not see it; both write nothing. The record keeps its key, whatever key `record` has.
    fn update(
        &self,
        key: &KeyOf<Self>,
        version: u64,
        record: &Self::Row,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Written>> + Send;

    /// Deletes the record whose key is `key`, when it still has `version`: [`Written::Done`]. [`Written::Changed`]
    /// when it has another version, and [`Written::Gone`] when there is none, or the user may not see it; both
    /// delete nothing.
    fn delete(
        &self,
        key: &KeyOf<Self>,
        version: u64,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Written>> + Send;
}
