//! The links that sort the rows of a view in the page's own markup (#1388): a [`SortLink`] anywhere, and a
//! [`SortHeader`], the header cell around one.

use std::borrow::Cow;
use std::future::ready;

use crate::component::{child_ids_of, child_of, for_each_child_of, no_such_event};
use crate::components::set_click;
use crate::data::SortOrder;
use crate::{
    BoxFuture, Child, Children, Component, EachChild, Error, ErrorKind, Event, EventContext, Given, Lens, Markup,
    RenderContext, Result, WithChildren,
};

use super::{TableState, ancestor, text};

/// The class Wicket gives what sorts the rows, for their `order` by its key; `None` while they are not sorted by it.
pub(super) fn order_class(order: Option<SortOrder>) -> &'static str {
    match order {
        Some(SortOrder::Ascending) => "wicket_orderUp",
        Some(SortOrder::Descending) => "wicket_orderDown",
        None => "wicket_orderNone",
    }
}

/// The `aria-sort` of a header cell whose column's rows are in `order`.
pub(super) fn aria_sort(order: Option<SortOrder>) -> &'static str {
    match order {
        Some(SortOrder::Ascending) => "ascending",
        Some(SortOrder::Descending) => "descending",
        None => "none",
    }
}

/// Wicket's `OrderByLink`: a link, or a button, that sorts the rows of a [`TableState`] by a key, in any markup, as the
/// list of cards of a [`DataView`](super::DataView).
///
/// ```
/// use bails::table::{SortLink, TableState};
/// use bails::lens;
///
/// struct Shown {
///     users: TableState,
/// }
///
/// // <a href="#" bails:id="by_name">Name</a>
/// let by_name = SortLink::new(lens!(Shown => users), "name");
/// # let _: SortLink<Shown> = by_name;
/// ```
///
/// A click sorts the rows up by the key, or the other way when they are sorted by it already, from the first page, as
/// the headers of a [`DataTable`](super::DataTable) do, and updates the component around the link, as a
/// [`PagingNavigator`](super::PagingNavigator)'s links do, with or without the JavaScript client. The key is the
/// code's: the browser sends none.
///
/// It gets the classes of Wicket's table, `wicket_orderUp`, `wicket_orderDown` and `wicket_orderNone`. While the rows
/// are sorted by its key, its accessible name says so after its text, with the table's texts `table-sorted-ascending`
/// and `table-sorted-descending` ([`TableTextsExt`](super::TableTextsExt)); in a [`SortHeader`], the cell's `aria-sort`
/// says it instead.
pub struct SortLink<S, F = (), C = ()> {
    state: Box<dyn Lens<S, Target = TableState<F>>>,
    key: Cow<'static, str>,
    children: C,
}

impl<S, F> SortLink<S, F> {
    /// A link that sorts the rows of `state` by `key`, one their provider knows
    /// ([`DataProvider::rows`](crate::data::DataProvider::rows)).
    pub fn new<L>(state: L, key: impl Into<Cow<'static, str>>) -> Self
    where
        L: Lens<S, Target = TableState<F>> + 'static,
    {
        Self {
            state: Box::new(state),
            key: key.into(),
            children: (),
        }
    }
}

impl<S, F, C> SortLink<S, F, C> {
    /// The same link, with `children` for the nested ids of its element.
    pub fn with_children<D>(self, children: D) -> SortLink<S, F, D> {
        SortLink {
            state: self.state,
            key: self.key,
            children,
        }
    }

