//! A provider or records that the application puts into the requests' extensions (#155): [`InRequest`].

use std::any::type_name;
use std::fmt;
use std::marker::PhantomData;

use super::{
    CrudProvider, DataProvider, FacetAsked, FacetCount, Faceted, GroupedProvider, Grouping, Groups, IdOf, Query, Saved,
    Versioned, Written,
};
use crate::{Error, ErrorKind, Keyed, PageContext, Result};

/// The [`DataProvider`], or the [`CrudProvider`], `P` that the request brings in its extensions: each method reads `P`
/// there, and asks it.
///
/// A page builds its components without a request, in [`DataPage::build`](crate::DataPage::build), while the records
/// of a database hold its pool, which the application puts into the requests' extensions: with
/// [`AppBuilder::extension`](crate::AppBuilder::extension), a `tower` layer, or the tester's `with_extension`.
/// `InRequest::<P>::new()` stands for them in the components, as the rows of a table or of a CRUD panel, and finds
/// them in each request; it holds nothing, so it is a `const`. A request that does not bring them is answered with an
/// internal error that names their type alone, and nothing of the request.
///
/// ```
/// use bails::Keyed;
/// use bails::data::{InRequest, MemoryCrud};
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
/// /// What the page's components hold: the records of the request.
/// const NOTES: InRequest<MemoryCrud<Note>> = InRequest::new();
///
/// // The records the application adds to every request, as it would records over a database's pool.
/// let notes: MemoryCrud<Note> = MemoryCrud::builder(|note: &mut Note, id| note.id = id).build();
/// let app = bails::App::builder().extension(notes).build();
/// # let _ = (app, NOTES);
/// ```
pub struct InRequest<P>(PhantomData<fn() -> P>);

impl<P> InRequest<P> {
    /// The `P` of each request.
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<P: Send + Sync + 'static> InRequest<P> {
    /// The `P` that the request of `cx` brings; an internal error, naming the type, when it brings none.
    fn of<'r>(cx: &PageContext<'r>) -> Result<&'r P> {
        cx.extension::<P>().ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                format!(
                    "the request brings no `{}` in its extensions: the application adds it to every request",
                    type_name::<P>()
                ),
            )
        })
    }
}

impl<P> Clone for InRequest<P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for InRequest<P> {}

impl<P> Default for InRequest<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P> fmt::Debug for InRequest<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "InRequest<{}>", type_name::<P>())
    }
}

impl<P: DataProvider + 'static> DataProvider for InRequest<P> {
    type Row = P::Row;
    type Filter = P::Filter;

    async fn count(&self, filter: &P::Filter, cx: &PageContext<'_>) -> Result<u64> {
        Self::of(cx)?.count(filter, cx).await
    }

    async fn rows(&self, query: &Query<'_, P::Filter>, cx: &PageContext<'_>) -> Result<Vec<P::Row>> {
        Self::of(cx)?.rows(query, cx).await
    }

    async fn row(&self, key: &<P::Row as Keyed>::Key, cx: &PageContext<'_>) -> Result<Option<P::Row>> {
        Self::of(cx)?.row(key, cx).await
    }
}

impl<P: Faceted + 'static> Faceted for InRequest<P> {
    async fn facet(
        &self,
        key: &str,
        filter: &P::Filter,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        Self::of(cx)?.facet(key, filter, max, rows, cx).await
    }

    async fn facet_matching(
        &self,
        key: &str,
        filter: &P::Filter,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> Result<Vec<FacetCount>> {
        Self::of(cx)?.facet_matching(key, filter, term, max, rows, cx).await
    }

    async fn facets_at_once(
        &self,
        asked: &[FacetAsked<'_>],
        filter: &P::Filter,
        cx: &PageContext<'_>,
    ) -> Result<Option<Vec<Vec<FacetCount>>>> {
        Self::of(cx)?.facets_at_once(asked, filter, cx).await
    }
}

impl<P: GroupedProvider + 'static> GroupedProvider for InRequest<P> {
    async fn groups(&self, filter: &P::Filter, grouping: &Grouping, cx: &PageContext<'_>) -> Result<Groups> {
        Self::of(cx)?.groups(filter, grouping, cx).await
    }
}

