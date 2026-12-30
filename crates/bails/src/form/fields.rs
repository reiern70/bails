//! The fields: [`TextField`], [`TextArea`], [`CheckBox`] and [`DropDownChoice`].

use std::collections::HashSet;
use std::fmt::Display;
use std::future::ready;
use std::marker::PhantomData;

use super::{
    Bounds, Checked, Checks, ChoiceGroup, ChoiceGroups, Constraint, Convert, Converter, DisabledValues, DisabledWhen,
    Field, FormPart, FormRules, INVALID_CLASS, LabelOrder, MessageText, NeverDisabled, OptionalChoice, RESERVED_NAMES,
    SortedByLabel, TagAttributes, TypeConverter, Unchecked, Ungrouped, ValidationError, Validator, WithAttributes,
    WithLabelAttributes, arranged, bounds, option_groups::DisabledOrGrouped,
};
use crate::tag_attributes::Tag;
use crate::{
    Binding, BoxFuture, Component, Error, ErrorKind, Markup, Model, PageContext, Place, RenderContext, Result,
};

/// Refuses an element other than those named `names`, for `what`, such as "a TextField".
pub(crate) fn expect_element(markup: &Markup, names: &[&str], what: &str) -> Result<()> {
    let element = markup.element().filter(|_| markup.has_tag());
    if element.is_some_and(|element| names.iter().any(|name| element.is(name))) {
        return Ok(());
    }
    let wanted: Vec<String> = names.iter().map(|name| format!("<{name}>")).collect();
    let found = element.map_or_else(
        || "no element of its own".to_owned(),
        |element| format!("<{}>", element.name()),
    );
    Err(Error::new(
        ErrorKind::Internal,
        format!(
            "{what} needs {}, but {} has {found}",
            wanted.join(" or "),
            markup.location()
        ),
    ))
}

/// The name of the form control of the component being rendered; an error when it is a name of the page's tokens.
pub(crate) fn control_name(cx: &RenderContext<'_>, markup: &Markup) -> Result<String> {
    let name = cx.field_name();
    if RESERVED_NAMES.contains(&name.as_str()) {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the form control at {} would be named `{name}`, the name of one of the page's tokens: give it \
                 another bails:id",
                markup.location()
            ),
        ));
    }
    Ok(name)
}

/// Marks the next element: `disabled`, `aria-required` and, with an error message, `aria-invalid` and the class.
pub(crate) fn mark(cx: &mut RenderContext<'_>, required: bool) {
    if !cx.is_enabled() {
        cx.set_flag("disabled");
    }
    if required || cx.is_required() {
        cx.set_attribute("aria-required", "true");
    }
    if cx.is_invalid() {
        cx.set_attribute("aria-invalid", "true");
        cx.append_attribute("class", INVALID_CLASS, " ");
    }
}

/// The most characters a [`TextField`] takes unless it [says another number](TextField::max_length) (#379).
pub const TEXT_FIELD_MAX_LENGTH: usize = 4096;

/// The most characters a [`TextArea`] takes unless it [says another number](TextArea::max_length) (#379).
pub const TEXT_AREA_MAX_LENGTH: usize = 16_384;

/// The types of `<input>` that take `maxlength`: those of text (#379).
const LIMITED_INPUTS: [&str; 6] = ["text", "search", "url", "tel", "email", "password"];

/// The spaces of its input a text input drops.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trim {
    /// Those around it.
    Around,
    /// Those of an input of nothing else, which is then empty.
    Blank,
    Nothing,
}

/// What a text field and a text area share: their lens, whether they are required, their validators, whether they
/// trim their input, what converts it, and the most characters they take.
struct TextInput<L, T, C = TypeConverter> {
    lens: L,
    required: bool,
    validators: Vec<Box<dyn Validator<T>>>,
    trim: Trim,
    converter: C,
    /// Whether the text is the one people type in the request's locale, which some inputs never send.
    localized: bool,
    max_length: usize,
    /// Whether the text is the type's own, not that of a converter given.
    own_text: bool,
}

impl<L, T> TextInput<L, T> {
    fn new(lens: L, trim: Trim, max_length: usize) -> Self {
        Self {
            lens,
            required: false,
            validators: Vec::new(),
            trim,
            converter: TypeConverter::default(),
            localized: false,
            max_length,
            own_text: true,
        }
    }
}

impl<L, T, C> TextInput<L, T, C> {
    /// The same input, converted by `converter`.
    fn converter<D>(self, converter: D) -> TextInput<L, T, D> {
        TextInput {
            lens: self.lens,
            required: self.required,
            validators: self.validators,
            trim: self.trim,
            converter,
            localized: false,
            max_length: self.max_length,
            own_text: false,
        }
    }

