//! What a table keeps in its page's state.

use std::fmt::Display;
use std::ops::{Deref, DerefMut};
use std::str::FromStr;

use bails::data::Sort;
use serde::{Deserialize, Serialize};

use super::columns::ColumnsState;

/// What a table keeps in its page's state between requests: the core's [`TableState`](bails::table::TableState), the
/// page it shows, its sort and its filter, and the keys of its selected rows. Never its rows, which its provider reads
/// for each request (#29).
///
/// The page's state holds it, and the table reaches it through a lens: `lens!(Orders => table)`. Handlers change it,
/// as a sortable header or a search form does: a new sort or filter starts over from the first page. It is the core's
/// state, which it dereferences to, with the selection: its page, its sort and its filter are the core's, with the same
/// limits, such as [`page_shown`](bails::table::TableState::page_shown), and a lens reaches its filter as the core's,
/// `lens!(Orders => table.filter)`.
///
/// So a page switches between the two tables without changing its state: Bails' own
/// [`DataTable`](bails::table::DataTable) shows the same page, sort and filter from its [`table`](Self::table),
/// `lens!(Orders => table.table)`, and an [`AntiliaTable`](super::AntiliaTable) takes the core's state as well, whose
/// rows it does not select ([`AsTableState`]).
///
/// The keys of the selected rows are kept as the browser shows them, in their `Display` form: `42`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableState<F = ()> {
    /// The page shown, the sort and the filter, as the core's table keeps them.
    pub table: bails::table::TableState<F>,
    selected: Vec<String>,
    /// Whether every row the filter keeps is selected, which no list of keys holds.
    #[serde(default)]
    all: bool,
    /// The rows a page shows, as the user chose them; `None` for the reading's own.
    #[serde(default)]
    per_page: Option<u64>,
    /// The columns as the user arranged them; `None` until the table reads them from its store, or the user does.
    #[serde(default)]
    columns: Option<ColumnsState>,
    /// The keys of the rows shown, in the order a push gave them (#413); empty for the rows' own order.
    #[serde(default)]
    order: Vec<String>,
    /// The row's action the table asks to confirm, and the row's key (#594).
    #[serde(default)]
    asking: Option<(String, String)>,
}

impl<F> TableState<F> {
    pub(crate) fn asking(&self) -> Option<(&str, &str)> {
        self.asking
            .as_ref()
            .map(|(action, key)| (action.as_str(), key.as_str()))
    }

    pub(crate) fn ask(&mut self, action: &str, key: &str) {
        self.asking = Some((action.to_owned(), key.to_owned()));
    }

    pub(crate) fn take_asking(&mut self) -> Option<(String, String)> {
        self.asking.take()
    }

    /// A table on its first page, in its provider's own order, with `filter` and no row selected.
    pub fn new(filter: F) -> Self {
        bails::table::TableState::new(filter).into()
    }

    // The core's own, here as well, so that `shown.people.set_page(shown.people.page() + 1)` borrows as before.

    /// The page asked for, counting from 0: [`bails::table::TableState::page`].
    pub fn page(&self) -> u64 {
        self.table.page()
    }

    /// Shows page `page`, counting from 0: [`bails::table::TableState::set_page`].
    pub fn set_page(&mut self, page: u64) {
        self.table.set_page(page);
    }

    /// The order of the rows; `None` for the provider's own: [`bails::table::TableState::sort`].
    pub fn sort(&self) -> Option<&Sort> {
        self.table.sort()
    }

    /// Sorts the rows by `sort`, from the first page: [`bails::table::TableState::set_sort`].
    pub fn set_sort(&mut self, sort: Option<Sort>) {
        self.table.set_sort(sort);
    }

    /// Sorts the rows as a click on the header of the column sorted by `key` does, from the first page:
    /// [`bails::table::TableState::sort_by`].
    pub fn sort_by(&mut self, key: &str) {
        self.table.sort_by(key);
    }

