//! The renderers of choices that give attributes to the options, the controls and the labels (#1581), as Wicket's
//! `setOptionAttributes`: [`WithAttributes`] and [`WithLabelAttributes`].

use super::{ChoiceRenderer, TagAttributes};
use crate::RenderContext;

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
}