    /// The text the field shows: the input it was sent when its form refused it, else its value.
    fn text<S, K>(&self, state: &S, cx: &RenderContext<'_>) -> String
    where
        L: Binding<S, K, Value = T>,
        C: Converter<T>,
    {
        match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self
                .lens
                .read(state, |value| self.converter.write(value, cx))
                .unwrap_or_default(),
        }
    }

    /// What the form's rules ask of the place in the state (#1587).
    fn constraints<S, K>(&self, state: &S, cx: &RenderContext<'_>) -> Vec<Constraint>
    where
        L: Binding<S, K, Value = T>,
    {
        // A converter of the field's own may show the value in another unit, or as another text, than the rules'.
        cx.given::<FormRules>()
            .filter(|_| self.own_text)
            .and_then(|rules| Some(rules.of(&self.lens.bound_to(state)?)))
            .unwrap_or_default()
    }

    /// Writes the bounds of the validators and of `constraints` into the next element, whose value is `text` (#1159).
    fn write_bounds(&self, markup: &Markup, cx: &mut RenderContext<'_>, text: &str, constraints: &[Constraint])
    where
        C: Converter<T>,
    {
        let bounds: Vec<Bounds<String>> = self
            .validators
            .iter()
            .map(|validator| {
                let Bounds { min, max, step } = validator.bounds();
                Bounds {
                    min: min.map(|min| self.converter.write(&min, cx)),
                    max: max.map(|max| self.converter.write(&max, cx)),
                    // A converter of the field's own may show the value in another unit than the step's.
                    step: step.filter(|_| self.own_text),
                }
            })
            .chain(constraints.iter().map(Constraint::bounds))
            .collect();
        bounds::write(markup, cx, text, self.converter.whole(), bounds.into_iter());
    }

    /// Writes the lengths and the pattern of the text, and the lengths of `constraints`, into the next element (#1396).
    fn write_text_bounds(&self, markup: &Markup, cx: &mut RenderContext<'_>, constraints: &[Constraint]) {
        // A converter of the field's own may show a text of another length than the value's.
        let validators = self.validators.iter().filter(|_| self.own_text);
        let bounds = validators
            .map(|validator| validator.text_bounds())
            .chain(constraints.iter().map(Constraint::text_bounds));
        bounds::write_text(markup, cx, self.max_length, bounds);
    }

    fn update<S, K>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = T>,
        C: Converter<T>,
    {
        let sent = input.first().map_or("", String::as_str);
        let text = match self.trim {
            Trim::Around => sent.trim(),
            Trim::Blank if sent.trim().is_empty() => "",
            Trim::Blank | Trim::Nothing => sent,
        };
        if (self.required || cx.is_required()) && text.trim().is_empty() {
            return Err(ValidationError::required());
        }
        let value = if text.is_empty() {
            self.converter.empty().ok_or_else(ValidationError::required)?
        } else {
            let value = self.converter.read(text, cx)?;
            for validator in &self.validators {
                validator.validate_in(&value, cx)?;
            }
            value
        };
        self.lens.write(state, value);
        Ok(())
    }
}

/// A text field: an `<input>`, of any type that takes text (`text`, `number`, `date`, `email`), whose value is a `T`
/// in the state, through a lens, converted as [`Convert`] says.
///
/// It sets the element's `name` and `value`, `aria-required="true"` when it is [required](Self::required), and
/// `disabled` when it is disabled. Its input is trimmed, unless [`trim`](Self::trim) says otherwise. Empty input is
/// missing when the field is required, and else the type's [empty value](Convert::empty): the empty text, `None`; the
/// validators check only input that is there.
///
/// It takes at most [`TEXT_FIELD_MAX_LENGTH`] characters, 4 096, unless [`max_length`](Self::max_length) says
/// another number: longer input is refused with `too-long` before it is converted, and is not kept, so the field shows
/// empty with its message (#379). It writes the number as the element's `maxlength`, so the browser stops the user
/// first, on an `<input>` of text (no `type`, or `text`, `search`, `url`, `tel`, `email` or `password`); a smaller
/// `maxlength` in the template stays.
///
/// The bounds of its [`Range`](super::Range) and its step go to the element's `min`, `max` and `step` (#1159);
/// those of its [`Length`](super::Length) and its [`Pattern`](super::Pattern) to `maxlength`, `minlength` and `pattern`
/// (#1396).
///
/// Its text is that of HTML's inputs, `1234.5`, `2026-12-31`, whatever the request's language; a
/// [localized](Self::localized) field reads and writes it as people type it in the request's locale, `1234,5` and
/// `31/12/2026` in Spain.
///
/// ```
/// # use bails::{TextField, form::Range, lens};
/// # #[derive(Default)] struct Order { quantity: u32, note: Option<String> }
/// let quantity = TextField::new(lens!(Order => quantity)).required().validator(Range::between(1, 99));
/// let note = TextField::new(lens!(Order => note));
/// # fn of<C: bails::Component<Order>>(_: C) {}
/// # of(quantity);
/// # of(note);
/// ```
pub struct TextField<L, T, K = Place, C = TypeConverter> {
    input: TextInput<L, T, C>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, T, K> TextField<L, T, K> {
    /// A text field of the place `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            input: TextInput::new(lens, Trim::Around, TEXT_FIELD_MAX_LENGTH),
            _kind: PhantomData,
        }
    }
}

impl<L, T, K, C> TextField<L, T, K, C> {
    /// The same field, which takes at most `max` characters, in place of [`TEXT_FIELD_MAX_LENGTH`] (#379): a
    /// [`Length`](super::Length) validator checks a text's length as a rule of the application; this guards what the
    /// server takes at all, before conversion, of any type. A line break sent as CRLF counts as one character.
    ///
    /// ```
    /// # use bails::{TextField, lens};
    /// # #[derive(Default)] struct Key { pem: String }
    /// let pem = TextField::new(lens!(Key => pem)).max_length(8 * 1024);
    /// # fn of<C: bails::Component<Key>>(_: C) {}
    /// # of(pem);
    /// ```
    pub fn max_length(mut self, max: usize) -> Self {
        self.input.max_length = max;
        self
    }

