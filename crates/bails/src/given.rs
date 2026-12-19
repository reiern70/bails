//! Values a component gives to itself and to the components inside it while they render (#287).
//!
//! A component sometimes decides something for everything inside it: the style a container sets for the widgets in
//! it, a unit, a mode. It gives it in [`Component::provide`](crate::Component::provide), each value of a type of its
//! own, and a component inside reads it while it renders with [`RenderContext::given`](crate::RenderContext::given):
//! the value of that type the nearest component around gives, its own included. A value given nearer hides one given
//! farther out, and a component never sees what a sibling, or a sibling's children, give.
//!
//! The values follow the component tree, not the order of rendering, and are the same in an Ajax update (#10) as in
//! the whole page: an update renders the updated component alone, but first asks each component on the way down to it
//! for its values, once, from the page's root down. So a component renders the same by Ajax as in its page.
//!
//! # In handlers
//!
//! A handler reads them too (#230): an event's with [`EventContext::given`](crate::EventContext::given), a component's
//! resource with [`ResourceContext::given`](crate::ResourceContext::given). It reads what the components around its
//! component give, its own included, as a render does: the dispatch asks each component on the way down to it for its
//! values, once, from the page's root down. Nothing is asked of a component the request may not reach: the dispatch
//! refuses one that is hidden or disabled, or sits in a hidden enclosure, before asking it.
//!
//! A handler reads the values given as the event came, from the state before any handler changed it: those of a
//! form's button, and of a form inside the submitted one, are asked as the submit came too, before its fields took
//! their input. A handler that changes the state does not change what it reads; the components it adds to the Ajax
//! answer render with what is given from the state it left, since every render asks anew. A listener of an
//! announcement (#185) reads what is given around it as it hears, once the handler is done.
//!
//! # In fields
//!
//! A field reads them while it converts and checks its input (#347), with
//! [`PageContext::given`](crate::PageContext::given) in [`Field::update`](crate::form::Field::update), and so does a
//! validator of the field, in [`Validator::validate_in`](crate::form::Validator::validate_in): on a submit, on a check
//! as the user types, and in an Ajax update of the field alone. It reads the values given as the event came, before
//! any field took its input.
//!
//! `provide` must be pure: what it gives comes from the state alone, and it changes nothing, since it runs on every
//! render of the component, on the walk of every Ajax update that goes through it, and on the way of every event and
//! request sent to it or to a component inside it. The values live for one render, or one event, and are never stored.
//! A page whose components give nothing pays nothing for it: nothing is kept, and nothing is allocated.
//!
//! ```
//! use bails::{Child, Component, Given, Markup, RenderContext, Result};
//!
//! /// The unit the lengths inside a [`Measured`] are shown in.
//! struct Unit(&'static str);
//!
//! /// A component that shows the lengths inside it in `unit`.
//! struct Measured<C> {
//!     unit: &'static str,
//!     inner: C,
//! }
//!
//! impl<S, C: Component<S>> Component<S> for Measured<C> {
//!     fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
//!         self.inner.render(markup, state, cx)
//!     }
//!
//!     fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
//!         self.inner.child(markup, state, id)
//!     }
//!
//!     fn for_each_child(
//!         &self,
//!         markup: &Markup,
//!         state: &S,
//!         visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
//!     ) -> Result<()> {
//!         self.inner.for_each_child(markup, state, visit)
//!     }
//!
//!     fn provide(&self, state: &S, given: &mut Given<'_>) {
//!         self.inner.provide(state, given);
//!         given.give(Unit(self.unit));
//!     }
//! }
//!
//! /// A length, in the unit of the [`Measured`] around it, in metres without one.
//! struct Length(u32);
//!
//! impl<S> Component<S> for Length {
//!     fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
//!         let unit = cx.given::<Unit>().map_or("m", |unit| unit.0);
//!         cx.open_tag(markup);
//!         cx.out().text(&format!("{} {unit}", self.0));
//!         cx.close_tag(markup);
//!         Ok(())
//!     }
//! }
//! # let _ = Measured { unit: "cm", inner: Length(3) };
//! ```

