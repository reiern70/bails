//! The renderers of choices that give attributes to the options, the controls and the labels (#1581), as Wicket's
//! `setOptionAttributes`: [`WithAttributes`] and [`WithLabelAttributes`].

use super::fields::OPTION;
use super::{ChoiceRenderer, LabelOrder, TagAttributes};
use crate::{HtmlWriter, RenderContext, Result};

/// The attributes of a choice that also suit an element shown in place of its `<option>`.
const SHOWN: [&str; 3] = ["title", "lang", "dir"];

impl TagAttributes {
    /// Writes them into the start tag of a choice's `<option>`, for a component that writes its options itself (#1649).
    /// It fails on the attributes [`ChoiceRenderer::attributes`] may not give, so nothing it writes is code or takes the
    /// place of the component's own `value`, `selected` or `disabled`.
    ///
    /// ```
    /// use bails::HtmlWriter;
    /// use bails::form::TagAttributes;
    ///
    /// let mut out = HtmlWriter::new();
    /// out.markup("<option");
    /// TagAttributes::new().attribute("title", "<L>").write_option(&mut out)?;
    /// out.markup(">");
    /// assert_eq!(out.into_string(), "<option title=\"&lt;L&gt;\">");
    /// # Ok::<(), bails::Error>(())
    /// ```
    pub fn write_option(&self, out: &mut HtmlWriter) -> Result<()> {
        self.write(&OPTION, None, out)
    }

    /// Writes into the start tag of the element a component shows in place of a choice's `<option>` (#1649) the
    /// component's own classes, `class`, then these, and of the attributes `title`, `lang` and `dir`: the others are of
    /// the `<option>` alone.
    pub fn write_shown(&self, class: &str, out: &mut HtmlWriter) {
        out.attribute("class", &self.classes_after(Some(class)));
        for (name, value) in self.named(&SHOWN) {
            out.attribute(name, value);
        }
    }
}

/// A renderer whose options, radio buttons or check boxes get attributes from the choice:
/// [`ChoiceRenderer::with_attributes`].
#[derive(Clone, Copy, Debug)]
pub struct WithAttributes<R, A> {
    renderer: R,
    attributes: A,
}

impl<R, A> WithAttributes<R, A> {
    pub(super) fn new(renderer: R, attributes: A) -> Self {
        Self { renderer, attributes }
    }
}

impl<T, R, A> ChoiceRenderer<T> for WithAttributes<R, A>
where
    R: ChoiceRenderer<T>,
    A: Fn(&T) -> TagAttributes + Send + Sync,
{
    fn value(&self, choice: &T) -> String {
        self.renderer.value(choice)
    }

    fn label(&self, choice: &T, cx: &RenderContext<'_>) -> String {
        self.renderer.label(choice, cx)
    }

    fn attributes(&self, choice: &T, _cx: &RenderContext<'_>) -> TagAttributes {
        (self.attributes)(choice)
    }

    fn label_attributes(&self, choice: &T, cx: &RenderContext<'_>) -> TagAttributes {
        self.renderer.label_attributes(choice, cx)
    }

    fn label_order(&self) -> Option<LabelOrder> {
        self.renderer.label_order()
    }
}

/// A renderer whose radio buttons' or check boxes' labels get attributes from the choice:
/// [`ChoiceRenderer::with_label_attributes`].
#[derive(Clone, Copy, Debug)]
pub struct WithLabelAttributes<R, A> {
    renderer: R,
    attributes: A,
}

impl<R, A> WithLabelAttributes<R, A> {
    pub(super) fn new(renderer: R, attributes: A) -> Self {
        Self { renderer, attributes }
    }
}

impl<T, R, A> ChoiceRenderer<T> for WithLabelAttributes<R, A>
where
    R: ChoiceRenderer<T>,
    A: Fn(&T) -> TagAttributes + Send + Sync,
{
    fn value(&self, choice: &T) -> String {
        self.renderer.value(choice)
    }

    fn label(&self, choice: &T, cx: &RenderContext<'_>) -> String {
        self.renderer.label(choice, cx)
    }

    fn attributes(&self, choice: &T, cx: &RenderContext<'_>) -> TagAttributes {
        self.renderer.attributes(choice, cx)
    }

    fn label_attributes(&self, choice: &T, _cx: &RenderContext<'_>) -> TagAttributes {
        (self.attributes)(choice)
    }

    fn label_order(&self) -> Option<LabelOrder> {
        self.renderer.label_order()
    }
}