    /// The same field, whose input is trimmed of the spaces around it, as by default, or kept as it was sent (#1165).
    /// Spaces alone are missing in a required field either way; an optional one that does not trim keeps them.
    ///
    /// ```
    /// # use bails::{TextField, lens};
    /// # #[derive(Default)] struct Csv { separator: String }
    /// let separator = TextField::new(lens!(Csv => separator)).trim(false);
    /// # fn of<C: bails::Component<Csv>>(_: C) {}
    /// # of(separator);
    /// ```
    pub fn trim(mut self, trim: bool) -> Self {
        self.input.trim = if trim { Trim::Around } else { Trim::Nothing };
        self
    }

    /// The same field, which must not be left empty: `required`.
    pub fn required(mut self) -> Self {
        self.input.required = true;
        self
    }

    /// The same field, which also checks its converted input with `validator`, after those it has. The first that
    /// fails gives the field's error.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.input.validators.push(Box::new(validator));
        self
    }

    /// The same field, whose text `converter` reads and writes in place of the type's [`Convert`] (#1085), as a length
    /// in the unit given around the field: see [`Converter`].
    pub fn converter<D: Converter<T>>(self, converter: D) -> TextField<L, T, K, D> {
        TextField {
            input: self.input.converter(converter),
            _kind: PhantomData,
        }
    }
}

impl<L, T, K> TextField<L, T, K> {
    /// The same field, which reads and writes its text as people type it in the request's locale (#244), with the
    /// value's [`Convert::from_text`] and [`Convert::to_text`]: `1234,5` and `31/12/2026` in Spain, `1234.5` and
    /// `12/31/2026` in Panama, as Wicket's converters do in the session's locale. A number is read strictly in the
    /// locale's convention, and written without group separators ([`Convert`] tells how).
    ///
    /// Its `<input>` is one of text: one whose `type` is `number`, `date`, `time`, `datetime-local`, `month`, `week`
    /// or `range` fails the render, since the browser sends those in a format of its own, whatever the locale. An
    /// `inputmode="decimal"` brings a phone's keyboard of numbers.
    ///
    /// ```
    /// # use bails::{TextField, lens};
    /// # #[derive(Default)] struct Product { price: Option<rust_decimal::Decimal> }
    /// let price = TextField::new(lens!(Product => price)).localized();
    /// # fn of<C: bails::Component<Product>>(_: C) {}
    /// # of(price);
    /// ```
    pub fn localized(mut self) -> Self {
        self.input.converter.localized = true;
        self.input.localized = true;
        self
    }
}

/// The types of `<input>` the browser sends in a format of its own, which a localized field cannot read.
const TYPED_INPUTS: [&str; 7] = ["number", "date", "time", "datetime-local", "month", "week", "range"];

