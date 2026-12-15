//! The clocks the core reads (#752): the operating system's where the standard library has them, and on
//! `wasm32-unknown-unknown`, where it has none, the clock the host gives with [`set_clock`](crate::set_clock).

use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub(crate) use std::time::Instant;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub(crate) use hosted::Instant;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use hosted::set_clock;

/// The time of day.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub(crate) fn system_now() -> SystemTime {
    SystemTime::now()
}

/// The time of day.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub(crate) fn system_now() -> SystemTime {
    UNIX_EPOCH + hosted::since_epoch()
}

/// The time now, in milliseconds since the Unix epoch.
pub(crate) fn now_millis() -> u64 {
    let since = system_now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

#[cfg_attr(not(all(target_arch = "wasm32", target_os = "unknown")), allow(dead_code))]
mod hosted {
    use std::ops::{Add, AddAssign, Sub, SubAssign};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    static CLOCK: OnceLock<fn() -> Duration> = OnceLock::new();
    static LATEST: AtomicU64 = AtomicU64::new(0);

    /// Gives the core the time of day where the standard library has no clock, as on Cloudflare Workers: `clock`
    /// answers the time since the Unix epoch, as `Date.now()` does. Given once, before the first request; a second
    /// clock is ignored.
    pub fn set_clock(clock: fn() -> Duration) {
        let _ = CLOCK.set(clock);
    }

    pub(super) fn since_epoch() -> Duration {
        let clock = CLOCK
            .get()
            .expect("bails::set_clock must be called before the first request");
        clock()
    }

    /// A moment of the host's clock that never goes back, even when the time of day does.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub(crate) struct Instant(Duration);

    impl Instant {
        pub(crate) fn now() -> Self {
            Self::at(since_epoch())
        }

        fn at(since_epoch: Duration) -> Self {
            let nanos = u64::try_from(since_epoch.as_nanos()).unwrap_or(u64::MAX);
            let latest = LATEST.fetch_max(nanos, Ordering::Relaxed).max(nanos);
            Self(Duration::from_nanos(latest))
        }

        pub(crate) fn duration_since(&self, earlier: Self) -> Duration {
            self.saturating_duration_since(earlier)
        }

        pub(crate) fn saturating_duration_since(&self, earlier: Self) -> Duration {
            self.0.saturating_sub(earlier.0)
        }

        pub(crate) fn elapsed(&self) -> Duration {
            Self::now().saturating_duration_since(*self)
        }

        pub(crate) fn checked_add(&self, duration: Duration) -> Option<Self> {
            self.0.checked_add(duration).map(Self)
        }

        pub(crate) fn checked_sub(&self, duration: Duration) -> Option<Self> {
            self.0.checked_sub(duration).map(Self)
        }
    }

    impl Add<Duration> for Instant {
        type Output = Self;

        fn add(self, duration: Duration) -> Self {
            self.checked_add(duration)
                .expect("overflow when adding a duration to an instant")
        }
    }

    impl AddAssign<Duration> for Instant {
        fn add_assign(&mut self, duration: Duration) {
            *self = *self + duration;
        }
    }

    impl Sub<Duration> for Instant {
        type Output = Self;

        fn sub(self, duration: Duration) -> Self {
            self.checked_sub(duration)
                .expect("overflow when subtracting a duration from an instant")
        }
    }

    impl SubAssign<Duration> for Instant {
        fn sub_assign(&mut self, duration: Duration) {
            *self = *self - duration;
        }
    }

    impl Sub for Instant {
        type Output = Duration;

        fn sub(self, earlier: Self) -> Duration {
            self.duration_since(earlier)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn instants_never_go_back_when_the_time_of_day_does() {
            let later = Instant::at(Duration::from_secs(2_000_000_000));
            let after = Instant::at(Duration::from_secs(1_999_999_990));
            assert!(after >= later);
            assert_eq!(after.duration_since(later), Duration::ZERO);
            assert_eq!(
                (later + Duration::from_secs(5)).duration_since(later),
                Duration::from_secs(5)
            );
        }
    }
}
