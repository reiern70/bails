//! The groups of choices (#211): [`RadioChoice`], one of a list as radio buttons, and [`CheckBoxMultipleChoice`],
//! several of a list as check boxes, as Wicket's.

use std::collections::HashSet;
use std::future::ready;
use std::marker::PhantomData;

use super::fields::{WRITTEN, control_name, expect_element};
use super::{
    Checked, Checks, ChoiceRenderer, DisabledValues, DisabledWhen, DisplayChoices, Field, FormPart, INVALID_CLASS,
    NeverDisabled, SortedByLabel, TagAttributes, Unchecked, ValidationError, arranged,
};
use crate::tag_attributes::Tag;
use crate::{Binding, BoxFuture, Component, HtmlWriter, Markup, Model, PageContext, Place, RenderContext, Result};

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
/// choice's label, or as its [`label_position`](Self::label_position) says. The `<legend>` of a `<fieldset>` goes
/// around it: `<fieldset><legend>Size</legend><div bails:id="size"></div></fieldset>`. [`ChoiceRenderer`] gives each
/// choice's value and label, as for a [`DropDownChoice`](super::DropDownChoice), and so do the conversion and the
/// messages: input that is none of the choices is the error `not-a-choice`, and a [required](Self::required) one
/// refuses no choice, or the choice of value `""`. A choice that may be left empty is an `Option`, with `None` among
/// the choices.
///
/// Required, the group gets `aria-required="true"`; with an error message, `aria-invalid="true"` and the class
/// `bails-invalid`; disabled, each button gets `disabled`, or the button of a choice alone, by
/// [`disabled_when`](Self::disabled_when). With [`on_update`](crate::ComponentExt::on_update) or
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
pub struct RadioChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place, W = Unchecked> {
    lens: L,
    choices: M,
    renderer: R,
    disabled: D,
    required: bool,
    position: LabelPosition,
    checks: W,
    _kind: PhantomData<fn() -> K>,
}

impl<L, M, K> RadioChoice<L, M, DisplayChoices, NeverDisabled, K> {
    /// Radio buttons of the place `lens` points at, one for each choice `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            choices,
            renderer: DisplayChoices,
            disabled: NeverDisabled,
            required: false,
            position: LabelPosition::default(),
            checks: Unchecked,
            _kind: PhantomData,
        }
    }
}

impl<L, M, R, D, K, W> RadioChoice<L, M, R, D, K, W> {
    /// The same radio buttons, their choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> RadioChoice<L, M, R2, D, K, W> {
        RadioChoice {
            lens: self.lens,
            choices: self.choices,
            renderer,
            disabled: self.disabled,
            required: self.required,
            position: self.position,
            checks: self.checks,
            _kind: PhantomData,
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first. What the field takes does not change.
    pub fn sorted_by_label(self) -> RadioChoice<L, M, SortedByLabel<R>, D, K, W> {
        RadioChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: SortedByLabel(self.renderer),
            disabled: self.disabled,
            required: self.required,
            position: self.position,
            checks: self.checks,
            _kind: PhantomData,
        }
    }

    /// The same radio buttons, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> RadioChoice<L, M, R, D2, K, W> {
        RadioChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: self.renderer,
            disabled,
            required: self.required,
            position: self.position,
            checks: self.checks,
            _kind: PhantomData,
        }
    }

    /// The same radio buttons, each label where `position` says (#464): after its control by default.
    pub fn label_position(mut self, position: LabelPosition) -> Self {
        self.position = position;
        self
    }

    /// The same radio buttons, which refuse no choice, and the choice of value `""`.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same radio buttons, which also check the choice with `validator` (#1148), after those they have. The first that fails
    /// gives the field's error. An empty choice is not checked: whether it may be is what
    /// [`required`](Self::required) says.
    pub fn validator<V>(self, validator: V) -> RadioChoice<L, M, R, D, K, Checked<W, V>> {
        RadioChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: self.renderer,
            disabled: self.disabled,
            required: self.required,
            position: self.position,
            checks: Checked(self.checks, validator),
            _kind: PhantomData,
        }
    }
}