impl<S, L, T, K, C> Component<S> for TextField<L, T, K, C>
where
    L: Binding<S, K, Value = T>,
    C: Converter<T>,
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
        expect_element(markup, &["input"], "a TextField")?;
        if self.input.localized {
            let kind = markup.element().and_then(|element| element.attribute("type"));
            if let Some(kind) = kind.filter(|kind| TYPED_INPUTS.iter().any(|typed| kind.eq_ignore_ascii_case(typed))) {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "a localized TextField reads the text people type in the request's locale, which an <input \
                         type=\"{kind}\"> never sends, but {} has one: give it type=\"text\"",
                        markup.location()
                    ),
                ));
            }
        }
        let name = control_name(cx, markup)?;
        let text = self.input.text(state, cx);
        let constraints = self.input.constraints(state, cx);
        cx.set_bails_attribute("name", &name);
        cx.set_attribute("value", &text);
        let kind = markup.element().and_then(|element| element.attribute("type"));
        if kind.is_none_or(|kind| LIMITED_INPUTS.iter().any(|limited| kind.eq_ignore_ascii_case(limited))) {
            self.input.write_text_bounds(markup, cx, &constraints);
        }
        self.input.write_bounds(markup, cx, &text, &constraints);
        mark(cx, self.input.required);
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, T, K, C> Field<S> for TextField<L, T, K, C>
where
    L: Binding<S, K, Value = T>,
    C: Converter<T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.input.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.input.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.input.update(input, state, cx)))
    }

    fn max_length(&self) -> Option<usize> {
        Some(self.input.max_length)
    }
}

/// A text area: a `<textarea>` whose text is a `T` in the state, through a lens, as a [`TextField`]'s is; its input
/// is not trimmed, unless [`trim`](Self::trim) says so.
///
/// It takes at most [`TEXT_AREA_MAX_LENGTH`] characters, 16 384, unless [`max_length`](Self::max_length) says another
/// number, and writes it as its `maxlength`, as a [`TextField`] does (#379). A text area that takes more needs a
/// larger [`state_limit`](crate::AppBuilder::state_limit) too, when its text goes into the page's state.
pub struct TextArea<L, T, K = Place, C = TypeConverter> {
    input: TextInput<L, T, C>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, T, K> TextArea<L, T, K> {
    /// A text area of the place `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            input: TextInput::new(lens, Trim::Nothing, TEXT_AREA_MAX_LENGTH),
            _kind: PhantomData,
        }
    }
}

impl<L, T, K, C> TextArea<L, T, K, C> {
    /// The same text area, which takes at most `max` characters, in place of [`TEXT_AREA_MAX_LENGTH`] (#379), a line
    /// break counting as one.
    pub fn max_length(mut self, max: usize) -> Self {
        self.input.max_length = max;
        self
    }

    /// The same area, whose input is kept as it was sent, as by default, or trimmed of the spaces around it (#1165).
    /// Spaces alone are missing in a required area either way; an optional one that does not trim keeps them.
    pub fn trim(mut self, trim: bool) -> Self {
        self.input.trim = if trim { Trim::Around } else { Trim::Nothing };
        self
    }

    /// The same text area, which must not be left empty, nor hold only spaces.
    pub fn required(mut self) -> Self {
        self.input.required = true;
        self
    }

    /// The same text area, which also checks its converted input with `validator`.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.input.validators.push(Box::new(validator));
        self
    }

    /// The same text area, whose text `converter` reads and writes, as [`TextField::converter`]'s.
    pub fn converter<D: Converter<T>>(self, converter: D) -> TextArea<L, T, K, D> {
        TextArea {
            input: self.input.converter(converter),
            _kind: PhantomData,
        }
    }
}

impl<S, L, T, K, C> Component<S> for TextArea<L, T, K, C>
where
    L: Binding<S, K, Value = T>,
    C: Converter<T>,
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
        expect_element(markup, &["textarea"], "a TextArea")?;
        let name = control_name(cx, markup)?;
        let text = self.input.text(state, cx);
        let constraints = self.input.constraints(state, cx);
        cx.set_bails_attribute("name", &name);
        self.input.write_text_bounds(markup, cx, &constraints);
        mark(cx, self.input.required);
        cx.open_tag(markup);
        // The browser drops a line break right after the start tag, so a text that starts with one gets another.
        if text.starts_with('\n') {
            cx.out().markup("\n");
        }
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, T, K, C> Field<S> for TextArea<L, T, K, C>
where
    L: Binding<S, K, Value = T>,
    C: Converter<T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.input.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.input.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.input.update(input, state, cx)))
    }

    fn max_length(&self) -> Option<usize> {
        Some(self.input.max_length)
    }
}

