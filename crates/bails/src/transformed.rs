//! Transformers (#1590): [`Transformed`], a component that rewrites the markup its body rendered, as Wicket's
//! `AbstractOutputTransformerContainer`.

use crate::component::{child_ids_of, child_of, for_each_child_of};
use crate::components::needs_body;
use crate::{Child, Children, Component, Markup, RenderContext, Result, TrustedHtml, WithChildren};

/// Renders its element, and in it what the application makes of the markup its body rendered, as Wicket's
/// `AbstractOutputTransformerContainer` (#1590): code coloured on the server, a class on every table of a text.
///
/// The function takes the state and the body's markup, with the nested ids filled from the children, and gives the
/// markup written in its place. The body's is escaped already, so it comes as [`TrustedHtml`]; a change of it is
/// [trusted](TrustedHtml::trust) again by the application, which answers for it: whatever it adds from the state it
/// escapes itself. An error fails the render.
///
/// The element, its attributes and its id are not the function's, and what the children ask of the page's head stays,
/// whatever it gives. It should keep the ids and the `data-bails-` attributes of the children, by which the page finds
/// them, and the comments of a body that holds a `<bails:head-items/>`.
///
/// An Ajax answer that updates it, or a component around it, transforms its body too. One that updates a component
/// inside it holds that component alone, as it rendered: update the transformer instead, where that matters.
///
/// In a document of XML ([`Document::render_xml`](crate::Document::render_xml)) it fails the render, as every
/// component that writes markup of its own does.
///
/// ```
/// use bails::{Component, Children, Transformed, TrustedHtml};
///
/// fn article<C: Children<()>>(children: C) -> impl Component<()> {
///     Transformed::new(children, |_: &(), body: TrustedHtml| {
///         Ok(TrustedHtml::trust(body.as_str().replace("<table>", "<table class=\"table\">")))
///     })
/// }
/// # let _ = article(());
/// ```
pub struct Transformed<C, F> {
    children: C,
    transform: F,
}

impl<C, F> Transformed<C, F> {
    /// A transformer of the body with `children`, `()` for one without components, by `transform`.
    pub fn new<S>(children: C, transform: F) -> Self
    where
        F: Fn(&S, TrustedHtml) -> Result<TrustedHtml> + Send + Sync,
    {
        Self { children, transform }
    }
}

impl<C, F> WithChildren for Transformed<C, F> {
    type Children = C;
}

impl<S, C, F> Component<S> for Transformed<C, F>
where
    C: Children<S>,
    F: Fn(&S, TrustedHtml) -> Result<TrustedHtml> + Send + Sync,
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
        needs_body(markup, "a Transformed")?;
        cx.open_tag(markup);
        let body = cx.capture(|cx| cx.render_body(markup, &self.children, state))?;
        let html = (self.transform)(state, body)?;
        cx.out().trusted(&html);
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
}
