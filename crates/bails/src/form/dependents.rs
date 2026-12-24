//! The fields a form's validator reads (#1580): the form asks it once those passed, whatever its other fields did.

use super::validate::Spot;
use super::{Bounds, Rules, TextBounds, ValidationError, Validator};
use crate::PageContext;
use crate::handle;

/// The fields a form's [validator](Validator::depends_on) reads: none, by default, for one that reads the whole form.
#[derive(Clone, Debug, Default)]
pub struct Dependencies(Vec<Dependency>);

#[derive(Clone, Debug)]
struct Dependency {
    /// What names the field; the first that finds one counts.
    spots: Vec<Spot>,
    /// Whether the validator is left out when they find none, rather than not depending on it.
    named: bool,
}

impl Dependencies {
    /// None.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same, and the field at the path `field` from the form, or that carries that [`Handle`](crate::Handle); of a
    /// component with fields inside it, all of those.
    pub fn field(mut self, field: impl handle::Named) -> Self {
        self.0.push(Dependency {
            spots: vec![Spot::of(field)],
            named: true,
        });
        self
    }

    /// The same, and the field the first of `spots` that finds one names, if one does.
    pub(super) fn found_by(mut self, spots: Vec<Spot>) -> Self {
        self.0.push(Dependency { spots, named: false });
        self
    }

    fn and(mut self, others: Self) -> Self {
        self.0.extend(others.0);
        self
    }
}

/// A form's validator that names the fields it reads (#1580), as Wicket's
/// `IFormValidator.getDependentFormComponents`: it runs once those passed, whatever the other fields of the form did, so
/// its message shows beside theirs. It is left out when one of them is not on the page or is hidden, and when none of
/// them is enabled.
///
/// ```
/// # use bails::{Form, Handle, form::{Depending, ValidationError}};
/// # struct Trip { from: u32, to: u32 }
/// # fn dates<C>(children: C) -> Form<Trip, C> {
/// let to = Handle::new();
/// Form::new(children).validator(
///     Depending::new(move |trip: &Trip| {
///         if trip.to < trip.from {
///             Err(ValidationError::new("before-the-start").at(&to))
///         } else {
///             Ok(())
///         }
///     })
///     .on("from")
///     .on(&to),
/// )
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Depending<V> {
    validator: V,
    on: Dependencies,
}

impl<V> Depending<V> {
    /// `validator`, which reads the fields [`on`](Self::on) names.
    pub fn new(validator: V) -> Self {
        Self {
            validator,
            on: Dependencies::new(),
        }
    }

    /// The same validator, which reads `field` too: see [`Dependencies::field`].
    pub fn on(mut self, field: impl handle::Named) -> Self {
        self.on = self.on.field(field);
        self
    }
}

impl<T: ?Sized, V: Validator<T>> Validator<T> for Depending<V> {
    fn validate(&self, value: &T) -> Result<(), ValidationError> {
        self.validator.validate(value)
    }

    fn validate_in(&self, value: &T, cx: &PageContext<'_>) -> Result<(), ValidationError> {
        self.validator.validate_in(value, cx)
    }

    fn bounds(&self) -> Bounds<T>
    where
        T: Sized,
    {
        self.validator.bounds()
    }

    fn text_bounds(&self) -> TextBounds {
        self.validator.text_bounds()
    }

    fn rules(&self, state: &T) -> Option<Rules> {
        self.validator.rules(state)
    }

    fn depends_on(&self, state: &T) -> Dependencies {
        self.on.clone().and(self.validator.depends_on(state))
    }
}

/// What became of a field in the submit; of several, the first of these that one of them is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Outcome {
    Refused,
    Passed,
    /// Shown but disabled: its value is the state's.
    Disabled,
    /// Hidden, or in a part of the page the submit leaves out.
    LeftOut,
}

/// Finds the fields a validator names, in the form being processed.
pub(crate) trait Outcomes: Sync {
    /// What became of those at `spot`, from the form whose validators run; `None` when there are none.
    fn of(&self, spot: &Spot) -> Option<Outcome>;
}

/// What a form's validators are asked with, while the form processes its input.
#[derive(Clone, Copy)]
pub(crate) struct Checking<'r> {
    outcomes: &'r dyn Outcomes,
    /// Whether a validator that names no field runs.
    all_passed: bool,
    /// The path the validator's own are from, below `around`'s.
    prefix: &'r str,
    around: Option<&'r Checking<'r>>,
}

impl<'r> Checking<'r> {
    pub(crate) fn new(outcomes: &'r dyn Outcomes, all_passed: bool) -> Self {
        Self {
            outcomes,
            all_passed,
            prefix: "",
            around: None,
        }
    }

    pub(crate) fn all_passed(&self) -> bool {
        self.all_passed
    }

    /// The same, for a validator whose paths are from `prefix`.
    pub(super) fn within<'p>(&'p self, prefix: &'p str) -> Checking<'p> {
        Checking {
            outcomes: self.outcomes,
            all_passed: self.all_passed,
            prefix,
            around: Some(self),
        }
    }

    /// The same, inside a validator that runs: what it asks in turn runs too, unless it names a field that did not
    /// pass.
    pub(super) fn inside(self) -> Self {
        Self {
            all_passed: true,
            ..self
        }
    }

    /// Whether a validator that depends on `dependencies` runs.
    pub(super) fn admits(&self, dependencies: Dependencies) -> bool {
        let mut outcomes = Vec::new();
        for Dependency { spots, named } in dependencies.0 {
            let outcome = spots.into_iter().find_map(|mut spot| {
                let mut at = Some(self);
                while let Some(checking) = at {
                    spot.within(checking.prefix);
                    at = checking.around;
                }
                let outcome = self.outcomes.of(&spot);
                if outcome.is_none() && named {
                    tracing::warn!(
                        "a form's validator is left out: it depends on {spot:?}, where the form has no field"
                    );
                }
                outcome
            });
            outcomes.extend(outcome.or(named.then_some(Outcome::LeftOut)));
        }
        if outcomes.is_empty() {
            return self.all_passed;
        }
        outcomes.contains(&Outcome::Passed)
            && !outcomes
                .iter()
                .any(|outcome| matches!(outcome, Outcome::Refused | Outcome::LeftOut))
    }
}
