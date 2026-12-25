use bails::markup::ElementKind;
use bails::{Component, Error, ErrorKind, Head, Markup, Model, RenderContext, Result};

use super::{CleanHtml, HtmlSanitizer, RichTextPolicy, highlight_html};
use crate::{Look, Part, assets};

/// A saved rich text shown as a page shows it, cleaned by its sanitizer each time, drawn by Advanced Widgets' style
/// sheet.
///
/// ```
/// use antilia_widgets::rich_text::{RichTextPolicy, RichTextView};
///
/// struct Article {
///     body: String,
/// }
///
/// let view = RichTextView::new(|article: &Article| article.body.clone(), RichTextPolicy::all());
/// # let _ = view;
/// ```
pub struct RichTextView<M, Z = RichTextPolicy> {
    html: M,
    sanitizer: Z,
    highlighted: bool,
}

impl<M, Z> RichTextView<M, Z> {
    /// A view of the HTML `html` reads from the page state, cleaned by `sanitizer`.
    pub fn new(html: M, sanitizer: Z) -> Self {
        Self {
            html,
            sanitizer,
            highlighted: false,
        }
    }

    /// The view with its blocks of code in a language highlighted, in the colors of the code editor, as an editor of
    /// [`highlight_code`](super::RichTextEditorOptions::highlight_code) shows them.
    pub fn highlighted(mut self) -> Self {
        self.highlighted = true;
        self
    }
}

impl<S, M, Z> Component<S> for RichTextView<M, Z>
where
    M: Model<S, Value = String>,
    Z: HtmlSanitizer,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let holds = markup
            .element()
            .is_some_and(|element| matches!(element.kind(), ElementKind::Normal | ElementKind::SelfClosing));
        if !holds {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a RichTextView's element holds the text, as a <div> does",
                    markup.location()
                ),
            ));
        }
        let cleaned = self.sanitizer.clean(&self.html.get(state));
        let class = Look::around(cx).classes(&[Part::RICH_TEXT_VIEW]);
        cx.append_attribute("class", &class, " ");
        cx.open_tag(markup);
        if self.highlighted {
            cx.out()
                .trusted(&CleanHtml::trust(highlight_html(cleaned.html.as_str())).trusted());
        } else {
            cx.out().trusted(&cleaned.html.trusted());
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(assets::THEMES_CSS.url());
        head.style(assets::RICH_TEXT_EDITOR_CSS.url());
        if self.highlighted {
            head.style(assets::CODE_EDITOR_CSS.url());
        }
        Ok(())
    }
}

impl<M, Z> std::fmt::Debug for RichTextView<M, Z> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RichTextView").finish_non_exhaustive()
    }
}
