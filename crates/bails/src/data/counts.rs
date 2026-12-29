//! The counts a request keeps, so that an event which changes no rows has them counted once (#1822).

use std::any::Any;
use std::sync::{Mutex, PoisonError};

use crate::{PageContext, Result};

/// How many rows the providers of a request counted, each under what it counted, and whether that still holds.
#[derive(Default)]
pub(crate) struct Counts(Mutex<Kept>);

#[derive(Default)]
struct Kept {
    counts: Vec<(Box<dyn Any + Send + Sync>, u64)>,
    hold: bool,
}

impl PageContext<'_> {
    /// How many rows a [`DataProvider`](super::DataProvider) has of what `counted` says, as itself and its filter:
    /// what `count` gives, or, once a component said that the event [changes no rows](Self::rows_unchanged), the
    /// count read of the same before its handler (#1822). For the [`count`](super::DataProvider::count) of a provider
    /// that takes long to count. The rows of a detail are counted each time, as their master is not in `counted`.
    ///
    /// # Errors
    ///
    /// Those of `count`.
    pub async fn counted<K>(&self, counted: K, count: impl Future<Output = Result<u64>> + Send) -> Result<u64>
    where
        K: PartialEq + Send + Sync + 'static,
    {
        if self.master().is_some() {
            return count.await;
        }
        let kept = || self.counts().0.lock().unwrap_or_else(PoisonError::into_inner);
        let same = |(key, _): &(Box<dyn Any + Send + Sync>, u64)| key.downcast_ref::<K>() == Some(&counted);
        {
            let kept = kept();
            if kept.hold
                && let Some((_, count)) = kept.counts.iter().find(|count| same(count))
            {
                return Ok(*count);
            }
        }
        let count = count.await?;
        let mut kept = kept();
        kept.counts.retain(|count| !same(count));
        kept.counts.push((Box::new(counted), count));
        Ok(count)
    }

    /// Says that the event being handled changes no rows and none of what decides which a user sees, as a table's
    /// navigation: the answer shows the counts [`counted`](Self::counted) before its handler (#1822).
    pub fn rows_unchanged(&self) {
        let mut kept = self.counts().0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.hold = true;
    }
}
