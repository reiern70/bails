//! The navigator of the [`DataTable`](super::DataTable), and the [`PagingNavigator`] of a view's rows (#498).

use crate::{
    Args, Child, Component, ComponentExt, Constant, Container, Error, ErrorKind, EventContext, Label, Lens, Link,
    Markup, RenderContext, Result,
};

use super::{Parts, RowsFn, TableRows, TableState, ancestor, navigation_markup, text, visit_parts};

/// How many links to pages the navigator shows around the page shown, as Wicket's `PagingNavigation`.
const PAGE_LINKS: u64 = 10;

/// The pages linked around the page shown, counting from 0: the first and the one after the last.
pub(super) fn page_window(page: u64, pages: u64) -> (u64, u64) {
    let first = page
        .saturating_sub(PAGE_LINKS / 2)
        .min(pages.saturating_sub(PAGE_LINKS));
    (first, first.saturating_add(PAGE_LINKS).min(pages))
}

#[derive(Default)]
pub(super) struct NavigationTexts {
    label: String,
    first: String,
    previous: String,
    next: String,
    last: String,
    pages: Vec<String>,
}

/// A navigator's state and rows, and how many segments above it is the component its links update.
pub(super) struct Pager<'a, S, R, F> {
    pub(super) state: &'a dyn Lens<S, Target = TableState<F>>,
    pub(super) rows: &'a RowsFn<S, R>,
    pub(super) above: usize,
}

impl<S, R, F> Clone for Pager<'_, S, R, F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, R, F> Copy for Pager<'_, S, R, F> {}

impl<'a, S, R, F> Pager<'a, S, R, F>
where
    S: Send + Sync + 'static,
    R: Send + Sync,
    F: Send + Sync + 'static,
{
    fn turn(self, state: &mut S, cx: &mut EventContext<'_>, up: usize, page: u64) {
        if let Some(table) = self.state.get_mut(state) {
            table.set_page(page);
        }
        let target = ancestor(cx.path(), self.above + up);
        cx.add(target);
    }

    pub(super) fn parts(self, state: &S, texts: NavigationTexts) -> Parts<'a, S> {
        let rows = (self.rows)(state);
        let page = rows.page();
        let last = rows.pages().saturating_sub(1);
        let (first, end) = page_window(page, rows.pages());
        let to = move |target: u64| move |state: &mut S, cx: &mut EventContext<'_>| self.turn(state, cx, 1, target);
        Parts::new()
            .with("label", Label::new(Constant(texts.label)))
            .with(
                "first",
                Link::new(to(0))
                    .enabled_when(Constant(page > 0))
                    .set_attribute("title", Constant(texts.first)),
            )
            .with(
                "previous",
                Link::new(to(page.saturating_sub(1)))
                    .enabled_when(Constant(page > 0))
                    .set_attribute("title", Constant(texts.previous)),
            )
            .with(
                "pages",
                PageLinks {
                    pager: self,
                    first,
                    end,
                    page,
                    titles: texts.pages,
                },
            )
            .with(
                "next",
                Link::new(to(page.saturating_add(1).min(last)))
                    .enabled_when(Constant(page < last))
                    .set_attribute("title", Constant(texts.next)),
            )
            .with(
                "last",
                Link::new(to(last))
                    .enabled_when(Constant(page < last))
                    .set_attribute("title", Constant(texts.last)),
            )
    }

    fn texts(self, state: &S, cx: &RenderContext<'_>) -> Result<NavigationTexts> {
        let rows = (self.rows)(state);
        let label = if rows.rows().is_empty() {
            text(cx, "table-no-records", None)?
        } else {
            let shown = u64::try_from(rows.rows().len()).unwrap_or(u64::MAX);
            let args = Args::new()
                .with("from", rows.first().saturating_add(1))
                .with("to", rows.first().saturating_add(shown))
                .with("of", rows.count());
            text(cx, "table-rows", Some(&args))?
        };
        let (first, end) = page_window(rows.page(), rows.pages());
        let mut pages = Vec::new();
        for page in first..end {
            let args = Args::new().with("page", page.saturating_add(1));
            pages.push(text(cx, "table-page", Some(&args))?);
        }
        Ok(NavigationTexts {
            label,
            first: text(cx, "table-first", None)?,
            previous: text(cx, "table-previous", None)?,
            next: text(cx, "table-next", None)?,
            last: text(cx, "table-last", None)?,
            pages,
        })
    }

    pub(super) fn render(self, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let parts = self.parts(state, self.texts(state, cx)?);
        cx.render_body(navigation_markup(), &parts, state)
    }

    pub(super) fn child(self, state: &S, id: &str) -> Option<Child<'a, S>> {
        let markup = navigation_markup().find(id)?;
        self.parts(state, NavigationTexts::default())
            .take(id)
            .map(|component| Child::owned(component, markup))
    }

    pub(super) fn for_each_child(
        self,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        visit_parts(
            navigation_markup(),
            &self.parts(state, NavigationTexts::default()),
            visit,
        )
    }
}

