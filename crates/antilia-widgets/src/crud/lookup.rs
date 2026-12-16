//! A lookup over the records of another table (#868): the [`ChoiceProvider`] of an [`Autocomplete`](crate::Autocomplete)
//! that chooses the record a foreign key points at, as a [`Reference`] with its label.

use bails::data::{CrudProvider, IdOf, Identifiable, Query, Reference, Searched, Versioned};
use bails::{BoxFuture, PageContext, Result};

use crate::ChoiceProvider;

/// What labels a record of a lookup.
type LabelOf<R> = dyn Fn(&R) -> String + Send + Sync;

/// The choices of an auto-complete of the records of `P`, each a [`Reference`] labelled by the lookup's function: for
/// what the user typed, the record whose id it is, if any, then those the records' search finds for it, at most as
/// many as the auto-complete shows. A key the browser sends is a record's id; one of no record, or of a record out of
/// the provider's scope, is no choice.
///
/// ```
/// use antilia_widgets::Autocomplete;
/// use antilia_widgets::crud::Lookup;
/// use bails::data::{Identifiable, MemoryCrud, Reference};
/// use bails::lens;
///
/// #[derive(Clone, Default)]
/// struct Customer {
///     id: u64,
///     name: String,
/// }
///
/// impl Identifiable for Customer {
///     type Id = u64;
///
///     fn id(&self) -> Option<u64> {
///         (self.id != 0).then_some(self.id)
///     }
/// }
///
/// #[derive(Default)]
/// struct Order {
///     customer: Option<Reference<u64>>,
/// }
///
/// fn customer(customers: MemoryCrud<Customer>) -> impl bails::Component<Order> {
///     Autocomplete::new(lens!(Order => customer), Lookup::new(customers, |c: &Customer| c.name.clone())).required()
/// }
/// ```
pub struct Lookup<P: CrudProvider> {
    records: P,
    label: Box<LabelOf<P::Row>>,
}

impl<P: CrudProvider> Lookup<P> {
    /// The lookup over `records`, each labelled by `label`, such as its name.
    pub fn new(records: P, label: impl Fn(&P::Row) -> String + Send + Sync + 'static) -> Self {
        Self {
            records,
            label: Box::new(label),
        }
    }

    /// The records it looks over.
    pub fn records(&self) -> &P {
        &self.records
    }

    /// The reference to `record`, labelled; `None` when it was never saved.
    pub fn reference(&self, record: &P::Row) -> Option<Reference<IdOf<P>>> {
        Some(Reference::new(record.id()?, (self.label)(record)))
    }

    /// The reference to the record whose id is `id`, as the records hold it now; `None` when there is none.
    ///
    /// # Errors
    ///
    /// The records' own, when they cannot be read.
    pub async fn find(&self, id: &IdOf<P>, cx: &PageContext<'_>) -> Result<Option<Reference<IdOf<P>>>> {
        Ok(self
            .records
            .find(id, cx)
            .await?
            .and_then(|Versioned { record, .. }| self.reference(&record)))
    }
}

impl<S, P> ChoiceProvider<S> for Lookup<P>
where
    S: Sync,
    P: CrudProvider<Filter: Searched>,
{
    type Choice = Reference<IdOf<P>>;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Self::Choice>>> {
        Box::pin(async move {
            let mut found = Vec::new();
            let id = term.parse::<IdOf<P>>().ok();
            if let Some(id) = id {
                found.extend(self.find(&id, cx).await?);
            }
            let mut filter = P::Filter::default();
            filter.search(term);
            let most = u64::try_from(max).unwrap_or(u64::MAX);
            for record in self.records.rows(&Query::new(0, most, None, &filter), cx).await? {
                if let Some(reference) = self.reference(&record)
                    && !found.iter().any(|it: &Self::Choice| it.id == reference.id)
                {
                    found.push(reference);
                }
            }
            found.truncate(max);
            Ok(found)
        })
    }

    fn key(&self, choice: &Self::Choice) -> String {
        choice.id.to_string()
    }

    fn label(&self, choice: &Self::Choice) -> String {
        choice.label.clone()
    }

    fn choice<'a>(
        &'a self,
        key: &'a str,
        _state: &'a S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Option<Self::Choice>> {
        Box::pin(async move {
            let id = key.parse::<IdOf<P>>().ok()?;
            self.find(&id, cx).await.ok()?
        })
    }
}
