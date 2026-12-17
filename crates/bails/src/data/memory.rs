//! Records held in memory (#155, #456), for tests and examples: [`MemoryCrud`].

use std::cmp::Ordering;
use std::fmt;
use std::future::{Future, ready};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::facet::MAX_FACET_VALUES;
use super::{
    Criterion, CrudProvider, DataProvider, FacetCount, Faceted, GroupedProvider, Grouping, Groups, IdOf, Identifiable,
    Query, Saved, SortOrder, Versioned, Written,
};
use crate::{Error, ErrorKind, Keyed, PageContext, Result};

/// Gives a new record its key, from the number of the insert.
type Assign<R> = dyn Fn(&mut R, u64) + Send + Sync;

/// Whether a filter keeps a record.
type Keeps<R, F> = dyn Fn(&R, &F) -> bool + Send + Sync;

/// The order of two records, for a sort's key.
type Compare<R> = dyn Fn(&R, &R) -> Ordering + Send + Sync;

/// Whether the user of a request may see a record.
type Sees<R> = dyn Fn(&R, &PageContext<'_>) -> bool + Send + Sync;

/// The value of a facet a record holds, and its label, if it has one.
type FacetOf<R> = dyn Fn(&R) -> Option<(String, Option<String>)> + Send + Sync;

/// The value of a record that groups it, as text.
type GroupValue<R> = dyn Fn(&R) -> Option<String> + Send + Sync;

/// The number of a record that measures its group.
type MeasureValue<R> = dyn Fn(&R) -> Option<f64> + Send + Sync;

/// Rows held in memory, in the order they were inserted, for tests and examples: a clone shares them.
///
/// Built with [`MemoryCrud::builder`], which takes how a new record gets its key from the number of its insert,
/// 1, 2, 3 and on; then what a filter keeps, if it keeps any out, and the keys the records are sorted by, each with
/// its order. A sort by another key leaves the records in the order they were inserted, as do the ties of a sort. A
/// record's version is 1 when it is inserted, and grows by one with each update.
///
/// Of [`Identifiable`] records, it is a [`CrudProvider`]; of other [`Keyed`](crate::Keyed) rows, a [`DataProvider`].
///
/// A scope ([`MemoryCrudBuilder::scope`]) keeps every method to the records the user of the request may see, as a
/// [`CrudProvider`] does: the others are not there, and a save that would put a record out of it is refused with an
/// error. Without one, every user sees every record.
///
/// ```
/// use std::cmp::Ordering;
///
/// use bails::Keyed;
/// use bails::data::MemoryCrud;
///
/// #[derive(Clone, Default)]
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
/// let notes: MemoryCrud<Note> = MemoryCrud::builder(|note: &mut Note, id| note.id = id)
///     .filter(|note: &Note, text: &String| note.text.contains(text.as_str()))
///     .sort("text", |a: &Note, b: &Note| a.text.cmp(&b.text))
///     .record(Note { text: "Buy bread".into(), ..Note::default() })
///     .record(Note { text: "Call Ana".into(), ..Note::default() })
///     .build();
///
/// assert_eq!(notes.all().iter().map(|note| note.record.id).collect::<Vec<_>>(), [1, 2]);
/// ```
pub struct MemoryCrud<R, F = String> {
    inner: Arc<Inner<R, F>>,
}

struct Inner<R, F> {
    store: Mutex<Store<R>>,
    assign: Box<Assign<R>>,
    filter: Option<Box<Keeps<R, F>>>,
    sorts: Vec<(String, Box<Compare<R>>)>,
    facets: Vec<(String, Box<FacetOf<R>>)>,
    scope: Option<Box<Sees<R>>>,
    groups: Vec<(String, Box<GroupValue<R>>)>,
    measures: Vec<(String, Box<MeasureValue<R>>)>,
}

/// The records, in the order they were inserted.
struct Store<R> {
    /// The number of the last insert.
    last: u64,
    held: Vec<Held<R>>,
}

/// A record, with the number of its insert, which its key was made from.
struct Held<R> {
    number: u64,
    versioned: Versioned<R>,
}

/// Builds [`MemoryCrud`]: see [`MemoryCrud::builder`].
pub struct MemoryCrudBuilder<R, F = String> {
    assign: Box<Assign<R>>,
    filter: Option<Box<Keeps<R, F>>>,
    sorts: Vec<(String, Box<Compare<R>>)>,
    facets: Vec<(String, Box<FacetOf<R>>)>,
    scope: Option<Box<Sees<R>>>,
    groups: Vec<(String, Box<GroupValue<R>>)>,
    measures: Vec<(String, Box<MeasureValue<R>>)>,
    records: Vec<R>,
}

impl<R, F> MemoryCrud<R, F> {
    /// A builder of records whose new ones get their key from `assign`, with the number of their insert, 1, 2, 3 and
    /// on: `|note: &mut Note, id| note.id = id`.
    pub fn builder(assign: impl Fn(&mut R, u64) + Send + Sync + 'static) -> MemoryCrudBuilder<R, F> {
        MemoryCrudBuilder {
            assign: Box::new(assign),
            filter: None,
            sorts: Vec::new(),
            facets: Vec::new(),
            scope: None,
            groups: Vec::new(),
            measures: Vec::new(),
            records: Vec::new(),
        }
    }

    fn store(&self) -> MutexGuard<'_, Store<R>> {
        self.inner.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the user of `cx` may see `record`.
    fn sees(&self, record: &R, cx: &PageContext<'_>) -> bool {
        self.inner.scope.as_ref().is_none_or(|sees| sees(record, cx))
    }

    /// Whether `filter` keeps `record`.
    fn keeps(&self, record: &R, filter: &F) -> bool {
        self.inner.filter.as_ref().is_none_or(|keeps| keeps(record, filter))
    }
}

impl<R: Clone, F> MemoryCrud<R, F> {
    /// Every record, with its version, in the order they were inserted, whoever may see them: for a test's checks.
    pub fn all(&self) -> Vec<Versioned<R>> {
        self.store().held.iter().map(|held| held.versioned.clone()).collect()
    }
}

impl<R, F> MemoryCrudBuilder<R, F> {
    /// Keeps the records for which `keeps` is `true` with the filter of a query or a count; without it, a filter keeps
    /// every record.
    pub fn filter(mut self, keeps: impl Fn(&R, &F) -> bool + Send + Sync + 'static) -> Self {
        self.filter = Some(Box::new(keeps));
        self
    }

    /// Sorts the records by `key` in the order of `compare`, up, and the other way down. In place of an order the key
    /// had.
    pub fn sort(
        mut self,
        key: impl Into<String>,
        compare: impl Fn(&R, &R) -> Ordering + Send + Sync + 'static,
    ) -> Self {
        let key = key.into();
        self.sorts.retain(|(other, _)| *other != key);
        self.sorts.push((key, Box::new(compare)));
        self
    }

    /// Counts the values `value` gives of the records, for the facet `key` (#875); a record it gives `None` holds no
    /// value. In place of a facet the key had.
    pub fn facet(self, key: impl Into<String>, value: impl Fn(&R) -> Option<String> + Send + Sync + 'static) -> Self {
        self.facet_of(
            key.into(),
            Box::new(move |record| value(record).map(|value| (value, None))),
        )
    }

    /// Counts the values `value` gives of the records, each with its label, for the facet `key`, as a reference's key
    /// and the name of the row it refers to. In place of a facet the key had.
    pub fn labelled_facet(
        self,
        key: impl Into<String>,
        value: impl Fn(&R) -> Option<(String, String)> + Send + Sync + 'static,
    ) -> Self {
        self.facet_of(
            key.into(),
            Box::new(move |record| value(record).map(|(value, label)| (value, Some(label)))),
        )
    }

    fn facet_of(mut self, key: String, value: Box<FacetOf<R>>) -> Self {
        self.facets.retain(|(other, _)| *other != key);
        self.facets.push((key, value));
        self
    }

    /// Keeps every method to the records for which `sees` is `true` with the request's context: those of the user in
    /// its session, or of a tenant in its extensions.
    pub fn scope(mut self, sees: impl Fn(&R, &PageContext<'_>) -> bool + Send + Sync + 'static) -> Self {
        self.scope = Some(Box::new(sees));
        self
    }

    /// Groups the records by the value `value` gives each, as text, for the grouping keyed `key` of a
    /// [`Grouping`](super::Grouping), whose groups each keep their records with [`Criterion::AnyOf`] of their value,
    /// or with [`Criterion::Dates`] of their period, under `key`. In place of a value the key had.
    ///
    /// [`Criterion::AnyOf`]: super::Criterion::AnyOf
    /// [`Criterion::Dates`]: super::Criterion::Dates
    pub fn group(
        mut self,
        key: impl Into<String>,
        value: impl Fn(&R) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        let key = key.into();
        self.groups.retain(|(other, _)| *other != key);
        self.groups.push((key, Box::new(value)));
        self
    }

    /// Measures the groups by the number `number` gives each record, for the sum or the average keyed `key` of a
    /// [`Measure`](super::Measure). In place of a number the key had.
    pub fn measure(
        mut self,
        key: impl Into<String>,
        number: impl Fn(&R) -> Option<f64> + Send + Sync + 'static,
    ) -> Self {
        let key = key.into();
        self.measures.retain(|(other, _)| *other != key);
        self.measures.push((key, Box::new(number)));
        self
    }

    /// Inserts `record` when the records are built, after those before it, whoever may see it.
    pub fn record(mut self, record: R) -> Self {
        self.records.push(record);
        self
    }

    /// Inserts `records` when the records are built, in their order, after those before them, whoever may see them.
    pub fn records(mut self, records: impl IntoIterator<Item = R>) -> Self {
        self.records.extend(records);
        self
    }

    /// The records.
    pub fn build(self) -> MemoryCrud<R, F> {
        let mut store = Store {
            last: 0,
            held: Vec::with_capacity(self.records.len()),
        };
        for record in self.records {
            store.insert(record, &*self.assign);
        }
        MemoryCrud {
            inner: Arc::new(Inner {
                store: Mutex::new(store),
                assign: self.assign,
                filter: self.filter,
                sorts: self.sorts,
                facets: self.facets,
                scope: self.scope,
                groups: self.groups,
                measures: self.measures,
            }),
        }
    }
}

impl<R> Store<R> {
    /// Inserts `record` with the key `assign` gives it, at version 1.
    fn insert(&mut self, mut record: R, assign: &Assign<R>) -> &R {
        self.last += 1;
        assign(&mut record, self.last);
        self.held.push(Held {
            number: self.last,
            versioned: Versioned { record, version: 1 },
        });
        &self.held.last().expect("just pushed").versioned.record
    }
}

impl<R, F> Clone for MemoryCrud<R, F> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<R, F> fmt::Debug for MemoryCrud<R, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sorts: Vec<&str> = self.inner.sorts.iter().map(|(key, _)| key.as_str()).collect();
        f.debug_struct("MemoryCrud")
            .field("records", &self.store().held.len())
            .field("sorts", &sorts)
            .field("scoped", &self.inner.scope.is_some())
            .finish_non_exhaustive()
    }
}

