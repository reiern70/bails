//! WebSockets (#14): a page's two-way connection, for pages that talk with the server often and want their answers
//! soon, such as a chat. Over one socket the page gets what the server pushes (#13), as it does over server-sent events,
//! and sends its events, which the server answers as it answers them by Ajax (#10), in the same format
//! (`docs/ajax-protocol.md`, "WebSocket").
//!
//! An application takes sockets once it says so, with [`AppBuilder::websockets`](crate::AppBuilder::websockets): its
//! pages then have the `<meta name="bails-socket">` element ([`SOCKET_META`]), and those that subscribe to topics
//! connect to [`SOCKET_PATH`] rather than to [`PUSH_PATH`](crate::push::PUSH_PATH). By default, and wherever the socket
//! cannot open, pages get their pushes over server-sent events and send their events by Ajax.
//!
//! # The socket
//!
//! A socket is the connection of server-sent events in another frame: the same subscriptions, signed for the page and
//! its session, the same pushes, which the page gets again from the last one it got when it connects again, the same
//! limits, the same heartbeats and the same end, when the session ends. What the page sends over it are its events, as
//! the Ajax requests would send them, with the same request token: the server answers each with the Ajax answer, or
//! the status the request would have had.
//!
//! # Where it opens
//!
//! The core of Bails runs on any runtime and server, and the socket's frames on its connection are the server's
//! business. The application checks a request for [`SOCKET_PATH`] as it checks one for server-sent events, before
//! anything is upgraded: a `GET` from the page's own site, with `Origin`, the session's cookie and the page's tokens.
//! It takes it, with `101 Switching Protocols`, only when the server's adapter can upgrade it, which it says by putting
//! [`Upgrades`] into the request's extensions, and the answer's extensions then hold the [`Socket`], in an
//! [`Accepted`]: the adapter completes the handshake and passes the frames between the connection and the socket, as
//! `bails-axum` does. Without such an adapter the application answers `501 Not Implemented`, and the page keeps to
//! server-sent events and Ajax.
//!
//! # Cookies
//!
//! A socket's frames cannot set cookies. When the answer to an event sets some, as a login or a logout does, the frame
//! brings them sealed, for the session's cookie the browser has, and the page sends them to [`COOKIE_PATH`], which
//! sets them, before it applies the answer. A session the browser carries in a cookie, as
//! [`SealedSessionStore`](crate::SealedSessionStore) keeps it, sends its events by Ajax: other requests change that
//! cookie, which the socket would not see.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

pub use crate::app::socket::Socket;

/// The path of a page's WebSocket: `GET /_bails/socket?t=<token>&t=<token>[&last=<id>]`, with the query of
/// [`PUSH_PATH`](crate::push::PUSH_PATH).
pub const SOCKET_PATH: &str = "/_bails/socket";

/// The path that sets the cookies the answer to an event sent over a socket set: `POST /_bails/cookie`, with the
/// fields [`COOKIE_FIELD`] and [`TOKEN_FIELD`](crate::ajax::TOKEN_FIELD).
pub const COOKIE_PATH: &str = "/_bails/cookie";

/// The field of a request to [`COOKIE_PATH`] that holds the sealed cookies.
pub const COOKIE_FIELD: &str = "c";

/// The name of the `<meta>` element of the pages of an application that takes sockets, whose content is
/// [`SOCKET_PATH`].
pub const SOCKET_META: &str = "bails-socket";

/// The header of an event sent by Ajax while the page's own socket is open, with the value `1` (#1118): the server that
/// handles the event may not be the one that holds the socket.
pub const SOCKET_HEADER: &str = "Bails-Socket";

/// Put into a request's extensions by a server's adapter that can upgrade it to a WebSocket and pass the frames of a
/// [`Socket`]: without it, the application does not take a socket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Upgrades;

/// The [`Socket`] the application took, in the extensions of its `101 Switching Protocols` answer, for the adapter to
/// [take](Self::take).
#[derive(Clone)]
pub struct Accepted(Arc<Mutex<Option<Socket>>>);

impl Accepted {
    pub(crate) fn new(socket: Socket) -> Self {
        Self(Arc::new(Mutex::new(Some(socket))))
    }

    /// The socket; `None` once taken.
    pub fn take(&self) -> Option<Socket> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl fmt::Debug for Accepted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Accepted").finish_non_exhaustive()
    }
}

/// What a [`Socket`] gives the adapter to send to the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    /// A text frame.
    Text(String),
    /// A ping, the heartbeat that keeps proxies from closing the connection and finds one that broke; the browser
    /// answers it.
    Ping,
}

/// Why a [`Socket`] refuses what the page sent, and the code the adapter closes the connection with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Close {
    /// The close code.
    pub code: u16,
    /// The reason, for the close frame.
    pub reason: &'static str,
}

impl Close {
    /// A frame that is not an event of the protocol, or one more than the socket keeps waiting: `1008`.
    pub const POLICY: Self = Self {
        code: 1008,
        reason: "not an event of the protocol",
    };

    /// A frame larger than the socket takes ([`Socket::max_frame`]): `1009`.
    pub const TOO_BIG: Self = Self {
        code: 1009,
        reason: "the frame is too large",
    };

    /// A binary frame, which the protocol has none of: `1003`.
    pub const UNSUPPORTED: Self = Self {
        code: 1003,
        reason: "the protocol sends text",
    };
}