impl<S, L, M, R, D, T, K, W> Component<S> for RadioChoice<L, M, R, D, K, W>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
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
        let choices = arranged(self.choices.get(state), &self.renderer, |_| (), cx);
        let disabled = DisabledValues::of(&choices, state, &self.renderer, &self.disabled);
        let held = self.lens.read(state, |value| self.renderer.value(value));
        let chosen = HashSet::from_iter(disabled.shown_one(cx.input(), held));
        render_group(
            markup,
            cx,
            &Group {
                what: "a RadioChoice",
                kind: "radio",
                role: "radiogroup",
                required: self.required || cx.is_required(),
                position: self.position,
            },
            choices.iter().map(|choice| (self.renderer.value(choice), choice)),
            &chosen,
            &disabled,
            &self.renderer,
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, M, R, D, T, K, W> Field<S> for RadioChoice<L, M, R, D, K, W>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    W: Checks<T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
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

impl<L, M, R, D, K, W> RadioChoice<L, M, R, D, K, W> {
    /// Writes the choice whose value is the first of `input` into `state`.
    fn choose<S, T>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = T>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        D: DisabledWhen<S, T>,
        W: Checks<T>,
    {
        let choices = self.choices.get(state);
        let disabled = DisabledValues::of(&choices, state, &self.renderer, &self.disabled);
        let held = self.lens.read(state, |value| self.renderer.value(value));
        let Some(sent) = disabled.take_one(input, held.as_deref(), self.required || cx.is_required())? else {
            return Ok(());
        };
        let choice = choices
            .into_iter()
            .find(|choice| self.renderer.value(choice) == sent)
            .ok_or_else(|| ValidationError::new("not-a-choice"))?;
        if !sent.is_empty() {
            self.checks.check(&choice, cx)?;
        }
        self.lens.write(state, choice);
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
pub struct CheckBoxMultipleChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place, W = Unchecked> {
    pub(super) lens: L,
    pub(super) choices: M,
    pub(super) renderer: R,
    pub(super) disabled: D,
    pub(super) required: bool,
    position: LabelPosition,
    checks: W,
    _kind: PhantomData<fn() -> K>,
}

impl<L, M, K> CheckBoxMultipleChoice<L, M, DisplayChoices, NeverDisabled, K> {
    /// Check boxes of the collection `lens` points at, one for each choice `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            choices,
            renderer: DisplayChoices,
            disabled: NeverDisabled,
            required: false,
            position: LabelPosition::default(),
            checks: Unchecked,
            _kind: PhantomData,
        }
    }
}

impl<L, M, R, D, K, W> CheckBoxMultipleChoice<L, M, R, D, K, W> {
    /// The same check boxes, their choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> CheckBoxMultipleChoice<L, M, R2, D, K, W> {
        CheckBoxMultipleChoice {
            lens: self.lens,
            choices: self.choices,
            renderer,
            disabled: self.disabled,
            required: self.required,
            position: self.position,
            checks: self.checks,
            _kind: PhantomData,
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first. What the field takes does not change.
    pub fn sorted_by_label(self) -> CheckBoxMultipleChoice<L, M, SortedByLabel<R>, D, K, W> {
        CheckBoxMultipleChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: SortedByLabel(self.renderer),
            disabled: self.disabled,
            required: self.required,
            position: self.position,
            checks: self.checks,
            _kind: PhantomData,
        }
    }

    /// The same check boxes, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> CheckBoxMultipleChoice<L, M, R, D2, K, W> {
        CheckBoxMultipleChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: self.renderer,
            disabled,
            required: self.required,
            position: self.position,
            checks: self.checks,
            _kind: PhantomData,
        }
    }

    /// The same check boxes, each label where `position` says (#464): after its control by default.
    pub fn label_position(mut self, position: LabelPosition) -> Self {
        self.position = position;
        self
    }

    /// The same check boxes, of which one at least must be checked.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same check boxes, which also check the choices with `validator` (#1148), after those they have. The first that fails
    /// gives the field's error. No choice at all is not checked: whether it may be is
    /// what [`required`](Self::required) says; [`Count`](super::Count) checks how many there are.
    pub fn validator<V>(self, validator: V) -> CheckBoxMultipleChoice<L, M, R, D, K, Checked<W, V>> {
        CheckBoxMultipleChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: self.renderer,
            disabled: self.disabled,
            required: self.required,
            position: self.position,
            checks: Checked(self.checks, validator),
            _kind: PhantomData,
        }
    }
}

