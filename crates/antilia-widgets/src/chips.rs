//! The chips (#64), rendered on the server (#229): a form field of several values, each shown as a chip with an x that
//! takes it out, typed in or chosen from a list. They are an [auto-complete](crate::autocomplete) of several choices
//! whose list is written into the page: the server writes the same markup, and the auto-complete's module searches the
//! list in the browser, without asking the server.
//!
//! Each value is a `T` that [`Convert`] reads, as a field's: a `String`, a number, a date, an application's own type;
//! its text is both what the form sends and its chip. [`suggestions`](Chips::suggestions) gives a list to choose from,
//! which the field shows as the user types, those that match first; [`only_suggestions`](Chips::only_suggestions)
//! refuses any other value, `not-a-choice`.
//!
//! # What the server writes
//!
//! The auto-complete's wrapper, `<div class="antilia-autocomplete antilia-autocomplete-multiple">`, with
//! `data-written`, and `data-free` unless the chips take only their suggestions, holds:
//!
//! - the template's `<input>`, the form control, with the values chosen, apart by commas;
//! - the field: a chip for each value, with an x that takes it out, and the box to type in, which has no name;
//! - the list, empty and hidden, and its status, which says that nothing matches;
//! - in a `<template>`, the parts the module copies, and the suggestions, each the text of an `<li>`, escaped: the
//!   module reads them as text, never as markup.
//!
//! # In the browser
//!
//! The module shows the suggestions that have the words typed, regardless of case and accents, in their order, the
//! parts that match marked, and none of those chosen; from no character on, as [`ChipsOptions::min_length`] has it
//! unless it says another number, all of them by ArrowDown in the empty box. Chips that take other values show what was
//! typed as the first of the list, and take it by Enter or a comma too; Enter sends no form with what was typed. A
//! choice becomes a chip, and the `<input>` holds the values as a JSON array, `["red","blue"]`, which the form sends.
//!
//! # Without the client
//!
//! A browser that runs no script shows the `<input>` itself, with the values apart by commas, as the field reads them
//! back: a value with a comma in it is then two.
//!
//! # What the server takes
//!
//! At most [`max_values`](Chips::max_values) values, [`DEFAULT_MAX_VALUES`] unless it says another number, else
//! `antilia-autocomplete-too-many`; each of at most [`MAX_VALUE`] characters, else `too-long`; then, for chips that
//! take only their suggestions, each one of them; and each converted and checked by the field's validators.
//!
//! Its texts are the auto-complete's (`antilia-autocomplete-…`, #89); [`configure`](Chips::configure) changes its
//! [`ChipsOptions`].

use std::future::ready;
use std::marker::PhantomData;

use bails::form::{Convert, Field, FormPart, TextBounds, ValidationError, Validator};
use bails::{Binding, BoxFuture, Component, Head, Markup, Model, PageContext, Place, RenderContext, Result};
use serde::{Deserialize, Serialize};

use crate::autocomplete::{self, ChoiceItem, DEFAULT_MAX_VALUES, Drawing, MAX_TERM, NO_ROWS, Source};
use crate::input::{self, Configure};

/// The most characters of a value the chips take: as many as the box to type in takes.
pub const MAX_VALUE: usize = MAX_TERM;

/// The most suggestions the list shows at once.
const SHOWN: usize = 50;

/// The options of the chips: the values chosen, the list to choose from, whether other values can be typed in, and
/// the texts of the auto-complete.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChipsOptions {
    /// The values chosen, each the text of its chip.
    #[serde(default)]
    pub chosen: Vec<String>,
    /// The values to choose from, shown as the user types: those whose text has the words typed, regardless of case
    /// and accents.
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// Whether a value can be typed in, one of no suggestion: the text typed is then the first suggestion.
    #[serde(default)]
    pub free: bool,
    /// The number of characters typed from which on suggestions are shown; 0, all of them by ArrowDown in the empty
    /// box, when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u32>,
    /// The text of the empty field: `antilia-autocomplete-placeholder`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// The text when nothing matches: `antilia-autocomplete-no-match`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_match: Option<String>,
    /// The label of the x of a chip, `{0}` standing for its text: `antilia-autocomplete-remove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove: Option<String>,
}

