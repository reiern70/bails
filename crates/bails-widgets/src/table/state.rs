//! What a table keeps in its page's state.

use std::fmt::Display;
use std::str::FromStr;

use bails::data::Sort;
use serde::{Deserialize, Serialize};

/// What a table keeps in its page's state between requests: the page it shows, its sort, its filter, and the keys of
/// its selected rows. Never its rows, which its provider reads for each request (#29).
///
/// The page's state holds it, and the table reaches it through a lens: `lens!(Orders => table)`. Handlers change it,
/// as a sortable header or a search form does: a new sort or filter starts over from the first page.
///
/// The keys of the selected rows are kept as the browser shows them, in their `Display` form: `42`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableState<F = ()> {
    page: u64,
    sort: Option<Sort>,
    filter: F,
    selected: Vec<String>,
}

impl<F> TableState<F> {
    /// A table on its first page, in its provider's own order, with `filter` and no row selected.
    pub fn new(filter: F) -> Self {
        Self {
            page: 0,
            sort: None,
            filter,
            selected: Vec::new(),
        }
    }

    /// The page shown, counting from 0. It may be past the last page, when rows went since; the table then shows the
    /// last one.
    pub fn page(&self) -> u64 {
        self.page
    }

    /// Shows page `page`, counting from 0.
    pub fn set_page(&mut self, page: u64) {
        self.page = page;
    }

    /// The order of the rows; `None` for the provider's own.
    pub fn sort(&self) -> Option<&Sort> {
        self.sort.as_ref()
    }

    /// Sorts the rows by `sort`, from the first page.
    pub fn set_sort(&mut self, sort: Option<Sort>) {
        self.sort = sort;
        self.page = 0;
    }

    /// Sorts the rows as a click on the header of the column sorted by `key` does: up by `key`, or the other way when
    /// they are sorted by `key` already; from the first page.
    pub fn sort_by(&mut self, key: &str) {
        self.set_sort(Some(Sort::toggled(self.sort.as_ref(), key)));
    }

    /// What keeps rows out.
    pub fn filter(&self) -> &F {
        &self.filter
    }

    /// Keeps the rows out that `filter` keeps out, from the first page.
    pub fn set_filter(&mut self, filter: F) {
        self.filter = filter;
        self.page = 0;
    }

    /// The keys of the selected rows, as the browser shows them, in the order they were selected.
    pub fn selected(&self) -> &[String] {
        &self.selected
    }

    /// The keys of the selected rows, as the rows have them: those `K` reads.
    pub fn selected_keys<K: FromStr>(&self) -> Vec<K> {
        self.selected.iter().filter_map(|key| key.parse().ok()).collect()
    }

    /// Whether the row with `key` is selected.
    pub fn is_selected(&self, key: &impl Display) -> bool {
        let key = key.to_string();
        self.selected.contains(&key)
    }

    /// Selects the row with `key`, besides those selected.
    pub fn select(&mut self, key: &impl Display) {
        let key = key.to_string();
        if !self.selected.contains(&key) {
            self.selected.push(key);
        }
    }

    /// Leaves the row with `key` unselected.
    pub fn deselect(&mut self, key: &impl Display) {
        let key = key.to_string();
        self.selected.retain(|selected| *selected != key);
    }

    /// Leaves every row unselected.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_sort_or_filter_starts_over_from_the_first_page() {
        let mut state = TableState::new(String::new());
        state.set_page(3);
        state.sort_by("name");
        assert_eq!(state.page(), 0);
        assert_eq!(state.sort(), Some(&Sort::ascending("name")));

        state.set_page(3);
        state.sort_by("name");
        assert_eq!(state.sort(), Some(&Sort::descending("name")));

        state.set_page(3);
        state.set_filter("Ana".into());
        assert_eq!((state.page(), state.filter().as_str()), (0, "Ana"));
        assert_eq!(state.sort(), Some(&Sort::descending("name")), "the sort stays");
    }

    #[test]
    fn rows_are_selected_by_key_once() {
        let mut state = TableState::<()>::default();
        state.select(&42);
        state.select(&7);
        state.select(&42);
        assert_eq!(state.selected(), ["42", "7"]);
        assert!(state.is_selected(&7));
        assert_eq!(state.selected_keys::<u32>(), [42, 7]);

        state.deselect(&42);
        assert!(!state.is_selected(&42));
        state.clear_selection();
        assert!(state.selected().is_empty());
    }
}
