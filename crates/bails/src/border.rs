//! Borders (#943): [`Border`], a component whose template surrounds the markup written inside its element, as Wicket's.

use crate::component::{child_of, for_each_child_of};
use crate::markup::Node;
use crate::page::Held;
use crate::{
    BorderTemplate, Child, Children, Component, Constant, Error, ErrorKind, Markup, Model, RenderContext, Result,
    Variation, WithChildren,
};

/// A component with a template of its own around the markup the using template writes inside its element, as Wicket's
/// `Border` (#943): a titled box, a collapsible frame, the row of a field.
///
/// Its template holds a `<bails:border>`, with a `<bails:body/>` where that markup goes:
/// `<bails:border><h2 bails:id="title"></h2><bails:body/></bails:border>`. The struct `#[template]` writes for it holds
/// the border's own components; those written inside the element are the using template's, in the struct of its
/// `bails:id`, given to [`with_children`](Self::with_children).
///
/// Both are at the border's path: in `<div bails:id="box"><input bails:id="name"></div>`, the input is `box:name` and
/// the title `box:title`. So their ids differ, else the border does not render.
///
/// [`body_visible_when`](Self::body_visible_when) hides the body alone, whose components then take no events nor input,
/// as those of a hidden component.
///
/// ```
/// use bails::{Border, Children, Component, Label, Link, template};
///
/// // <bails:border><a bails:id="toggle">…</a> <h2 bails:id="title">…</h2> <bails:body/></bails:border>
/// #[template("tests/templates/borders/collapsible.html")]
/// struct FrameView;
///
/// struct Order {
///     open: bool,
/// }
///
/// fn frame<C: Children<Order>>(title: &'static str, children: C) -> impl Component<Order> {
///     Border::new(FrameView {
///         toggle: Link::new(|order: &mut Order, _| order.open = !order.open),
///         title: Label::new(move |_: &Order| title),
///     })
///     .with_children(children)
///     .body_visible_when(|order: &Order| order.open)
/// }
/// # let _ = frame("Order", ());
/// ```
pub struct Border<V, C = (), B = Constant<bool>> {
    view: V,
    children: C,
    shown: B,
    variation: Option<Variation>,
}

impl<V> Border<V> {
    /// The border `view`, the struct `#[template]` wrote for its template, around markup without components.
    pub fn new(view: V) -> Self {
        Self {
            view,
            children: (),
            shown: Constant(true),
            variation: None,
        }
    }
}

impl<V, C, B> Border<V, C, B> {
    /// The same border, with `children` for the nested ids the using template writes inside its element.
    pub fn with_children<D>(self, children: D) -> Border<V, D, B> {
        Border {
            view: self.view,
            children,
            shown: self.shown,
            variation: self.variation,
        }
    }

    /// The same border, whose body shows only while `shown` says so, from the state: as Wicket's
    /// `getBodyContainer().setVisible`. A second takes the place of the first.
    pub fn body_visible_when<S, F>(self, shown: F) -> Border<V, C, F>
    where
        F: Fn(&S) -> bool + Send + Sync,
    {
        Border {
            view: self.view,
            children: self.children,
            shown,
            variation: self.variation,
        }
    }

    /// The same border in `variation` (#245): its template's form named in it, and those of its own components'
    /// templates, not of the body's.
    pub fn variation(mut self, variation: Variation) -> Self {
        self.variation = Some(variation);
        self
    }

    /// Calls `visit` with the border's own components whose markups are `markups`.
    fn visit_own<S>(
        &self,
        markups: impl Iterator<Item = &'static Markup>,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()>
    where
        V: Children<S>,
    {
        let _chosen = self.choose();
        for markup in markups {
            if let Some(component) = self.view.get(markup.id()) {
                visit(markup.id(), Child::borrowed(component, markup))?;
            }
        }
        Ok(())
    }

    /// Has the templates give their forms in the border's variation, if any, while the guard lives.
    fn choose(&self) -> Option<crate::markup::Chosen> {
        self.variation.as_ref().map(crate::markup::varying)
    }
}

impl<V, C, B> WithChildren for Border<V, C, B> {
    type Children = C;
}

impl<S, V, C, B> Component<S> for Border<V, C, B>
where
    V: BorderTemplate + Children<S>,
    C: Children<S>,
    B: Model<S, Value = bool>,
{
    fn deaf() -> bool {
        <V as Children<S>>::all_deaf() && <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <V as Children<S>>::all_deaf() && <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <V as Children<S>>::all_loadless() && <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <V as Children<S>>::all_loadless() && <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <V as Children<S>>::all_handleless() && <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <V as Children<S>>::all_handleless() && <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a border needs an element with a body, but {} has none",
                    markup.location()
                ),
            ));
        }
        let outer = crate::markup::variation();
        let _chosen = self.choose();
        let root = cx.template_root(V::markup())?;
        for own in root.children() {
            if let Some(inside) = markup.find(own.id()) {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "bails:id `{}` at {} is the border's too, at {}: a border and what is written inside it have \
                         ids of their own",
                        inside.id(),
                        inside.location(),
                        own.location()
                    ),
                ));
            }
        }
        cx.open_tag(markup);
        cx.render_border(root, &self.view, state, |cx| {
            if !self.shown.get(state) {
                return Ok(());
            }
            let _chosen = self.variation.as_ref().map(|_| crate::markup::varying_as(outer));
            cx.render_body(markup, &self.children, state)
        })?;
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if let Some(child) = child_of(markup, &self.children, id) {
            return Some(if self.shown.get(state) {
                child
            } else {
                Held::hidden(child)
            });
        }
        let _chosen = self.choose();
        let child = child_of(V::markup(), &self.view, id)?;
        Some(match &self.variation {
            Some(variation) => Held::varying(child, variation.clone()),
            None => child,
        })
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let root = {
            let _chosen = self.choose();
            V::markup()
        };
        let before = root.border_body().map_or(0, |at| ids(&root.body()[..at]));
        self.visit_own(root.children().take(before), visit)?;
        let shown = self.shown.get(state);
        for_each_child_of(markup, &self.children, &mut |id, child| {
            visit(id, if shown { child } else { Held::hidden(child) })
        })?;
        self.visit_own(root.children().skip(before), visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        let _chosen = self.choose();
        let own = V::markup().children();
        Some(own.chain(markup.children()).map(Markup::id).collect())
    }
}

/// How many ids `nodes` holds at their level, those inside its enclosures too.
fn ids(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            Node::Child(_) => 1,
            Node::Enclosure(enclosure) => ids(enclosure.body()),
            _ => 0,
        })
        .sum()
}
