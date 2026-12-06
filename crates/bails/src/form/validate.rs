//! Validation: why a field's input is refused ([`ValidationError`]), the [`Validator`]s of fields and forms, the
//! built-in ones, and their default messages.

use std::borrow::Cow;
use std::sync::LazyLock;

use crate::text::Scope;
use crate::{Arg, Args, ComponentPath, Language, Result, Texts};

/// The default messages of the built-in validators and converters, and of the file fields (#177), in English, as
/// Fluent: what a field shows when the application's texts have no text of the key.
pub(crate) const DEFAULT_MESSAGES: &str = concat!(
    "\
required = { $label } is required.
not-a-number = { $label } must be a number.
not-an-integer = { $label } must be a whole number.
not-a-date = { $label } must be a date, such as 2026-12-31.
not-a-time = { $label } must be a time, such as 14:30.
not-a-date-time = { $label } must be a date and a time, such as 2026-12-31T14:30.
not-a-choice = { $label } must be one of the choices.
too-short = { $label } must be at least { $min } { $min ->
    [one] character
   *[other] characters
} long.
too-long = { $label } must be at most { $max } { $max ->
    [one] character
   *[other] characters
} long.
length-out-of-range = { $label } must be between { $min } and { $max } characters long.
too-small = { $label } must be at least { $min }.
too-large = { $label } must be at most { $max }.
out-of-range = { $label } must be between { $min } and { $max }.
no-match = { $label } is not in the expected form.
input-not-kept = { $label } could not be kept, as the form held too much: type it again.
",
    include_str!("../../texts/files/en.ftl")
);

static DEFAULTS: LazyLock<Texts> = LazyLock::new(|| {
    Texts::builder()
        .add("en", DEFAULT_MESSAGES)
        .build()
        .expect("the default messages are valid Fluent")
});

/// The default message `key` with `args`; `None` when there is no such default message.
pub(crate) fn default_message(key: &str, args: &Args) -> Result<Option<String>> {
    DEFAULTS.try_find(
        &Language::default(),
        &Language::default(),
        &Scope::default(),
        &ComponentPath::root(),
        key,
        Some(args),
    )
}

/// Why the input of a field, or of a form, is refused: the key of the message's text with its arguments, or a text
/// as it is; and, for a form's validator, the component the message is about.
///
/// The message's text is looked up as every text is (#11), for the field: in the application's texts
/// (`form-name-required`, then `required`), else among Bails' default messages, in English. Its arguments always hold
/// `label`, the field's text `label` (or its id, when it has none), and `input`, what the field was sent.
///
/// ```
/// use bails::form::ValidationError;
///
/// fn even(number: &u32) -> Result<(), ValidationError> {
///     if number % 2 == 0 {
///         Ok(())
///     } else {
///         Err(ValidationError::new("not-even").with("number", *number))
///     }
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationError {
    text: Text,
    args: Args,
    at: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Text {
    Key(Cow<'static, str>),
    Literal(String),
}

impl ValidationError {
    /// An error whose message is the text `key`; the module's documentation lists the keys of the built-in
    /// validators and converters.
    pub fn new(key: impl Into<Cow<'static, str>>) -> Self {
        Self {
            text: Text::Key(key.into()),
            args: Args::new(),
            at: None,
        }
    }

    /// An error whose message is `text`, as it is: for an application without texts.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Text::Literal(text.into()),
            args: Args::new(),
            at: None,
        }
    }

    /// The same error, with the argument `name` of its text set to `value`.
    pub fn with(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) -> Self {
        self.args.set(name, value);
        self
    }

    /// The same error, about the component at `path` from the form: what a form's validator, which checks several
    /// fields, says of one of them, `to` or `dates:to`. Without it, a form's error is about the form itself. A field's
    /// own error is always about the field.
    pub fn at(mut self, path: impl Into<String>) -> Self {
        self.at = Some(path.into());
        self
    }

    /// The key of the message's text; `None` for a [text](Self::text) as it is.
    pub fn key(&self) -> Option<&str> {
        match &self.text {
            Text::Key(key) => Some(key),
            Text::Literal(_) => None,
        }
    }

    /// The arguments of the message's text.
    pub fn args(&self) -> &Args {
        &self.args
    }

    /// The path from the form of the component the error is about, as [`at`](Self::at) set it.
    pub fn path(&self) -> Option<&str> {
        self.at.as_deref()
    }

    /// The text `key` of a built-in check.
    pub(crate) fn required() -> Self {
        Self::new("required")
    }

    /// The literal text, when the error has one.
    pub(crate) fn literal(&self) -> Option<&str> {
        match &self.text {
            Text::Key(_) => None,
            Text::Literal(text) => Some(text),
        }
    }
}

