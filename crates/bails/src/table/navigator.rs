//! The navigator of the [`DataTable`](super::DataTable), and the [`PagingNavigator`] of a view's rows (#498).

use crate::form::MessageText;
use crate::{
    Args, Child, Component, ComponentExt, Constant, Container, Error, ErrorKind, EventContext, Label, Lens, Link,
    Markup, RenderContext, Result, Template,
};

use super::{Parts, RowsFn, TableRows, TableState, ancestor, navigation_markup, text, visit_parts};

/// How many links to pages a navigator shows unless it says, as Wicket's `PagingNavigation`.
const PAGE_LINKS: u64 = 10;

/// The most links to pages a navigator shows.
const MAX_PAGE_LINKS: u64 = 100;

/// A page a navigator links, and the places of its rows among all those the filter keeps, each counting from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageRows {
    /// The page's number.
    pub page: u64,
    /// The place of its first row.
    pub from: u64,
    /// The place of its last row.
    pub to: u64,
}

type PageTextFn<S> = dyn Fn(&S, PageRows) -> MessageText + Send + Sync;

/// What a [`PagingNavigator`], or the navigator of a [`DataTable`](super::DataTable), shows: how many links to pages
/// and what they say, its label, its links to the ends, and its markup (#1391).
pub struct PageNavigation<S> {
    links: u64,
    margin: Option<u64>,
    text: Option<Box<PageTextFn<S>>>,
    label: bool,
    ends: bool,
    template: fn() -> &'static Markup,
}

impl<S> Default for PageNavigation<S> {
    fn default() -> Self {
        Self {
            links: PAGE_LINKS,
            margin: None,
            text: None,
            label: true,
            ends: true,
            template: navigation_markup,
        }
    }
}

impl<S> PageNavigation<S> {
    /// Ten links to pages, each saying its number, the page shown in their middle; the label; and the links to the
    /// first, previous, next and last page.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same navigation, with at most `count` links to pages, 100 at most; none with 0.
    pub fn page_links(mut self, count: u64) -> Self {
        self.links = count.min(MAX_PAGE_LINKS);
        self
    }

    /// The same navigation, whose links stay the same while the page shown has `margin` of them at each side, instead
    /// of following it in their middle: with 0, the pages 1 to 10, then 11 to 20. A margin that leaves no room for the
    /// page shown is the widest that does.
    pub fn margin(mut self, margin: u64) -> Self {
        self.margin = Some(margin);
        self
    }

    /// The same navigation, whose links to pages say what `text` gives, a string or a [`Text`](crate::Text), from the
    /// tree's state and the page; their `title` still says which page it is.
    pub fn page_text<T: Into<MessageText>>(mut self, text: impl Fn(&S, PageRows) -> T + Send + Sync + 'static) -> Self {
        self.text = Some(Box::new(move |state, page| text(state, page).into()));
        self
    }

    /// The same navigation, without the label of the rows shown.
    pub fn without_label(mut self) -> Self {
        self.label = false;
        self
    }

    /// The same navigation, without the links to the first and the last page.
    pub fn without_ends(mut self) -> Self {
        self.ends = false;
        self
    }

    /// The same navigation, in the markup of `template`, a struct of the `#[template]` macro whose fields only name its
    /// ids, `Pagination { previous: (), pages: (), next: () }`: any of `label`, `first`, `previous`, `pages`, `next`
    /// and `last`, with a `page` in `pages` and a `number` in it.
    pub fn template<T: Template>(mut self, _template: T) -> Self {
        self.template = T::markup;
        self
    }

    /// The pages linked when `page` is shown, counting from 0: the first and the one after the last.
    fn window(&self, page: u64, pages: u64) -> (u64, u64) {
        let first = match self.margin {
            None => page.saturating_sub(self.links / 2),
            Some(margin) => {
                let margin = margin.min(self.links.saturating_sub(1) / 2);
                let step = (self.links - 2 * margin).max(1);
                page.saturating_sub(margin) / step * step
            }
        }
        .min(pages.saturating_sub(self.links));
        (first, first.saturating_add(self.links).min(pages))
    }

