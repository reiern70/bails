//! How the server slows a session down (#419), as Advanced Widgets' `Throttle`: the user chooses, for their own session
//! only, a delay before each of its Ajax events is answered and a speed its uploads are read at, so the veils, the
//! progress bars and the pauses show on a fast network. Off by default, and bounded: a few delays and speeds, and at most
//! [`MAX_SLOWED`] requests of a session slowed down at once, the others answered at full speed.
//!
//! ```
//! use bails::EventContext;
//! use bails::slowdown::{AnswerDelay, Slowdown, UploadSpeed};
//!
//! fn slow(cx: &mut EventContext<'_>) {
//!     cx.set_slowdown(Slowdown {
//!         delay: AnswerDelay::Second,
//!         upload: UploadSpeed::Slow,
//!     });
//! }
//! ```
//!
//! The session keeps it ([`EventContext::set_slowdown`](crate::EventContext::set_slowdown)); a handler reads it with
//! [`EventContext::slowdown`](crate::EventContext::slowdown), a page with
//! [`PageContext::slowdown`](crate::PageContext::slowdown), a component as it renders with [`current::slowdown`].
//! An event whose Ajax call is [`unslowed`](crate::ajax::AjaxAttributes::unslowed) never waits, so the components that
//! change it take effect at once.
//! Neither the requests without JavaScript nor those over a page's socket wait.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::clock::Instant;

use http::Method;
use http::header::CONTENT_TYPE;
use http::request::Parts;
use serde::{Deserialize, Serialize};

use crate::BoxFuture;
#[cfg(doc)]
use crate::current;
use crate::push::Timer;
use crate::state::SessionId;

/// Bails' own parameter of the Ajax calls whose events never wait, with any value:
/// [`AjaxAttributes::unslowed`](crate::ajax::AjaxAttributes::unslowed).
pub const EXEMPT_PARAM: &str = "bails-unslowed";

/// How many requests of a session are slowed down at once, at most.
pub const MAX_SLOWED: usize = 2;

/// How the server slows a session down: none by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Slowdown {
    /// How long the server waits before it answers each Ajax event.
    pub delay: AnswerDelay,
    /// How fast the server reads the files sent.
    pub upload: UploadSpeed,
}

impl Slowdown {
    /// Whether anything slows down.
    pub fn is_slowing(&self) -> bool {
        *self != Self::default()
    }
}

/// How long the server waits before it answers an Ajax event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnswerDelay {
    /// No waiting.
    #[default]
    None,
    /// Half a second.
    HalfSecond,
    /// A second.
    Second,
    /// Two seconds.
    TwoSeconds,
    /// Five seconds.
    FiveSeconds,
}

impl AnswerDelay {
    /// Every delay, shortest first.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::HalfSecond,
        Self::Second,
        Self::TwoSeconds,
        Self::FiveSeconds,
    ];

    /// How long the server waits.
    pub fn duration(self) -> Duration {
        Duration::from_millis(match self {
            Self::None => 0,
            Self::HalfSecond => 500,
            Self::Second => 1000,
            Self::TwoSeconds => 2000,
            Self::FiveSeconds => 5000,
        })
    }

    /// Its name in forms and texts: `none`, `half-second`, `second`, `two-seconds`, `five-seconds`.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::HalfSecond => "half-second",
            Self::Second => "second",
            Self::TwoSeconds => "two-seconds",
            Self::FiveSeconds => "five-seconds",
        }
    }

    /// The delay [`name`](Self::name) gives `name`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|delay| delay.name() == name)
    }
}

/// How fast the server reads the files a session sends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UploadSpeed {
    /// As fast as they come.
    #[default]
    Full,
    /// A megabyte a second.
    Megabyte,
    /// 256 kilobytes a second.
    QuarterMegabyte,
    /// 64 kilobytes a second.
    Slow,
}

impl UploadSpeed {
    /// Every speed, fastest first.
    pub const ALL: [Self; 4] = [Self::Full, Self::Megabyte, Self::QuarterMegabyte, Self::Slow];

    /// The bytes the server reads a second; `None` at full speed.
    pub fn bytes_per_second(self) -> Option<u64> {
        match self {
            Self::Full => None,
            Self::Megabyte => Some(1024 * 1024),
            Self::QuarterMegabyte => Some(256 * 1024),
            Self::Slow => Some(64 * 1024),
        }
    }

    /// Its name in forms and texts: `full`, `megabyte`, `quarter-megabyte`, `slow`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Megabyte => "megabyte",
            Self::QuarterMegabyte => "quarter-megabyte",
            Self::Slow => "slow",
        }
    }

    /// The speed [`name`](Self::name) gives `name`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|speed| speed.name() == name)
    }
}

/// Whether the request of `parts` sends files: a multipart `POST`, or a chunk of a resumable upload by `PATCH` or `POST`.
pub(crate) fn is_upload(parts: &Parts) -> bool {
    let Some(kind) = parts.headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok()) else {
        return false;
    };
    let kind = kind.trim_start().to_ascii_lowercase();
    let post = parts.method == Method::POST;
    (post && kind.starts_with("multipart/"))
        || ((post || parts.method == Method::PATCH) && kind.starts_with("application/offset+octet-stream"))
}