/// A password field: an `<input type="password">` whose value is a `T` in the state, through a lens, as a
/// [`TextField`]'s is (#495), which never writes it back into the page.
///
/// It writes an empty `value`, whatever the state holds; when its form refuses the submit, it keeps nothing of what
/// it was sent, and shows empty again, with its message, whose `$input` is empty too. It is required unless
/// [`optional`](Self::optional), and its input is not trimmed. It takes at most [`TEXT_FIELD_MAX_LENGTH`] characters,
/// or [`max_length`](Self::max_length)'s.
///
/// ```
/// # use bails::{PasswordField, form::Length, lens};
/// # #[derive(Default)] struct Signup { password: String }
/// let password = PasswordField::new(lens!(Signup => password)).validator(Length::min(12));
/// # fn of<C: bails::Component<Signup>>(_: C) {}
/// # of(password);
/// ```
pub struct PasswordField<L, T, K = Place> {
    input: TextInput<L, T>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, T, K> PasswordField<L, T, K> {
    /// A required password field of the place `lens` points at.
    pub fn new(lens: L) -> Self {
        let mut input = TextInput::new(lens, Trim::Blank, TEXT_FIELD_MAX_LENGTH);
        input.required = true;
        Self {
            input,
            _kind: PhantomData,
        }
    }

    /// The same field, which may be left empty: the type's [empty value](Convert::empty).
    pub fn optional(mut self) -> Self {
        self.input.required = false;
        self
    }

    /// The same field, which takes at most `max` characters, in place of [`TEXT_FIELD_MAX_LENGTH`].
    pub fn max_length(mut self, max: usize) -> Self {
        self.input.max_length = max;
        self
    }

    /// The same field, which also checks its converted input with `validator`.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.input.validators.push(Box::new(validator));
        self
    }
}

impl<S, L, T, K> Component<S> for PasswordField<L, T, K>
where
    L: Binding<S, K, Value = T>,
    T: Convert,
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
        expect_element(markup, &["input"], "a PasswordField")?;
        let kind = markup.element().and_then(|element| element.attribute("type"));
        if !kind.is_some_and(|kind| kind.eq_ignore_ascii_case("password")) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a PasswordField needs an <input type=\"password\">, but {} has another type",
                    markup.location()
                ),
            ));
        }
        let name = control_name(cx, markup)?;
        cx.set_bails_attribute("name", &name);
        let constraints = self.input.constraints(state, cx);
        cx.set_attribute("value", "");
        self.input.write_text_bounds(markup, cx, &constraints);
        mark(cx, self.input.required);
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, T, K> Field<S> for PasswordField<L, T, K>
where
    L: Binding<S, K, Value = T>,
    T: Convert,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.input.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.input.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.input.update(input, state, cx)))
    }

    fn max_length(&self) -> Option<usize> {
        Some(self.input.max_length)
    }

    fn keeps_input(&self) -> bool {
        false
    }
}

/// A check box: an `<input type="checkbox">` whose state is a `bool` in the state, through a lens.
///
/// It sets the element's `name`, and `checked` while it is checked. The browser sends a check box only when it is
/// checked, with any value; [required](Self::required), it must be checked, as "I accept the terms".
pub struct CheckBox<L, K = Place, W = Unchecked> {
    lens: L,
    required: bool,
    checks: W,
    _kind: PhantomData<fn() -> K>,
}

impl<L, K> CheckBox<L, K> {
    /// A check box of the `bool` `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            required: false,
            checks: Unchecked,
            _kind: PhantomData,
        }
    }
}

impl<L, K, W> CheckBox<L, K, W> {
    /// The same check box, which must be checked.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same check box, which also checks whether it is checked with `validator` (#1148), after those it has. The first that fails
    /// gives the field's error.
    pub fn validator<V>(self, validator: V) -> CheckBox<L, K, Checked<W, V>> {
        CheckBox {
            lens: self.lens,
            required: self.required,
            checks: Checked(self.checks, validator),
            _kind: PhantomData,
        }
    }
}

impl<S, L, K, W> Component<S> for CheckBox<L, K, W>
where
    L: Binding<S, K, Value = bool>,
    W: Checks<bool>,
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
        expect_element(markup, &["input"], "a CheckBox")?;
        let name = control_name(cx, markup)?;
        let checked = match cx.input() {
            Some(input) => !input.is_empty(),
            None => self.lens.read(state, |checked| *checked).unwrap_or(false),
        };
        cx.set_bails_attribute("name", &name);
        if checked {
            cx.set_flag("checked");
        } else {
            cx.remove_attribute("checked");
        }
        mark(cx, self.required);
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, K, W> Field<S> for CheckBox<L, K, W>
where
    L: Binding<S, K, Value = bool>,
    W: Checks<bool>,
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
        let checked = !input.is_empty();
        let result = if (self.required || cx.is_required()) && !checked {
            Err(ValidationError::required())
        } else {
            self.checks.check(&checked, cx).map(|()| {
                self.lens.write(state, checked);
            })
        };
        Box::pin(ready(result))
    }
}

/// How a [`DropDownChoice`] shows its choices: the value each option sends, which tells the choices apart, and the
/// label it shows.
///
/// [`DisplayChoices`] shows a choice as it displays; a pair of functions, the value's and the label's, is a renderer
/// too: `(|c: &Country| c.code.clone(), |c: &Country| c.name.clone())`. A renderer of its own can look the labels up
/// as texts, with [`RenderContext::text`].
pub trait ChoiceRenderer<T>: Send + Sync {
    /// The value of `choice`'s option, which the browser sends when it is chosen: unique among the choices.
    fn value(&self, choice: &T) -> String;

