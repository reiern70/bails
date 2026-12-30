//! The drop-down choice that writes its empty option itself (#1157): [`OptionalChoice`].

use std::borrow::Cow;
use std::collections::HashSet;
use std::future::ready;

use super::fields::{expect_element, render_select};
use super::{
    Checked, Checks, ChoiceGroups, ChoiceRenderer, DisabledValues, DisabledWhen, DisplayChoices, DropDownChoice, Field,
    FormPart, NeverDisabled, SortedByLabel, Unchecked, Ungrouped, ValidationError, arranged, default_message,
    option_groups::DisabledOrGrouped,
};
use crate::{Args, Binding, BoxFuture, Component, Markup, Model, PageContext, Place, RenderContext, Result};

/// The key of the text of the empty option.
const EMPTY: &str = "empty-choice";

/// A [`DropDownChoice`] of an `Option<T>` in the state whose choices, renderer and validators are of `T`, as Wicket's
/// (#1157): it writes the option of value `""`, which is `None`, before the choices.
///
/// The empty option's label is the field's text `empty-choice`, looked up as every text is
/// (`form-country-empty-choice`, then `empty-choice`), else Bails' own, «Choose one», which
/// [`form_texts`](super::FormTextsExt::form_texts) adds in each language. An optional field always offers the empty
/// option; a [required](Self::required) one only while none of its choices is chosen.
///
/// ```
/// use bails::{DropDownChoice, lens};
///
/// struct Address {
///     country: Option<String>,
/// }
///
/// let country = DropDownChoice::optional(lens!(Address => country), |_: &Address| {
///     vec!["Panamá".to_owned(), "España".to_owned()]
/// })
/// .required();
/// # fn of<C: bails::Component<Address>>(_: C) {}
/// # of(country);
/// ```
pub struct OptionalChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place, W = Unchecked, G = Ungrouped> {
    choice: DropDownChoice<L, M, R, D, K, W, G>,
}

impl<L, M, K> OptionalChoice<L, M, DisplayChoices, NeverDisabled, K> {
    /// A drop-down choice of the place `lens` points at, among the choices `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            choice: DropDownChoice::new(lens, choices),
        }
    }
}

impl<L, M, R, D, K, W, G> OptionalChoice<L, M, R, D, K, W, G> {
    /// The same drop-down choice, its choices shown by `renderer`, none by the value `""`.
    pub fn renderer<R2>(self, renderer: R2) -> OptionalChoice<L, M, R2, D, K, W, G> {
        OptionalChoice {
            choice: self.choice.renderer(renderer),
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first, and the choices of a group in it. What the field takes does not change.
    pub fn sorted_by_label(self) -> OptionalChoice<L, M, SortedByLabel<R>, D, K, W, G> {
        OptionalChoice {
            choice: self.choice.sorted_by_label(),
        }
    }

    /// The same drop-down choice, the choices `disabled` says, from the state, disabled: see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> OptionalChoice<L, M, R, D2, K, W, G> {
        OptionalChoice {
            choice: self.choice.disabled_when(disabled),
        }
    }

    /// The same drop-down choice, its choices in the `<optgroup>`s `groups` gives them: see [`ChoiceGroups`].
    pub fn groups<G2>(self, groups: G2) -> OptionalChoice<L, M, R, D, K, W, G2> {
        OptionalChoice {
            choice: self.choice.groups(groups),
        }
    }

    /// The same drop-down choice, which refuses the empty option.
    pub fn required(self) -> Self {
        Self {
            choice: self.choice.required(),
        }
    }

    /// The same drop-down choice, which also checks the choice with `validator`, after those it has. The first that
    /// fails gives the field's error. The empty option is not checked.
    pub fn validator<V>(self, validator: V) -> OptionalChoice<L, M, R, D, K, Checked<W, V>, G> {
        OptionalChoice {
            choice: self.choice.validator(validator),
        }
    }

    /// The value of the choice `state` holds.
    fn held<S, T>(&self, state: &S) -> Option<String>
    where
        L: Binding<S, K, Value = Option<T>>,
        R: ChoiceRenderer<T>,
    {
        self.choice
            .lens
            .read(state, |value| {
                value.as_ref().map(|value| self.choice.renderer.value(value))
            })
            .flatten()
    }

    /// Writes the choice whose option's value is the first of `input`, or none, into `state`.
    fn choose<S, T>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = Option<T>>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        D: DisabledWhen<S, T>,
        G: ChoiceGroups<T>,
        W: Checks<T>,
    {
        let field = &self.choice;
        let choices = field.choices.get(state);
        let disabled = DisabledOrGrouped(&field.disabled, &field.groups);
        let disabled = DisabledValues::of(&choices, state, &field.renderer, &disabled);
        let held = self.held(state);
        let Some(sent) = disabled.take_one(input, held.as_deref(), field.required || cx.is_required())? else {
            return Ok(());
        };
        let chosen = if sent.is_empty() {
            None
        } else {
            let choice = choices
                .into_iter()
                .find(|choice| field.renderer.value(choice) == sent)
                .ok_or_else(|| ValidationError::new("not-a-choice"))?;
            field.checks.check(&choice, cx)?;
            Some(choice)
        };
        field.lens.write(state, chosen);
        Ok(())
    }
}

/// The key of the text of the empty option of the choices inside the component that gives it, in place of
/// `empty-choice`, as a filter's «all» (#1390).
pub(crate) struct EmptyText(pub(crate) Cow<'static, str>);

/// The label of the empty option.
fn empty_label(cx: &RenderContext<'_>) -> Result<String> {
    if let Some(EmptyText(key)) = cx.given() {
        return cx.text(key);
    }
    if let Some(label) = cx.try_text(EMPTY)? {
        return Ok(label);
    }
    Ok(default_message(EMPTY, &Args::new())?.unwrap_or_default())
}

impl<S, L, M, R, D, T, K, W, G> Component<S> for OptionalChoice<L, M, R, D, K, W, G>
where
    L: Binding<S, K, Value = Option<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    G: ChoiceGroups<T>,
    W: Checks<T>,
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
        expect_element(markup, &["select"], "an OptionalChoice")?;
        let field = &self.choice;
        let choices = field.choices.get(state);
        let choices = arranged(choices, &field.renderer, |choice| field.groups.group(choice), cx);
        let disabled = DisabledOrGrouped(&field.disabled, &field.groups);
        let disabled = DisabledValues::of(&choices, state, &field.renderer, &disabled);
        // A value that is no choice any more shows none chosen, as the browser would choose the first.
        let chosen: HashSet<String> = disabled
            .shown_one(cx.input(), self.held(state))
            .into_iter()
            .filter(|chosen| choices.iter().any(|choice| field.renderer.value(choice) == *chosen))
            .collect();
        let empty = if (field.required || cx.is_required()) && !chosen.is_empty() {
            None
        } else {
            Some(empty_label(cx)?)
        };
        render_select(
            markup,
            cx,
            &choices,
            &chosen,
            &disabled,
            &field.renderer,
            &field.groups,
            field.required,
            empty.as_deref(),
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, M, R, D, T, K, W, G> Field<S> for OptionalChoice<L, M, R, D, K, W, G>
where
    L: Binding<S, K, Value = Option<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    G: ChoiceGroups<T>,
    W: Checks<T>,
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
        Box::pin(ready(self.choose(input, state, cx)))
    }
}