/// The requests of each session slowed down now.
#[derive(Debug, Default)]
pub(crate) struct Slowed(Mutex<HashMap<SessionId, usize>>);

impl Slowed {
    /// A permit to slow down a request of `session`; `None` while [`MAX_SLOWED`] of its requests are.
    pub(crate) fn permit(self: &Arc<Self>, session: &SessionId) -> Option<Permit> {
        let mut slowed = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let count = slowed.entry(session.clone()).or_default();
        if *count >= MAX_SLOWED {
            return None;
        }
        *count += 1;
        Some(Permit {
            slowed: Arc::clone(self),
            session: session.clone(),
        })
    }

    #[cfg(test)]
    fn count(&self, session: &SessionId) -> usize {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(session)
            .copied()
            .unwrap_or_default()
    }
}

/// The speed a body is read at, from the moment it is first read, for a request slowed down.
pub(crate) struct Pace {
    bytes_per_second: u64,
    timer: Timer,
    started: Option<Instant>,
    _permit: Permit,
}

impl Pace {
    pub(crate) fn new(bytes_per_second: u64, timer: Timer, permit: Permit) -> Self {
        Self {
            bytes_per_second: bytes_per_second.max(1),
            timer,
            started: None,
            _permit: permit,
        }
    }

    /// How long to wait before reading on once `read` bytes came; `None` when the body may be read at once.
    pub(crate) fn wait(&mut self, read: u64) -> Option<Duration> {
        let started = *self.started.get_or_insert_with(Instant::now);
        let nanos = u128::from(read) * 1_000_000_000 / u128::from(self.bytes_per_second);
        let due = Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX));
        due.checked_sub(started.elapsed()).filter(|wait| !wait.is_zero())
    }

    pub(crate) fn sleep(&self, wait: Duration) -> BoxFuture<'static, ()> {
        self.timer.sleep(wait)
    }
}

/// A request of a session slowed down, until it is dropped.
#[derive(Debug)]
pub(crate) struct Permit {
    slowed: Arc<Slowed>,
    session: SessionId,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut slowed = self.slowed.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = slowed.get_mut(&self.session) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                slowed.remove(&self.session);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(method: Method, kind: &str) -> Parts {
        let (parts, ()) = http::Request::builder()
            .method(method)
            .header(CONTENT_TYPE, kind)
            .body(())
            .unwrap()
            .into_parts();
        parts
    }

    #[test]
    fn names_read_back_and_nothing_else_does() {
        for delay in AnswerDelay::ALL {
            assert_eq!(AnswerDelay::parse(delay.name()), Some(delay));
        }
        for speed in UploadSpeed::ALL {
            assert_eq!(UploadSpeed::parse(speed.name()), Some(speed));
        }
        assert_eq!(AnswerDelay::parse("ten-seconds"), None);
        assert_eq!(UploadSpeed::parse(""), None);
        assert!(!Slowdown::default().is_slowing());
        assert_eq!(AnswerDelay::FiveSeconds.duration(), Duration::from_secs(5));
        assert_eq!(UploadSpeed::Full.bytes_per_second(), None);
    }

    #[test]
    fn only_files_sent_are_uploads() {
        assert!(is_upload(&parts(Method::POST, "multipart/form-data; boundary=x")));
        assert!(is_upload(&parts(Method::PATCH, "application/offset+octet-stream")));
        assert!(is_upload(&parts(Method::POST, "Application/Offset+Octet-Stream")));
        assert!(!is_upload(&parts(Method::PUT, "multipart/form-data; boundary=x")));
        assert!(!is_upload(&parts(Method::POST, "application/x-www-form-urlencoded")));
        assert!(!is_upload(&parts(Method::PATCH, "application/json")));
    }

    #[test]
    fn a_body_is_read_no_faster_than_its_pace() {
        let slowed = Arc::new(Slowed::default());
        let timer = Timer::new(|_| Box::pin(std::future::ready(())));
        let mut pace = Pace::new(1000, timer, slowed.permit(&SessionId::generate()).unwrap());
        assert_eq!(pace.wait(0), None, "the first piece at once");
        let wait = pace.wait(500).expect("half a second's bytes wait");
        assert!(
            wait <= Duration::from_millis(500) && wait > Duration::from_millis(400),
            "{wait:?}"
        );
        assert!(pace.wait(2000).unwrap() > Duration::from_millis(1900));
        drop(pace);
        assert!(slowed.0.lock().unwrap().is_empty(), "its permit goes with it");
    }

    #[test]
    fn a_session_slows_down_two_requests_at_once_at_most() {
        let slowed = Arc::new(Slowed::default());
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let first = slowed.permit(&ana).unwrap();
        let second = slowed.permit(&ana).unwrap();
        assert!(slowed.permit(&ana).is_none(), "a third waits not");
        assert!(slowed.permit(&luis).is_some(), "another session has its own");
        drop(first);
        let third = slowed.permit(&ana).unwrap();
        drop((second, third));
        assert_eq!(slowed.count(&ana), 0);
        assert!(
            slowed.0.lock().unwrap().is_empty(),
            "nothing is kept for a session no longer slowed down"
        );
    }
}
