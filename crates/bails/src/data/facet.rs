//! Facets (#875): the values of a column among the records a filter keeps, each with how many records hold it. On a
//! large table a facet counts the first records only, and its counts are then at least what they say (#900).

use std::future::Future;

use super::DataProvider;
use crate::{PageContext, Result};

/// The most values a facet counts.
pub const MAX_FACET_VALUES: usize = 200;

/// How many records a facet counts unless told otherwise: on a larger table its counts are at least what they say.
pub const FACET_ROWS: usize = 10_000;

/// The value of a yes-or-no facet for yes.
pub const YES: &str = "yes";
/// The value of a yes-or-no facet for no.
pub const NO: &str = "no";

/// A value of a facet: the value as text, its label, if the provider reads one (the name of a referenced row), and how
/// many records hold it, at least, when the provider counted only some of the records the filter keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FacetCount {
    /// The value, as a [`Criterion::AnyOf`](super::Criterion::AnyOf) of its column names it; [`YES`] or [`NO`] for a
    /// column of yes or no.
    pub value: String,
    /// What describes it, as a referenced row's name; `None` to show the value.
    pub label: Option<String>,
    /// How many records hold it.
    pub count: u64,
    /// Whether more records may hold it: the filter keeps more records than the provider counted (#900).
    pub more: bool,
}

impl FacetCount {
    /// `count` records hold `value`, without a label.
    pub fn new(value: impl Into<String>, count: u64) -> Self {
        Self {
            value: value.into(),
            label: None,
            count,
            more: false,
        }
    }

    /// The same value, described by `label`.
    #[must_use]
    pub fn labelled(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The same count, of the first records only: more may hold the value.
    #[must_use]
    pub fn at_least(mut self) -> Self {
        self.more = true;
        self
    }
}

/// Records that count the values of their columns: a facets panel shows those counts beside its check boxes.
pub trait Faceted: DataProvider {
    /// The values of the column the criterion `key` filters, among the records `filter` keeps, each with how many
    /// hold it: those held most first, ties by value, or periods of dates newest first (#899), at most `max` of them
    /// (and at most [`MAX_FACET_VALUES`]). Records without a value are left out. Only the first `rows` records the
    /// filter keeps, and one more, are counted: when the filter keeps more, every count is
    /// [`more`](FacetCount::more) (#900). A key the provider does not facet is an error.
    fn facet(
        &self,
        key: &str,
        filter: &Self::Filter,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<FacetCount>>> + Send;

    /// The values of the column the criterion `key` filters whose text or label holds `term`, regardless of case,
    /// among the records `filter` keeps, each with how many hold it, ordered and capped as [`facet`](Self::facet)'s:
    /// what the search box of a facet with many values suggests (#898), among as many records. `term` is a bound
    /// value, never written into a query; an empty one matches every value.
    fn facet_matching(
        &self,
        key: &str,
        filter: &Self::Filter,
        term: &str,
        max: usize,
        rows: usize,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<FacetCount>>> + Send;
}
