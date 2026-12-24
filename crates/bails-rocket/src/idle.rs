//! The wait for the start of a form's body (#1670), which Rocket reads before it routes the request, so before the
//! application can bound the wait itself: the connection does, from a request's head to its first fairing.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use rocket::fairing::{Fairing, Info, Kind};
use rocket::http::Status;
use rocket::listener::Endpoint;
use rocket::{Data, Orbit, Request, Response, Rocket};

use crate::listener::reading;

/// What an HTTP/2 connection starts with, and no request of HTTP/1 does.
const HTTP2: &[u8] = b"PRI ";

/// The patience of each address served on a [`Watched`](crate::Watched) listener.
static SERVED: Mutex<BTreeMap<SocketAddr, Weak<Patience>>> = Mutex::new(BTreeMap::new());

fn served() -> MutexGuard<'static, BTreeMap<SocketAddr, Weak<Patience>>> {
    SERVED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long the connections of a listener wait for the start of a body: as long as the most patient of its
/// applications, in milliseconds; 0 until they said.
#[derive(Default)]
pub(crate) struct Patience(AtomicU64);

impl Patience {
    /// That of the connections served at `address`.
    pub(crate) fn at(address: SocketAddr) -> Arc<Self> {
        let mut served = served();
        served.retain(|_, patience| patience.strong_count() > 0);
        if let Some(patience) = served.get(&address).and_then(Weak::upgrade) {
            return patience;
        }
        let patience = Arc::new(Self::default());
        served.insert(address, Arc::downgrade(&patience));
        patience
    }

    /// The wait; `None` when there is no bound.
    pub(crate) fn wait(&self) -> Option<Duration> {
        match self.0.load(Ordering::Relaxed) {
            0 | u64::MAX => None,
            millis => Some(Duration::from_millis(millis)),
        }
    }

    /// Waits for `idle` at least; without a bound when it is zero.
    fn allow(&self, idle: Duration) {
        let millis = match idle.is_zero() {
            true => u64::MAX,
            false => u64::try_from(idle.as_millis()).unwrap_or(u64::MAX).max(1),
        };
        self.0.fetch_max(millis, Ordering::Relaxed);
    }
}

/// Where the reading of a connection is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Reading {
    /// At its start: so many bytes of [`HTTP2`] came.
    Start(usize),
    /// In a request's head, or before it: whether a line just ended.
    Head { line_ended: bool },
    /// Past a request's head, which Rocket did not give its fairings yet: it waits for the start of its body.
    Body,
    /// The wait for the start of a body was too long.
    Stalled,
    /// The request is with Rocket's fairings and routes, which bound their own waits.
    Routed,
    /// The connection is no longer read as HTTP/1.
    Other,
}

impl Reading {
    /// Notes the `bytes` that came.
    pub(crate) fn came(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            *self = match (*self, byte) {
                (Self::Start(matched), byte) if byte == HTTP2[matched] => match matched + 1 {
                    all if all == HTTP2.len() => Self::Other,
                    matched => Self::Start(matched),
                },
                (Self::Head { line_ended: true }, b'\n') => Self::Body,
                (Self::Start(_) | Self::Head { .. }, b'\n') => Self::Head { line_ended: true },
                (Self::Head { line_ended }, b'\r') => Self::Head { line_ended },
                (Self::Start(_) | Self::Head { .. }, _) => Self::Head { line_ended: false },
                _ => return,
            };
        }
    }

    /// Rocket gave its request to the fairings.
    fn routed(&mut self) {
        if !matches!(self, Self::Stalled | Self::Other) {
            *self = Self::Routed;
        }
    }

    /// Its request is answered with `status`.
    fn answered(&mut self, status: Status) {
        if status == Status::SwitchingProtocols {
            *self = Self::Other;
        } else if *self == Self::Routed {
            *self = Self::Head { line_ended: false };
        }
    }
}

/// Tells the connections how long the application waits for a body, and when Rocket read the start of one.
pub(crate) struct IdleBodies(pub(crate) Duration);

#[rocket::async_trait]
impl Fairing for IdleBodies {
    fn info(&self) -> Info {
        Info {
            name: "Bails: idle bodies",
            kind: Kind::Liftoff | Kind::Request | Kind::Response,
        }
    }

    async fn on_liftoff(&self, rocket: &Rocket<Orbit>) {
        for address in rocket.endpoints().filter_map(Endpoint::socket_addr) {
            Patience::at(address).allow(self.0);
        }
    }

    async fn on_request(&self, request: &mut Request<'_>, _: &mut Data<'_>) {
        reading(request, Reading::routed);
    }

    async fn on_response<'r>(&self, request: &'r Request<'_>, response: &mut Response<'r>) {
        reading(request, |reading| reading.answered(response.status()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(pieces: &[&str]) -> Reading {
        let mut reading = Reading::Start(0);
        for piece in pieces {
            reading.came(piece.as_bytes());
        }
        reading
    }

    #[test]
    fn a_body_is_waited_for_from_the_end_of_the_head() {
        assert_eq!(
            after(&["POST / HTTP/1.1\r\nHost: a\r\n"]),
            Reading::Head { line_ended: true }
        );
        assert_eq!(after(&["POST / HTTP/1.1\r\nHost: a\r\n\r\n"]), Reading::Body);
        assert_eq!(after(&["P", "OST / HTTP/1.1\r\n\r", "\na=b"]), Reading::Body);
        assert_eq!(after(&["PRINT / HTTP/1.1\n\n"]), Reading::Body);
    }

    #[test]
    fn a_connection_of_http_2_is_left_alone() {
        assert_eq!(after(&["PR", "I * HTTP/2.0\r\n\r\nSM\r\n\r\n"]), Reading::Other);
    }

    #[test]
    fn only_the_wait_before_the_fairings_counts() {
        let mut reading = after(&["POST / HTTP/1.1\r\n\r\n"]);
        reading.routed();
        reading.came(b"a\n\n");
        assert_eq!(reading, Reading::Routed);
        reading.answered(Status::Ok);
        reading.came(b"GET / HTTP/1.1\r\n\r\n");
        assert_eq!(reading, Reading::Body);
        reading.routed();
        reading.answered(Status::SwitchingProtocols);
        reading.came(b"\n\n");
        assert_eq!(reading, Reading::Other);
    }
}