/// The links to the pages around the page shown, at `pages:<page number>`.
struct PageLinks<'a, S, R, F> {
    pager: Pager<'a, S, R, F>,
    first: u64,
    end: u64,
    page: u64,
    titles: Vec<String>,
}

impl<'a, S, R, F> PageLinks<'a, S, R, F>
where
    S: Send + Sync + 'static,
    R: Send + Sync,
    F: Send + Sync + 'static,
{
    fn item(&self, page: u64) -> impl Component<S> + 'a {
        let pager = self.pager;
        let title = usize::try_from(page - self.first)
            .ok()
            .and_then(|at| self.titles.get(at))
            .cloned()
            .unwrap_or_default();
        let link = Link::new(move |state: &mut S, cx: &mut EventContext<'_>| pager.turn(state, cx, 3, page))
            .with_children(Parts::new().with("number", Label::new(Constant(page.saturating_add(1).to_string()))))
            .enabled_when(Constant(page != self.page))
            .set_attribute("title", Constant(title));
        Container::new(Parts::new().with("page", link))
    }

    fn page_of(&self, id: &str) -> Option<u64> {
        let page = id.parse::<u64>().ok()?.checked_sub(1)?;
        (self.first..self.end).contains(&page).then_some(page)
    }
}

impl<S, R, F> Component<S> for PageLinks<'_, S, R, F>
where
    S: Send + Sync + 'static,
    R: Send + Sync,
    F: Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        for page in self.first..self.end {
            let id = page.saturating_add(1).to_string();
            cx.render_child(&id, &self.item(page), markup, state)?;
        }
        Ok(())
    }

    fn child<'b>(&'b self, markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let page = self.page_of(id)?;
        Some(Child::owned(Box::new(self.item(page)), markup))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for page in self.first..self.end {
            let id = page.saturating_add(1).to_string();
            visit(&id, Child::borrowed(&self.item(page), markup))?;
        }
        Ok(())
    }
}

/// Wicket's `AjaxPagingNavigator` and `NavigatorLabel`: its links turn the pages and update the component around it.
pub struct PagingNavigator<S, R, F = ()> {
    state: Box<dyn Lens<S, Target = TableState<F>>>,
    rows: Box<RowsFn<S, R>>,
}

impl<S, R, F> PagingNavigator<S, R, F> {
    /// A navigator that sets the page in `state` and tells the rows `rows` reads, as a `DataTable`.
    pub fn new<L, G>(state: L, rows: G) -> Self
    where
        L: Lens<S, Target = TableState<F>> + 'static,
        G: for<'s> Fn(&'s S) -> &'s TableRows<R> + Send + Sync + 'static,
    {
        Self {
            state: Box::new(state),
            rows: Box::new(rows),
        }
    }

    fn pager(&self) -> Pager<'_, S, R, F> {
        Pager {
            state: self.state.as_ref(),
            rows: self.rows.as_ref(),
            above: 1,
        }
    }
}

impl<S, R, F> Component<S> for PagingNavigator<S, R, F>
where
    S: Send + Sync + 'static,
    R: Send + Sync,
    F: Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() {
            let name = markup.element().map_or("", |element| element.name());
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a PagingNavigator needs an element with a body, but <{name}> at {} has none",
                    markup.location()
                ),
            ));
        }
        cx.open_tag(markup);
        self.pager().render(state, cx)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, _markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.pager().child(state, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.pager().for_each_child(state, visit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_navigator_links_the_pages_around_the_one_shown() {
        assert_eq!(page_window(0, 3), (0, 3));
        assert_eq!(page_window(0, 100), (0, 10));
        assert_eq!(page_window(7, 100), (2, 12));
        assert_eq!(page_window(99, 100), (90, 100));
        assert_eq!(page_window(0, 0), (0, 0));
    }
}
