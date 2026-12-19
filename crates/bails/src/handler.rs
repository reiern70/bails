//! What a link, a button, a form or an Ajax behavior runs (#1150): an [`EventHandler`], a closure, or an async one.
//!
//! Each constructor and method that takes a closure has a twin whose name ends in `_async`, for a handler that calls a
//! database or a service where it stands. It gives a boxed future, which may borrow the state and the context:
//!
//! ```
//! use bails::{Button, EventContext, Form};
//!
//! struct Person {
//!     name: String,
//! }
//!
//! async fn save(name: &str) -> bails::Result<()> {
//!     Ok(())
//! }
//!
//! let button = Button::new_async(|person: &mut Person, cx: &mut EventContext<'_>| {
//!     Box::pin(async move {
//!         match save(&person.name).await {
//!             Ok(()) => cx.info("Saved."),
//!             Err(error) => cx.fail(error),
//!         }
//!     })
//! });
//! # fn of<C: bails::Component<Person>>(_: C) {}
//! # of(button);
//! ```
//!
//! The order is the same: the next handler of a submit runs once the future of the one before is done.

use std::future::ready;

use crate::{BoxFuture, EventContext};

/// What an event runs with the page's state: a closure `Fn(&mut S, &mut EventContext<'_>)`, or an [`Awaited`] one.
pub trait EventHandler<S>: Send + Sync {
    /// Runs with the page's `state`, the context acting for the component of the handler.
    fn handle<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()>;
}

impl<S, F> EventHandler<S> for F
where
    F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync,
{
    fn handle<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        self(state, cx);
        Box::pin(ready(()))
    }
}

/// The [`EventHandler`] of a closure that gives a future, as [`Button::new_async`](crate::Button::new_async) takes.
#[derive(Clone, Copy, Debug)]
pub struct Awaited<F>(pub(crate) F);

impl<S, F> EventHandler<S> for Awaited<F>
where
    F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync,
{
    fn handle<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        (self.0)(state, cx)
    }
}

/// A handler that runs once the session kept what the browser told of itself.
pub(crate) struct KeepsClientInfo<H>(pub(crate) H);

impl<S, H: EventHandler<S>> EventHandler<S> for KeepsClientInfo<H> {
    fn handle<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        cx.keep_client_info();
        self.0.handle(state, cx)
    }
}