    /// The order of the rows by its key; `None` while they are not sorted by it.
    fn order(&self, state: &S) -> Option<SortOrder> {
        let sort = self.state.get(state)?.sort()?;
        (sort.key == self.key).then_some(sort.order)
    }
}

impl<S, F, C> WithChildren for SortLink<S, F, C> {
    type Children = C;
}

impl<S, F, C> Component<S> for SortLink<S, F, C>
where
    S: Send + Sync,
    F: Send + Sync,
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

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let order = self.order(state);
        set_click(markup, cx);
        cx.append_attribute("class", order_class(order), " ");
        if cx.given::<InHeader>().is_some() {
            return cx.render_element(markup, &self.children, state);
        }
        // Looked up while the rows are not sorted too, so that a page without the table's texts fails at once.
        let sorted = match order {
            Some(SortOrder::Descending) => text(cx, "table-sorted-descending", None)?,
            _ => text(cx, "table-sorted-ascending", None)?,
        };
        let Some(id) = order.and_then(|_| cx.markup_id(markup)) else {
            return cx.render_element(markup, &self.children, state);
        };
        // What names it is its own text, or what the template says names it, and then the hidden order.
        let order_id = format!("{id}-order");
        let named = markup
            .element()
            .and_then(|element| element.attribute("aria-labelledby"))
            .unwrap_or(&id);
        let named = format!("{named} {order_id}");
        cx.set_attribute("aria-labelledby", &named);
        cx.open_tag(markup);
        cx.render_body(markup, &self.children, state)?;
        let out = cx.out();
        out.markup("<span");
        out.attribute("id", &order_id);
        out.markup(" hidden>");
        out.text(&sorted);
        out.markup("</span>");
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if event.name() != "click" {
            return Box::pin(ready(Err(no_such_event(event))));
        }
        if let Some(table) = self.state.get_mut(state) {
            table.sort_by(&self.key);
        }
        let around = if cx.given::<InHeader>().is_some() { 2 } else { 1 };
        let target = ancestor(cx.path(), around);
        cx.add_path(target);
        Box::pin(ready(Ok(())))
    }
}

/// Tells a [`SortLink`] that a [`SortHeader`] is around it.
struct InHeader;

/// Wicket's `OrderByBorder`: the header cell around a [`SortLink`].
///
/// ```
/// use bails::table::{SortHeader, SortLink, TableState};
/// use bails::{Component, lens, template};
///
/// struct Shown {
///     users: TableState,
/// }
///
/// // <th bails:id="by_name"><a href="#" bails:id="link">Name</a></th>
/// #[template("tests/templates/sort_header.html")]
/// struct UsersView;
///
/// let view = UsersView {
///     by_name: SortHeader::new(users_view::ByName {
///         link: SortLink::new(lens!(Shown => users), "name"),
///     }),
/// };
/// # let _: &dyn Component<Shown> = &view;
/// ```
///
/// The cell, a `<th>` or an element with the role `columnheader` or `rowheader`, gets the `aria-sort` of its rows,
/// which such a cell alone may have, and the classes the link gets. The link is the one component of its markup, and
/// updates the component around the cell.
pub struct SortHeader<S, C> {
    children: C,
    order: fn(&C, &S) -> Option<SortOrder>,
}

impl<S, C> SortHeader<S, C> {
    /// The header cell around the link of `children`, the struct the template wrote for the cell.
    pub fn new<F, D>(children: C) -> Self
    where
        C: EachChild<SortLink<S, F, D>>,
    {
        Self {
            children,
            order: |children, state| {
                let mut order = None;
                children.each_child(&mut |_, link| order = order.or(link.order(state)));
                order
            },
        }
    }
}

impl<S, C> WithChildren for SortHeader<S, C> {
    type Children = C;
}

impl<S, C: Children<S>> Component<S> for SortHeader<S, C> {
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn provide(&self, _state: &S, given: &mut Given<'_>) {
        given.give(InHeader);
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let is_header = markup.element().is_some_and(|element| {
            element.is("th") || matches!(element.attribute("role"), Some("columnheader" | "rowheader"))
        });
        if !is_header {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the SortHeader `{}` at {} needs a <th>", cx.path(), markup.location()),
            ));
        }
        let order = (self.order)(&self.children, state);
        cx.append_attribute("class", order_class(order), " ");
        cx.set_attribute("aria-sort", aria_sort(order));
        cx.render_element(markup, &self.children, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }
}
