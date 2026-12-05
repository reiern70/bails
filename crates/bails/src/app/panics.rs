//! Panics caught at the boundary of one request, or of one event over a page's socket (#156), so that they are
//! answered with a `500` instead of dropping the connection, and logged once.
//!
//! [`catch`] polls a request's future inside [`std::panic::catch_unwind`]. A panic ends the future: it is dropped and
//! never polled again, and what it changed of the request's own copies (the page's state, its session) goes with it.
//! What it shares with other requests it reaches only through the stores, the hub and the bus, whose locks no
//! application code runs under, and which all recover from poisoning.
//!
//! The location of a panic is known only to the panic hook, so the application installs one, once per process, which
//! chains to the hook it finds. While a catch of Bails is polling on a thread, the hook keeps the panic's message,
//! location and backtrace there for the catch, and calls the hook before it only when the application
//! [forwards](crate::AppBuilder::forward_panics) them; elsewhere, as in a task the request spawned, it calls the
//! hook before it alone.

use std::any::Any;
use std::backtrace::{Backtrace, BacktraceStatus};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::future::Future;
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind};
use std::pin::Pin;
use std::sync::Once;
use std::task::{Context, Poll};

use crate::BoxFuture;

thread_local! {
    /// How the catches of Bails polling on this thread stand.
    static CATCHING: Cell<Catching> = const { Cell::new(Catching { depth: 0, forward: false }) };

    /// The last panic the hook kept for a catch on this thread.
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

/// How many catches of Bails are polling on a thread, and whether the innermost forwards its panics to the hook
/// before Bails'.
#[derive(Clone, Copy)]
struct Catching {
    depth: u32,
    forward: bool,
}

/// What the hook keeps of a panic.
struct Kept {
    message: String,
    location: Option<String>,
    backtrace: Option<String>,
}

/// A panic caught while answering a request: its message, and where it happened, when the hook of Bails saw it.
#[derive(Debug)]
pub(crate) struct Panic {
    pub(crate) message: String,
    pub(crate) location: Option<String>,
    /// The backtrace, when `RUST_BACKTRACE` asks for one.
    pub(crate) backtrace: Option<String>,
}

impl fmt::Display for Panic {
    /// `panicked at src/pages.rs:42:9: the message`, as Rust writes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.location {
            Some(location) => write!(f, "panicked at {location}: {}", self.message),
            None => write!(f, "panicked: {}", self.message),
        }
    }
}

/// Installs the hook of Bails, once per process, before the hook it finds.
pub(crate) fn install() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info: &PanicHookInfo<'_>| {
            // A thread whose locals are gone already polls no catch.
            let catching = CATCHING.try_with(Cell::get).unwrap_or(Catching {
                depth: 0,
                forward: false,
            });
            if catching.depth == 0 {
                before(info);
                return;
            }
            let kept = Kept {
                message: message(info.payload()),
                location: info
                    .location()
                    .map(|at| format!("{}:{}:{}", at.file(), at.line(), at.column())),
                backtrace: backtrace(),
            };
            let _ = KEPT.try_with(|cell| cell.replace(Some(kept)));
            if catching.forward {
                before(info);
            }
        }));
    });
}

/// The backtrace of the panic, when `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` asks for one.
fn backtrace() -> Option<String> {
    let backtrace = Backtrace::capture();
    (backtrace.status() == BacktraceStatus::Captured).then(|| backtrace.to_string())
}

/// The message of a panic's payload: the text of `panic!`, or a word for another payload.
fn message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "Box<dyn Any>".to_owned()
    }
}

/// A catch of Bails polling on this thread, until it is dropped.
struct Polling(Catching);

impl Polling {
    fn enter(forward: bool) -> Self {
        let before = CATCHING.get();
        CATCHING.set(Catching {
            depth: before.depth + 1,
            forward,
        });
        KEPT.set(None);
        Self(before)
    }

