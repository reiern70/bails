//! The groups of choices (#211): [`RadioChoice`], one of a list as radio buttons, and [`CheckBoxMultipleChoice`],
//! several of a list as check boxes, as Wicket's.

use std::future::ready;

use super::fields::{control_name, expect_element};
use super::{ChoiceRenderer, DisplayChoices, Field, FormPart, INVALID_CLASS, ValidationError};
use crate::{BoxFuture, Component, Lens, Markup, Model, PageContext, RenderContext, Result};

/// The class of each choice of a group: its control and its label.
pub const CHOICE_CLASS: &str = "bails-choice";

/// The elements a group of choices takes.
const GROUP_ELEMENTS: [&str; 3] = ["div", "fieldset", "span"];

/// Radio buttons: one choice of a list, as `<input type="radio">`s sharing the field's name, whose chosen one is a `T`
/// in the state, through a lens, as Wicket's `RadioChoice` (#211).
///
/// Its element, a `<div>`, a `<fieldset>` or a `<span>`, gets `role="radiogroup"`, unless it has a role of its own,
/// and its body is replaced with a `<span class="bails-choice">` for each choice: its radio button, of the id
/// `<the element's id>.<n>`, the choice's value and checked when it is the state's, and its `<label for>`, the
/// choice's label. The `<legend>` of a `<fieldset>` goes around it: `<fieldset><legend>Size</legend><div
/// bails:id="size"></div></fieldset>`. [`ChoiceRenderer`] gives each choice's value and label, as for a
/// [`DropDownChoice`](super::DropDownChoice), and so do the conversion and the messages: input that is none of the
/// choices is the error `not-a-choice`, and a [required](Self::required) one refuses no choice, or the choice of value
/// `""`. A choice that may be left empty is an `Option`, with `None` among the choices.
///
/// Required, the group gets `aria-required="true"`; with an error message, `aria-invalid="true"` and the class
/// `bails-invalid`; disabled, each button gets `disabled`. With [`on_update`](crate::ComponentExt::on_update) or
/// [`on_change`](crate::ComponentExt::on_change), the button the user checks sends the event from the group.
///
/// ```
/// use bails::{RadioChoice, lens};
///
/// struct Order {
///     size: String,
/// }
///
/// let size = RadioChoice::new(lens!(Order => size), |_: &Order| {
///     vec!["S".to_owned(), "M".to_owned(), "L".to_owned()]
/// })
/// .required();
/// # fn of<C: bails::Component<Order>>(_: C) {}
/// # of(size);
/// ```
pub struct RadioChoice<L, M, R = DisplayChoices> {
    lens: L,
    choices: M,
    renderer: R,
    required: bool,
}

impl<L, M> RadioChoice<L, M> {
    /// Radio buttons of the place `lens` points at, one for each choice `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            choices,
            renderer: DisplayChoices,
            required: false,
        }
    }
}

impl<L, M, R> RadioChoice<L, M, R> {
    /// The same radio buttons, their choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> RadioChoice<L, M, R2> {
        RadioChoice {
            lens: self.lens,
            choices: self.choices,
            renderer,
            required: self.required,
        }
    }

    /// The same radio buttons, which refuse no choice, and the choice of value `""`.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
}

impl<S, L, M, R, T> Component<S> for RadioChoice<L, M, R>
where
    L: Lens<S, Target = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let chosen: Vec<String> = match cx.input() {
            Some(input) => input.iter().take(1).cloned().collect(),
            None => self
                .lens
                .get(state)
                .map(|value| self.renderer.value(value))
                .into_iter()
                .collect(),
        };
        let choices = self.choices.get(state);
        render_group(
            markup,
            cx,
            &Group {
                what: "a RadioChoice",
                kind: "radio",
                role: "radiogroup",
                required: self.required,
            },
            choices.iter().map(|choice| (self.renderer.value(choice), choice)),
            &chosen,
            &self.renderer,
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, M, R, T> Field<S> for RadioChoice<L, M, R>
where
    L: Lens<S, Target = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state)))
    }
}

impl<L, M, R> RadioChoice<L, M, R> {
    /// Writes the choice whose value is the first of `input` into `state`.
    fn choose<S, T>(&self, input: &[String], state: &mut S) -> std::result::Result<(), ValidationError>
    where
        L: Lens<S, Target = T>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
    {
        let Some(sent) = input.first() else {
            return if self.required {
                Err(ValidationError::required())
            } else {
                Ok(())
            };
        };
        if sent.is_empty() && self.required {
            return Err(ValidationError::required());
        }
        let choice = self
            .choices
            .get(state)
            .into_iter()
            .find(|choice| self.renderer.value(choice) == *sent)
            .ok_or_else(|| ValidationError::new("not-a-choice"))?;
        self.lens.set(state, choice);
        Ok(())
    }
}

