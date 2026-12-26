//! The records a [`Crud`](super::Crud) shows: a [`CrudProvider`]'s, which it lists, creates, edits and deletes, or a
//! [`ReadOnly`] provider's, which it only lists (#908).

use std::fmt::{self, Display};
use std::future::Future;
use std::hash::Hash;
use std::str::FromStr;

use bails::data::{
    Criterion, CrudProvider, DataProvider, FacetAsked, FacetCount, Faceted, GroupedProvider, Grouping, Groups, IdOf,
    Identifiable, Query, Saved, Versioned, Written,
};
use bails::{Error, ErrorKind, EventContext, Keyed, PageContext, Result};

use super::Changed;

mod sealed {
    pub trait Sealed {}
}

/// The records of a [`Crud`](super::Crud): those of every [`CrudProvider`], and those of a [`ReadOnly`] provider.
/// Not implemented outside this crate.
pub trait Records: DataProvider + sealed::Sealed {
    /// The id of a record, which the panel keeps in its state as its text.
    type Id: Clone + Eq + Hash + Display + FromStr + Send + Sync + 'static;

    /// Whether the panel creates, edits and deletes the records; a panel of records that do not only lists them.
    const WRITES: bool;

    /// The id of `record`; `None` when it was never saved.
    fn id_of(record: &Self::Row) -> Option<Self::Id>;

    /// As [`CrudProvider::find`].
    fn find_record(
        &self,
        id: &Self::Id,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Versioned<Self::Row>>>> + Send;

    /// As [`CrudProvider::find_of`].
    fn find_record_of(
        &self,
        record: &Self::Row,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Versioned<Self::Row>>>> + Send;

    /// As [`CrudProvider::save`].
    fn save_record(
        &self,
        record: &Self::Row,
        version: Option<u64>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Saved<Self::Id>>> + Send;

    /// As [`CrudProvider::delete`].
    fn delete_record(
        &self,
        id: &Self::Id,
        version: u64,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Written>> + Send;

    /// As [`CrudProvider::takes`]; every criterion for records that do not write.
    fn takes_criterion(&self, key: &str, criterion: &Criterion, cx: &PageContext<'_>) -> bool;

    /// Announces to the page that the record `key` was added, saved or, with no record, deleted: a [`Changed`].
    fn announce_change(cx: &mut EventContext<'_>, key: Self::Id, record: Option<(Self::Row, bool)>)
    where
        Self::Row: 'static;
}

impl<P: CrudProvider> sealed::Sealed for P {}

impl<P: CrudProvider> Records for P {
    type Id = IdOf<P>;

    const WRITES: bool = true;

    fn id_of(record: &P::Row) -> Option<IdOf<P>> {
        record.id()
    }

    fn find_record(
        &self,
        id: &IdOf<P>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Versioned<P::Row>>>> + Send {
        self.find(id, cx)
    }

    fn find_record_of(
        &self,
        record: &P::Row,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Versioned<P::Row>>>> + Send {
        self.find_of(record, cx)
    }

    fn save_record(
        &self,
        record: &P::Row,
        version: Option<u64>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Saved<IdOf<P>>>> + Send {
        self.save(record, version, cx)
    }

    fn delete_record(
        &self,
        id: &IdOf<P>,
        version: u64,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Written>> + Send {
        self.delete(id, version, cx)
    }

    fn takes_criterion(&self, key: &str, criterion: &Criterion, cx: &PageContext<'_>) -> bool {
        self.takes(key, criterion, cx)
    }

    fn announce_change(cx: &mut EventContext<'_>, key: IdOf<P>, record: Option<(P::Row, bool)>)
    where
        P::Row: 'static,
    {
        cx.announce(match record {
            Some((record, true)) => Changed::Added { key, record },
            Some((record, false)) => Changed::Saved { key, record },
            None => Changed::<P::Row>::Deleted { key },
        });
    }
}

/// The rows of `P`, which need no id, as records a [`Crud`](super::Crud) only lists, searches and filters: it shows
/// no «New», no actions of its own on the rows and no dialog, and refuses the events that would open one. For a
/// database's view, or a table without a primary key.
#[derive(Clone, Debug, Default)]
pub struct ReadOnly<P>(pub P);

/// The id of a [`ReadOnly`] provider's record, which has none: no text is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoId {}

impl Display for NoId {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

impl FromStr for NoId {
    type Err = Error;

    fn from_str(_: &str) -> Result<Self> {
        Err(read_only())
    }
}

/// The error of an event that would write a [`ReadOnly`] provider's records.
fn read_only() -> Error {
    Error::new(ErrorKind::BadRequest, "the CRUD panel only lists these records")
}

impl<P: DataProvider> DataProvider for ReadOnly<P> {
    type Row = P::Row;
    type Filter = P::Filter;

    fn count(&self, filter: &P::Filter, cx: &PageContext<'_>) -> impl Future<Output = Result<u64>> + Send {
        self.0.count(filter, cx)
    }

    fn rows(
        &self,
        query: &Query<'_, P::Filter>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<P::Row>>> + Send {
        self.0.rows(query, cx)
    }

    fn row(
        &self,
        key: &<P::Row as Keyed>::Key,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<P::Row>>> + Send {
        self.0.row(key, cx)
    }
}

impl<P: Faceted> Faceted for ReadOnly<P> {
    fn facet(
        &self,
        key: &str,
        filter: &P::Filter,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<FacetCount>>> + Send {
        self.0.facet(key, filter, max, rows, cx)
    }

    fn facet_matching(
        &self,
        key: &str,
        filter: &P::Filter,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<FacetCount>>> + Send {
        self.0.facet_matching(key, filter, term, max, rows, cx)
    }

    fn facets_at_once(
        &self,
        asked: &[FacetAsked<'_>],
        filter: &P::Filter,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Vec<Vec<FacetCount>>>>> + Send {
        self.0.facets_at_once(asked, filter, cx)
    }
}

impl<P: GroupedProvider> GroupedProvider for ReadOnly<P> {
    fn groups(
        &self,
        filter: &P::Filter,
        grouping: &Grouping,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Groups>> + Send {
        self.0.groups(filter, grouping, cx)
    }
}

impl<P> sealed::Sealed for ReadOnly<P> {}

impl<P: DataProvider> Records for ReadOnly<P> {
    type Id = NoId;

    const WRITES: bool = false;

    fn id_of(_: &P::Row) -> Option<NoId> {
        None
    }

    async fn find_record(&self, id: &NoId, _: &PageContext<'_>) -> Result<Option<Versioned<P::Row>>> {
        match *id {}
    }

    async fn find_record_of(&self, _: &P::Row, _: &PageContext<'_>) -> Result<Option<Versioned<P::Row>>> {
        Ok(None)
    }

    async fn save_record(&self, _: &P::Row, _: Option<u64>, _: &PageContext<'_>) -> Result<Saved<NoId>> {
        Err(read_only())
    }

    async fn delete_record(&self, id: &NoId, _: u64, _: &PageContext<'_>) -> Result<Written> {
        match *id {}
    }

    fn takes_criterion(&self, _: &str, _: &Criterion, _: &PageContext<'_>) -> bool {
        true
    }

    fn announce_change(_: &mut EventContext<'_>, key: NoId, _: Option<(P::Row, bool)>)
    where
        P::Row: 'static,
    {
        match key {}
    }
}