    /// The label of `choice`'s option, as the user sees it.
    fn label(&self, choice: &T, cx: &RenderContext<'_>) -> String;

    /// The classes and attributes of `choice`'s `<option>`, or of its radio button or check box, as Wicket's
    /// `setOptionAttributes` (#1581); none by default. The fields of Bails write them, besides their own: one of
    /// `value`, `selected`, `checked`, `disabled`, `name`, `id`, `type` and `for` fails the render.
    fn attributes(&self, _choice: &T, _cx: &RenderContext<'_>) -> TagAttributes {
        TagAttributes::new()
    }

    /// The classes and attributes of the `<label>` of `choice`'s radio button or check box (#1581), with the limits of
    /// [`attributes`](Self::attributes); none by default. An `<option>` has no label of its own.
    fn label_attributes(&self, _choice: &T, _cx: &RenderContext<'_>) -> TagAttributes {
        TagAttributes::new()
    }

    /// The same renderer, whose options, radio buttons or check boxes get the [`attributes`](Self::attributes) that
    /// `attributes` gives, in place of its own.
    ///
    /// ```
    /// use bails::form::{ChoiceRenderer, DisplayChoices, TagAttributes};
    /// use bails::{DropDownChoice, lens};
    ///
    /// # struct Order { size: String }
    /// let size = DropDownChoice::new(lens!(Order => size), |_: &Order| vec!["S".to_owned(), "XXL".to_owned()])
    ///     .renderer(DisplayChoices.with_attributes(|size: &String| {
    ///         TagAttributes::new()
    ///             .class_when("large", size.starts_with('X'))
    ///             .attribute("title", format!("Size {size}"))
    ///     }));
    /// # fn of<C: bails::Component<Order>>(_: C) {}
    /// # of(size);
    /// ```
    fn with_attributes<A>(self, attributes: A) -> WithAttributes<Self, A>
    where
        Self: Sized,
        A: Fn(&T) -> TagAttributes + Send + Sync,
    {
        WithAttributes::new(self, attributes)
    }

    /// The same renderer, whose radio buttons' or check boxes' labels get the
    /// [`label_attributes`](Self::label_attributes) that `attributes` gives, in place of its own.
    fn with_label_attributes<A>(self, attributes: A) -> WithLabelAttributes<Self, A>
    where
        Self: Sized,
        A: Fn(&T) -> TagAttributes + Send + Sync,
    {
        WithLabelAttributes::new(self, attributes)
    }

    /// What puts the choices in the order of their labels, if the field shows them so.
    #[doc(hidden)]
    fn label_order(&self) -> Option<LabelOrder> {
        None
    }
}

/// The `<option>` of a choice.
pub(super) const OPTION: Tag = Tag {
    what: "a choice's option",
    element: "option",
    written: &WRITTEN,
};

/// The attributes the fields write on their choices themselves, besides the `id`.
pub(super) const WRITTEN: [&str; 7] = ["value", "selected", "checked", "disabled", "name", "type", "for"];

/// Shows each choice as it displays, as its value and as its label.
#[derive(Clone, Copy, Debug, Default)]
pub struct DisplayChoices;

impl<T: Display> ChoiceRenderer<T> for DisplayChoices {
    fn value(&self, choice: &T) -> String {
        choice.to_string()
    }

