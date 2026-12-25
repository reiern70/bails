//! A provider's rows a page at a time in the template's own markup: a [`DataView`], and a [`GridView`] of them in rows
//! of so many columns (#498).

use std::collections::HashSet;

use crate::components::needs_body;
use crate::path::{find_each, key_search};
use crate::{
    Child, Children, Component, ComponentPath, Container, Error, ErrorKind, Keyed, Markup, RenderContext, Result,
    WithChildren,
};

use super::{RowsFn, TableRows};

/// The keys of `rows` as path segments; an error when one is none or comes twice.
fn keys<R: Keyed>(rows: &[R], markup: &Markup, what: &str) -> Result<Vec<String>> {
    let mut seen = HashSet::with_capacity(rows.len());
    let mut keys = Vec::with_capacity(rows.len());
    for row in rows {
        let key = row.key().to_string();
        let problem = if !ComponentPath::is_valid_segment(&key) {
            "is no path segment (ASCII letters, digits, `_` and `-`)"
        } else if !seen.insert(key.clone()) {
            "comes twice on the page"
        } else {
            keys.push(key);
            continue;
        };
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the key `{key}` of a row of the {what} at {} {problem}",
                markup.location()
            ),
        ));
    }
    Ok(keys)
}

/// Wicket's `DataView`: repeats its element for each row of the page shown, at `<view>:<row's key>`, with the
/// components `item` builds from the row.
pub struct DataView<S, R, B> {
    rows: Box<RowsFn<S, R>>,
    item: B,
}

impl<S, R, B> DataView<S, R, B> {
    /// A view of the rows `rows` reads from the tree's state, `|page: &View| &page.data().users`, each with the
    /// components `item` builds from it.
    pub fn new<G>(rows: G, item: B) -> Self
    where
        G: for<'s> Fn(&'s S) -> &'s TableRows<R> + Send + Sync + 'static,
    {
        Self {
            rows: Box::new(rows),
            item,
        }
    }
}

impl<S, R, B, C> WithChildren for DataView<S, R, B>
where
    B: Fn(&R) -> C,
{
    type Children = C;
}

impl<S, R, B, C> Component<S> for DataView<S, R, B>
where
    R: Keyed + Send + Sync,
    B: Fn(&R) -> C + Send + Sync,
    C: Children<S> + 'static,
{
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        needs_body(markup, "a DataView")?;
        let rows = (self.rows)(state).rows();
        for (key, row) in keys(rows, markup, "DataView")?.iter().zip(rows) {
            cx.render_child(key, &Container::new((self.item)(row)), markup, state)?;
        }
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let finds = key_search::<R::Key>(id);
        let row = (self.rows)(state).rows().iter().find(|row| finds(&row.key()))?;
        Some(Child::owned(Box::new(Container::new((self.item)(row))), markup))
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        if let [id] = ids {
            return vec![self.child(markup, state, id)];
        }
        find_each(ids, (self.rows)(state).rows(), |row| row.key().to_string())
            .into_iter()
            .map(|row| Some(Child::owned(Box::new(Container::new((self.item)(row?))), markup)))
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let rows = (self.rows)(state).rows();
        for (key, row) in keys(rows, markup, "DataView")?.iter().zip(rows) {
            visit(key, Child::borrowed(&Container::new((self.item)(row)), markup))?;
        }
        Ok(())
    }
}

/// Wicket's `GridView`: repeats its element for each row of a grid, at `<grid>:<row number>`, with the components
/// `row` builds around the row's [`GridCells`], so many columns of the page's rows; the last row's cells after its
/// rows are empty.
pub struct GridView<S, R, W, B> {
    rows: Box<RowsFn<S, R>>,
    columns: usize,
    row: W,
    item: B,
}

impl<S, R, W, B> GridView<S, R, W, B> {
    /// A grid of the rows `rows` reads, of one column: `row` builds a grid row's components around its cells,
    /// `|cells| view::Gallery { cells }`, and `item` a cell's from its row.
    pub fn new<G>(rows: G, row: W, item: B) -> Self
    where
        G: for<'s> Fn(&'s S) -> &'s TableRows<R> + Send + Sync + 'static,
    {
        Self {
            rows: Box::new(rows),
            columns: 1,
            row,
            item,
        }
    }

    /// The same grid, with `columns` cells in a row, at least one.
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns.max(1);
        self
    }
}

impl<S, R, W, B, C, T> WithChildren for GridView<S, R, W, B>
where
    B: Fn(&R) -> C,
    W: Fn(GridCells<C>) -> T,
{
    type Children = T;
}

impl<S, R, W, B, C, T> GridView<S, R, W, B>
where
    R: Keyed,
    B: Fn(&R) -> C,
    W: Fn(GridCells<C>) -> T,
{
    fn grid_row(&self, rows: &[R], keys: &[String]) -> Container<T> {
        let items = keys
            .iter()
            .zip(rows)
            .map(|(key, row)| (key.clone(), Container::new((self.item)(row))))
            .collect();
        let empty = self.columns.saturating_sub(rows.len());
        Container::new((self.row)(GridCells { items, empty }))
    }
}

impl<S, R, W, B, C, T> Component<S> for GridView<S, R, W, B>
where
    R: Keyed + Send + Sync,
    B: Fn(&R) -> C + Send + Sync,
    W: Fn(GridCells<C>) -> T + Send + Sync,
    C: Children<S> + 'static,
    T: Children<S> + 'static,
{
    fn deaf() -> bool {
        <T as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <T as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <T as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <T as Children<S>>::all_handleless()
    }

    fn is_loadless(&self) -> bool {
        <T as Children<S>>::all_loadless()
    }

    fn is_handleless(&self) -> bool {
        <T as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        needs_body(markup, "a GridView")?;
        let rows = (self.rows)(state).rows();
        let keys = keys(rows, markup, "GridView")?;
        for (at, (rows, keys)) in rows.chunks(self.columns).zip(keys.chunks(self.columns)).enumerate() {
            let id = at.saturating_add(1).to_string();
            cx.render_child(&id, &self.grid_row(rows, keys), markup, state)?;
        }
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let at = id.parse::<usize>().ok()?.checked_sub(1)?;
        if at.saturating_add(1).to_string() != id {
            return None;
        }
        let rows = (self.rows)(state).rows().chunks(self.columns).nth(at)?;
        let keys: Vec<String> = rows.iter().map(|row| row.key().to_string()).collect();
        Some(Child::owned(Box::new(self.grid_row(rows, &keys)), markup))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let rows = (self.rows)(state).rows();
        let keys = keys(rows, markup, "GridView")?;
        for (at, (rows, keys)) in rows.chunks(self.columns).zip(keys.chunks(self.columns)).enumerate() {
            let id = at.saturating_add(1).to_string();
            visit(&id, Child::borrowed(&self.grid_row(rows, keys), markup))?;
        }
        Ok(())
    }
}

/// The cells of a row of a [`GridView`]: repeats its element for each of the row's items, at `<cells>:<row's key>`,
/// then once empty for each column left.
pub struct GridCells<C> {
    items: Vec<(String, Container<C>)>,
    empty: usize,
}

impl<C> WithChildren for GridCells<C> {
    type Children = C;
}

impl<S, C> Component<S> for GridCells<C>
where
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        for (key, item) in &self.items {
            cx.render_child(key, item, markup, state)?;
        }
        for _ in 0..self.empty {
            cx.open_tag(markup);
            cx.close_tag(markup);
        }
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        self.items
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, item)| Child::borrowed(item, markup))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for (key, item) in &self.items {
            visit(key, Child::borrowed(item, markup))?;
        }
        Ok(())
    }
}
