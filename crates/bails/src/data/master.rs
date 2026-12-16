//! The row of a master whose details a page lists (#888): the records of one table that point at a row of another,
//! such as the rentals of a customer, read in a context that holds the customer's id once its records gave it.

use std::any::{Any, type_name};
use std::fmt;

use super::{DataProvider, Identifiable};
use crate::{Error, Keyed, PageContext, Result};

/// The id of a master's row, which its records gave the user: the scope of the records of its details.
///
/// The id comes from the page's state, as the row the user opened in the master's panel, so it is no more trusted
/// than what the browser sends: [`check`](Self::check) reads it from the master's records, in their scope, and only
/// a row they give makes a `Master`. The records of the details read it from the context [`context`](Self::context)
/// gives with [`key`](Self::key), as a column of their scope does, and so keep to the rows of a master the user may
/// see.
///
/// ```
/// use bails::data::{DataProvider, Identifiable, Master, MemoryCrud};
/// use bails::{PageContext, Result};
///
/// #[derive(Clone, Default)]
/// struct Customer {
///     id: u64,
/// }
///
/// impl Identifiable for Customer {
///     type Id = u64;
///
///     fn id(&self) -> Option<u64> {
///         Some(self.id)
///     }
/// }
///
/// async fn rentals_of(customers: &MemoryCrud<Customer>, chosen: u64, cx: &PageContext<'_>) -> Result<()> {
///     if let Some(master) = Master::check(customers, &chosen, cx).await? {
///         let cx = master.context(cx);
///         // The records of the rentals read `Master::key::<u64>(&cx)` for their column `customer_id`.
///         assert_eq!(Master::key::<u64>(&cx)?, chosen);
///     }
///     Ok(())
/// }
/// ```
pub struct Master {
    key: Box<dyn Any + Send + Sync>,
    type_name: &'static str,
}

impl Master {
    /// The master's row whose id is `key`, when `records` give the user that row; `None` when they give none, as for
    /// a row deleted since or out of their scope.
    pub async fn check<M>(records: &M, key: &<M::Row as Keyed>::Key, cx: &PageContext<'_>) -> Result<Option<Self>>
    where
        M: DataProvider<Row: Identifiable>,
    {
        Ok(records.row(key, cx).await?.and_then(|row| row.id()).map(|id| Self {
            key: Box::new(id),
            type_name: type_name::<<M::Row as Identifiable>::Id>(),
        }))
    }

    /// The context `cx`, in which [`key`](Self::key) gives this master's id.
    pub fn context<'p>(&'p self, cx: &PageContext<'p>) -> PageContext<'p> {
        (*cx).with_master(self)
    }

    /// The id of the master's row of `cx`, which [`check`](Self::check) read; an error of kind
    /// [`Forbidden`](crate::ErrorKind::Forbidden) when `cx` has none, or one of another type: the records of a detail
    /// read nothing without their master.
    pub fn key<K: Clone + 'static>(cx: &PageContext<'_>) -> Result<K> {
        cx.master()
            .and_then(|master| master.key.downcast_ref::<K>())
            .cloned()
            .ok_or_else(|| {
                Error::forbidden(format!(
                    "the records of a detail are read without the row of their master, a `{}`",
                    type_name::<K>()
                ))
            })
    }
}

impl fmt::Debug for Master {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Master")
            .field("key", &self.type_name)
            .finish_non_exhaustive()
    }
}