impl<R, F> fmt::Debug for MemoryCrudBuilder<R, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryCrudBuilder")
            .field("records", &self.records.len())
            .finish_non_exhaustive()
    }
}

fn out_of_scope() -> Error {
    Error::new(ErrorKind::Forbidden, "the record would be out of what the user may see")
}

impl<R, F> DataProvider for MemoryCrud<R, F>
where
    R: Keyed + Clone + Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    type Row = R;
    type Filter = F;

    fn count(&self, filter: &F, cx: &PageContext<'_>) -> impl Future<Output = Result<u64>> + Send {
        let store = self.store();
        let count = store
            .held
            .iter()
            .filter(|held| self.sees(&held.versioned.record, cx) && self.keeps(&held.versioned.record, filter))
            .count();
        ready(Ok(u64::try_from(count).unwrap_or(u64::MAX)))
    }

    fn rows(&self, query: &Query<'_, F>, cx: &PageContext<'_>) -> impl Future<Output = Result<Vec<R>>> + Send {
        let store = self.store();
        let mut kept: Vec<&R> = store
            .held
            .iter()
            .map(|held| &held.versioned.record)
            .filter(|record| self.sees(record, cx) && self.keeps(record, query.filter))
            .collect();
        let compare = query.sort.and_then(|sort| {
            self.inner
                .sorts
                .iter()
                .find(|(key, _)| *key == sort.key)
                .map(|(_, compare)| (compare, sort.order))
        });
        // A stable sort, so ties stay in the order of their inserts, whichever way.
        match compare {
            Some((compare, SortOrder::Ascending)) => kept.sort_by(|a, b| compare(a, b)),
            Some((compare, SortOrder::Descending)) => kept.sort_by(|a, b| compare(b, a)),
            None => {}
        }
        let rows = query.slice(&kept).iter().map(|record| (*record).clone()).collect();
        ready(Ok(rows))
    }

    fn row(&self, key: &<R as Keyed>::Key, cx: &PageContext<'_>) -> impl Future<Output = Result<Option<R>>> + Send {
        let store = self.store();
        let row = store
            .held
            .iter()
            .map(|held| &held.versioned.record)
            .find(|record| record.key() == *key && self.sees(record, cx))
            .cloned();
        ready(Ok(row))
    }
}

