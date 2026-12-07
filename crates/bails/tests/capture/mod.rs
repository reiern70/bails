//! How a test sees what its thread logs with `tracing` (#365): every test of these binaries that sets a subscriber of
//! its own sets it with [`set_default`], never with `tracing::subscriber::set_default` alone.
//!
//! `tracing` keeps, for each place that logs (a callsite), whether any subscriber cares for it: it asks the first time
//! the place logs, and keeps the answer until a new subscriber is set. While a single subscriber is known
//! (`has_just_one` of tracing-core's `Dispatchers`), it asks only the default of the thread that logs there first. A
//! test's subscriber, its own thread's default, is then not asked when another test, on a thread with no subscriber,
//! logs at the same place first: the place is kept as one nobody cares for (`Interest::never`), and the test's
//! subscriber misses what its own thread logs there. So a test of `message_attributes.rs` failed one run in five on
//! sixteen threads: the other tests of its binary warn at the same `tracing::warn!`, on threads of their own.
//!
//! [`set_default`] first installs, once for the binary, a global default that cares for every place "sometimes": no
//! place is kept as one nobody cares for, and at each event `tracing` asks the default of the thread that logs it.

use std::sync::Once;

use tracing::subscriber::{self, DefaultGuard, Interest};
use tracing::{Event, Metadata, Subscriber, span};

/// Sets `subscriber` as the thread's default until the guard goes, as `tracing::subscriber::set_default` does, once
/// the global default that keeps no place as one nobody cares for is installed.
///
/// # Panics
///
/// If another global default of `tracing` was set: it would answer for the places in its stead.
pub fn set_default<S: Subscriber + Send + Sync + 'static>(subscriber: S) -> DefaultGuard {
    static GLOBAL: Once = Once::new();
    GLOBAL.call_once(|| {
        subscriber::set_global_default(Sometimes)
            .expect("no other global default of `tracing` is set: the tests' subscribers would miss events (#365)");
    });
    subscriber::set_default(subscriber)
}

/// The global default: it cares for every place "sometimes", and for no event of a thread without a subscriber.
struct Sometimes;

impl Subscriber for Sometimes {
    fn register_callsite(&self, _metadata: &'static Metadata<'static>) -> Interest {
        Interest::sometimes()
    }

    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        false
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, _event: &Event<'_>) {}

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}
