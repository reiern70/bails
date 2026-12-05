//! The chips (#64): a form field of several values, each shown as a chip with an x that takes it out, typed in or
//! chosen from a list. `@antilia/core`'s auto-complete draws it, in its multiple mode, with the list searched in the
//! browser (`chips.ts`).
//!
//! Each value is a `T` that [`Convert`] reads, as a field's: a `String`, a number, a date, an application's own type;
//! its text is both what the form sends and its chip. [`suggestions`](Chips::suggestions) gives a list to choose from,
//! which the field shows as the user types, those that match first; [`only_suggestions`](Chips::only_suggestions)
//! refuses any other value, `not-a-choice`.
//!
//! The `<input>` stays in the page, hidden, and holds the values as a JSON array, `["red","blue"]`, which the form
//! sends. A page without the widget's script shows the template's `<input>` as it is, with the values apart by commas,
//! as the field reads them back: a value with a comma in it is then two.
//!
//! Its texts are the auto-complete's (`antilia-autocomplete-…`, #89); [`configure`](Chips::configure) changes its
//! [`ChipsOptions`].

use std::future::ready;

use bails::form::{Convert, Field, FormPart, ValidationError, Validator};
use bails::{BoxFuture, Component, Head, Lens, Markup, Model, PageContext, RenderContext, Result};
use serde::{Deserialize, Serialize};

use crate::input::{self, Configure, Control, wrapper};
use crate::{Widget, assets};

/// The wrapper the chips draw in: the auto-complete's.
static WRAPPER: Markup = wrapper!("antilia-autocomplete");

/// The chips as a [`Widget`]: `data-antilia="chips"`.
struct ChipsWidget;

impl Widget for ChipsWidget {
    const NAME: &'static str = "chips";
    type Options = ChipsOptions;

    fn script() -> &'static bails::asset::Asset {
        &assets::CHIPS_JS
    }

    fn styles() -> Vec<&'static bails::asset::Asset> {
        vec![&assets::LOOK_CSS, &assets::CHIPS_CSS]
    }
}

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
    /// The number of characters typed from which on suggestions are shown; 0, all of them as the field gets the
    /// focus, when `None`.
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
/// use bails_widgets::Chips;
///
/// struct Post {
///     tags: Vec<String>,
/// }
///
/// let tags = Chips::new(lens!(Post => tags))
///     .suggestions(|_: &Post| vec!["rust".to_owned(), "wicket".to_owned()])
///     .validator(Length::max(20))
///     .required();
/// # fn of<C: bails::Component<Post>>(_: C) {}
/// # of(tags);
/// ```
pub struct Chips<L, T, M = NoSuggestions> {
    lens: L,
    suggestions: M,
    only_suggestions: bool,
    required: bool,
    validators: Vec<Box<dyn Validator<T>>>,
    configure: Configure<ChipsOptions>,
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

impl<L, T> Chips<L, T> {
    /// Chips of the place `lens` points at, their values typed in.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            suggestions: NoSuggestions,
            only_suggestions: false,
            required: false,
            validators: Vec::new(),
            configure: None,
        }
    }
}

impl<L, T, M> Chips<L, T, M> {
    /// The same chips, which suggest the values `suggestions` gives, a `Vec<T>`, as the user types.
    pub fn suggestions<M2>(self, suggestions: M2) -> Chips<L, T, M2> {
        Chips {
            lens: self.lens,
            suggestions,
            only_suggestions: self.only_suggestions,
            required: self.required,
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

    /// The same chips, each of whose values `validator` checks too, once it is converted.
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

impl<L, T, M> Chips<L, T, M> {
    /// The texts of the suggestions in `state`.
    fn suggested<S, U>(&self, state: &S) -> Vec<String>
    where
        M: Model<S, Value = Vec<U>>,
        U: Convert,
    {
        self.suggestions.get(state).iter().map(U::to_input).collect()
    }
}

impl<S, L, T, M, U> Component<S> for Chips<L, T, M>
where
    L: Lens<S, Target = Vec<T>>,
    T: Convert + Send + Sync,
    M: Model<S, Value = Vec<U>>,
    U: Convert,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["input"], "a Chips")?;
        let name = input::control_name(cx, markup)?;
        let chosen = match cx.input() {
            Some(sent) => input::values_of(sent, true).unwrap_or_else(|_| sent.to_vec()),
            None => self
                .lens
                .get(state)
                .map(|values| values.iter().map(T::to_input).collect())
                .unwrap_or_default(),
        };
        let mut options = ChipsOptions {
            chosen: chosen.clone(),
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
        let value = chosen.join(", ");
        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: Some(&value),
            attributes: &[],
            flags: &[],
            content: "",
        };
        input::open::<ChipsWidget>(cx, markup, &WRAPPER, &options, &control)?;
        input::close(cx, markup, &WRAPPER);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<ChipsWidget>(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, T, M, U> Field<S> for Chips<L, T, M>
where
    L: Lens<S, Target = Vec<T>>,
    T: Convert + Send + Sync,
    M: Model<S, Value = Vec<U>>,
    U: Convert,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.take(input, state)))
    }
}

impl<L, T, M> Chips<L, T, M> {
    /// Converts and checks each value of `input`, and writes them into `state`.
    fn take<S, U>(&self, input: &[String], state: &mut S) -> std::result::Result<(), ValidationError>
    where
        L: Lens<S, Target = Vec<T>>,
        T: Convert,
        M: Model<S, Value = Vec<U>>,
        U: Convert,
    {
        let texts = input::values_of(input, true)?;
        if texts.is_empty() && self.required {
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
                validator.validate(&value)?;
            }
            values.push(value);
        }
        self.lens.set(state, values);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_are_written_as_the_browser_side_reads_them() {
        let options = ChipsOptions {
            chosen: vec!["rust".into()],
            suggestions: vec!["rust".into(), "wicket".into()],
            free: true,
            no_match: Some("No matches".into()),
            ..ChipsOptions::default()
        };

        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"chosen":["rust"],"suggestions":["rust","wicket"],"free":true,"noMatch":"No matches"}"#
        );
    }
}