    /// The panic caught, with what the hook kept of it.
    fn caught(&self, payload: &(dyn Any + Send)) -> Panic {
        match KEPT.take() {
            Some(kept) => Panic {
                message: kept.message,
                location: kept.location,
                backtrace: kept.backtrace,
            },
            // The application replaced the hook, or the panic was resumed without one.
            None => Panic {
                message: message(payload),
                location: None,
                backtrace: None,
            },
        }
    }
}

impl Drop for Polling {
    fn drop(&mut self) {
        CATCHING.set(self.0);
    }
}

/// `future`, whose panic, while it is polled, ends it with [`Err`]; `forward` when the panic goes to the hook before
/// Bails' too.
pub(crate) fn catch<'a, T>(future: impl Future<Output = T> + Send + 'a, forward: bool) -> Caught<'a, T> {
    Caught {
        future: Some(Box::pin(future)),
        forward,
    }
}

/// Runs `run`, whose panic gives [`Err`], as [`catch`] does for a future.
pub(crate) fn catch_now<T>(run: impl FnOnce() -> T, forward: bool) -> Result<T, Panic> {
    let polling = Polling::enter(forward);
    catch_unwind(AssertUnwindSafe(run)).map_err(|payload| polling.caught(&*payload))
}

/// What [`catch`] gives.
pub(crate) struct Caught<'a, T> {
    /// The future, until it is done or panicked.
    future: Option<BoxFuture<'a, T>>,
    forward: bool,
}

impl<T> Future for Caught<'_, T> {
    type Output = Result<T, Panic>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let forward = self.forward;
        let Some(future) = self.future.as_mut() else {
            panic!("a caught future polled after it was done");
        };
        let polling = Polling::enter(forward);
        // The future is the request's: after a panic nothing polls it again, and it is dropped with what it changed.
        match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(cx))) {
            Ok(Poll::Pending) => Poll::Pending,
            Ok(Poll::Ready(output)) => {
                self.future = None;
                Poll::Ready(Ok(output))
            }
            Err(payload) => {
                let panic = polling.caught(&*payload);
                drop(payload);
                let future = self.future.take();
                // Its locals are dropped with it, and their `Drop` may panic too.
                let _ = catch_unwind(AssertUnwindSafe(move || drop(future)));
                drop(polling);
                Poll::Ready(Err(panic))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::future::ready;

    fn poll<T>(future: &mut Caught<'_, T>) -> Poll<Result<T, Panic>> {
        Pin::new(future).poll(&mut Context::from_waker(std::task::Waker::noop()))
    }

    #[test]
    fn a_future_that_panics_ends_with_its_message_and_location() {
        install();
        let mut caught = catch(
            async {
                let text = String::from("boom");
                if !text.is_empty() {
                    panic!("{text} at once");
                }
            },
            false,
        );

        let Poll::Ready(Err(panic)) = poll(&mut caught) else {
            panic!("not caught");
        };

        assert_eq!(panic.message, "boom at once");
        let location = panic.location.expect("the hook saw it");
        assert!(location.starts_with(file!()), "{location}");
        assert_eq!(CATCHING.get().depth, 0, "left");
    }

    #[test]
    fn a_future_that_does_not_panic_gives_its_output() {
        install();
        let mut caught = catch(ready(7), false);

        assert!(matches!(poll(&mut caught), Poll::Ready(Ok(7))));
        assert_eq!(CATCHING.get().depth, 0);
    }

    #[test]
    fn catches_nest() {
        install();
        let mut outer = catch(
            async {
                let inner = catch(async { panic!("inner") }, false).await;
                assert_eq!(CATCHING.get().depth, 1, "the inner one left");
                inner.unwrap_err().message
            },
            false,
        );

        let Poll::Ready(Ok(message)) = poll(&mut outer) else {
            panic!("the inner catch took it");
        };
        assert_eq!(message, "inner");
    }

    #[test]
    fn a_closure_that_panics_gives_its_panic() {
        install();
        let panic = catch_now(|| panic!("now"), false).unwrap_err();

        assert_eq!(panic.message, "now");
        assert!(panic.to_string().starts_with("panicked at "), "{panic}");
        assert_eq!(catch_now(|| 3, false).unwrap(), 3);
    }
}