/// Check boxes: several choices of a list, as `<input type="checkbox">`s sharing the field's name, whose chosen ones
/// are a collection of `T`s in the state, through a lens, as Wicket's `CheckBoxMultipleChoice` (#211): a `Vec<T>`, or
/// any collection made from its items and read by reference, as a `BTreeSet<T>`.
///
/// It renders as a [`RadioChoice`], with check boxes and `role="group"`, each checked when its choice is in the
/// collection. It writes the choices whose values the browser sent, in the order of the choices, none twice; a value
/// that is none of them is the error `not-a-choice`, and a [required](Self::required) one refuses no choice. The browser
/// sends no check box that is not checked, so a group left empty sends nothing.
///
/// With [`on_update`](crate::ComponentExt::on_update) or [`on_change`](crate::ComponentExt::on_change), the client
/// sends every box of the group that is checked, not only the one the user clicked: the whole value, as a submit.
///
/// ```
/// use bails::{CheckBoxMultipleChoice, lens};
///
/// struct Order {
///     toppings: Vec<String>,
/// }
///
/// let toppings = CheckBoxMultipleChoice::new(lens!(Order => toppings), |_: &Order| {
///     vec!["Cheese".to_owned(), "Olives".to_owned(), "Basil".to_owned()]
/// });
/// # fn of<C: bails::Component<Order>>(_: C) {}
/// # of(toppings);
/// ```
pub struct CheckBoxMultipleChoice<L, M, R = DisplayChoices> {
    lens: L,
    choices: M,
    renderer: R,
    required: bool,
}

impl<L, M> CheckBoxMultipleChoice<L, M> {
    /// Check boxes of the collection `lens` points at, one for each choice `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            choices,
            renderer: DisplayChoices,
            required: false,
        }
    }
}

impl<L, M, R> CheckBoxMultipleChoice<L, M, R> {
    /// The same check boxes, their choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> CheckBoxMultipleChoice<L, M, R2> {
        CheckBoxMultipleChoice {
            lens: self.lens,
            choices: self.choices,
            renderer,
            required: self.required,
        }
    }

    /// The same check boxes, of which one at least must be checked.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
}

impl<S, L, M, R, T, C> Component<S> for CheckBoxMultipleChoice<L, M, R>
where
    L: Lens<S, Target = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let chosen: Vec<String> = match cx.input() {
            Some(input) => input.to_vec(),
            None => self
                .lens
                .get(state)
                .map(|chosen| chosen.into_iter().map(|value| self.renderer.value(value)).collect())
                .unwrap_or_default(),
        };
        let choices = self.choices.get(state);
        render_group(
            markup,
            cx,
            &Group {
                what: "a CheckBoxMultipleChoice",
                kind: "checkbox",
                role: "group",
                required: false,
            },
            choices.iter().map(|choice| (self.renderer.value(choice), choice)),
            &chosen,
            &self.renderer,
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, M, R, T, C> Field<S> for CheckBoxMultipleChoice<L, M, R>
where
    L: Lens<S, Target = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state)))
    }
}

impl<L, M, R> CheckBoxMultipleChoice<L, M, R> {
    /// Writes the choices whose values `input` holds into `state`, in the order of the choices.
    fn choose<S, T, C>(&self, input: &[String], state: &mut S) -> std::result::Result<(), ValidationError>
    where
        L: Lens<S, Target = C>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        C: FromIterator<T>,
    {
        if input.is_empty() && self.required {
            return Err(ValidationError::required());
        }
        let choices: Vec<(String, T)> = self
            .choices
            .get(state)
            .into_iter()
            .map(|choice| (self.renderer.value(&choice), choice))
            .collect();
        if input.iter().any(|sent| choices.iter().all(|(value, _)| value != sent)) {
            return Err(ValidationError::new("not-a-choice"));
        }
        let chosen = choices
            .into_iter()
            .filter(|(value, _)| input.contains(value))
            .map(|(_, choice)| choice)
            .collect();
        self.lens.set(state, chosen);
        Ok(())
    }
}

/// What a group of choices writes, besides its choices.
struct Group {
    /// The component, for the error of an element it does not take.
    what: &'static str,
    /// The `type` of its controls.
    kind: &'static str,
    /// The element's role, unless it has one.
    role: &'static str,
    /// Whether it is marked `aria-required`.
    required: bool,
}

/// Writes the group's element, `markup`'s, with a control and its label for each of `choices`, each a value and the
/// choice, checked when `chosen` holds its value.
fn render_group<'c, T: 'c, R: ChoiceRenderer<T>>(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    group: &Group,
    choices: impl Iterator<Item = (String, &'c T)>,
    chosen: &[String],
    renderer: &R,
) -> Result<()> {
    expect_element(markup, &GROUP_ELEMENTS, group.what)?;
    let name = control_name(cx, markup)?;
    let id = cx.markup_id(markup).unwrap_or_default();
    let options: Vec<(String, String)> = choices
        .map(|(value, choice)| (value, renderer.label(choice, cx)))
        .collect();
    let has_role = markup
        .element()
        .is_some_and(|element| element.attribute("role").is_some());
    if !has_role {
        cx.set_attribute("role", group.role);
    }
    if group.required {
        cx.set_attribute("aria-required", "true");
    }
    if cx.is_invalid() {
        cx.set_attribute("aria-invalid", "true");
        cx.append_attribute("class", INVALID_CLASS, " ");
    }
    let enabled = cx.is_enabled();
    cx.open_tag(markup);
    let out = cx.out();
    for (index, (value, label)) in options.iter().enumerate() {
        let control = format!("{id}.{index}");
        out.markup("<span");
        out.attribute("class", CHOICE_CLASS);
        out.markup("><input");
        out.attribute("type", group.kind);
        out.attribute("id", &control);
        out.attribute("name", &name);
        out.attribute("value", value);
        if chosen.contains(value) {
            out.markup(" checked");
        }
        if !enabled {
            out.markup(" disabled");
        }
        out.markup("><label");
        out.attribute("for", &control);
        out.markup(">");
        out.text(label);
        out.markup("</label></span>");
    }
    cx.close_tag(markup);
    Ok(())
}