    fn text_of(&self, state: &S, page: PageRows) -> MessageText {
        match &self.text {
            Some(text) => text(state, page),
            None => page.page.to_string().into(),
        }
    }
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
    pub(super) navigation: &'a PageNavigation<S>,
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
        let (first, end) = self.navigation.window(page, rows.pages());
        let to = move |target: u64| move |state: &mut S, cx: &mut EventContext<'_>| self.turn(state, cx, 1, target);
        Parts::new()
            .with(
                "label",
                Label::new(Constant(texts.label)).visible_when(Constant(self.navigation.label)),
            )
            .with(
                "first",
                Link::new(to(0))
                    .enabled_when(Constant(page > 0))
                    .set_attribute("title", Constant(texts.first))
                    .visible_when(Constant(self.navigation.ends)),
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
                    per_page: rows.per_page(),
                    count: rows.count(),
                    titles: texts.pages,
                }
                .visible_when(Constant(first < end)),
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
                    .set_attribute("title", Constant(texts.last))
                    .visible_when(Constant(self.navigation.ends)),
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
        let (first, end) = self.navigation.window(rows.page(), rows.pages());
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
        let template = cx.template_root((self.navigation.template)())?;
        cx.render_body(template, &parts, state)
    }

    pub(super) fn child(self, state: &S, id: &str) -> Option<Child<'a, S>> {
        let markup = (self.navigation.template)().find(id)?;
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
            (self.navigation.template)(),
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
    per_page: u64,
    count: u64,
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
        let number = page.saturating_add(1);
        let rows = PageRows {
            page: number,
            from: page.saturating_mul(self.per_page).saturating_add(1),
            to: number.saturating_mul(self.per_page).min(self.count),
        };
        let text = move |state: &S| pager.navigation.text_of(state, rows);
        let link = Link::new(move |state: &mut S, cx: &mut EventContext<'_>| pager.turn(state, cx, 3, page))
            .with_children(Parts::new().with("number", Label::new(text)))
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
    navigation: PageNavigation<S>,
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
            navigation: PageNavigation::new(),
        }
    }

    /// The same navigator, showing what `navigation` says.
    pub fn navigation(mut self, navigation: PageNavigation<S>) -> Self {
        self.navigation = navigation;
        self
    }

    fn pager(&self) -> Pager<'_, S, R, F> {
        Pager {
            state: self.state.as_ref(),
            rows: self.rows.as_ref(),
            above: 1,
            navigation: &self.navigation,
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

    fn window(navigation: PageNavigation<()>, page: u64, pages: u64) -> (u64, u64) {
        navigation.window(page, pages)
    }

    #[test]
    fn the_navigator_links_the_pages_around_the_one_shown() {
        for (page, pages, linked) in [
            (0, 3, (0, 3)),
            (0, 100, (0, 10)),
            (7, 100, (2, 12)),
            (99, 100, (90, 100)),
            (0, 0, (0, 0)),
        ] {
            assert_eq!(window(PageNavigation::new(), page, pages), linked);
        }
        assert_eq!(window(PageNavigation::new().page_links(u64::MAX), 0, 1000), (0, 100));
        let (first, end) = window(PageNavigation::new().page_links(0), 7, 100);
        assert_eq!(first, end);
    }

    #[test]
    fn a_margin_keeps_the_page_shown_from_the_ends_of_the_links() {
        assert_eq!(window(PageNavigation::new().margin(0), 9, 100), (0, 10));
        assert_eq!(window(PageNavigation::new().margin(0), 10, 100), (10, 20));
        assert_eq!(window(PageNavigation::new().margin(2), 7, 100), (0, 10));
        assert_eq!(window(PageNavigation::new().margin(2), 8, 100), (6, 16));

        for links in 0..12 {
            for margin in [0, 1, 2, 5, u64::MAX] {
                let kept = margin.min(u64::saturating_sub(links, 1) / 2);
                for page in 0..40 {
                    let (first, end) = window(PageNavigation::new().page_links(links).margin(margin), page, 40);
                    assert_eq!(end - first, links);
                    if links > 0 {
                        assert!(first <= page.saturating_sub(kept), "{links} {margin} {page}");
                        assert!(end > (page + kept).min(39), "{links} {margin} {page}");
                    }
                }
            }
        }
    }
}