impl<R, F> Faceted for MemoryCrud<R, F>
where
    R: Keyed + Clone + Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    fn facet(
        &self,
        key: &str,
        filter: &F,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<FacetCount>>> + Send {
        ready(self.counted(key, filter, "", max, rows, cx))
    }

    /// The text or label of a value holds `term` when they do once both are lower case.
    fn facet_matching(
        &self,
        key: &str,
        filter: &F,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<FacetCount>>> + Send {
        ready(self.counted(key, filter, term, max, rows, cx))
    }
}

impl<R, F> MemoryCrud<R, F>
where
    R: Keyed + Clone + Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    /// The counts of the values of the facet `key` whose text or label holds `term`, regardless of case: at most `max`
    /// of them, among the first `rows` records, and one more, that the filter keeps and whose value holds the term.
    fn counted(
        &self,
        key: &str,
        filter: &F,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        let Some((_, value)) = self.inner.facets.iter().find(|(other, _)| other == key) else {
            return Err(Error::new(
                ErrorKind::BadRequest,
                format!("the records have no facet {key:?}"),
            ));
        };
        let term = term.to_lowercase();
        let store = self.store();
        let mut counts: Vec<FacetCount> = Vec::new();
        let mut counted = 0;
        for held in &store.held {
            let record = &held.versioned.record;
            if !(self.sees(record, cx) && self.keeps(record, filter)) {
                continue;
            }
            let Some((value, label)) = value(record) else {
                continue;
            };
            let holds = |text: &str| text.to_lowercase().contains(&term);
            if !(holds(&value) || label.as_deref().is_some_and(holds)) {
                continue;
            }
            if counted > rows {
                break;
            }
            counted += 1;
            match counts.iter_mut().find(|count| count.value == value) {
                Some(count) => count.count += 1,
                None => counts.push(FacetCount {
                    value,
                    label,
                    count: 1,
                    more: false,
                }),
            }
        }
        if counted > rows {
            counts.iter_mut().for_each(|count| count.more = true);
        }
        counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.value.cmp(&b.value)));
        counts.truncate(max.min(MAX_FACET_VALUES));
        Ok(counts)
    }
}

