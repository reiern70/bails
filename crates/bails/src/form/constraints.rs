//! A form's validator that checks the constraints of a type, those of the `validator` crate (#1587).

use std::borrow::Cow;
use std::collections::HashMap;
use std::marker::PhantomData;

use serde_json::Value;
use validator::{Validate, ValidationErrors, ValidationErrorsKind};

use super::{Constrained, Rules, ValidationError, Validator};
use crate::model::{Whole, join_places};
use crate::{Arg, Lens};

/// The name `validator` gives the errors of a type's `schema`.
const WHOLE_TYPE: &str = "__all__";

/// The name `validator` gives the items of a list validated on its own.
const WHOLE_LIST: &str = "_tmp_validator";

/// Checks the constraints of a type that derives the `validator` crate's `Validate`, as Wicket's bean validation: the
/// rules are written once, with the data. Needs the `validator` feature.
///
/// It is a [form's validator](super::Form::validator): once every field passed its own checks, the value is checked with
/// the input written into it. Each error goes to the field bound to its place through a lens of [`lens!`](crate::lens),
/// and those of no field, as of the type's `schema`, to the form ([`ValidationError::at_place`]).
///
/// The messages are Bails' own, looked up as those of its validators: `required`; `too-short` and its kin for the
/// `length` of a text, `too-few` and its kin for that of a list; `too-small` and its kin for a `range`, with
/// `not-more-than` and `not-less-than` for its exclusive bounds; `not-an-email`, `not-a-url`, `not-a-card-number`;
/// `not-the-same` for `must_match`; and `no-match` for `regex`, `contains`, `does_not_contain`, `ip` and
/// `non_control_character`. Any other `code`, an attribute's or a function's, is the key of a text of the application's,
/// with the error's parameters as its arguments, but for the values checked, which it is not given. An error with a
/// `message` shows it as it is, in any language.
///
/// With [`in_fields`](Self::in_fields), the fields have the constraints in their elements too.
///
/// ```
/// use bails::form::{Constrained, Constraints, Form};
/// use bails::{TextField, lens};
/// use validator::Validate;
///
/// #[derive(Validate, Constrained)]
/// struct Signup {
///     #[validate(length(min = 2, max = 40))]
///     name: String,
///     #[validate(required, range(min = 18))]
///     age: Option<u8>,
/// }
///
/// // The rules are the type's: the fields name none.
/// let name = TextField::new(lens!(Signup => name));
/// let age = TextField::new(lens!(Signup => age));
/// let form = Form::<Signup, _>::new(()).validator(Constraints::new().in_fields());
/// # fn of<C: bails::Component<Signup>>(_: C) {}
/// # of(name);
/// # of(age);
/// ```
pub struct Constraints<T, L = Whole> {
    lens: L,
    rules: Option<fn(String) -> Rules>,
    _checked: PhantomData<fn() -> T>,
}

impl<T> Constraints<T> {
    /// Checks the whole state.
    pub fn new() -> Self {
        Self::at(Whole)
    }
}

impl<T> Default for Constraints<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, L> Constraints<T, L> {
    /// Checks the value `lens` points at, `lens!(CustomerPage => customer)`; nothing while it is not there.
    pub fn at(lens: L) -> Self {
        Self {
            lens,
            rules: None,
            _checked: PhantomData,
        }
    }

    /// The same constraints, which the fields bound to the type's places write into their elements, as those of their
    /// own validators: `aria-required`, `maxlength`, `min` and `max`, and the class of a required field's label. The
    /// type derives [`Constrained`] for it.
    pub fn in_fields(mut self) -> Self
    where
        T: Constrained,
    {
        self.rules = Some(|at| Rules::new::<T>(at));
        self
    }
}

impl<S, T, L> Validator<S> for Constraints<T, L>
where
    S: ?Sized,
    T: Validate,
    L: Lens<S, Target = T>,
{
    fn validate(&self, state: &S) -> Result<(), ValidationError> {
        let Some(Err(errors)) = self.lens.get(state).map(Validate::validate) else {
            return Ok(());
        };
        let mut found = Vec::new();
        collect(errors, &self.lens.place(state).unwrap_or_default(), &mut found);
        ValidationError::all(found)
    }

    fn rules(&self, state: &S) -> Option<Rules> {
        self.rules.zip(self.lens.place(state)).map(|(rules, at)| rules(at))
    }
}

/// Adds `errors`, of the value at the place `at`, to `found`, in an order that is always the same.
fn collect(errors: ValidationErrors, at: &str, found: &mut Vec<ValidationError>) {
    let mut errors: Vec<_> = errors.into_errors().into_iter().collect();
    errors.sort_by(|(a, _), (b, _)| a.cmp(b));
    for (name, kind) in errors {
        let place = match name.as_ref() {
            WHOLE_TYPE | WHOLE_LIST => at.to_owned(),
            name => join_places(at, name.strip_prefix("r#").unwrap_or(name)),
        };
        match kind {
            ValidationErrorsKind::Struct(inner) => collect(*inner, &place, found),
            ValidationErrorsKind::List(items) => {
                for (index, inner) in items {
                    collect(*inner, &format!("{place}[{index}]"), found);
                }
            }
            ValidationErrorsKind::Field(errors) => found.extend(errors.into_iter().map(|error| {
                let error = worded(error);
                if place.is_empty() {
                    error
                } else {
                    error.at_place(&*place)
                }
            })),
        }
    }
}

