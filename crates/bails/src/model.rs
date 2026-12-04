//! Models and lenses: how components read and write the page state, without reflection (#4).
//!
//! A [`Model`] reads a value from the state: a label's text, a derived total. A [`Lens`] points at a place in the
//! state and reads and writes it: a form field's value, a list's row. Both are plain values the compiler checks; there
//! are no string paths and no lookup at runtime. The `lens!` macro builds a lens from a path:
//! `lens!(State => customer.name)` (#4).
#![allow(unused_variables)] // Stubs of #1: #4 fills in the bodies.

use std::marker::PhantomData;

/// A read-only value computed from the page state `S`.
///
/// Any `Fn(&S) -> T` is a model, and so is a [`Constant`].
pub trait Model<S: ?Sized>: Send + Sync {
    /// The value the model gives.
    type Value;

    /// Reads the value from the state.
    fn get(&self, state: &S) -> Self::Value;
}

impl<S: ?Sized, T, F> Model<S> for F
where
    F: Fn(&S) -> T + Send + Sync,
{
    type Value = T;

    fn get(&self, state: &S) -> T {
        self(state)
    }
}

/// A model that gives the same value whatever the state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Constant<T>(pub T);

impl<S: ?Sized, T: Clone + Send + Sync> Model<S> for Constant<T> {
    type Value = T;

    fn get(&self, _state: &S) -> T {
        self.0.clone()
    }
}

/// A place in the page state `S` that can be read and written.
///
/// [`get`](Self::get) and [`get_mut`](Self::get_mut) give `None` when the place is not there: when the way to it goes
/// through an `Option` that is `None`, or to a list item, by key, that is gone. That is how lenses work through optional
/// fields and into the rows of a `Vec`.
pub trait Lens<S: ?Sized>: Send + Sync {
    /// What the lens points at.
    type Target: ?Sized;

    /// Reads the place; `None` when it is not there.
    fn get<'s>(&self, state: &'s S) -> Option<&'s Self::Target>;

    /// Reads the place for writing; `None` when it is not there.
    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut Self::Target>;

    /// Writes `value` into the place; `false` when it is not there, and nothing changed.
    fn set(&self, state: &mut S, value: Self::Target) -> bool
    where
        Self::Target: Sized,
    {
        todo!("#4")
    }

    /// This lens, then `next` into what it points at: `customer`, then `name`.
    fn then<L>(self, next: L) -> Then<Self, L>
    where
        Self: Sized,
        L: Lens<Self::Target>,
    {
        todo!("#4")
    }
}

/// Two lenses, one after the other; see [`Lens::then`].
#[derive(Clone, Copy, Debug)]
pub struct Then<A, B> {
    _todo: PhantomData<(A, B)>,
}

impl<S: ?Sized, A, B> Lens<S> for Then<A, B>
where
    A: Lens<S>,
    B: Lens<A::Target>,
{
    type Target = B::Target;

    fn get<'s>(&self, state: &'s S) -> Option<&'s B::Target> {
        todo!("#4")
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut B::Target> {
        todo!("#4")
    }
}
