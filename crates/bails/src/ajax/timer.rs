//! Timers (#186), as Wicket's `AbstractAjaxTimerBehavior` and `AjaxSelfUpdatingTimerBehavior`: a component whose
//! element the client sends the event [`TIMER_EVENT`](super::TIMER_EVENT) at an interval, while the page shows it.

use std::borrow::Cow;
use std::time::Duration;

use super::TIMER_EVENT;
use crate::Model;

/// The interval of a component's timer (#186), and while when it runs: see
/// [`ComponentExt::on_timer`](crate::ComponentExt::on_timer).
///
/// ```
/// use std::time::Duration;
///
/// use bails::ajax::Timer;
///
/// struct Job {
///     done: bool,
/// }
///
/// // Every two seconds, until the job is done.
/// let timer = Timer::every(Duration::from_secs(2)).when(|job: &Job| !job.done);
/// ```
pub struct Timer<S> {
    interval: Duration,
    when: Option<Box<dyn Model<S, Value = bool>>>,
}

/// The shortest interval of a timer: 100 ms.
pub const SHORTEST_TIMER_INTERVAL: Duration = Duration::from_millis(100);

/// The event of the timer `number` of an element (#1442), counted from 1: `timer`, `timer-2`, `timer-3`. The timers of a
/// widget's own come first, then the component's in the order they were added, then its behaviors'.
pub fn timer_event(number: usize) -> Cow<'static, str> {
    if number <= 1 {
        Cow::Borrowed(TIMER_EVENT)
    } else {
        Cow::Owned(format!("{TIMER_EVENT}-{number}"))
    }
}

/// What [`TIMER_ATTRIBUTE`](super::TIMER_ATTRIBUTE) holds for the timer `number` of an element (#1442): its interval in
/// milliseconds, after its event and a colon from the second on, as `timer-2:5000`.
pub fn timer_token(number: usize, interval: Duration) -> String {
    let interval = interval.as_millis();
    if number <= 1 {
        interval.to_string()
    } else {
        format!("{}:{interval}", timer_event(number))
    }
}

/// The number of the timer whose event is `event`, as [`timer_event`] names it.
pub(crate) fn timer_number(event: &str) -> Option<usize> {
    let rest = event.strip_prefix(TIMER_EVENT)?;
    let number = if rest.is_empty() {
        1
    } else {
        rest.strip_prefix('-')?.parse().ok()?
    };
    (timer_event(number) == event).then_some(number)
}

impl<S> Timer<S> {
    /// A timer that fires every `interval`.
    ///
    /// # Panics
    ///
    /// When `interval` is shorter than [`SHORTEST_TIMER_INTERVAL`], 100 ms: each tick is a request to the server, which
    /// a shorter one would flood, and the browser and the network do not keep to a shorter one anyway.
    pub fn every(interval: Duration) -> Self {
        assert!(
            interval >= SHORTEST_TIMER_INTERVAL,
            "a timer fires every {} ms at least, not every {} ms: each tick is a request to the server",
            SHORTEST_TIMER_INTERVAL.as_millis(),
            interval.as_millis()
        );
        Self { interval, when: None }
    }

    /// The timer runs only while `when` gives `true`: the element gets it while the page renders the component with a
    /// state for which it does, and a tick that comes once it does not is not handled. A handler that changes the state
    /// so that it does not, and [adds](crate::EventContext::add) the component, stops it, as Wicket's `stop(target)`.
    pub fn when(mut self, when: impl Model<S, Value = bool> + 'static) -> Self {
        self.when = Some(Box::new(when));
        self
    }

    /// How often it fires.
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Whether it runs for `state`.
    pub(crate) fn runs(&self, state: &S) -> bool {
        self.when.as_ref().is_none_or(|when| when.get(state))
    }
}

impl<S> std::fmt::Debug for Timer<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timer")
            .field("interval", &self.interval)
            .field("when", &self.when.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timer_runs_while_its_condition_holds() {
        let timer = Timer::every(Duration::from_secs(1)).when(|count: &u32| *count < 3);
        assert!(timer.runs(&2));
        assert!(!timer.runs(&3));
        assert!(Timer::<u32>::every(SHORTEST_TIMER_INTERVAL).runs(&7));
    }

    #[test]
    fn a_timers_event_gives_its_number() {
        for number in [1, 2, 13] {
            assert_eq!(timer_number(&timer_event(number)), Some(number));
        }
        for event in [
            "timers", "timer-", "timer-0", "timer-1", "timer-02", "timer-+2", "click",
        ] {
            assert_eq!(timer_number(event), None, "{event}");
        }
    }

    #[test]
    #[should_panic(expected = "a timer fires every 100 ms at least, not every 99 ms")]
    fn a_timer_fires_every_100_ms_at_least() {
        let _ = Timer::<()>::every(Duration::from_millis(99));
    }
}