impl<S, L, M, R, D, T, C, K, W> Component<S> for CheckBoxMultipleChoice<L, M, R, D, K, W>
where
    L: Binding<S, K, Value = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
    W: Checks<C>,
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
        let choices = arranged(self.choices.get(state), &self.renderer, |_| (), cx);
        let disabled = DisabledValues::of(&choices, state, &self.renderer, &self.disabled);
        let chosen = disabled.shown_several(cx.input(), self.held(state));
        render_group(
            markup,
            cx,
            &Group {
                what: "a CheckBoxMultipleChoice",
                kind: "checkbox",
                role: "group",
                required: false,
                position: self.position,
            },
            choices.iter().map(|choice| (self.renderer.value(choice), choice)),
            &chosen,
            &disabled,
            &self.renderer,
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, M, R, D, T, C, K, W> Field<S> for CheckBoxMultipleChoice<L, M, R, D, K, W>
where
    L: Binding<S, K, Value = C>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    C: FromIterator<T>,
    for<'c> &'c C: IntoIterator<Item = &'c T>,
    W: Checks<C>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state, &self.disabled, cx)))
    }
}

impl<L, M, R, D, K, W> CheckBoxMultipleChoice<L, M, R, D, K, W> {
    /// The values of the choices `state` holds.
    pub(super) fn held<S, T, C>(&self, state: &S) -> Vec<String>
    where
        L: Binding<S, K, Value = C>,
        R: ChoiceRenderer<T>,
        for<'c> &'c C: IntoIterator<Item = &'c T>,
    {
        self.lens
            .read(state, |chosen| {
                chosen.into_iter().map(|value| self.renderer.value(value)).collect()
            })
            .unwrap_or_default()
    }

