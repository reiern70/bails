//! Data providers: rows of data read a page at a time, sorted and filtered (#62, #32), after Wicket's
//! `IDataProvider`.
//!
//! A table of thousands of rows shows them a page at a time, and reads only that page: a [`DataProvider`] counts the
//! rows a filter keeps, and gives those a [`Query`] asks for: from the first one, so many of them, in the [`Sort`]
//! asked for. It reads them for each request, from the database whose pool the application put into the requests'
//! extensions, say, and they are never stored: the page's state keeps only the page shown, the sort and the filter,
//! as a [`DataPage`](crate::DataPage) keeps only ids (#29).
//!
//! Each row has a key of its own ([`Keyed`]), such as its id in the database, which tells it across pages and sorts.
//! A row that an event of the browser names by its key is found again with [`DataProvider::row`], which gives it only
//! when the user may see it: the key comes from the browser, and could be any.
//!
//! The same provider feeds a table rendered on the server (#32), reading in its page's
//! [`load`](crate::DataPage::load), and a table drawn in the browser from rows as JSON (#62), reading in the table's
//! resource and its event handlers. It gets a [`PageContext`] in each of them: a page's `load` has it, and
//! [`ResourceContext::page_context`](crate::ResourceContext::page_context) and
//! [`EventContext::page_context`](crate::EventContext::page_context) give it.
//!
//! ```
//! use bails::data::{DataProvider, Query, Sort, SortOrder};
//! use bails::{Keyed, PageContext, Result};
//!
//! #[derive(Clone)]
//! struct Customer {
//!     id: u32,
//!     name: String,
//! }
//!
//! impl Keyed for Customer {
//!     type Key = u32;
//!
//!     fn key(&self) -> u32 {
//!         self.id
//!     }
//! }
//!
//! /// All the customers, which the application puts into the requests' extensions, as it would a database pool.
//! #[derive(Clone)]
//! struct Db(Vec<Customer>);
//!
//! impl Db {
//!     /// The customers whose name holds `text`.
//!     fn named(&self, text: &str) -> Vec<Customer> {
//!         self.0.iter().filter(|customer| customer.name.contains(text)).cloned().collect()
//!     }
//! }
//!
//! fn db<'r>(cx: &PageContext<'r>) -> &'r Db {
//!     cx.extension::<Db>().expect("the application adds the database")
//! }
//!
//! /// The customers, filtered by a text in their names and sorted by name.
//! struct Customers;
//!
//! impl DataProvider for Customers {
//!     type Row = Customer;
//!     type Filter = String;
//!
//!     async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
//!         Ok(db(cx).named(filter).len() as u64)
//!     }
//!
//!     async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Customer>> {
//!         let mut rows = db(cx).named(query.filter);
//!         if let Some(Sort { key, order }) = query.sort
//!             && key == "name"
//!         {
//!             rows.sort_by(|a, b| a.name.cmp(&b.name));
//!             if *order == SortOrder::Descending {
//!                 rows.reverse();
//!             }
//!         }
//!         Ok(query.slice(&rows).to_vec())
//!     }
//!
//!     async fn row(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<Customer>> {
//!         Ok(db(cx).0.iter().find(|customer| customer.id == *id).cloned())
//!     }
//! }
//! ```
//!
//! # Records
//!
//! A screen that creates, edits and deletes the rows it lists, as the CRUD panel of a widgets crate (#155), reads and
//! writes [`Identifiable`] records through a [`CrudProvider`]: a provider that also finds one record with its version,
//! saves one, and deletes one at the version it was read at, refusing to overwrite what was written since. Every one of
//! its methods keeps to the records the user may see. [`MemoryCrud`] holds them in memory, for tests and examples;
//! `bails-sqlx` has records in a table of a SQL database.
//!
//! A page builds its components without a request, and records over a database hold its pool, which the application
//! puts into the requests' extensions: [`InRequest`] stands for the provider or the records of each request.

mod counts;
mod crud;
pub mod facet;
pub mod filter;
pub mod group;
mod in_request;
mod master;
mod memory;

use std::fmt;
use std::future::Future;

use serde::{Deserialize, Serialize};

use crate::{Keyed, PageContext, Result};

pub(crate) use counts::Counts;
pub use crud::{Constraint, CrudProvider, IdOf, Identifiable, Reference, Refusal, Saved, Versioned, Written};
pub use facet::{FacetAsked, FacetCount, Faceted};
pub use filter::{Criterion, Filters, Searched};
pub use group::{GroupedProvider, Grouping, Groups, Measure, Period};
pub use in_request::InRequest;
pub use master::Master;
pub use memory::{MemoryCrud, MemoryCrudBuilder};