impl<P: CrudProvider + 'static> CrudProvider for InRequest<P> {
    async fn find(&self, id: &IdOf<P>, cx: &PageContext<'_>) -> Result<Option<Versioned<P::Row>>> {
        Self::of(cx)?.find(id, cx).await
    }

    async fn save(&self, record: &P::Row, version: Option<u64>, cx: &PageContext<'_>) -> Result<Saved<IdOf<P>>> {
        Self::of(cx)?.save(record, version, cx).await
    }

    async fn delete(&self, id: &IdOf<P>, version: u64, cx: &PageContext<'_>) -> Result<Written> {
        Self::of(cx)?.delete(id, version, cx).await
    }

    fn takes(&self, key: &str, criterion: &crate::data::Criterion, cx: &PageContext<'_>) -> bool {
        Self::of(cx).is_ok_and(|records| records.takes(key, criterion, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Identifiable, MemoryCrud, Sort};
    use crate::text::Language;

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Note {
        id: u64,
        text: String,
    }

    impl Identifiable for Note {
        type Id = u64;

        fn id(&self) -> Option<u64> {
            (self.id != 0).then_some(self.id)
        }
    }

    fn note(text: &str) -> Note {
        Note {
            id: 0,
            text: text.to_owned(),
        }
    }

    fn notes() -> MemoryCrud<Note> {
        MemoryCrud::builder(|note: &mut Note, id| note.id = id)
            .filter(|note: &Note, text: &String| note.text.contains(text.as_str()))
            .sort("text", |a: &Note, b: &Note| a.text.cmp(&b.text))
            .records([note("pear"), note("apple"), note("plum")])
            .build()
    }

    /// What the requests bring that is not the application's to tell.
    const PRIVATE: &str = "s3cret";

    /// Runs `test` with the context of a request that brings `notes` in its extensions, or nothing, and something
    /// private in its address and its headers.
    async fn with<T>(notes: Option<&MemoryCrud<Note>>, test: impl AsyncFnOnce(&PageContext<'_>) -> T) -> T {
        let request = http::Request::builder()
            .uri(format!("/notes?token={PRIVATE}"))
            .header("cookie", format!("session={PRIVATE}"))
            .body(())
            .expect("a request");
        let (mut parts, ()) = request.into_parts();
        if let Some(notes) = notes {
            parts.extensions.insert(notes.clone());
        }
        let session = crate::session::for_tests::<()>();
        let language = Language::default();
        test(&PageContext::of(&parts, &session, (&language, &language))).await
    }

    const RECORDS: InRequest<MemoryCrud<Note>> = InRequest::new();

    #[tokio::test]
    async fn the_records_of_the_request_are_read_and_written() {
        let notes = notes();
        with(Some(&notes), async |cx| {
            let filter = String::from("pl");
            assert_eq!(RECORDS.count(&filter, cx).await.unwrap(), 2);
            let sort = Sort::ascending("text");
            let rows = RECORDS
                .rows(&Query::new(0, 10, Some(&sort), &filter), cx)
                .await
                .unwrap();
            assert_eq!(
                rows.iter().map(|note| note.id).collect::<Vec<_>>(),
                [2, 3],
                "apple, plum"
            );
            assert_eq!(
                RECORDS.row(&2, cx).await.unwrap(),
                Some(Note {
                    id: 2,
                    text: "apple".into()
                })
            );

            assert_eq!(RECORDS.save(&note("fig"), None, cx).await.unwrap(), Saved::Inserted(4));
            let read = RECORDS.find(&4, cx).await.unwrap().unwrap();
            assert_eq!((read.record.text.as_str(), read.version), ("fig", 1));
            let figs = Note { id: 4, ..note("figs") };
            assert_eq!(RECORDS.save(&figs, Some(1), cx).await.unwrap(), Saved::Updated);
            let old = Note { id: 4, ..note("old") };
            assert_eq!(RECORDS.save(&old, Some(1), cx).await.unwrap(), Saved::Stale);
            assert_eq!(RECORDS.delete(&4, 2, cx).await.unwrap(), Written::Done);
            assert_eq!(RECORDS.delete(&4, 3, cx).await.unwrap(), Written::Gone);
        })
        .await;
        assert_eq!(notes.all().len(), 3, "the same records, which the request shares");
    }

    #[tokio::test]
    async fn a_request_without_them_is_an_internal_error_that_names_their_type_alone() {
        with(None, async |cx| {
            let errors = [
                RECORDS.count(&String::new(), cx).await.unwrap_err(),
                RECORDS.find(&1, cx).await.unwrap_err(),
                RECORDS.save(&note("fig"), None, cx).await.unwrap_err(),
                RECORDS.delete(&1, 1, cx).await.unwrap_err(),
            ];
            for error in errors {
                assert_eq!(error.kind(), ErrorKind::Internal);
                assert!(error.to_string().contains("MemoryCrud<"), "{error}");
                assert!(error.to_string().contains("Note>"), "{error}");
                assert!(!format!("{error} {error:?}").contains(PRIVATE), "{error:?}");
            }
        })
        .await;
    }

    #[test]
    fn it_is_shown_as_the_type_it_stands_for() {
        let shown = format!("{RECORDS:?}");
        assert!(
            shown.starts_with("InRequest<bails::data::memory::MemoryCrud<"),
            "{shown}"
        );
    }
}
