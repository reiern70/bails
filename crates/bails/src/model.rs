//! Models and lenses: how components read and write the page state, without reflection (#4).
//!
//! A [`Model`] reads a value from the state: a label's text, a derived total. A [`Lens`] points at a place in the
//! state and reads and writes it: a form field's value, a list's row. Both are plain values the compiler checks; there
//! are no string paths and no lookup at runtime.
//!
//! The [`lens!`](crate::lens) macro builds a lens from a path, checked by the compiler:
//!
//! ```
//! # use bails::{Keyed, Lens, lens};
//! # #[derive(Default)] struct Street { name: String }
//! # #[derive(Default)] struct Address { street: Street }
//! # #[derive(Default)] struct Customer { name: String, address: Option<Address> }
//! # struct Line { id: u32, quantity: u32 }
//! # impl Keyed for Line { type Key = u32; fn key(&self) -> u32 { self.id } }
//! # #[derive(Default)] struct Order { customer: Customer, lines: Vec<Line> }
//! let name = lens!(Order => customer.name);                  // a field of a field
//! let street = lens!(Order => customer.address?.street.name); // through an Option
//! let quantity = lens!(Order => lines[7].quantity);           // the line whose key is 7
//!
//! let mut order = Order::default();
//! name.set(&mut order, "Ana".into());
//! assert_eq!(name.get(&order).map(String::as_str), Some("Ana"));
//! assert_eq!(street.get(&order), None, "no address yet");
//! assert!(!quantity.set(&mut order, 2), "no line 7");
//! ```
//!
//! A lens is a model too, when what it points at can be cloned and has a default: a label shows it, and shows the
//! default when the place is not there. The rows of a [`ListView`](crate::ListView) come from [`keys`], and each row
//! reaches its item with a lens by key.

use std::fmt::Display;
use std::marker::PhantomData;

/// A read-only value computed from the page state `S`.
///
/// Any `Fn(&S) -> T` is a model, and so is a [`Constant`], and a lens whose target can be cloned and has a default.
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
        match self.get_mut(state) {
            Some(place) => {
                *place = value;
                true
            }
            None => false,
        }
    }

    /// This lens, then `next` into what it points at: `customer`, then `name`.
    fn then<L>(self, next: L) -> Then<Self, L>
    where
        Self: Sized,
        L: Lens<Self::Target>,
    {
        Then { first: self, next }
    }
}

/// Two lenses, one after the other; see [`Lens::then`].
#[derive(Clone, Copy, Debug)]
pub struct Then<A, B> {
    first: A,
    next: B,
}

/// The place between the two lenses must not borrow (`'static`), as nothing in a page's state does.
impl<S: ?Sized, A, B> Lens<S> for Then<A, B>
where
    A: Lens<S>,
    A::Target: 'static,
    B: Lens<A::Target>,
{
    type Target = B::Target;

    fn get<'s>(&self, state: &'s S) -> Option<&'s B::Target> {
        self.next.get(self.first.get(state)?)
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut B::Target> {
        self.next.get_mut(self.first.get_mut(state)?)
    }
}

impl<S: ?Sized, A, B> Model<S> for Then<A, B>
where
    A: Lens<S>,
    A::Target: 'static,
    B: Lens<A::Target>,
    B::Target: Clone + Default,
{
    type Value = B::Target;

    fn get(&self, state: &S) -> B::Target {
        Lens::get(self, state).cloned().unwrap_or_default()
    }
}

/// A lens made of two functions, one that reads the place and one that writes it; what the
/// [`lens!`](crate::lens) macro writes.
///
/// The functions take the state and give the place, or `None` when it is not there.
pub struct FnLens<S: ?Sized, T: ?Sized, G, M> {
    get: G,
    get_mut: M,
    _types: PhantomData<fn(&S) -> &T>,
}

impl<S: ?Sized, T: ?Sized, G, M> FnLens<S, T, G, M>
where
    G: for<'s> Fn(&'s S) -> Option<&'s T> + Send + Sync,
    M: for<'s> Fn(&'s mut S) -> Option<&'s mut T> + Send + Sync,
{
    /// A lens that reads with `get` and writes with `get_mut`.
    pub fn new(get: G, get_mut: M) -> Self {
        Self {
            get,
            get_mut,
            _types: PhantomData,
        }
    }
}

impl<S: ?Sized, T: ?Sized, G, M> Lens<S> for FnLens<S, T, G, M>
where
    G: for<'s> Fn(&'s S) -> Option<&'s T> + Send + Sync,
    M: for<'s> Fn(&'s mut S) -> Option<&'s mut T> + Send + Sync,
{
    type Target = T;

    fn get<'s>(&self, state: &'s S) -> Option<&'s T> {
        (self.get)(state)
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut T> {
        (self.get_mut)(state)
    }
}