/// Chips: a form field whose value is a `Vec<T>` in the state, through a lens, each value converted as [`Convert`]
/// says and checked by the field's validators; see the [module](self).
///
/// [Required](Self::required), it refuses no value at all.
///
/// ```
/// use bails::form::Length;
/// use bails::lens;
/// use antilia_widgets::Chips;
///
/// struct Post {
///     tags: Vec<String>,
/// }
///
/// let tags = Chips::new(lens!(Post => tags))
///     .suggestions(|_: &Post| vec!["rust".to_owned(), "wicket".to_owned()])
///     .validator(Length::max(20))
///     .max_values(10)
///     .required();
/// # fn of<C: bails::Component<Post>>(_: C) {}
/// # of(tags);
/// ```
pub struct Chips<L, T, M = NoSuggestions, K = Place> {
    lens: L,
    suggestions: M,
    only_suggestions: bool,
    required: bool,
    max_values: usize,
    validators: Vec<Box<dyn Validator<T>>>,
    configure: Configure<ChipsOptions>,
    _kind: PhantomData<fn() -> K>,
}

/// No suggestions: every value is typed in.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoSuggestions;

impl<S: ?Sized> Model<S> for NoSuggestions {
    type Value = Vec<String>;

    fn get(&self, _state: &S) -> Vec<String> {
        Vec::new()
    }
}

impl<L, T, K> Chips<L, T, NoSuggestions, K> {
    /// Chips of the place `lens` points at, their values typed in.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            suggestions: NoSuggestions,
            only_suggestions: false,
            required: false,
            max_values: DEFAULT_MAX_VALUES,
            validators: Vec::new(),
            configure: None,
        }
    }
}

impl<L, T, M, K> Chips<L, T, M, K> {
    /// The same chips, which suggest the values `suggestions` gives, a `Vec<T>`, as the user types.
    pub fn suggestions<M2>(self, suggestions: M2) -> Chips<L, T, M2, K> {
        Chips {
            lens: self.lens,
            _kind: PhantomData,
            suggestions,
            only_suggestions: self.only_suggestions,
            required: self.required,
            max_values: self.max_values,
            validators: self.validators,
            configure: self.configure,
        }
    }

    /// The same chips, which take only their [suggestions](Self::suggestions): the field refuses any other value
    /// with `not-a-choice`, and the browser offers no other.
    pub fn only_suggestions(mut self) -> Self {
        self.only_suggestions = true;
        self
    }

    /// The same chips, which refuse no value at all.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same chips, which take at most `most` values, [`DEFAULT_MAX_VALUES`] unless this says another number: the
    /// field refuses more with `antilia-autocomplete-too-many`, and the browser adds no more.
    pub fn max_values(mut self, most: usize) -> Self {
        self.max_values = most;
        self
    }

    /// The same chips, each of whose values `validator` checks too, once it is converted. The box to type in takes no
    /// more characters than its [bounds](Validator::text_bounds) say, unless the chips take only their suggestions.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The same chips, whose options `configure` changes once they hold the values and the texts.
    pub fn configure(mut self, configure: impl Fn(&mut ChipsOptions) + Send + Sync + 'static) -> Self {
        self.configure = Some(Box::new(configure));
        self
    }
}

impl<L, T, M, K> Chips<L, T, M, K> {
    /// The most characters the box to type in takes: the validators' where it takes a value, [`MAX_TERM`] where it only
    /// searches the suggestions.
    fn most(&self, free: bool) -> usize {
        let validators = self.validators.iter().filter(|_| free);
        validators
            .filter_map(|validator| validator.text_bounds().max_length)
            .fold(MAX_TERM, usize::min)
    }