impl<R, F> GroupedProvider for MemoryCrud<R, F>
where
    R: Keyed + Clone + Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    /// A key of the grouping, its measure's or one it sums, that the builder did not
    /// [`group`](MemoryCrudBuilder::group) or [`measure`](MemoryCrudBuilder::measure) by is an error of kind [`BadRequest`](ErrorKind::BadRequest).
    fn groups(
        &self,
        filter: &F,
        grouping: &Grouping,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Groups>> + Send {
        let unknown =
            |what: &str, key: &str| Error::new(ErrorKind::BadRequest, format!("the records are not {what} by {key:?}"));
        let Some((_, value)) = self.inner.groups.iter().find(|(key, _)| key == grouping.by()) else {
            return ready(Err(unknown("grouped", grouping.by())));
        };
        if let Some(key) = grouping
            .numbers()
            .find(|key| !self.inner.measures.iter().any(|(other, _)| other == key))
        {
            return ready(Err(unknown("measured", key)));
        }
        let number = |record: &R, key: &str| {
            let (_, number) = self.inner.measures.iter().find(|(other, _)| other == key)?;
            number(record)
        };
        let store = self.store();
        let kept = store
            .held
            .iter()
            .map(|held| &held.versioned.record)
            .filter(|record| self.sees(record, cx) && self.keeps(record, filter));
        let period = grouping.by_period();
        let groups = Groups::of(
            kept,
            grouping,
            |record| value(record),
            |record, key| number(record, key),
            |value| match period {
                Some(period) => period.criterion(value),
                None => Some(Criterion::any_of([value])),
            },
        );
        ready(Ok(groups))
    }
}

