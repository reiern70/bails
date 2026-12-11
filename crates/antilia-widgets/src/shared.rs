//! A lens shared by the components of a widget.

use std::sync::Arc;

use bails::Lens;

/// A lens that the components of a widget share.
pub(crate) struct Shared<L>(pub(crate) Arc<L>);

impl<L> Clone for Shared<L> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S, L: Lens<S>> Lens<S> for Shared<L> {
    type Target = L::Target;

    fn get<'s>(&self, state: &'s S) -> Option<&'s L::Target> {
        self.0.get(state)
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut L::Target> {
        self.0.get_mut(state)
    }
}
