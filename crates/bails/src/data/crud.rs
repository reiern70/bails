//! Records that are written as well as read (#155, #456): [`Identifiable`] records and the [`CrudProvider`] that finds,
//! saves and deletes them, refusing to overwrite a record written since its version was read.

use std::fmt::Display;
use std::future::Future;
use std::hash::Hash;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::DataProvider;
use crate::{Error, ErrorKind, Keyed, PageContext, Result, Text};

/// A record with an id of its own, such as a database's key: `None` until it is saved for the first time.
///
/// Its id is its [`Keyed`] key, so the records a [`CrudProvider`] lists are the rows of a table: a record listed has
/// its id. The id is written into the page as its `Display` and read back from the browser with `FromStr`.
pub trait Identifiable {
    /// The type of the id.
    type Id: Clone + Eq + Hash + Display + FromStr + Send + Sync + 'static;

    /// The record's id; `None` when it was never saved.
    fn id(&self) -> Option<Self::Id>;
}

impl<R: Identifiable> Keyed for R {
    type Key = R::Id;

    /// The record's id.
    ///
    /// # Panics
    ///
    /// When the record has no id: one never saved is not a row.
    fn key(&self) -> R::Id {
        self.id().expect("a record listed has its id")
    }
}

/// The id of the records of `P`.
pub type IdOf<P> = <<P as DataProvider>::Row as Identifiable>::Id;

/// A record another one points at, as a foreign key does: its id, and the label it showed when it was chosen, such
/// as a customer's name. A record keeps the label with the id, so a form shows its choice without reading the record
/// it points at again; a lookup of an auto-complete chooses one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Reference<K> {
    /// The id of the record pointed at.
    pub id: K,
    /// Its label.
    pub label: String,
}

impl<K> Reference<K> {
    /// The reference to the record whose id is `id`, labelled `label`.
    pub fn new(id: K, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
        }
    }
}

impl<K> Display for Reference<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A record as its [`CrudProvider`] holds it, with the version it has there: what a save or a delete of it gives back,
/// so that it is refused when the record was written since.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Versioned<R> {
    /// The record.
    pub record: R,
    /// Its version, which each write of the record changes.
    pub version: u64,
}

/// The kinds of constraint a storage refuses a record for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Constraint {
    /// Another record has the same values, which are unique, as a `UNIQUE` constraint or index of a database keeps them.
    Unique,
    /// No record is there that the values refer to, as a `FOREIGN KEY` asks for.
    Reference,
    /// The values break a rule of the storage, as a `CHECK` states.
    Check,
    /// A value is missing, as `NOT NULL` asks for.
    Required,
}

/// Why the storage refused to save a record ([`Saved::Refused`]) or to delete it ([`Written::Refused`]), as far as the
/// provider knows: nothing by default. It holds no text of the storage, which may tell the values of records the user
/// may not see.
///
/// A rule of the application's own says why with a text of its bundles, which the CRUD panel shows in place of its own:
/// `Written::Refused(Refusal::because(Text::new("user-is-yourself")))`. A hook of `bails-sqlx`'s `SqlCrud` refuses
/// what it runs for with the same as its error, `Err(Refusal::because(…).into())`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refusal {
    /// The kind of constraint the record breaks, or `None` for another reason or one not known.
    pub constraint: Option<Constraint>,
    /// The fields of the record it is about, named as in the form that edits it; empty when they are not known.
    pub fields: Vec<String>,
    /// What the user is told, a text of the application's.
    pub reason: Option<Text>,
}

impl Refusal {
    /// A refusal the user is told `reason` of.
    pub fn because(reason: Text) -> Self {
        Self {
            reason: Some(reason),
            ..Self::default()
        }
    }
}

impl Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the application refused what was asked of a record")
    }
}

impl std::error::Error for Refusal {}

/// A [`BadRequest`](ErrorKind::BadRequest) error whose cause is the refusal.
impl From<Refusal> for Error {
    fn from(refusal: Refusal) -> Self {
        Self::new(ErrorKind::BadRequest, refusal.to_string()).with_source(refusal)
    }
}

/// What came of a [`CrudProvider::save`].
#[derive(Clone, Debug, PartialEq)]
#[must_use = "a save that was refused wrote nothing, and the user is told"]
pub enum Saved<I> {
    /// The record was new and is inserted, with this id, which the provider chose.
    Inserted(I),
    /// The record was written over the stored one, and its version changed.
    Updated,
    /// Nothing was written: the record was written or deleted since the version given, or the user may not see it.
    /// The three are one answer, so that it tells nothing of the records the user may not see.
    Stale,
    /// Nothing was written: the record is new, its key written by the user, and another record has that key.
    Taken,
    /// Nothing was written: the storage refused the record for its values, as a database whose constraint they break.
    Refused(Refusal),
}