    fn label(&self, choice: &T, _cx: &RenderContext<'_>) -> String {
        choice.to_string()
    }
}

impl<T, V, L> ChoiceRenderer<T> for (V, L)
where
    V: Fn(&T) -> String + Send + Sync,
    L: Fn(&T) -> String + Send + Sync,
{
    fn value(&self, choice: &T) -> String {
        (self.0)(choice)
    }

    fn label(&self, choice: &T, _cx: &RenderContext<'_>) -> String {
        (self.1)(choice)
    }
}

/// A drop-down choice: a `<select>` whose options are the choices a model gives, and whose chosen one is a `T` in the
/// state, through a lens.
///
/// It replaces the element's body with an `<option>` for each choice, the one equal to the state's value (by its
/// option's value) selected. Input that is none of the choices is the error `not-a-choice`. A choice that may be left
/// empty is an `Option`, with `None` among the choices as the option of value `""`: required, the field refuses it.
/// [`groups`](Self::groups) puts its choices into `<optgroup>`s. An [`optional`](Self::optional) one writes the empty
/// option itself.
///
/// ```
/// use bails::{DropDownChoice, lens};
///
/// #[derive(Clone, PartialEq)]
/// struct Country {
///     code: &'static str,
///     name: &'static str,
/// }
///
/// struct Address {
///     country: Option<Country>,
/// }
///
/// fn countries(_: &Address) -> Vec<Option<Country>> {
///     vec![None, Some(Country { code: "PA", name: "Panamá" }), Some(Country { code: "ES", name: "España" })]
/// }
///
/// let country = DropDownChoice::new(lens!(Address => country), countries)
///     .renderer((
///         |c: &Option<Country>| c.as_ref().map_or("", |c| c.code).to_owned(),
///         |c: &Option<Country>| c.as_ref().map_or("Choose one", |c| c.name).to_owned(),
///     ))
///     .required();
/// # fn of<C: bails::Component<Address>>(_: C) {}
/// # of(country);
/// ```
pub struct DropDownChoice<L, M, R = DisplayChoices, D = NeverDisabled, K = Place, W = Unchecked, G = Ungrouped> {
    pub(super) lens: L,
    pub(super) choices: M,
    pub(super) renderer: R,
    pub(super) disabled: D,
    pub(super) required: bool,
    pub(super) checks: W,
    pub(super) groups: G,
    _kind: PhantomData<fn() -> K>,
}

impl<L, M, K> DropDownChoice<L, M, DisplayChoices, NeverDisabled, K> {
    /// A drop-down choice of the place `lens` points at, among the choices `choices` gives, each shown as it
    /// displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            choices,
            renderer: DisplayChoices,
            disabled: NeverDisabled,
            required: false,
            checks: Unchecked,
            groups: Ungrouped,
            _kind: PhantomData,
        }
    }

    /// A drop-down choice of an `Option<T>` at the place `lens` points at, among the choices `choices` gives, of `T`,
    /// which writes the empty option itself (#1157): see [`OptionalChoice`].
    pub fn optional(lens: L, choices: M) -> OptionalChoice<L, M, DisplayChoices, NeverDisabled, K> {
        OptionalChoice::new(lens, choices)
    }
}

impl<L, M, R, D, K, W, G> DropDownChoice<L, M, R, D, K, W, G> {
    /// The same drop-down choice, its choices shown by `renderer`.
    pub fn renderer<R2>(self, renderer: R2) -> DropDownChoice<L, M, R2, D, K, W, G> {
        DropDownChoice {
            lens: self.lens,
            choices: self.choices,
            renderer,
            disabled: self.disabled,
            required: self.required,
            checks: self.checks,
            groups: self.groups,
            _kind: PhantomData,
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first, and the choices of a group in it. What the field takes does not change.
    pub fn sorted_by_label(self) -> DropDownChoice<L, M, SortedByLabel<R>, D, K, W, G> {
        DropDownChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: SortedByLabel(self.renderer),
            disabled: self.disabled,
            required: self.required,
            checks: self.checks,
            groups: self.groups,
            _kind: PhantomData,
        }
    }

    /// The same drop-down choice, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> DropDownChoice<L, M, R, D2, K, W, G> {
        DropDownChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: self.renderer,
            disabled,
            required: self.required,
            checks: self.checks,
            groups: self.groups,
            _kind: PhantomData,
        }
    }

    /// The same drop-down choice, its choices in the `<optgroup>`s `groups` gives them, in place of those given before
    /// (#1156): see [`ChoiceGroups`].
    ///
    /// ```
    /// use bails::form::ChoiceGroup;
    /// use bails::{DropDownChoice, lens};
    ///
    /// # struct Trip { to: String }
    /// let to = DropDownChoice::new(lens!(Trip => to), |_: &Trip| ["Lima", "Quito", "Oslo"].map(str::to_owned).to_vec())
    ///     .groups(|city: &String| {
    ///         Some(match city.as_str() {
    ///             "Oslo" => ChoiceGroup::new("Europe").disabled(),
    ///             _ => ChoiceGroup::new("America"),
    ///         })
    ///     });
    /// # fn of<C: bails::Component<Trip>>(_: C) {}
    /// # of(to);
    /// ```
    pub fn groups<G2>(self, groups: G2) -> DropDownChoice<L, M, R, D, K, W, G2> {
        DropDownChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: self.renderer,
            disabled: self.disabled,
            required: self.required,
            checks: self.checks,
            groups,
            _kind: PhantomData,
        }
    }

    /// The same drop-down choice, which refuses the option of value `""`, and no choice at all.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same drop-down choice, which also checks the choice with `validator` (#1148), after those it has. The first that fails
    /// gives the field's error. An empty choice is not checked: whether it may be is what
    /// [`required`](Self::required) says.
    pub fn validator<V>(self, validator: V) -> DropDownChoice<L, M, R, D, K, Checked<W, V>, G> {
        DropDownChoice {
            lens: self.lens,
            choices: self.choices,
            renderer: self.renderer,
            disabled: self.disabled,
            required: self.required,
            checks: Checked(self.checks, validator),
            groups: self.groups,
            _kind: PhantomData,
        }
    }
}