/// Checks a value: a field's converted input, or, for a form's validator, the page's state with the form's input
/// written into it.
///
/// Any `Fn(&T) -> Result<(), ValidationError>` is a validator; Bails brings [`Length`], [`Range`] and, with the
/// `regex` feature, [`Pattern`].
pub trait Validator<T: ?Sized>: Send + Sync {
    /// `Ok` when `value` passes; else why not.
    fn validate(&self, value: &T) -> Result<(), ValidationError>;
}

impl<T: ?Sized, F> Validator<T> for F
where
    F: Fn(&T) -> Result<(), ValidationError> + Send + Sync,
{
    fn validate(&self, value: &T) -> Result<(), ValidationError> {
        self(value)
    }
}

/// Checks the length of a text, in characters: `too-short` with `$min`, `too-long` with `$max`, or, between two,
/// `length-out-of-range` with both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length {
    min: Option<usize>,
    max: Option<usize>,
}

impl Length {
    /// At least `min` characters.
    pub fn min(min: usize) -> Self {
        Self {
            min: Some(min),
            max: None,
        }
    }

    /// At most `max` characters.
    pub fn max(max: usize) -> Self {
        Self {
            min: None,
            max: Some(max),
        }
    }

    /// From `min` to `max` characters.
    pub fn between(min: usize, max: usize) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
        }
    }
}

impl Validator<str> for Length {
    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        let length = value.chars().count();
        let short = self.min.is_some_and(|min| length < min);
        let long = self.max.is_some_and(|max| length > max);
        if !short && !long {
            return Ok(());
        }
        Err(match (self.min, self.max) {
            (Some(min), Some(max)) => ValidationError::new("length-out-of-range")
                .with("min", min)
                .with("max", max),
            (Some(min), None) => ValidationError::new("too-short").with("min", min),
            (_, max) => ValidationError::new("too-long").with("max", max.unwrap_or_default()),
        })
    }
}

impl Validator<String> for Length {
    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
impl Validator<Option<String>> for Length {
    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

/// Checks that a value lies in a range: `too-small` with `$min`, `too-large` with `$max`, or, between two,
/// `out-of-range` with both. The bounds belong to the range, and are the message's arguments as they are any text's
/// (#244): an integer as it is, a decimal or a date in the request's locale, `0,01` and `31/12/2026` in Spain. A type
/// of an application's own is a bound once it converts into an [`Arg`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range<T> {
    min: Option<T>,
    max: Option<T>,
}

impl<T> Range<T> {
    /// At least `min`.
    pub fn min(min: T) -> Self {
        Self {
            min: Some(min),
            max: None,
        }
    }

    /// At most `max`.
    pub fn max(max: T) -> Self {
        Self {
            min: None,
            max: Some(max),
        }
    }

    /// From `min` to `max`, both included.
    pub fn between(min: T, max: T) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
        }
    }
}

impl<T: PartialOrd + Clone + Into<Arg> + Send + Sync> Validator<T> for Range<T> {
    fn validate(&self, value: &T) -> Result<(), ValidationError> {
        let small = self.min.as_ref().is_some_and(|min| value < min);
        let large = self.max.as_ref().is_some_and(|max| value > max);
        if !small && !large {
            return Ok(());
        }
        Err(match (&self.min, &self.max) {
            (Some(min), Some(max)) => ValidationError::new("out-of-range")
                .with("min", min.clone())
                .with("max", max.clone()),
            (Some(min), None) => ValidationError::new("too-small").with("min", min.clone()),
            (None, max) => match max {
                Some(max) => ValidationError::new("too-large").with("max", max.clone()),
                None => ValidationError::new("too-large"),
            },
        })
    }
}

/// An empty optional value is not checked.
impl<T: PartialOrd + Clone + Into<Arg> + Send + Sync> Validator<Option<T>> for Range<T> {
    fn validate(&self, value: &Option<T>) -> Result<(), ValidationError> {
        value
            .as_ref()
            .map_or(Ok(()), |value| Validator::<T>::validate(self, value))
    }
}