use std::any::{Any, TypeId};
use std::fmt;
use std::sync::Arc;

/// A value a component gives, with its type; shared, so that what a form's button or a form inside it is given can be
/// kept for its handler at no more cost than a count (#230).
#[derive(Clone)]
pub(crate) struct Gift {
    type_id: TypeId,
    value: Arc<dyn Any + Send + Sync>,
    /// The depth of the path of the component that gives it.
    depth: usize,
}

/// The values given around the component being rendered, the nearest last.
pub(crate) type Gifts = Vec<Gift>;

/// The values given around a field (#347), shared by the fields around which the same are given; `None` for none.
pub(crate) type SharedGifts = Option<Arc<[Gift]>>;

/// The nearest value of type `T` in `gifts`.
pub(crate) fn nearest<T: Any>(gifts: &[Gift]) -> Option<&T> {
    gifts
        .iter()
        .rev()
        .find(|gift| gift.type_id == TypeId::of::<T>())
        .and_then(|gift| gift.value.downcast_ref::<T>())
}

/// The depths of the paths of the components that give a value of type `T` in `gifts`, the outermost first (#948).
pub(crate) fn givers<T: Any>(gifts: &[Gift]) -> impl Iterator<Item = usize> {
    gifts
        .iter()
        .filter(|gift| gift.type_id == TypeId::of::<T>())
        .map(|gift| gift.depth)
}

/// The depth of the path of the component that gives the nearest value of type `T` in `gifts`.
pub(crate) fn giver<T: Any>(gifts: &[Gift]) -> Option<usize> {
    gifts
        .iter()
        .rev()
        .find(|gift| gift.type_id == TypeId::of::<T>())
        .map(|gift| gift.depth)
}

/// Where a component gives its values, in [`Component::provide`](crate::Component::provide): see the
/// [module](self).
pub struct Given<'g> {
    gifts: &'g mut Gifts,
    depth: usize,
}

impl<'g> Given<'g> {
    /// Where the component whose path is `depth` segments deep gives its values.
    pub(crate) fn new(gifts: &'g mut Gifts, depth: usize) -> Self {
        Given { gifts, depth }
    }

    /// Gives `value` to the component and to the components inside it, which read it with
    /// [`RenderContext::given`](crate::RenderContext::given) while they render: in place of a value of the same type
    /// given farther out, and of one the component gave before.
    pub fn give<T: Any + Send + Sync>(&mut self, value: T) {
        self.gifts.push(Gift {
            type_id: TypeId::of::<T>(),
            value: Arc::new(value),
            depth: self.depth,
        });
    }

    /// The value of type `T` the components around give, or the component gave already: to give one made from it,
    /// such as a style that adds to the one around.
    pub fn get<T: Any>(&self) -> Option<&T> {
        nearest(self.gifts)
    }
}

impl fmt::Debug for Given<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Given").field("values", &self.gifts.len()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_value_of_a_type_hides_those_given_farther_out() {
        let mut gifts = Gifts::new();
        let mut given = Given::new(&mut gifts, 1);
        given.give("outer");
        given.give(7_u32);
        assert_eq!(given.get::<&str>(), Some(&"outer"));
        given.give("inner");
        assert_eq!(given.get::<&str>(), Some(&"inner"));
        assert_eq!(given.get::<u32>(), Some(&7));
        assert_eq!(given.get::<i64>(), None);
        assert_eq!(nearest::<&str>(&gifts), Some(&"inner"));

        let mut inner = Given::new(&mut gifts, 2);
        inner.give(8_u32);
        assert_eq!(giver::<&str>(&gifts), Some(1));
        assert_eq!(giver::<u32>(&gifts), Some(2));
        assert_eq!(giver::<i64>(&gifts), None);

        gifts.truncate(2);
        assert_eq!(nearest::<&str>(&gifts), Some(&"outer"));
    }

    #[test]
    fn nothing_given_keeps_nothing() {
        let gifts = Gifts::new();
        assert_eq!(gifts.capacity(), 0);
        assert!(nearest::<u32>(&gifts).is_none());
    }
}
