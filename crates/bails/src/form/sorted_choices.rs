//! Choices in the order of their labels (#1847): [`SortedByLabel`].

use super::{ChoiceRenderer, TagAttributes};
use crate::format::names;
use crate::{Language, RenderContext};

/// What puts labels in order: it gives their places, in the order a language has them.
#[doc(hidden)]
pub type LabelOrder = fn(&[String], &Language) -> Vec<usize>;

/// A renderer whose field shows its choices in the order of their labels, as the `sorted_by_label` of the fields, such as
/// [`DropDownChoice::sorted_by_label`](super::DropDownChoice::sorted_by_label), makes of the one it has.
#[derive(Clone, Copy, Debug, Default)]
pub struct SortedByLabel<R>(pub R);

impl<T, R: ChoiceRenderer<T>> ChoiceRenderer<T> for SortedByLabel<R> {
    fn value(&self, choice: &T) -> String {
        self.0.value(choice)
    }

    fn label(&self, choice: &T, cx: &RenderContext<'_>) -> String {
        self.0.label(choice, cx)
    }

    fn attributes(&self, choice: &T, cx: &RenderContext<'_>) -> TagAttributes {
        self.0.attributes(choice, cx)
    }

    fn label_attributes(&self, choice: &T, cx: &RenderContext<'_>) -> TagAttributes {
        self.0.label_attributes(choice, cx)
    }

    // The renderer gives the function, so a program that sorts no choices does not link ICU4X's data of the orders.
    fn label_order(&self) -> Option<LabelOrder> {
        Some(names::order)
    }
}

/// `choices` as a field shows them: in the order of their labels when `renderer` is a [`SortedByLabel`], the one of value `""`
/// first, and those next to each other in the same `group` among themselves; else as they are.
#[doc(hidden)]
pub fn arranged<T, G: PartialEq>(
    choices: Vec<T>,
    renderer: &impl ChoiceRenderer<T>,
    group: impl Fn(&T) -> G,
    cx: &RenderContext<'_>,
) -> Vec<T> {
    let Some(order) = renderer.label_order() else {
        return choices;
    };
    let mut runs: Vec<(G, Vec<T>)> = Vec::new();
    for choice in choices {
        let group = group(&choice);
        match runs.last_mut() {
            Some((last, run)) if *last == group => run.push(choice),
            _ => runs.push((group, vec![choice])),
        }
    }
    let mut arranged = Vec::new();
    for (_, run) in runs {
        let (empty, run): (Vec<T>, Vec<T>) = run.into_iter().partition(|choice| renderer.value(choice).is_empty());
        arranged.extend(empty);
        let labels: Vec<String> = run.iter().map(|choice| renderer.label(choice, cx)).collect();
        let mut run: Vec<Option<T>> = run.into_iter().map(Some).collect();
        arranged.extend(
            order(&labels, cx.language())
                .into_iter()
                .filter_map(|at| run[at].take()),
        );
    }
    arranged
}