/// The error with Bails' key, or its own code or message.
fn worded(error: validator::ValidationError) -> ValidationError {
    if let Some(message) = error.message {
        return ValidationError::text(message);
    }
    let params = &error.params;
    let built_in = match error.code.as_ref() {
        "required" => "required",
        "email" => "not-an-email",
        "url" => "not-a-url",
        "credit_card" => "not-a-card-number",
        "must_match" => "not-the-same",
        "regex" | "contains" | "does_not_contain" | "ip" | "non_control_character" => "no-match",
        "length" => return length(params),
        "range" => return range(params),
        _ => {
            // The values checked, such as a password, are no part of a message.
            let mut params: Vec<_> = params
                .iter()
                .filter(|(name, _)| !matches!(name.as_ref(), "value" | "other"))
                .collect();
            params.sort_by_key(|(name, _)| *name);
            return params
                .into_iter()
                .filter_map(|(name, value)| Some((name.clone(), arg(value)?)))
                .fold(ValidationError::new(error.code.clone()), |error, (name, value)| {
                    error.with(name, value)
                });
        }
    };
    ValidationError::new(built_in)
}

type Params = HashMap<Cow<'static, str>, Value>;

/// The argument of a message for a parameter; `None` for one a text cannot show.
fn arg(value: &Value) -> Option<Arg> {
    match value {
        Value::String(text) => Some(text.as_str().into()),
        Value::Bool(is) => Some(is.to_string().into()),
        Value::Number(number) => number
            .as_i64()
            .map(Arg::from)
            .or_else(|| number.as_u64().map(Arg::from))
            .or_else(|| number.as_f64().map(Arg::from)),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// The error `between` with both bounds, or that of the one there is.
fn between(min: Option<Arg>, max: Option<Arg>, [low, high, between]: [&'static str; 3]) -> ValidationError {
    match (min, max) {
        (Some(min), Some(max)) => ValidationError::new(between).with("min", min).with("max", max),
        (Some(min), None) => ValidationError::new(low).with("min", min),
        (None, Some(max)) => ValidationError::new(high).with("max", max),
        (None, None) => ValidationError::new("no-match"),
    }
}

/// The error of a text's length, or of how many items a list has.
fn length(params: &Params) -> ValidationError {
    let bound = |name| params.get("equal").or_else(|| params.get(name)).and_then(arg);
    let keys = match params.get("value") {
        Some(Value::Array(_) | Value::Object(_)) => ["too-few", "too-many", "count-out-of-range"],
        _ => ["too-short", "too-long", "length-out-of-range"],
    };
    between(bound("min"), bound("max"), keys)
}

/// The error of a number's range; with an exclusive bound, that of the bound the number passes.
fn range(params: &Params) -> ValidationError {
    let bound = |name| params.get(name).and_then(arg);
    let number = |name| params.get(name).and_then(Value::as_f64);
    if !params.contains_key("exclusive_min") && !params.contains_key("exclusive_max") {
        let keys = ["too-small", "too-large", "out-of-range"];
        return between(bound("min"), bound("max"), keys);
    }
    let value = number("value");
    let passes = |name, passed: fn(f64, f64) -> bool| {
        value
            .zip(number(name))
            .filter(|(value, bound)| passed(*value, *bound))
            .and_then(|_| bound(name))
    };
    if let Some(min) = passes("exclusive_min", |value, min| value <= min) {
        ValidationError::new("not-more-than").with("min", min)
    } else if let Some(max) = passes("exclusive_max", |value, max| value >= max) {
        ValidationError::new("not-less-than").with("max", max)
    } else if let Some(min) = passes("min", |value, min| value < min) {
        ValidationError::new("too-small").with("min", min)
    } else if let Some(max) = passes("max", |value, max| value > max) {
        ValidationError::new("too-large").with("max", max)
    } else {
        ValidationError::new("no-match")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(code: &'static str, params: &[(&'static str, Value)]) -> ValidationError {
        let mut error = validator::ValidationError::new(code);
        for (name, value) in params {
            error.add_param((*name).into(), value);
        }
        worded(error)
    }

    #[test]
    fn a_code_of_the_application_keeps_its_parameters_but_the_values_checked() {
        let error = params(
            "weak",
            &[
                ("value", "secret".into()),
                ("other", "secret".into()),
                ("score", 3.into()),
            ],
        );
        assert_eq!(error, ValidationError::new("weak").with("score", 3));
    }

    #[test]
    fn a_length_is_a_texts_or_a_lists() {
        let text = params("length", &[("equal", 4.into()), ("value", "abc".into())]);
        let four = ValidationError::new("length-out-of-range")
            .with("min", 4)
            .with("max", 4);
        assert_eq!(text, four);
        let list = params("length", &[("max", 1.into()), ("value", vec![1, 2].into())]);
        assert_eq!(list, ValidationError::new("too-many").with("max", 1));
    }

    #[test]
    fn an_exclusive_range_tells_the_bound_the_number_passes() {
        let range = |value: f64| {
            let bounds = [("exclusive_min", 0.into()), ("max", 9.into()), ("value", value.into())];
            params("range", &bounds)
        };
        assert_eq!(range(0.0), ValidationError::new("not-more-than").with("min", 0));
        assert_eq!(range(9.5), ValidationError::new("too-large").with("max", 9));
        assert_eq!(range(f64::NAN), ValidationError::new("no-match"));
    }
}