    /// What keeps rows out: [`bails::table::TableState::filter`].
    pub fn filter(&self) -> &F {
        self.table.filter()
    }

    /// Keeps the rows out that `filter` keeps out, from the first page: [`bails::table::TableState::set_filter`].
    pub fn set_filter(&mut self, filter: F) {
        self.table.set_filter(filter);
    }

    /// The keys of the selected rows, as the browser shows them, in the order they were selected.
    pub fn selected(&self) -> &[String] {
        &self.selected
    }

    /// The keys of the selected rows, as the rows have them: those `K` reads.
    pub fn selected_keys<K: FromStr>(&self) -> Vec<K> {
        self.selected.iter().filter_map(|key| key.parse().ok()).collect()
    }

    /// Whether the row with `key` is selected: one of [`selected`](Self::selected), or any row once
    /// [all are](Self::is_all_selected).
    pub fn is_selected(&self, key: &impl Display) -> bool {
        let key = key.to_string();
        self.all || self.selected.contains(&key)
    }

    /// Whether every row the filter keeps is selected, those of no page shown as well, whose keys
    /// [`selected`](Self::selected) does not hold.
    pub fn is_all_selected(&self) -> bool {
        self.all
    }

    /// Selects every row the filter keeps.
    pub fn select_all(&mut self) {
        self.selected.clear();
        self.all = true;
    }

    /// How many rows are selected of `count` the filter keeps.
    pub fn selected_count(&self, count: u64) -> u64 {
        if self.all {
            count
        } else {
            u64::try_from(self.selected.len()).unwrap_or(u64::MAX)
        }
    }

    /// Turns a selection of all rows into one of `shown`, the keys of the rows the page shows, so that one of them
    /// can be left out.
    pub fn keep_shown(&mut self, shown: impl IntoIterator<Item = String>) {
        if self.all {
            self.all = false;
            self.selected = shown.into_iter().collect();
        }
    }

    /// The keys of the rows shown in the order a push gave them (#413), as the browser shows them; empty for the order of
    /// the rows the provider reads. The table keeps to it while it shows those rows and no others, and leaves it at its
    /// own actions: a page turned, a sort or a selection.
    pub fn order(&self) -> &[String] {
        &self.order
    }

    /// Shows the rows of `keys` in their order (#413), as [`order`](Self::order) says.
    pub fn set_order(&mut self, keys: Vec<String>) {
        self.order = keys;
    }

    /// The rows a page shows, as the user chose them; `None` for those the page reads.
    pub fn per_page(&self) -> Option<u64> {
        self.per_page
    }

    /// The columns as the user arranged them; `None` until the table reads them from its store, or the user does.
    pub fn columns(&self) -> Option<&ColumnsState> {
        self.columns.as_ref()
    }

    /// Arranges the columns as `columns` says; `None` to read them from the table's store again, or else to show them
    /// as they are at first.
    pub fn set_columns(&mut self, columns: Option<ColumnsState>) {
        self.columns = columns.map(ColumnsState::checked);
    }

    /// Shows the columns as they are at first, whatever the table's store keeps: [`KeptColumns::reset`] keeps that in
    /// the store too.
    ///
    /// [`KeptColumns::reset`]: super::KeptColumns::reset
    pub fn reset_columns(&mut self) {
        self.columns = Some(ColumnsState::default());
    }

    /// Shows `rows` rows a page, from the first page.
    pub fn set_per_page(&mut self, rows: u64) {
        self.per_page = Some(rows.max(1));
        self.table.set_page(0);
    }

    /// Selects the row with `key`, besides those selected.
    pub fn select(&mut self, key: &impl Display) {
        let key = key.to_string();
        if !self.selected.contains(&key) {
            self.selected.push(key);
        }
    }

    /// Leaves the row with `key` unselected, among those [`selected`](Self::selected): a selection of all rows
    /// first [keeps those shown](Self::keep_shown).
    pub fn deselect(&mut self, key: &impl Display) {
        let key = key.to_string();
        self.selected.retain(|selected| *selected != key);
    }

