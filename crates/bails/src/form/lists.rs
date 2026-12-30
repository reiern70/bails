//! The lists of choices (#945): [`ListChoice`], one of a list as a list box, and [`ListMultipleChoice`], several of a
//! list as a `<select multiple>`, as Wicket's.

use std::future::ready;

use super::fields::{expect_element, render_select};
use super::{
    CheckBoxMultipleChoice, Checked, Checks, ChoiceGroups, ChoiceRenderer, DisabledValues, DisabledWhen,
    DisplayChoices, DropDownChoice, Field, FormPart, NeverDisabled, SortedByLabel, Unchecked, Ungrouped,
    ValidationError, arranged, option_groups::DisabledOrGrouped,
};
use crate::{Binding, BoxFuture, Component, Markup, Model, PageContext, Place, RenderContext, Result};

/// The rows a [`ListChoice`] shows when neither the code nor the template says, as Wicket's.
const ROWS: usize = 8;

/// A list box: one choice of a list, as a `<select size="8">`, whose chosen one is a `T` in the state, through a lens,
/// as Wicket's `ListChoice` (#945).
///
/// It is a [`DropDownChoice`] that shows its choices in as many [rows](Self::rows) as said, or as the template's `size`
/// says, at least two, since a browser shows a drop-down choice for one. No option is chosen when the state's value is
/// none of the choices; left so, the state keeps its value, unless the list is [required](Self::required).
///
/// ```
/// use bails::{ListChoice, lens};
///
/// struct Order {
///     size: String,
/// }
///
/// let size = ListChoice::new(lens!(Order => size), |_: &Order| {
///     vec!["S".to_owned(), "M".to_owned(), "L".to_owned()]
/// })
/// .rows(3)
/// .required();
/// # fn of<C: bails::Component<Order>>(_: C) {}
/// # of(size);
/// ```
pub struct ListChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place, W = Unchecked, G = Ungrouped> {
    choice: DropDownChoice<L, M, R, D, K, W, G>,
    rows: Option<usize>,
}

impl<L, M, K> ListChoice<L, M, DisplayChoices, NeverDisabled, K> {
    /// A list box of the place `lens` points at, among the choices `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            choice: DropDownChoice::new(lens, choices),
            rows: None,
        }
    }
}

impl<L, M, R, D, K, W, G> ListChoice<L, M, R, D, K, W, G> {
    /// The same list, its choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> ListChoice<L, M, R2, D, K, W, G> {
        ListChoice {
            choice: self.choice.renderer(renderer),
            rows: self.rows,
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first, and the choices of a group in it. What the field takes does not change.
    pub fn sorted_by_label(self) -> ListChoice<L, M, SortedByLabel<R>, D, K, W, G> {
        ListChoice {
            choice: self.choice.sorted_by_label(),
            rows: self.rows,
        }
    }

    /// The same list, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> ListChoice<L, M, R, D2, K, W, G> {
        ListChoice {
            choice: self.choice.disabled_when(disabled),
            rows: self.rows,
        }
    }

    /// The same list, its choices in the `<optgroup>`s `groups` gives them, in place of those given before (#1156): see
    /// [`ChoiceGroups`].
    pub fn groups<G2>(self, groups: G2) -> ListChoice<L, M, R, D, K, W, G2> {
        ListChoice {
            choice: self.choice.groups(groups),
            rows: self.rows,
        }
    }

    /// The same list, showing `rows` rows: its `size`, over the one the template writes.
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = Some(rows);
        self
    }

    /// The same list, which refuses the option of value `""`, and no choice at all.
    pub fn required(mut self) -> Self {
        self.choice = self.choice.required();
        self
    }

    /// The same list box, which also checks the choice with `validator` (#1148), after those it has. The first that fails
    /// gives the field's error. An empty choice is not checked: whether it may be is what
    /// [`required`](Self::required) says.
    pub fn validator<V>(self, validator: V) -> ListChoice<L, M, R, D, K, Checked<W, V>, G> {
        ListChoice {
            choice: self.choice.validator(validator),
            rows: self.rows,
        }
    }
}

impl<S, L, M, R, D, T, K, W, G> Component<S> for ListChoice<L, M, R, D, K, W, G>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    W: Checks<T>,
    G: ChoiceGroups<T>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let written = || {
            let size = markup.element().and_then(|element| element.attribute("size"));
            size.and_then(|size| size.trim().parse().ok())
        };
        let rows = self.rows.or_else(written).unwrap_or(ROWS).max(2);
        cx.set_attribute("size", &rows.to_string());
        cx.remove_attribute("multiple");
        self.choice.render_as("a ListChoice", markup, state, cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, M, R, D, T, K, W, G> Field<S> for ListChoice<L, M, R, D, K, W, G>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    W: Checks<T>,
    G: ChoiceGroups<T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.choice.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.choice.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choice.choose(input, state, cx)))
    }
}