/// The rows of a table, read a page at a time, sorted and filtered: see the [module](self).
///
/// Each method reads for one request, with what the request brings in its [`PageContext`]: the database pool the
/// application put into its extensions, the user in its session, its language. An error is answered as the
/// request's: a page's, a resource's or an event's.
///
/// An event reads the rows before its handler and again after it. A provider that takes long to count them counts
/// through [`PageContext::counted`], so an event that changes none, as a page turned, has them counted once.
///
/// # Sort keys in an enum of the application's
///
/// A sort key is text, but an application can keep its own in an enum. With a `From` into `Cow<'static, str>` a
/// column takes a variant, `.sortable(Col::Name)`, and with a `parse` the other way [`rows`](Self::rows) matches the
/// enum, so a key added to it and not sorted by does not compile:
///
/// ```
/// use std::borrow::Cow;
///
/// use bails::data::{DataProvider, Query, SortOrder};
/// use bails::table::PropertyColumn;
/// use bails::{Keyed, PageContext, Result};
///
/// #[derive(Clone, Copy)]
/// enum Col {
///     Name,
///     City,
/// }
///
/// impl Col {
///     const ALL: [Self; 2] = [Self::Name, Self::City];
///
///     const fn key(self) -> &'static str {
///         match self {
///             Self::Name => "name",
///             Self::City => "city",
///         }
///     }
///
///     /// The column whose key is `key`, if any.
///     fn parse(key: &str) -> Option<Self> {
///         Self::ALL.into_iter().find(|col| col.key() == key)
///     }
/// }
///
/// impl From<Col> for Cow<'static, str> {
///     fn from(col: Col) -> Self {
///         Cow::Borrowed(col.key())
///     }
/// }
///
/// #[derive(Clone)]
/// struct Person {
///     id: u32,
///     name: String,
///     city: String,
/// }
///
/// impl Keyed for Person {
///     type Key = u32;
///
///     fn key(&self) -> u32 {
///         self.id
///     }
/// }
///
/// struct People(Vec<Person>);
///
/// impl DataProvider for People {
///     type Row = Person;
///     type Filter = ();
///
///     async fn count(&self, _: &(), _: &PageContext<'_>) -> Result<u64> {
///         Ok(self.0.len() as u64)
///     }
///
///     async fn rows(&self, query: &Query<'_, ()>, _: &PageContext<'_>) -> Result<Vec<Person>> {
///         let mut rows = self.0.clone();
///         // A key that is none of the enum's leaves the rows in their own order.
///         if let Some(sort) = query.sort
///             && let Some(col) = Col::parse(&sort.key)
///         {
///             match col {
///                 Col::Name => rows.sort_by(|a, b| a.name.cmp(&b.name)),
///                 Col::City => rows.sort_by(|a, b| a.city.cmp(&b.city)),
///             }
///             if sort.order == SortOrder::Descending {
///                 rows.reverse();
///             }
///         }
///         Ok(query.slice(&rows).to_vec())
///     }
///
///     async fn row(&self, key: &u32, _: &PageContext<'_>) -> Result<Option<Person>> {
///         Ok(self.0.iter().find(|person| person.id == *key).cloned())
///     }
/// }
///
/// // The columns of a table of the page's, whose state is `()` here.
/// let name = PropertyColumn::<(), _, _>::new("name", |person: &Person| person.name.clone()).sortable(Col::Name);
/// let city = PropertyColumn::<(), _, _>::new("city", |person: &Person| person.city.clone()).sortable(Col::City);
/// # assert!(Col::parse("city").is_some() && Col::parse("id").is_none());
/// ```
pub trait DataProvider: Send + Sync {
    /// A row, with its own key.
    type Row: Keyed + Send + Sync;

    /// What keeps rows out, which the page's state keeps: a text to search for, a status to show, a struct of
    /// several; `()` for no filter.
    type Filter: Send + Sync;

