//! The lists of choices (#945): [`ListChoice`], one of a list as a list box, and [`ListMultipleChoice`], several of a
//! list as a `<select multiple>`, as Wicket's.

use std::future::ready;

use super::fields::{expect_element, render_select};
use super::{
    CheckBoxMultipleChoice, ChoiceRenderer, DisabledValues, DisabledWhen, DisplayChoices, DropDownChoice, Field,
    FormPart, NeverDisabled, ValidationError,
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
pub struct ListChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place> {
    choice: DropDownChoice<L, M, R, D, K>,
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

impl<L, M, R, D, K> ListChoice<L, M, R, D, K> {
    /// The same list, its choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> ListChoice<L, M, R2, D, K> {
        ListChoice {
            choice: self.choice.renderer(renderer),
            rows: self.rows,
        }
    }

    /// The same list, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> ListChoice<L, M, R, D2, K> {
        ListChoice {
            choice: self.choice.disabled_when(disabled),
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
}

impl<S, L, M, R, D, T, K> Component<S> for ListChoice<L, M, R, D, K>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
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
}

impl<S, L, M, R, D, T, K> Field<S> for ListChoice<L, M, R, D, K>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choice.choose(input, state)))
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
pub struct ListMultipleChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place> {
    choice: CheckBoxMultipleChoice<L, M, R, D, K>,
    rows: Option<usize>,
}

impl<L, M, K> ListMultipleChoice<L, M, DisplayChoices, NeverDisabled, K> {
    /// A list of the collection `lens` points at, among the choices `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            choice: CheckBoxMultipleChoice::new(lens, choices),
            rows: None,
        }
    }
}

impl<L, M, R, D, K> ListMultipleChoice<L, M, R, D, K> {
    /// The same list, its choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> ListMultipleChoice<L, M, R2, D, K> {
        ListMultipleChoice {
            choice: self.choice.renderer(renderer),
            rows: self.rows,
        }
    }

    /// The same list, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> ListMultipleChoice<L, M, R, D2, K> {
        ListMultipleChoice {
            choice: self.choice.disabled_when(disabled),
            rows: self.rows,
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
}

impl<S, L, M, R, D, T, C, K> Component<S> for ListMultipleChoice<L, M, R, D, K>
where
    L: Binding<S, K, Value = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        expect_element(markup, &["select"], "a ListMultipleChoice")?;
        let choices = self.choice.choices.get(state);
        let disabled = DisabledValues::of(&choices, state, &self.choice.renderer, &self.choice.disabled);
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
            self.choice.required,
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, M, R, D, T, C, K> Field<S> for ListMultipleChoice<L, M, R, D, K>
where
    L: Binding<S, K, Value = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choice.choose(input, state)))
    }
}