    /// The texts of the suggestions in `state`.
    fn suggested<S, U>(&self, state: &S) -> Vec<String>
    where
        M: Model<S, Value = Vec<U>>,
        U: Convert,
    {
        self.suggestions.get(state).iter().map(U::to_input).collect()
    }
}

impl<S, L, T, M, U, K> Component<S> for Chips<L, T, M, K>
where
    L: Binding<S, K, Value = Vec<T>>,
    T: Convert + Send + Sync,
    M: Model<S, Value = Vec<U>>,
    U: Convert,
{
    fn deaf() -> bool {
        true
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-control")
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
        input::expect_element(markup, &["input"], "a Chips")?;
        let name = input::control_name(cx, markup)?;
        let chosen = match cx.input() {
            Some(sent) => input::values_of(sent, true).unwrap_or_else(|_| sent.to_vec()),
            None => self
                .lens
                .read(state, |values| values.iter().map(T::to_input).collect())
                .unwrap_or_default(),
        };
        let mut options = ChipsOptions {
            chosen,
            suggestions: self.suggested(state),
            free: !self.only_suggestions,
            min_length: None,
            placeholder: Some(cx.text("antilia-autocomplete-placeholder")?),
            no_match: Some(cx.text("antilia-autocomplete-no-match")?),
            remove: Some(input::text_with_placeholder(
                cx,
                "antilia-autocomplete-remove",
                "choice",
            )?),
        };
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        let drawing = Drawing {
            name,
            value: options.chosen.join(", "),
            required: self.required || cx.is_required(),
            multiple: true,
            pick: false,
            search: false,
            source: Source::Written {
                suggestions: options.suggestions,
                free: options.free,
            },
            min_length: options.min_length.unwrap_or(0),
            max_length: self.most(options.free),
            bounds: TextBounds::default(),
            submit: false,
            tells: false,
            max: SHOWN,
            max_values: Some(self.max_values),
            highlight: true,
            placeholder: options.placeholder.unwrap_or_default(),
            no_match: options.no_match.unwrap_or_default(),
            searching: String::new(),
            remove: options.remove.unwrap_or_default(),
            chosen: options
                .chosen
                .into_iter()
                .map(|text| ChoiceItem {
                    id: text.clone(),
                    label: text,
                })
                .collect(),
            rows: &NO_ROWS,
        };
        autocomplete::draw(markup, &drawing, cx)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        autocomplete::styles(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, T, M, U, K> Field<S> for Chips<L, T, M, K>
where
    L: Binding<S, K, Value = Vec<T>>,
    T: Convert + Send + Sync,
    M: Model<S, Value = Vec<U>>,
    U: Convert,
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
        Box::pin(ready(self.take(input, state, cx)))
    }
}

impl<L, T, M, K> Chips<L, T, M, K> {
    /// Converts and checks each value of `input`, and writes them into `state`.
    fn take<S, U>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = Vec<T>>,
        T: Convert,
        M: Model<S, Value = Vec<U>>,
        U: Convert,
    {
        let texts = input::values_of(input, true)?;
        if texts.len() > self.max_values {
            return Err(input::too_many(self.max_values));
        }
        if texts.iter().any(|text| text.chars().count() > MAX_VALUE) {
            return Err(ValidationError::new("too-long").with("max", MAX_VALUE));
        }
        if texts.is_empty() && (self.required || cx.is_required()) {
            return Err(input::required());
        }
        if self.only_suggestions {
            let suggested = self.suggested(state);
            if texts.iter().any(|text| !suggested.contains(text)) {
                return Err(ValidationError::new("not-a-choice"));
            }
        }
        let mut values = Vec::with_capacity(texts.len());
        for text in &texts {
            let value = T::from_input(text)?;
            for validator in &self.validators {
                validator.validate_in(&value, cx)?;
            }
            values.push(value);
        }
        self.lens.write(state, values);
        Ok(())
    }
}