/// What came of a [`CrudProvider::delete`].
#[derive(Clone, Debug, PartialEq)]
#[must_use = "a delete that was refused deleted nothing, and the user is told"]
pub enum Written {
    /// The record was deleted.
    Done,
    /// Nothing was deleted: the record was written since the version given, by someone else, say.
    Changed,
    /// Nothing was deleted: there is no record with the id, as one deleted since, or the user may not see it. The
    /// two are one answer, so that it tells nothing of the records the user may not see.
    Gone,
    /// Nothing was deleted: the storage refused it, as a database where another record still refers to this one, or a
    /// rule of the application's, whose [reason](Refusal::because) the user is told.
    Refused(Refusal),
}

/// The storage of one kind of [`Identifiable`] records that a screen lists, searches, creates, edits and deletes, such
/// as the CRUD panel of a widgets crate: a [`DataProvider`], which counts them and lists a page of them, sorted and
/// filtered, that also finds one with its version, saves one and deletes one at the version it was read at.
///
/// # Versions
///
/// Each record has a version, a number the provider changes with each write of it, such as a column `version` that an
/// update increments (the `@Version` of JPA). [`find`](Self::find) gives it with the record, and a
/// [`save`](Self::save) or a [`delete`](Self::delete) gives it back: when the record was written since, it is refused
/// and writes nothing. So a user never overwrites what another wrote after the record was opened (optimistic locking).
///
/// # Scope
///
/// Every method keeps to the records the user may see, whatever their id: the same scope for
/// [`count`](DataProvider::count), [`rows`](DataProvider::rows), [`row`](DataProvider::row) and
/// [`find`](Self::find), and for [`save`](Self::save) and [`delete`](Self::delete), which never trust an id because
/// `find` gave it once. A record out of the scope is not there: `find` gives `None`, a save is [`Saved::Stale`] and a
/// delete [`Written::Gone`], as for an id no record has. A new record out of the scope is refused with an error, or
/// is put into it, as a column that tells the record's owner set from the request.
///
/// The scope comes from the request's [`PageContext`]: the user in its session, or a tenant the application put into
/// its extensions.
///
/// ```
/// use bails::data::{CrudProvider, DataProvider, Identifiable, Query, Saved, Versioned, Written};
/// use bails::{PageContext, Result};
///
/// #[derive(Clone)]
/// struct Note {
///     id: Option<u64>,
///     text: String,
/// }
///
/// impl Identifiable for Note {
///     type Id = u64;
///
///     fn id(&self) -> Option<u64> {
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
/// impl CrudProvider for Notes {
///     # async fn find(&self, _: &u64, _: &PageContext<'_>) -> Result<Option<Versioned<Note>>> { Ok(None) }
///     # async fn save(&self, _: &Note, _: Option<u64>, _: &PageContext<'_>) -> Result<Saved<u64>> { Ok(Saved::Updated) }
///     # async fn delete(&self, _: &u64, _: u64, _: &PageContext<'_>) -> Result<Written> { Ok(Written::Done) }
///     // find, save and delete write the database, keeping to the user's notes:
///     // UPDATE note SET text = $1, version = version + 1 WHERE id = $2 AND version = $3 AND owner = $4
/// }
/// ```
///
/// [`MemoryCrud`](super::MemoryCrud) holds records in memory, for tests and examples, and `bails-sqlx` has records in
/// one table of a SQL database.
pub trait CrudProvider: DataProvider<Row: Identifiable> {
    /// The record whose id is `id`, with its version; `None` when there is none, or the user may not see it.
    fn find(
        &self,
        id: &IdOf<Self>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Versioned<Self::Row>>>> + Send;

    /// The stored form of `of`, by its id; `None` when it has none, as one never saved.
    fn find_of(
        &self,
        of: &impl Identifiable<Id = IdOf<Self>>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Versioned<Self::Row>>>> + Send {
        let id = of.id();
        async move {
            match id {
                Some(id) => self.find(&id, cx).await,
                None => Ok(None),
            }
        }
    }

    /// Saves `record`. One without an id is inserted, with an id the provider chooses, as a database's sequence does:
    /// [`Saved::Inserted`]; `version` is not read. One with an id is written over the stored record with that id, when
    /// it still has `version`, and its version changes: [`Saved::Updated`]; [`Saved::Stale`] when it has another, when
    /// `version` is `None`, or when there is no such record the user may see. A new record whose key the user writes,
    /// when another record has that key: [`Saved::Taken`]. One whose values the storage
    /// refuses: [`Saved::Refused`]. An error when the record cannot be written, as a new one out of the user's scope.
    fn save(
        &self,
        record: &Self::Row,
        version: Option<u64>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Saved<IdOf<Self>>>> + Send;

    /// Deletes the record whose id is `id`, when it still has `version`: [`Written::Done`]. [`Written::Changed`]
    /// when it has another version, and [`Written::Gone`] when there is none, or the user may not see it;
    /// [`Written::Refused`] when the storage refuses to delete it. The three delete nothing.
    fn delete(
        &self,
        id: &IdOf<Self>,
        version: u64,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Written>> + Send;

    /// Whether the records filter by `criterion` under the column `key` (#882): a saved view leaves out a criterion
    /// they no longer take. Every one by default.
    fn takes(&self, key: &str, criterion: &super::Criterion, cx: &PageContext<'_>) -> bool {
        let _ = (key, criterion, cx);
        true
    }
}