    /// Writes the choices whose values `input` holds into `state`, in the order of the choices, those `disabled` says
    /// refused.
    pub(super) fn choose<S, T, C>(
        &self,
        input: &[String],
        state: &mut S,
        disabled: &impl DisabledWhen<S, T>,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = C>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        W: Checks<C>,
        C: FromIterator<T>,
        for<'c> &'c C: IntoIterator<Item = &'c T>,
    {
        let choices = self.choices.get(state);
        let disabled = DisabledValues::of(&choices, state, &self.renderer, disabled);
        let held = self.held(state);
        let taken = disabled.take_several(input.iter().map(String::as_str), &held)?;
        if taken.is_empty() && (self.required || cx.is_required()) {
            return Err(ValidationError::required());
        }
        let choices: Vec<(String, T)> = choices
            .into_iter()
            .map(|choice| (self.renderer.value(&choice), choice))
            .collect();
        let known: HashSet<&str> = choices.iter().map(|(value, _)| value.as_str()).collect();
        if !taken.is_subset(&known) {
            return Err(ValidationError::new("not-a-choice"));
        }
        let none = taken.is_empty();
        let chosen = choices
            .into_iter()
            .filter(|(value, _)| taken.contains(value.as_str()))
            .map(|(_, choice)| choice)
            .collect();
        if !none {
            self.checks.check(&chosen, cx)?;
        }
        self.lens.write(state, chosen);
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
    /// Where each choice's label goes.
    position: LabelPosition,
}

/// Where a [`RadioChoice`]'s or a [`CheckBoxMultipleChoice`]'s label of each choice goes, as Wicket's `LabelPosition`
/// (#464): beside its control, in a `<span class="bails-choice">` with it, the label's `for` naming the control; or
/// around it, the `<label class="bails-choice">` the choice's element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelPosition {
    /// `<span class="bails-choice"><label for="…">Text</label><input id="…"></span>`.
    Before,
    /// `<span class="bails-choice"><input id="…"><label for="…">Text</label></span>`, the default.
    #[default]
    After,
    /// `<label class="bails-choice">Text <input id="…"></label>`.
    WrapBefore,
    /// `<label class="bails-choice"><input id="…"> Text</label>`.
    WrapAfter,
}

/// Writes the group's element, `markup`'s, with a control and its label for each of `choices`, each a value and the
/// choice, checked when `chosen` holds its value.
fn render_group<'c, T: 'c, R: ChoiceRenderer<T>>(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    group: &Group,
    choices: impl Iterator<Item = (String, &'c T)>,
    chosen: &HashSet<String>,
    disabled: &DisabledValues,
    renderer: &R,
) -> Result<()> {
    expect_element(markup, &GROUP_ELEMENTS, group.what)?;
    let name = control_name(cx, markup)?;
    let id = cx.markup_id(markup).unwrap_or_default();
    let options: Vec<Shown> = choices
        .map(|(value, choice)| Shown {
            value,
            label: renderer.label(choice, cx),
            attributes: renderer.attributes(choice, cx),
            label_attributes: renderer.label_attributes(choice, cx),
        })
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
    for (index, choice) in options.iter().enumerate() {
        let control = Control {
            kind: group.kind,
            id: format!("{id}.{index}"),
            name: &name,
            checked: chosen.contains(&choice.value),
            enabled: enabled && !disabled.contains(&choice.value),
        };
        let wrapped = matches!(group.position, LabelPosition::WrapBefore | LabelPosition::WrapAfter);
        if wrapped {
            out.markup("<label");
            choice.label_attributes.write(&LABEL, Some(CHOICE_CLASS), out)?;
        } else {
            out.markup("<span");
            out.attribute("class", CHOICE_CLASS);
        }
        out.markup(">");
        match group.position {
            LabelPosition::Before => {
                write_label(out, &control, choice)?;
                write_control(out, &control, choice)?;
                out.markup("</span>");
            }
            LabelPosition::After => {
                write_control(out, &control, choice)?;
                write_label(out, &control, choice)?;
                out.markup("</span>");
            }
            LabelPosition::WrapBefore => {
                out.text(&choice.label);
                out.markup(" ");
                write_control(out, &control, choice)?;
                out.markup("</label>");
            }
            LabelPosition::WrapAfter => {
                write_control(out, &control, choice)?;
                out.markup(" ");
                out.text(&choice.label);
                out.markup("</label>");
            }
        }
    }
    cx.close_tag(markup);
    Ok(())
}

/// What a group shows of a choice.
struct Shown {
    value: String,
    label: String,
    attributes: TagAttributes,
    label_attributes: TagAttributes,
}

/// The `<input>` of a choice.
struct Control<'a> {
    kind: &'static str,
    id: String,
    name: &'a str,
    checked: bool,
    enabled: bool,
}

/// The radio button or check box of a choice.
const CONTROL: Tag = Tag {
    what: "a choice's control",
    element: "input",
    written: &WRITTEN,
};

/// The `<label>` of a choice.
const LABEL: Tag = Tag {
    what: "a choice's label",
    element: "label",
    written: &WRITTEN,
};

/// Writes the `<input>` of `choice`.
fn write_control(out: &mut HtmlWriter, control: &Control<'_>, choice: &Shown) -> Result<()> {
    out.markup("<input");
    out.attribute("type", control.kind);
    out.attribute("id", &control.id);
    out.attribute("name", control.name);
    out.attribute("value", &choice.value);
    if control.checked {
        out.markup(" checked");
    }
    if !control.enabled {
        out.markup(" disabled");
    }
    choice.attributes.write(&CONTROL, None, out)?;
    out.markup(">");
    Ok(())
}

/// Writes the `<label>` of `choice` beside its control.
fn write_label(out: &mut HtmlWriter, control: &Control<'_>, choice: &Shown) -> Result<()> {
    out.markup("<label");
    out.attribute("for", &control.id);
    choice.label_attributes.write(&LABEL, None, out)?;
    out.markup(">");
    out.text(&choice.label);
    out.markup("</label>");
    Ok(())
}