    /// How many rows `filter` keeps.
    fn count(&self, filter: &Self::Filter, cx: &PageContext<'_>) -> impl Future<Output = Result<u64>> + Send;

    /// The rows `query` asks for: those its filter keeps, in its sort, from its first one, at most its count of them;
    /// fewer, or none, past the end. A sort by a key the provider does not know leaves the rows in its own order.
    ///
    /// The sort is the one the table's [`TableState`](crate::table::TableState) keeps, where a key comes only from
    /// code: a table's header sorts by its column's key, and neither table takes another from the browser (#151). So
    /// it is a key of a sortable column of a table that keeps its state in the same `TableState`, or one the
    /// application's code set. That table may be another than the one whose rows are read: Bails' own
    /// [`DataTable`](crate::table::DataTable) and the data table of a widgets crate share one state
    /// (#135), and [`TableRows::load`](crate::table::TableRows::load) reads the rows in its sort as it is, where the
    /// widgets' table reads them in it only when one of its own columns sorts by its key. A state can also outlive the
    /// code that wrote it, whose column is gone since. So a provider checks the key against those it knows before it
    /// builds a query with it, and never writes it into SQL as it is.
    fn rows(
        &self,
        query: &Query<'_, Self::Filter>,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Vec<Self::Row>>> + Send;

    /// The row whose key is `key`, whatever the filter; `None` when there is none, or the user may not see it. An
    /// event about a row that the browser names by its key finds the row with it, as a widgets
    /// crate's data table does, so the key the browser sends is checked here.
    fn row(
        &self,
        key: &<Self::Row as Keyed>::Key,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Self::Row>>> + Send;
}

/// What a [`DataProvider`] is asked for: the rows its filter keeps, in its sort, from its first one, so many of them.
pub struct Query<'q, F> {
    /// The place of the first row asked for among all those the filter keeps, counting from 0.
    pub first: u64,
    /// How many rows are asked for, at most.
    pub count: u64,
    /// The order of the rows; `None` for the provider's own.
    pub sort: Option<&'q Sort>,
    /// What keeps rows out.
    pub filter: &'q F,
}

impl<'q, F> Query<'q, F> {
    /// The rows from `first`, `count` of them at most, in `sort`, that `filter` keeps.
    pub fn new(first: u64, count: u64, sort: Option<&'q Sort>, filter: &'q F) -> Self {
        Self {
            first,
            count,
            sort,
            filter,
        }
    }

    /// The rows the query asks for out of `rows`, all those the filter keeps, in the order of the sort: for a
    /// provider that holds its rows in memory. Empty past the end.
    pub fn slice<'a, T>(&self, rows: &'a [T]) -> &'a [T] {
        let len = rows.len();
        let start = usize::try_from(self.first).map_or(len, |first| first.min(len));
        let end = usize::try_from(self.count).map_or(len, |count| start.saturating_add(count).min(len));
        &rows[start..end]
    }
}

impl<F> Clone for Query<'_, F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<F> Copy for Query<'_, F> {}

impl<F: fmt::Debug> fmt::Debug for Query<'_, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Query")
            .field("first", &self.first)
            .field("count", &self.count)
            .field("sort", &self.sort)
            .field("filter", &self.filter)
            .finish()
    }
}

/// The order of a table's rows: by the value its key names, such as `name` or `total`, up or down. The keys are the
/// provider's own; the table's sortable columns name them, and a table takes from the browser no key that none of
/// them names ([`DataProvider::rows`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Sort {
    /// What the rows are sorted by.
    pub key: String,
    /// Up or down.
    pub order: SortOrder,
}

impl Sort {
    /// By `key`, from the smallest up.
    pub fn ascending(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            order: SortOrder::Ascending,
        }
    }

    /// By `key`, from the largest down.
    pub fn descending(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            order: SortOrder::Descending,
        }
    }

    /// The sort a click on the header of the column sorted by `key` asks for, after `sort`: by `key` from the smallest
    /// up, and the other way when the rows were sorted by `key` already.
    pub fn toggled(sort: Option<&Sort>, key: &str) -> Self {
        match sort {
            Some(sort) if sort.key == key => Self {
                key: sort.key.clone(),
                order: sort.order.reversed(),
            },
            _ => Self::ascending(key),
        }
    }
}

/// Up or down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortOrder {
    /// From the smallest up.
    #[default]
    Ascending,
    /// From the largest down.
    Descending,
}

impl SortOrder {
    /// The other way.
    pub fn reversed(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_slices_the_rows_it_asks_for() {
        let rows: Vec<u32> = (0..10).collect();
        let slice = |first, count| Query::new(first, count, None, &()).slice(&rows).to_vec();

        assert_eq!(slice(0, 3), [0, 1, 2]);
        assert_eq!(slice(8, 3), [8, 9], "fewer at the end");
        assert_eq!(slice(10, 3), [] as [u32; 0], "none past the end");
        assert_eq!(slice(42, 3), [] as [u32; 0]);
        assert_eq!(slice(4, u64::MAX), [4, 5, 6, 7, 8, 9]);
        assert_eq!(slice(u64::MAX, 1), [] as [u32; 0]);
    }

    #[test]
    fn a_click_on_a_header_sorts_up_then_down() {
        let up = Sort::toggled(None, "name");
        assert_eq!(up, Sort::ascending("name"));

        let down = Sort::toggled(Some(&up), "name");
        assert_eq!(down, Sort::descending("name"));
        assert_eq!(Sort::toggled(Some(&down), "name"), up);

        assert_eq!(
            Sort::toggled(Some(&down), "total"),
            Sort::ascending("total"),
            "another column starts up"
        );
    }

    #[test]
    fn a_sort_is_kept_in_the_state_as_json() {
        let json = serde_json::to_string(&Sort::descending("total")).unwrap();
        assert_eq!(json, r#"{"key":"total","order":"Descending"}"#);
        assert_eq!(serde_json::from_str::<Sort>(&json).unwrap(), Sort::descending("total"));
    }
}