impl<S, L, M, R, D, T, K, W, G> Component<S> for DropDownChoice<L, M, R, D, K, W, G>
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
        self.render_as("a DropDownChoice", markup, state, cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, L, M, R, D, T, K, W, G> Field<S> for DropDownChoice<L, M, R, D, K, W, G>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledWhen<S, T>,
    W: Checks<T>,
    G: ChoiceGroups<T>,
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

/// Writes the `<select>` of `markup` with an `<option>` for each of `choices`, selected when `chosen` holds its value, in
/// the `<optgroup>`s of `groups`, after one of value `""` with the label `empty`, if any.
#[expect(
    clippy::too_many_arguments,
    reason = "what the fields of one choice and of several share"
)]
pub(super) fn render_select<T, R: ChoiceRenderer<T>>(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    choices: &[T],
    chosen: &HashSet<String>,
    disabled: &DisabledValues,
    renderer: &R,
    groups: &impl ChoiceGroups<T>,
    required: bool,
    empty: Option<&str>,
) -> Result<()> {
    let name = control_name(cx, markup)?;
    let mut options = Vec::with_capacity(choices.len());
    let mut last: Option<ChoiceGroup> = None;
    for choice in choices {
        let group = groups.group(choice);
        // The group that starts at the option: its label, none when the options are in no group from here on.
        let mut starts = None;
        if group != last {
            let label = match group.as_ref().map(|group| &group.label) {
                None => None,
                Some(MessageText::Plain(label)) => Some(label.clone()),
                Some(MessageText::Text(text)) => Some(cx.text_with(text.key(), text.args())?),
            };
            starts = Some(label.map(|label| (label, group.as_ref().is_some_and(|group| group.disabled))));
            last = group;
        }
        options.push((
            starts,
            renderer.value(choice),
            renderer.label(choice, cx),
            renderer.attributes(choice, cx),
        ));
    }
    cx.set_bails_attribute("name", &name);
    mark(cx, required);
    cx.open_tag(markup);
    let out = cx.out();
    if let Some(label) = empty {
        out.markup("<option value=\"\"");
        if chosen.iter().all(String::is_empty) {
            out.markup(" selected");
        }
        out.markup(">");
        out.text(label);
        out.markup("</option>");
    }
    let mut grouped = false;
    for (starts, value, label, attributes) in &options {
        if let Some(group) = starts {
            if std::mem::replace(&mut grouped, group.is_some()) {
                out.markup("</optgroup>");
            }
            if let Some((label, disabled)) = group {
                out.markup("<optgroup");
                out.attribute("label", label);
                if *disabled {
                    out.markup(" disabled");
                }
                out.markup(">");
            }
        }
        out.markup("<option");
        out.attribute("value", value);
        if chosen.contains(value) {
            out.markup(" selected");
        }
        if disabled.contains(value) {
            out.markup(" disabled");
        }
        attributes.write_option(out)?;
        out.markup(">");
        out.text(label);
        out.markup("</option>");
    }
    if grouped {
        out.markup("</optgroup>");
    }
    cx.close_tag(markup);
    Ok(())
}

impl<L, M, R, D, K, W, G> DropDownChoice<L, M, R, D, K, W, G> {
    /// Renders the `<select>`, of the component `what`, for the error of an element it does not take.
    pub(super) fn render_as<S, T>(
        &self,
        what: &str,
        markup: &Markup,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()>
    where
        L: Binding<S, K, Value = T>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        D: DisabledWhen<S, T>,
        G: ChoiceGroups<T>,
    {
        expect_element(markup, &["select"], what)?;
        let choices = self.choices.get(state);
        let choices = arranged(choices, &self.renderer, |choice| self.groups.group(choice), cx);
        let disabled = DisabledValues::of(
            &choices,
            state,
            &self.renderer,
            &DisabledOrGrouped(&self.disabled, &self.groups),
        );
        let held = self.lens.read(state, |value| self.renderer.value(value));
        let chosen = HashSet::from_iter(disabled.shown_one(cx.input(), held));
        render_select(
            markup,
            cx,
            &choices,
            &chosen,
            &disabled,
            &self.renderer,
            &self.groups,
            self.required,
            None,
        )
    }

    /// Writes the choice whose option's value is the first of `input` into `state`.
    pub(super) fn choose<S, T>(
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
        G: ChoiceGroups<T>,
        W: Checks<T>,
    {
        let choices = self.choices.get(state);
        let disabled = DisabledValues::of(
            &choices,
            state,
            &self.renderer,
            &DisabledOrGrouped(&self.disabled, &self.groups),
        );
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