impl<S: ?Sized, T, G, M> Model<S> for FnLens<S, T, G, M>
where
    T: Clone + Default,
    G: for<'s> Fn(&'s S) -> Option<&'s T> + Send + Sync,
    M: for<'s> Fn(&'s mut S) -> Option<&'s mut T> + Send + Sync,
{
    type Value = T;

    fn get(&self, state: &S) -> T {
        Lens::get(self, state).cloned().unwrap_or_default()
    }
}

/// An item of a list in the state that has a key of its own, such as a database id: the key of its row in a
/// [`ListView`](crate::ListView), and how a lens finds it again, `lens!(Order => lines[key])`, when items come and go.
///
/// The key becomes a segment of the row's path, so it shows as numbers, or as letters, digits, `_` and `-`.
pub trait Keyed {
    /// The type of the key.
    type Key: PartialEq + Clone + Display + Send + Sync + 'static;

    /// The item's key.
    fn key(&self) -> Self::Key;
}

/// The keys of the items that `items` points at, in order: the model of a [`ListView`](crate::ListView)'s rows.
/// None when the list is not there.
pub fn keys<S, T, L>(items: L) -> impl Model<S, Value = Vec<T::Key>>
where
    S: ?Sized,
    T: Keyed,
    L: Lens<S, Target = Vec<T>>,
{
    move |state: &S| {
        items
            .get(state)
            .map(|items| items.iter().map(Keyed::key).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq)]
    struct Customer {
        name: String,
        nickname: Option<String>,
    }

    #[derive(Debug, Default)]
    struct Order {
        customer: Customer,
        lines: Vec<Line>,
    }

    #[derive(Debug, PartialEq)]
    struct Line {
        id: u32,
        quantity: u32,
    }

    impl Keyed for Line {
        type Key = u32;

        fn key(&self) -> u32 {
            self.id
        }
    }

    fn customer() -> impl Lens<Order, Target = Customer> {
        FnLens::new(
            |order: &Order| Some(&order.customer),
            |order: &mut Order| Some(&mut order.customer),
        )
    }

    fn name() -> impl Lens<Customer, Target = String> {
        FnLens::new(
            |customer: &Customer| Some(&customer.name),
            |customer: &mut Customer| Some(&mut customer.name),
        )
    }

    fn nickname() -> impl Lens<Customer, Target = String> {
        FnLens::new(
            |customer: &Customer| customer.nickname.as_ref(),
            |customer: &mut Customer| customer.nickname.as_mut(),
        )
    }

    #[test]
    fn a_lens_reads_and_writes_its_place() {
        let mut order = Order::default();
        let name = customer().then(name());

        assert!(name.set(&mut order, "Ana".into()));

        assert_eq!(order.customer.name, "Ana");
        assert_eq!(Lens::get(&name, &order).map(String::as_str), Some("Ana"));
        name.get_mut(&mut order).unwrap().push_str(" Gómez");
        assert_eq!(order.customer.name, "Ana Gómez");
    }

    #[test]
    fn a_place_behind_a_none_is_not_there() {
        let mut order = Order::default();
        let nickname = customer().then(nickname());

        assert_eq!(Lens::get(&nickname, &order), None);
        assert!(!nickname.set(&mut order, "Anita".into()), "nothing to write into");
        assert_eq!(order.customer.nickname, None);

        order.customer.nickname = Some(String::new());
        assert!(nickname.set(&mut order, "Anita".into()));
        assert_eq!(order.customer.nickname.as_deref(), Some("Anita"));
    }

    #[test]
    fn a_lens_is_a_model_that_shows_the_default_when_its_place_is_not_there() {
        let mut order = Order::default();
        let nickname = customer().then(nickname());
        assert_eq!(Model::get(&nickname, &order), "");

        order.customer.nickname = Some("Anita".into());
        assert_eq!(Model::get(&nickname, &order), "Anita");
    }

    #[test]
    fn keys_give_the_rows_of_a_list() {
        let order = Order {
            lines: vec![Line { id: 4, quantity: 1 }, Line { id: 2, quantity: 5 }],
            ..Order::default()
        };
        let lines = FnLens::new(
            |order: &Order| Some(&order.lines),
            |order: &mut Order| Some(&mut order.lines),
        );

        assert_eq!(keys(lines).get(&order), [4, 2]);
    }

    #[test]
    fn constants_and_closures_are_models() {
        let order = Order::default();

        assert_eq!(Constant(3).get(&order), 3);
        assert_eq!((|order: &Order| order.lines.len()).get(&order), 0);
    }
}
