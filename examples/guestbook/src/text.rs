//! A component that shows a text with arguments, which a template's `<bails:message>` cannot fill.

use bails::{Args, Component, Markup, RenderContext, Result};

/// Shows the text `key` of its component, in the page's language, with the arguments a function reads from the page:
/// `{ $count } entries`. It replaces its element's body, as a [`Label`](bails::Label) does.
pub struct Text<F> {
    key: &'static str,
    args: F,
}

impl<F> Text<F> {
    /// The text `key`, with the arguments `args` gives.
    pub fn new<S>(key: &'static str, args: F) -> Self
    where
        F: Fn(&S) -> Args + Send + Sync,
    {
        Self { key, args }
    }
}

impl<S, F> Component<S> for Text<F>
where
    F: Fn(&S) -> Args + Send + Sync,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = cx.text_with(self.key, &(self.args)(state))?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}