/// Checks that a whole text matches a regular expression: `no-match`, with `$pattern`. Needs the `regex` feature.
#[cfg(feature = "regex")]
#[derive(Clone, Debug)]
pub struct Pattern {
    pattern: String,
    regex: regex::Regex,
}

#[cfg(feature = "regex")]
impl Pattern {
    /// The text must match `pattern` as a whole, as an HTML `pattern` does: `[0-9]{4}` takes `2026`, not `x2026`.
    /// An error when `pattern` is not a regular expression of the `regex` crate.
    pub fn new(pattern: &str) -> Result<Self, regex::Error> {
        Ok(Self {
            pattern: pattern.to_owned(),
            regex: regex::Regex::new(&format!("^(?:{pattern})$"))?,
        })
    }
}

#[cfg(feature = "regex")]
impl Validator<str> for Pattern {
    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        if self.regex.is_match(value) {
            Ok(())
        } else {
            Err(ValidationError::new("no-match").with("pattern", self.pattern.as_str()))
        }
    }
}

#[cfg(feature = "regex")]
impl Validator<String> for Pattern {
    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
#[cfg(feature = "regex")]
impl Validator<Option<String>> for Pattern {
    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(error: &ValidationError) -> String {
        let args = error.args().clone().with("label", "Name");
        default_message(error.key().unwrap(), &args).unwrap().unwrap()
    }

    #[test]
    fn lengths_count_characters() {
        assert_eq!(Validator::<str>::validate(&Length::max(3), "ñño"), Ok(()));
        assert_eq!(
            message(&Length::min(2).validate("a").unwrap_err()),
            "Name must be at least 2 characters long."
        );
        assert_eq!(
            message(&Length::min(1).validate("").unwrap_err()),
            "Name must be at least 1 character long."
        );
        assert_eq!(
            message(&Length::max(1).validate("ab").unwrap_err()),
            "Name must be at most 1 character long."
        );
        assert_eq!(
            message(&Length::between(2, 4).validate("abcde").unwrap_err()),
            "Name must be between 2 and 4 characters long."
        );
        assert_eq!(Length::min(3).validate(&None::<String>), Ok(()));
    }

    #[test]
    fn ranges_include_their_bounds() {
        assert_eq!(Range::between(1, 3).validate(&3), Ok(()));
        assert_eq!(
            message(&Range::min(18).validate(&17).unwrap_err()),
            "Name must be at least 18."
        );
        assert_eq!(
            message(&Range::max(9).validate(&10).unwrap_err()),
            "Name must be at most 9."
        );
        assert_eq!(
            message(&Range::between(1, 3).validate(&0).unwrap_err()),
            "Name must be between 1 and 3."
        );
        assert_eq!(Range::min(1).validate(&None::<i32>), Ok(()));
    }

    #[cfg(feature = "regex")]
    #[test]
    fn a_pattern_matches_the_whole_text() {
        let year = Pattern::new("[0-9]{4}").unwrap();

        assert_eq!(year.validate("2026"), Ok(()));
        assert_eq!(
            message(&year.validate("x2026").unwrap_err()),
            "Name is not in the expected form."
        );
        assert_eq!(year.validate(&None::<String>), Ok(()));
        assert!(Pattern::new("(").is_err());
    }

    #[test]
    fn closures_are_validators_and_errors_carry_their_arguments() {
        let even = |n: &u32| {
            if n.is_multiple_of(2) {
                Ok(())
            } else {
                Err(ValidationError::new("odd").with("n", *n).at("count"))
            }
        };

        let error = even.validate(&3).unwrap_err();

        assert_eq!(error.key(), Some("odd"));
        assert_eq!(error.path(), Some("count"));
        assert_eq!(error.args().iter().map(|(name, _)| name).collect::<Vec<_>>(), ["n"]);
        assert_eq!(ValidationError::text("No.").key(), None);
    }

    #[test]
    fn every_default_message_formats_with_its_arguments() {
        let args = Args::new()
            .with("label", "Name")
            .with("min", 1)
            .with("max", 2)
            .with("pattern", "x")
            .with("size", "2 MB")
            .with("file", "a.png")
            .with("count", 3);
        for line in DEFAULT_MESSAGES.lines() {
            let Some((key, _)) = line.split_once(" = ") else {
                continue;
            };
            let text = default_message(key, &args).unwrap().unwrap();
            assert!(text.starts_with("Name "), "{key}: {text}");
        }
        assert_eq!(default_message("unknown", &args).unwrap(), None);
    }
}
