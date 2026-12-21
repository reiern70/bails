//! The choices disabled on their own (#335): [`DisabledWhen`], and what a field shows and takes while some are.

use std::collections::HashSet;

use super::{ChoiceRenderer, ValidationError};

/// Which choices of a field the user cannot choose, from the state, as Wicket's `AbstractChoice#isDisabled` (#335).
///
/// A function is one: `|order: &Order, size: &Size| !order.in_stock(size)`.
///
/// The browser sends no disabled choice, and one sent anyway is refused as `not-a-choice`, unless the state holds it
/// already: a choice disabled after it was chosen stays chosen until the user chooses another, or, in a field of
/// several, for as long as it is disabled.
pub trait DisabledWhen<S, T>: Send + Sync {
    /// Whether `choice` is disabled.
    fn is_disabled(&self, state: &S, choice: &T) -> bool;
}

/// No choice disabled.
#[derive(Clone, Copy, Debug, Default)]
pub struct NeverDisabled;

impl<S, T> DisabledWhen<S, T> for NeverDisabled {
    fn is_disabled(&self, _state: &S, _choice: &T) -> bool {
        false
    }
}

impl<S, T, F> DisabledWhen<S, T> for F
where
    F: Fn(&S, &T) -> bool + Send + Sync,
{
    fn is_disabled(&self, state: &S, choice: &T) -> bool {
        self(state, choice)
    }
}

/// The values of a field's disabled choices: the rules the fields here share with those of other crates.
#[doc(hidden)]
#[derive(Debug)]
pub struct DisabledValues(HashSet<String>);

impl DisabledValues {
    /// The values `renderer` gives those of `choices` that `disabled` says disabled.
    pub fn of<S, T>(
        choices: &[T],
        state: &S,
        renderer: &impl ChoiceRenderer<T>,
        disabled: &impl DisabledWhen<S, T>,
    ) -> Self {
        Self(
            choices
                .iter()
                .filter(|choice| disabled.is_disabled(state, choice))
                .map(|choice| renderer.value(choice))
                .collect(),
        )
    }

    /// Whether the choice of value `value` is disabled.
    pub fn contains(&self, value: &str) -> bool {
        self.0.contains(value)
    }

    /// The value a field of one choice shows: that of `input`, the one the form kept, if any, else `held`, the
    /// state's; also when `input` has none because the state's is disabled, or one that cannot be chosen.
    pub fn shown_one(&self, input: Option<&[String]>, held: Option<String>) -> Option<String> {
        let Some(input) = input else {
            return held;
        };
        match input.first() {
            Some(sent) if !self.contains(sent) => Some(sent.clone()),
            Some(_) => held,
            None => held.filter(|held| self.contains(held)),
        }
    }

    /// The values a field of several choices shows: those of `input` that can be chosen, with the disabled ones the
    /// state holds, or all of `held`, the state's, without an `input`.
    pub fn shown_several(&self, input: Option<&[String]>, held: Vec<String>) -> HashSet<String> {
        let Some(input) = input else {
            return held.into_iter().collect();
        };
        let sent = input.iter().filter(|sent| !self.contains(sent)).cloned();
        sent.chain(held.into_iter().filter(|held| self.contains(held)))
            .collect()
    }

    /// The value a field of one choice takes from `input`, with `held` the state's; `None` when it was sent none, and
    /// the state keeps its own.
    ///
    /// # Errors
    ///
    /// `required` when the field is and has no value, `not-a-choice` for a disabled choice the state does not hold.
    pub fn take_one<'a>(
        &self,
        input: &'a [String],
        held: Option<&str>,
        required: bool,
    ) -> Result<Option<&'a str>, ValidationError> {
        let Some(sent) = input.first() else {
            let kept = held.is_some_and(|held| !held.is_empty() && self.contains(held));
            return if required && !kept {
                Err(ValidationError::required())
            } else {
                Ok(None)
            };
        };
        if sent.is_empty() && required {
            return Err(ValidationError::required());
        }
        if self.contains(sent) && held != Some(sent) {
            return Err(ValidationError::new("not-a-choice"));
        }
        Ok(Some(sent))
    }

    /// The values a field of several choices takes: those `sent`, with the disabled ones among `held`, the state's.
    ///
    /// # Errors
    ///
    /// `not-a-choice` for a disabled choice the state does not hold.
    pub fn take_several<'a>(
        &self,
        sent: impl IntoIterator<Item = &'a str>,
        held: &'a [String],
    ) -> Result<HashSet<&'a str>, ValidationError> {
        let mut taken: HashSet<&str> = sent.into_iter().collect();
        let kept: HashSet<&str> = held
            .iter()
            .map(String::as_str)
            .filter(|held| self.contains(held))
            .collect();
        if taken.iter().any(|sent| self.contains(sent) && !kept.contains(sent)) {
            return Err(ValidationError::new("not-a-choice"));
        }
        taken.extend(kept);
        Ok(taken)
    }
}