/// A list where several can be chosen: a `<select multiple>`, whose chosen options are a collection of `T`s in the
/// state, through a lens, as Wicket's `ListMultipleChoice` (#945): a `Vec<T>`, or any collection made from its items and
/// read by reference, as a `BTreeSet<T>`.
///
/// It takes what a [`CheckBoxMultipleChoice`] takes: the choices whose values the browser sent, in the order of the
/// choices, none twice; a value that is none of them is the error `not-a-choice`, and a [required](Self::required) one
/// refuses no choice. Its [rows](Self::rows) are those said, else the template's `size`, else the browser's.
///
/// With [`on_update`](crate::ComponentExt::on_update) or [`on_change`](crate::ComponentExt::on_change), the client
/// sends every chosen option: the whole value, as a submit.
///
/// ```
/// use bails::{ListMultipleChoice, lens};
///
/// struct Order {
///     toppings: Vec<String>,
/// }
///
/// let toppings = ListMultipleChoice::new(lens!(Order => toppings), |_: &Order| {
///     vec!["Cheese".to_owned(), "Olives".to_owned(), "Basil".to_owned()]
/// })
/// .rows(3);
/// # fn of<C: bails::Component<Order>>(_: C) {}
/// # of(toppings);
/// ```
pub struct ListMultipleChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place, W = Unchecked, G = Ungrouped> {
    choice: CheckBoxMultipleChoice<L, M, R, D, K, W>,
    rows: Option<usize>,
    groups: G,
}

impl<L, M, K> ListMultipleChoice<L, M, DisplayChoices, NeverDisabled, K> {
    /// A list of the collection `lens` points at, among the choices `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            choice: CheckBoxMultipleChoice::new(lens, choices),
            rows: None,
            groups: Ungrouped,
        }
    }
}

impl<L, M, R, D, K, W, G> ListMultipleChoice<L, M, R, D, K, W, G> {
    /// The same list, its choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> ListMultipleChoice<L, M, R2, D, K, W, G> {
        ListMultipleChoice {
            choice: self.choice.renderer(renderer),
            rows: self.rows,
            groups: self.groups,
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first, and the choices of a group in it. What the field takes does not change.
    pub fn sorted_by_label(self) -> ListMultipleChoice<L, M, SortedByLabel<R>, D, K, W, G> {
        ListMultipleChoice {
            choice: self.choice.sorted_by_label(),
            rows: self.rows,
            groups: self.groups,
        }
    }

    /// The same list, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> ListMultipleChoice<L, M, R, D2, K, W, G> {
        ListMultipleChoice {
            choice: self.choice.disabled_when(disabled),
            rows: self.rows,
            groups: self.groups,
        }
    }

    /// The same list, its choices in the `<optgroup>`s `groups` gives them, in place of those given before (#1156): see
    /// [`ChoiceGroups`].
    pub fn groups<G2>(self, groups: G2) -> ListMultipleChoice<L, M, R, D, K, W, G2> {
        ListMultipleChoice {
            choice: self.choice,
            rows: self.rows,
            groups,
        }
    }

    /// The same list, showing `rows` rows: its `size`, over the one the template writes.
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = Some(rows);
        self
    }

    /// The same list, of which one at least must be chosen.
    pub fn required(mut self) -> Self {
        self.choice = self.choice.required();
        self
    }

    /// The same list, which also checks the choices with `validator` (#1148), after those it has. The first that fails
    /// gives the field's error. No choice at all is not checked: whether it may be is
    /// what [`required`](Self::required) says; [`Count`](super::Count) checks how many there are.
    pub fn validator<V>(self, validator: V) -> ListMultipleChoice<L, M, R, D, K, Checked<W, V>, G> {
        ListMultipleChoice {
            choice: self.choice.validator(validator),
            rows: self.rows,
            groups: self.groups,
        }
    }
}

impl<S, L, M, R, D, T, C, K, W, G> Component<S> for ListMultipleChoice<L, M, R, D, K, W, G>
where
    L: Binding<S, K, Value = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
    W: Checks<C>,
    G: ChoiceGroups<T>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        expect_element(markup, &["select"], "a ListMultipleChoice")?;
        let choices = self.choice.choices.get(state);
        let choices = arranged(choices, &self.choice.renderer, |choice| self.groups.group(choice), cx);
        let disabled = DisabledOrGrouped(&self.choice.disabled, &self.groups);
        let disabled = DisabledValues::of(&choices, state, &self.choice.renderer, &disabled);
        let chosen = disabled.shown_several(cx.input(), self.choice.held(state));
        cx.set_flag("multiple");
        if let Some(rows) = self.rows {
            cx.set_attribute("size", &rows.max(1).to_string());
        }
        render_select(
            markup,
            cx,
            &choices,
            &chosen,
            &disabled,
            &self.choice.renderer,
            &self.groups,
            self.choice.required,
            None,
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, M, R, D, T, C, K, W, G> Field<S> for ListMultipleChoice<L, M, R, D, K, W, G>
where
    L: Binding<S, K, Value = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
    W: Checks<C>,
    G: ChoiceGroups<T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.choice.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.choice.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let disabled = DisabledOrGrouped(&self.choice.disabled, &self.groups);
        Box::pin(ready(self.choice.choose(input, state, &disabled, cx)))
    }
}