impl<R, F> MemoryCrud<R, F>
where
    R: Identifiable + Clone + Send + Sync + 'static,
{
    /// Inserts `record`, with the key the builder's `assign` gives it.
    fn insert(&self, record: &R, cx: &PageContext<'_>) -> Result<Saved<R::Id>> {
        if !self.sees(record, cx) {
            return Err(out_of_scope());
        }
        let mut store = self.store();
        Ok(Saved::Inserted(store.insert(record.clone(), &*self.inner.assign).key()))
    }

    /// Writes `record` over the stored one with its `id`, when that is at `version`.
    fn update(&self, id: &R::Id, version: Option<u64>, record: &R, cx: &PageContext<'_>) -> Result<Saved<R::Id>> {
        let mut store = self.store();
        let Some(held) = store
            .held
            .iter_mut()
            .find(|held| held.versioned.record.id().as_ref() == Some(id) && self.sees(&held.versioned.record, cx))
        else {
            return Ok(Saved::Stale);
        };
        if Some(held.versioned.version) != version {
            return Ok(Saved::Stale);
        }
        let mut record = record.clone();
        // The record keeps its id.
        (self.inner.assign)(&mut record, held.number);
        if !self.sees(&record, cx) {
            return Err(out_of_scope());
        }
        held.versioned = Versioned {
            record,
            version: held.versioned.version.wrapping_add(1),
        };
        Ok(Saved::Updated)
    }
}

