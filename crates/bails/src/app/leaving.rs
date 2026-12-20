//! The events sent as a page is left (#1219), which the same page, asked for again right after, waits for.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::{Exchange, Inner, security};
use crate::push::Timer;
use crate::{SessionId, StateToken};

/// The first pause between two looks, which doubles up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: Duration = Duration::from_millis(2);

const LONGEST_PAUSE: Duration = Duration::from_millis(50);

/// The versions whose last event runs, with how many of them do.
#[derive(Clone, Default)]
pub(crate) struct Leavings(Arc<Mutex<HashMap<(SessionId, StateToken), usize>>>);

/// One event that runs as its page is left, until dropped.
pub(crate) struct Leaving {
    of: Leavings,
    key: (SessionId, StateToken),
}

impl Leavings {
    /// Notes an event of the version `token` finds, with a render's id or without.
    pub(crate) fn start(&self, session: SessionId, token: &str) -> Leaving {
        let key = (session, StateToken::new(security::without_render(token)));
        *self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key.clone())
            .or_default() += 1;
        Leaving { of: self.clone(), key }
    }

    fn has(&self, key: &(SessionId, StateToken)) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).contains_key(key)
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        let mut running = self.of.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = running.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 {
                running.remove(&self.key);
            }
        }
    }
}

impl Inner {
    /// Waits for the events of the version `token` finds that were sent as its page was left, for up to the
    /// [stale wait](crate::AppBuilder::stale_wait), with the runtime's [`Timer`]; without one, not at all.
    pub(crate) async fn left(&self, exchange: &Exchange, token: &StateToken) {
        let Some(timer) = exchange.parts.extensions.get::<Timer>() else {
            return;
        };
        let key = (exchange.session_id(), token.clone());
        let deadline = Instant::now() + self.stale_wait;
        let mut pause = FIRST_PAUSE;
        while self.leavings.has(&key) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            timer.sleep(pause.min(left)).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }
}
