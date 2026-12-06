//! The error of every fallible step: rendering, events, pages and stores.

use std::borrow::Cow;
use std::fmt;

use crate::BoxError;

/// The result of every fallible step in Bails.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What went wrong, which decides how the application answers (#6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Nothing there: an unknown page or component, or a page's parameters that point at nothing. Answered with 404.
    NotFound,
    /// A malformed request: parameters that do not convert, an unknown event. Answered with 400.
    BadRequest,
    /// A request that is not allowed: a missing or wrong request token, a foreign `Origin`, a tampered state token,
    /// or an event for an invisible or disabled component. Answered with 403.
    Forbidden,
    /// The page's state is gone: expired or evicted. Answered with the "page expired" page, or with a reload
    /// instruction to an Ajax request.
    Expired,
    /// Anything else. Answered with 500.
    Internal,
    /// A request's body larger than the URL takes (#178): past the resource's [limit](crate::ResourceBody::limit), or
    /// the application's [body limit](crate::AppBuilder::body_limit). Answered with 413.
    TooLarge,
    /// A request whose body stopped coming for longer than the application waits
    /// ([`body_idle_timeout`](crate::AppBuilder::body_idle_timeout), #178). Answered with 408.
    TimedOut,
    /// A request's body of a type or an encoding the URL does not take (#178), such as a compressed body to a resource
    /// that streams it. Answered with 415.
    Unsupported,
    /// A request the server cannot take now, but may later: a resource's multipart body whose files the room of the
    /// uploads kept at once cannot keep ([`AppBuilder::upload_room`](crate::AppBuilder::upload_room), #307). Answered
    /// with 503 and `Retry-After`.
    Unavailable,
}

/// An error, with its kind, a message for the log and the developer, and optionally its cause.
///
/// The message is never shown to users in [`Mode::Production`](crate::Mode::Production).
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    message: Cow<'static, str>,
    source: Option<BoxError>,
}

impl Error {
    /// An error of the given kind.
    pub fn new(kind: ErrorKind, message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            kind,
            message: message.into(),
            source: None,
        }
    }

    /// An [`ErrorKind::Forbidden`] error: the request may not do what it asks, answered with a `403 Forbidden`, as a
    /// [page listener](crate::lifecycle::PageListener) refuses a page or an event.
    pub fn forbidden(message: impl Into<Cow<'static, str>>) -> Self {
        Self::new(ErrorKind::Forbidden, message)
    }

    /// An [`ErrorKind::Internal`] error caused by `source`.
    pub fn internal(message: impl Into<Cow<'static, str>>, source: impl Into<BoxError>) -> Self {
        Self::new(ErrorKind::Internal, message).with_source(source)
    }

    /// The same error, caused by `source`.
    pub fn with_source(mut self, source: impl Into<BoxError>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// What went wrong.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The message, for the log and the developer.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    #[test]
    fn an_error_keeps_its_kind_message_and_source() {
        let cause = std::io::Error::other("disk full");
        let error = Error::internal("could not save the state", cause);

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert_eq!(error.to_string(), "could not save the state");
        assert_eq!(error.source().map(ToString::to_string).as_deref(), Some("disk full"));
    }

    #[test]
    fn an_error_without_a_source_has_none() {
        let error = Error::new(ErrorKind::NotFound, "no page at /nowhere");

        assert_eq!(error.kind(), ErrorKind::NotFound);
        assert_eq!(error.message(), "no page at /nowhere");
        assert!(error.source().is_none());
    }
}