    /// Leaves every row unselected.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.all = false;
    }
}

impl<F> From<bails::table::TableState<F>> for TableState<F> {
    /// The core's state, with no row selected: a page that kept it for Bails' own table, which now shows an
    /// [`AntiliaTable`](super::AntiliaTable) whose rows may be selected.
    fn from(table: bails::table::TableState<F>) -> Self {
        Self {
            table,
            selected: Vec::new(),
            all: false,
            per_page: None,
            columns: None,
            order: Vec::new(),
            asking: None,
        }
    }
}

impl<F> Deref for TableState<F> {
    type Target = bails::table::TableState<F>;

    fn deref(&self) -> &Self::Target {
        &self.table
    }
}

impl<F> DerefMut for TableState<F> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.table
    }
}

/// What an [`AntiliaTable`](super::AntiliaTable) keeps what it shows in: a [`TableState`] of the widgets, or the core's
/// [`bails::table::TableState`], which keeps no selection, so a page that shows Bails' own
/// [`DataTable`](bails::table::DataTable) shows an `AntiliaTable` instead without changing its state.
pub trait AsTableState: Send + Sync {
    /// What keeps rows out.
    type Filter;

    /// The page shown, the sort and the filter.
    fn table(&self) -> &bails::table::TableState<Self::Filter>;

    /// The page shown, the sort and the filter, to change.
    fn table_mut(&mut self) -> &mut bails::table::TableState<Self::Filter>;

    /// The state with the selected rows; `None` when it keeps no selection.
    fn selection(&self) -> Option<&TableState<Self::Filter>>;

    /// The state with the selected rows, to change; `None` when it keeps no selection.
    fn selection_mut(&mut self) -> Option<&mut TableState<Self::Filter>>;
}

impl<F: Send + Sync> AsTableState for TableState<F> {
    type Filter = F;

    fn table(&self) -> &bails::table::TableState<F> {
        &self.table
    }

    fn table_mut(&mut self) -> &mut bails::table::TableState<F> {
        &mut self.table
    }

    fn selection(&self) -> Option<&TableState<F>> {
        Some(self)
    }

    fn selection_mut(&mut self) -> Option<&mut TableState<F>> {
        Some(self)
    }
}

impl<F: Send + Sync> AsTableState for bails::table::TableState<F> {
    type Filter = F;

    fn table(&self) -> &bails::table::TableState<F> {
        self
    }

    fn table_mut(&mut self) -> &mut bails::table::TableState<F> {
        self
    }

    fn selection(&self) -> Option<&TableState<F>> {
        None
    }

    fn selection_mut(&mut self) -> Option<&mut TableState<F>> {
        None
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

    #[test]
    fn the_page_sort_and_filter_are_the_cores() {
        let mut core = bails::table::TableState::new("Ana".to_owned());
        core.sort_by("name");
        core.set_page(4);

        let mut state = TableState::from(core.clone());
        assert_eq!(state.table, core);
        assert!(state.selected().is_empty());
        assert_eq!(state.page_shown(25, 10), 2, "the core's limits: the last page");

        state.select(&7);
        state.sort_by("name");
        assert_eq!(state.table.sort(), Some(&Sort::descending("name")));
        assert_eq!(state.table.page(), 0);
        assert_eq!(state.selected(), ["7"], "the selection stays");

        struct Shown {
            people: TableState<String>,
        }
        let mut shown = Shown { people: state.clone() };
        let filter = bails::lens!(Shown => people.filter);
        assert!(
            bails::Lens::set(&filter, &mut shown, "Eva".into()),
            "a lens reaches the core's filter"
        );
        assert_eq!(shown.people.filter(), "Eva");

        let kept: &dyn AsTableState<Filter = String> = &state;
        assert!(kept.selection().is_some());
        let kept: &dyn AsTableState<Filter = String> = &core;
        assert!(kept.selection().is_none());
        assert_eq!(kept.table().filter(), "Ana");
    }
}
