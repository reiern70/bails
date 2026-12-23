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

    /// What the place is called from the state, by the names of its fields: `customer.address.street`, or
    /// `lines[0].quantity` with the position of a list's item, whatever its key (#1587). It is how a form finds the
    /// field bound to a place ([`ValidationError::at_place`](crate::form::ValidationError::at_place)). The empty text
    /// is the state itself; `None`, by default, for a lens that does not know, or a list's item that is not there. The
    /// lenses of [`lens!`](crate::lens) know.
    fn place(&self, state: &S) -> Option<String> {
        let _ = state;
        None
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

    fn place(&self, state: &S) -> Option<String> {
        let first = self.first.place(state)?;
        let next = self.next.place(self.first.get(state)?)?;
        Some(join_places(&first, &next))
    }
}

/// The place `next` of the one called `first`, as [`Lens::place`] calls it.
pub(crate) fn join_places(first: &str, next: &str) -> String {
    let separator = if first.is_empty() || next.is_empty() || next.starts_with('[') {
        ""
    } else {
        "."
    };
    [first, separator, next].concat()
}

/// The lens of the whole state, whose [place](Lens::place) is the empty text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Whole;

impl<S: ?Sized> Lens<S> for Whole {
    type Target = S;

    fn get<'s>(&self, state: &'s S) -> Option<&'s S> {
        Some(state)
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut S> {
        Some(state)
    }

    fn place(&self, _state: &S) -> Option<String> {
        Some(String::new())
    }
}

/// How a [`FnLens`] tells its [place](Lens::place): [`Unplaced`] or [`Placed`].
pub trait Tell<S: ?Sized>: Send + Sync {
    /// The place, as [`Lens::place`] gives it.
    fn tell(&self, state: &S) -> Option<String>;
}

/// The [`Tell`] of a [`FnLens`] that does not know its place.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unplaced;

impl<S: ?Sized> Tell<S> for Unplaced {
    fn tell(&self, _state: &S) -> Option<String> {
        None
    }
}

/// The [`Tell`] of a [`FnLens`] whose place a function tells: see [`FnLens::placed`].
#[derive(Clone, Copy, Debug)]
pub struct Placed<P>(P);

impl<S: ?Sized, P: Fn(&S) -> Option<String> + Send + Sync> Tell<S> for Placed<P> {
    fn tell(&self, state: &S) -> Option<String> {
        (self.0)(state)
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
pub struct FnLens<S: ?Sized, T: ?Sized, G, M, P = Unplaced> {
    get: G,
    get_mut: M,
    place: P,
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
            place: Unplaced,
            _types: PhantomData,
        }
    }

    /// The same lens, whose [place](Lens::place) `place` tells (#1587), as the [`lens!`](crate::lens) macro's does.
    pub fn placed<P>(self, place: P) -> FnLens<S, T, G, M, Placed<P>>
    where
        P: Fn(&S) -> Option<String> + Send + Sync,
    {
        FnLens {
            get: self.get,
            get_mut: self.get_mut,
            place: Placed(place),
            _types: PhantomData,
        }
    }
}

impl<S: ?Sized, T: ?Sized, G, M, P: Tell<S>> Lens<S> for FnLens<S, T, G, M, P>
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

    fn place(&self, state: &S) -> Option<String> {
        self.place.tell(state)
    }
}

impl<S: ?Sized, T, G, M, P: Tell<S>> Model<S> for FnLens<S, T, G, M, P>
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

impl<S: ?Sized, T: ?Sized, G: Clone, M: Clone, P: Clone> Clone for FnLens<S, T, G, M, P> {
    fn clone(&self) -> Self {
        Self {
            get: self.get.clone(),
            get_mut: self.get_mut.clone(),
            place: self.place.clone(),
            _types: PhantomData,
        }
    }
}

/// The kind of [`Binding`] every [`Lens`] is: a place in the state.
#[derive(Debug)]
pub enum Place {}

/// The kind of [`Binding`] whose value is computed, as [`binding`]'s.
#[derive(Debug)]
pub enum Computed {}

/// What a form field reads and writes in the state `S`: a place, through any [`Lens`], or a value computed by a pair
/// of functions, with [`binding`] (#69).
///
/// `K` is its kind, [`Place`] or [`Computed`], which the compiler infers where a field is used.
pub trait Binding<S: ?Sized, K = Place>: Send + Sync {
    /// The type of the value.
    type Value;

    /// Gives the value to `read`, and what it returns; `None` when the value is not there.
    fn read<R>(&self, state: &S, read: impl FnOnce(&Self::Value) -> R) -> Option<R>;

    /// Writes `value` into the state; `false` when there is nowhere to write it, and nothing changed.
    fn write(&self, state: &mut S, value: Self::Value) -> bool;

    /// The [place](Lens::place) the value is of, when it is one that knows what it is called (#1587); `None` by default,
    /// as for a computed value.
    fn bound_to(&self, state: &S) -> Option<String> {
        let _ = state;
        None
    }
}

impl<S: ?Sized, L> Binding<S, Place> for L
where
    L: Lens<S>,
    L::Target: Sized,
{
    type Value = L::Target;

    fn read<R>(&self, state: &S, read: impl FnOnce(&L::Target) -> R) -> Option<R> {
        self.get(state).map(read)
    }

    fn write(&self, state: &mut S, value: L::Target) -> bool {
        self.set(state, value)
    }

    fn bound_to(&self, state: &S) -> Option<String> {
        self.place(state)
    }
}

/// A pair of functions, as a [`Binding`]; made by [`binding`].
pub struct FnBinding<S: ?Sized, T, G, W> {
    getter: G,
    setter: W,
    _types: PhantomData<fn(&S) -> T>,
}

impl<S: ?Sized, T, G: Clone, W: Clone> Clone for FnBinding<S, T, G, W> {
    fn clone(&self) -> Self {
        Self {
            getter: self.getter.clone(),
            setter: self.setter.clone(),
            _types: PhantomData,
        }
    }
}

/// Binds a form field to a value that `getter` computes from the state and `setter` writes into it, as Wicket's
/// `LambdaModel.of` (#69): an amount kept in cents and edited in dollars. A page with loaded data wraps it in
/// [`InState`](crate::InState).
///
/// The setter runs whenever the form takes the field's input, also when the value is the one it had.
///
/// ```
/// # use bails::{TextField, binding};
/// # struct Order { cents: i64 }
/// let amount = TextField::new(binding(
///     |order: &Order| order.cents as f64 / 100.0,
///     |order: &mut Order, dollars: f64| order.cents = (dollars * 100.0).round() as i64,
/// ));
/// # fn of<C: bails::Component<Order>>(_: C) {}
/// # of(amount);
/// ```
pub fn binding<S, T, G, W>(getter: G, setter: W) -> FnBinding<S, T, G, W>
where
    S: ?Sized,
    G: Fn(&S) -> T + Send + Sync,
    W: Fn(&mut S, T) + Send + Sync,
{
    FnBinding {
        getter,
        setter,
        _types: PhantomData,
    }
}

impl<S, T, G, W> Binding<S, Computed> for FnBinding<S, T, G, W>
where
    S: ?Sized,
    G: Fn(&S) -> T + Send + Sync,
    W: Fn(&mut S, T) + Send + Sync,
{
    type Value = T;

    fn read<R>(&self, state: &S, read: impl FnOnce(&T) -> R) -> Option<R> {
        Some(read(&(self.getter)(state)))
    }

    fn write(&self, state: &mut S, value: T) -> bool {
        (self.setter)(state, value);
        true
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