impl<R, F> CrudProvider for MemoryCrud<R, F>
where
    R: Identifiable + Clone + Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    fn find(&self, id: &IdOf<Self>, cx: &PageContext<'_>) -> impl Future<Output = Result<Option<Versioned<R>>>> + Send {
        let store = self.store();
        let versioned = store
            .held
            .iter()
            .map(|held| &held.versioned)
            .find(|versioned| versioned.record.id().as_ref() == Some(id) && self.sees(&versioned.record, cx))
            .cloned();
        ready(Ok(versioned))
    }

    fn save(
        &self,
        record: &R,
        version: Option<u64>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Saved<IdOf<Self>>>> + Send {
        ready(match record.id() {
            None => self.insert(record, cx),
            Some(id) => self.update(&id, version, record, cx),
        })
    }

    fn delete(
        &self,
        id: &IdOf<Self>,
        version: u64,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Written>> + Send {
        let mut store = self.store();
        let found = store
            .held
            .iter()
            .position(|held| held.versioned.record.id().as_ref() == Some(id) && self.sees(&held.versioned.record, cx));
        let written = match found {
            None => Written::Gone,
            Some(at) if store.held[at].versioned.version != version => Written::Changed,
            Some(at) => {
                store.held.remove(at);
                Written::Done
            }
        };
        ready(Ok(written))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Sort;
    use crate::text::Language;

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Note {
        id: u64,
        owner: u32,
        text: String,
    }

    impl Identifiable for Note {
        type Id = u64;

        fn id(&self) -> Option<u64> {
            (self.id != 0).then_some(self.id)
        }
    }

    /// The user of a request, in its extensions.
    #[derive(Clone, Copy)]
    struct Owner(u32);

    fn note(owner: u32, text: &str) -> Note {
        Note {
            id: 0,
            owner,
            text: text.to_owned(),
        }
    }

    /// Notes of two owners, those of the request's owner seen alone, searched by their text and sorted by it.
    fn notes() -> MemoryCrud<Note> {
        MemoryCrud::builder(|note: &mut Note, id| note.id = id)
            .filter(|note: &Note, text: &String| note.text.contains(text.as_str()))
            .sort("text", |a: &Note, b: &Note| a.text.cmp(&b.text))
            .scope(|note: &Note, cx: &PageContext<'_>| {
                cx.extension::<Owner>().is_some_and(|owner| owner.0 == note.owner)
            })
            .records([
                note(1, "pear"),
                note(1, "apple"),
                note(2, "fig"),
                note(1, "plum"),
                note(1, "apple"),
            ])
            .build()
    }

    /// Runs `test` with the context of a request of `owner`.
    async fn as_owner<T>(owner: u32, test: impl AsyncFnOnce(&PageContext<'_>) -> T) -> T {
        let (mut parts, ()) = http::Request::new(()).into_parts();
        parts.extensions.insert(Owner(owner));
        let session = crate::session::for_tests::<()>();
        let language = Language::default();
        test(&PageContext::of(&parts, &session, (&language, &language))).await
    }

    fn ids(notes: &[Note]) -> Vec<u64> {
        notes.iter().map(|note| note.id).collect()
    }

    #[tokio::test]
    async fn the_records_are_listed_filtered_sorted_and_paged() {
        let notes = notes();
        as_owner(1, async |cx| {
            let all = String::new();
            assert_eq!(notes.count(&all, cx).await.unwrap(), 4, "the owner's four");
            let rows = notes.rows(&Query::new(0, 10, None, &all), cx).await.unwrap();
            assert_eq!(ids(&rows), [1, 2, 4, 5], "in the order of their inserts");

            let up = Sort::ascending("text");
            let rows = notes.rows(&Query::new(0, 10, Some(&up), &all), cx).await.unwrap();
            assert_eq!(ids(&rows), [2, 5, 1, 4], "ties in the order of their inserts");
            let down = Sort::descending("text");
            let rows = notes.rows(&Query::new(0, 10, Some(&down), &all), cx).await.unwrap();
            assert_eq!(ids(&rows), [4, 1, 2, 5], "ties in the order of their inserts, down too");
            let rows = notes.rows(&Query::new(1, 2, Some(&up), &all), cx).await.unwrap();
            assert_eq!(ids(&rows), [5, 1], "a page");

            let unknown = Sort::descending("owner");
            let rows = notes.rows(&Query::new(0, 10, Some(&unknown), &all), cx).await.unwrap();
            assert_eq!(ids(&rows), [1, 2, 4, 5], "a key it does not know keeps its own order");

            let p = "p".to_owned();
            assert_eq!(notes.count(&p, cx).await.unwrap(), 4);
            let pl = "pl".to_owned();
            assert_eq!(notes.count(&pl, cx).await.unwrap(), 3, "plum and the two apples");
            let rows = notes.rows(&Query::new(0, 10, Some(&down), &pl), cx).await.unwrap();
            assert_eq!(ids(&rows), [4, 2, 5]);
        })
        .await;
    }

    #[tokio::test]
    async fn a_record_is_inserted_with_a_key_of_its_own_at_version_1() {
        let notes = notes();
        as_owner(2, async |cx| {
            let saved = notes.save(&note(2, "kiwi"), Some(7), cx).await.unwrap();
            assert_eq!(
                saved,
                Saved::Inserted(6),
                "the id the records give it, whatever the version"
            );
            let versioned = notes.find(&6, cx).await.unwrap().unwrap();
            assert_eq!(versioned.version, 1);
            assert_eq!(
                versioned.record,
                Note {
                    id: 6,
                    ..note(2, "kiwi")
                }
            );
            assert_eq!(notes.row(&6, cx).await.unwrap(), Some(versioned.record));
            assert_eq!(notes.count(&String::new(), cx).await.unwrap(), 2);
        })
        .await;
    }

    #[tokio::test]
    async fn an_update_at_the_version_read_writes_and_changes_the_version() {
        let notes = notes();
        as_owner(1, async |cx| {
            let read = notes.find(&2, cx).await.unwrap().unwrap();
            assert_eq!(read.version, 1);
            let changed = Note {
                text: "apricot".into(),
                ..read.record.clone()
            };
            assert_eq!(
                notes.save(&changed, Some(read.version), cx).await.unwrap(),
                Saved::Updated
            );
            let now = notes.find(&2, cx).await.unwrap().unwrap();
            assert_eq!(now.version, 2);
            assert_eq!(now.record, changed.clone());

            assert_eq!(
                notes.save(&read.record, Some(read.version), cx).await.unwrap(),
                Saved::Stale,
                "a write at the version read before is refused"
            );
            assert_eq!(notes.find(&2, cx).await.unwrap().unwrap(), now, "and writes nothing");
            assert_eq!(notes.delete(&2, read.version, cx).await.unwrap(), Written::Changed);
            assert_eq!(notes.find(&2, cx).await.unwrap().unwrap(), now, "nor deletes");

            assert_eq!(notes.delete(&2, now.version, cx).await.unwrap(), Written::Done);
            assert_eq!(notes.find(&2, cx).await.unwrap(), None);
            assert_eq!(
                notes.save(&now.record, Some(now.version), cx).await.unwrap(),
                Saved::Stale
            );
            assert_eq!(notes.delete(&2, now.version, cx).await.unwrap(), Written::Gone);
            let other = Note {
                id: 77,
                ..now.record.clone()
            };
            assert_eq!(notes.save(&other, Some(1), cx).await.unwrap(), Saved::Stale);
            assert_eq!(
                notes.save(&other, None, cx).await.unwrap(),
                Saved::Stale,
                "an id without a version"
            );
            assert_eq!(notes.count(&String::new(), cx).await.unwrap(), 3);
        })
        .await;
    }

    #[tokio::test]
    async fn a_record_out_of_the_scope_is_not_there() {
        let notes = notes();
        let before = notes.all();
        as_owner(1, async |cx| {
            // Record 3 is owner 2's.
            assert_eq!(notes.find(&3, cx).await.unwrap(), None);
            assert_eq!(notes.row(&3, cx).await.unwrap(), None);
            assert_eq!(
                notes
                    .save(
                        &Note {
                            id: 3,
                            ..note(1, "mine now")
                        },
                        Some(1),
                        cx
                    )
                    .await
                    .unwrap(),
                Saved::Stale,
                "the same answer as for a key no record has"
            );
            assert_eq!(notes.delete(&3, 1, cx).await.unwrap(), Written::Gone);
            let rows = notes
                .rows(&Query::new(0, 10, None, &"fig".to_owned()), cx)
                .await
                .unwrap();
            assert!(rows.is_empty());

            let error = notes.save(&note(2, "not mine"), None, cx).await.unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Forbidden);
            let error = notes
                .save(
                    &Note {
                        id: 1,
                        ..note(2, "given away")
                    },
                    Some(1),
                    cx,
                )
                .await
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Forbidden, "nor moved out of it");
        })
        .await;
        assert_eq!(notes.all(), before, "nothing was written");
    }

    #[tokio::test]
    async fn without_a_scope_every_user_sees_every_record() {
        let notes: MemoryCrud<Note> = MemoryCrud::builder(|note: &mut Note, id| note.id = id)
            .records([note(1, "pear"), note(2, "fig")])
            .build();
        let shared = notes.clone();
        as_owner(3, async |cx| {
            assert_eq!(
                notes.count(&"anything".to_owned(), cx).await.unwrap(),
                2,
                "no filter keeps any out"
            );
            assert_eq!(notes.delete(&2, 1, cx).await.unwrap(), Written::Done);
        })
        .await;
        assert_eq!(shared.all().len(), 1, "a clone shares the records");
    }
}
