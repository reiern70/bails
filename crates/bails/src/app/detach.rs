//! Events that run to their end when the browser stops waiting for them (#176).
//!
//! A browser that sends a form again before the first answer came drops the first request, and a server cancels what
//! a dropped request was doing. Its event, which spent its page's render, would then never save the version the second
//! request waits for. So a server's adapter runs each request that may send an event on a task of its own, with a
//! [`Detach`] in its extensions, and cancels the task with its connection only until the application detached it: once
//! the render's id was checked and the render spent, as many at once as [`AppBuilder::detached_events`] allows.
//!
//! [`AppBuilder::detached_events`]: crate::AppBuilder::detached_events

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::{Exchange, Inner};

/// Whether a request runs to its end when its connection drops (#176): what a server's adapter puts into the extensions
/// of a request that may send an event, and runs on a task of its own. Until the application
/// [detaches](Self::is_detached) the request, the adapter cancels the task when the connection drops, as it cancels
/// any request; after, the task runs on, and the event saves the version a double submit goes to. `bails-axum` does
/// this for each `POST` and each `GET` that names an event.
#[derive(Clone, Debug, Default)]
pub struct Detach(Arc<AtomicBool>);

impl Detach {
    /// A request not detached yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the application detached the request: it runs to its end, also once its connection dropped.
    pub fn is_detached(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// One of the application's places for detached events, which the request holds until it ends.
pub(crate) struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Inner {
    /// Detaches the request, whose event spent its render (#176), when its adapter can and a place is free; else it
    /// runs as any request, cancelled with its connection.
    pub(crate) fn detach(&self, exchange: &Exchange) {
        let Some(detach) = exchange.parts.extensions.get::<Detach>() else {
            return;
        };
        if detach.is_detached() {
            return;
        }
        let limit = self.detached_events;
        let mut count = self.detached.load(Ordering::Acquire);
        loop {
            if count >= limit {
                tracing::debug!(
                    limit,
                    "as many events as allowed run detached: this one stays with its connection"
                );
                return;
            }
            match self
                .detached
                .compare_exchange_weak(count, count + 1, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => break,
                Err(now) => count = now,
            }
        }
        *exchange
            .detached
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Place(Arc::clone(&self.detached)));
        detach.0.store(true, Ordering::Release);
    }
}
