//! What the constraints of a type ask of the fields bound to its places (#1587), for the fields to write into their
//! elements.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

pub use bails_macros::Constrained;

use super::{Bounds, FormPart, TextBounds, Validator};
use crate::model::join_places;
use crate::{Component, Given};

/// What a type asks of one of its places: whether it must be there, how long its text may be, and the bounds of its
/// number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Constraint {
    required: bool,
    max_length: Option<usize>,
    min: Option<String>,
    max: Option<String>,
}

impl Constraint {
    /// One that asks nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same constraint, of a place that must be there.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same constraint, of a text of at most `max` characters.
    pub fn max_length(mut self, max: usize) -> Self {
        self.max_length = Some(max);
        self
    }

    /// The same constraint, of a value of at least `min`, as HTML writes it: `18`, `2026-12-31`.
    pub fn min(mut self, min: impl ToString) -> Self {
        self.min = Some(min.to_string());
        self
    }

    /// The same constraint, of a value of at most `max`, as HTML writes it.
    pub fn max(mut self, max: impl ToString) -> Self {
        self.max = Some(max.to_string());
        self
    }

    pub(super) fn bounds(&self) -> Bounds<String> {
        Bounds {
            min: self.min.clone(),
            max: self.max.clone(),
            step: None,
        }
    }

    pub(super) fn text_bounds(&self) -> TextBounds {
        TextBounds {
            max_length: self.max_length,
            ..TextBounds::default()
        }
    }
}

/// A type whose constraints can be read, place by place (#1587). `#[derive(Constrained)]` implements it from the
/// `#[validate(…)]` attributes of the `validator` crate.
pub trait Constrained {
    /// What the type asks of its place `place`, as [`Lens::place`](crate::Lens::place) calls it from a value of the
    /// type: `name`, `address.street`, `lines[0].quantity`. Nothing of a place it does not know.
    fn constraint(place: &str) -> Constraint;
}

macro_rules! constrained_as_inner {
    ($($outer:ty),*) => {
        $(
            impl<T: Constrained> Constrained for $outer {
                fn constraint(place: &str) -> Constraint {
                    T::constraint(place)
                }
            }
        )*
    };
}

constrained_as_inner!(Option<T>, Box<T>);

/// What `T` asks of `place`, `[0].quantity`, of a list of them.
fn of_item<T: Constrained>(place: &str) -> Constraint {
    match place.strip_prefix('[').and_then(|place| place.split_once(']')) {
        Some((_, rest)) if !rest.is_empty() => T::constraint(rest.strip_prefix('.').unwrap_or(rest)),
        _ => Constraint::default(),
    }
}

macro_rules! constrained_lists {
    ($($list:ty),*) => {
        $(
            impl<T: Constrained> Constrained for $list {
                fn constraint(place: &str) -> Constraint {
                    of_item::<T>(place)
                }
            }
        )*
    };
}

constrained_lists!(Vec<T>, VecDeque<T>);

impl<T: Constrained, const N: usize> Constrained for [T; N] {
    fn constraint(place: &str) -> Constraint {
        of_item::<T>(place)
    }
}

// No lens tells the places inside these.
macro_rules! constrained_by_nothing {
    ($([$($parameter:ident),*] $type:ty),*) => {
        $(
            impl<$($parameter),*> Constrained for $type {
                fn constraint(_place: &str) -> Constraint {
                    Constraint::default()
                }
            }
        )*
    };
}

constrained_by_nothing!([K, V, H] HashMap<K, V, H>, [K, V] BTreeMap<K, V>, [T, H] HashSet<T, H>, [T] BTreeSet<T>);

/// What is left of `place` inside the place `around`: `street` of `address.street` inside `address`, `[0].name` of
/// `lines[0].name` inside `lines`, and nothing of the place itself; `None` when it is not inside.
pub(super) fn place_within<'p>(place: &'p str, around: &str) -> Option<&'p str> {
    let rest = place.strip_prefix(around)?;
    if around.is_empty() || rest.is_empty() || rest.starts_with('[') {
        Some(rest)
    } else {
        rest.strip_prefix('.')
    }
}

/// The constraints a form's [validator](Validator::rules) checks: those of a [`Constrained`] type, for a value of it at
/// a place of the state.
#[derive(Clone, Debug)]
pub struct Rules {
    at: String,
    of: fn(&str) -> Constraint,
}

impl Rules {
    /// Those of `T`, whose value is at the place `at` of the state, the empty text for the state itself.
    pub fn new<T: Constrained>(at: impl Into<String>) -> Self {
        Self {
            at: at.into(),
            of: T::constraint,
        }
    }

    /// The same rules, of a state that is itself at the place `prefix` of another.
    pub fn within(mut self, prefix: &str) -> Self {
        self.at = join_places(prefix, &self.at);
        self
    }
}

/// The [rules](Rules) of the validators of the forms around a field, which a form [gives](Given) to its fields.
#[derive(Clone, Debug, Default)]
pub struct FormRules(Vec<Rules>);

impl FormRules {
    /// Gives the rules of `validators`, a form's own, to what is inside it, with those of the forms around it: from the
    /// [`provide`](Component::provide) of a component that is a form.
    pub fn give<T: ?Sized>(validators: &[Box<dyn Validator<T>>], state: &T, given: &mut Given<'_>) {
        let mut own = validators
            .iter()
            .filter_map(|validator| validator.rules(state))
            .peekable();
        if own.peek().is_some() {
            let mut rules = given.get::<Self>().cloned().unwrap_or_default();
            rules.0.extend(own);
            given.give(rules);
        }
    }

    /// Hides the rules given around from the fields inside a component, as their state is another.
    pub fn hide(given: &mut Given<'_>) {
        if given.get::<Self>().is_some() {
            given.give(Self::default());
        }
    }

    /// What the rules ask of `place`.
    pub fn of(&self, place: &str) -> Vec<Constraint> {
        self.0
            .iter()
            .filter_map(|rules| Some((rules.of)(place_within(place, &rules.at)?)))
            .collect()
    }

    /// Whether the rules require the place `component`, a field, is bound to.
    pub(crate) fn require<S>(&self, component: &(impl Component<S> + ?Sized), state: &S) -> bool {
        let Some(FormPart::Field(field)) = component.form_part().filter(|_| !self.0.is_empty()) else {
            return false;
        };
        field
            .bound_to(state)
            .is_some_and(|place| self.of(&place).iter().any(|constraint| constraint.required))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Line;

    impl Constrained for Line {
        fn constraint(place: &str) -> Constraint {
            match place {
                "quantity" => Constraint::new().min(1).max(9),
                _ => Constraint::new(),
            }
        }
    }

    #[test]
    fn a_place_is_inside_another_by_whole_names() {
        assert_eq!(place_within("address.street", "address"), Some("street"));
        assert_eq!(place_within("lines[0].name", "lines"), Some("[0].name"));
        assert_eq!(place_within("name", "name"), Some(""));
        assert_eq!(place_within("name", ""), Some("name"));
        assert_eq!(place_within("names", "name"), None);
        assert_eq!(place_within("name", "names"), None);
    }

    #[test]
    fn rules_reach_the_places_of_a_list() {
        let rules = FormRules(vec![Rules::new::<Option<Vec<Line>>>("lines").within("order")]);
        let bounded = Constraint::new().min(1).max(9);
        assert_eq!(rules.of("order.lines[12].quantity"), [bounded]);
        assert_eq!(rules.of("order.lines[12]"), [Constraint::new()]);
        assert_eq!(rules.of("order.lines"), [Constraint::new()]);
        assert_eq!(rules.of("lines[0].quantity"), []);
    }
}
