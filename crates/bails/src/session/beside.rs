//! The session read by what is beside the application, a route or a middleware of its router (#1392).

use std::fmt;
use std::ops::Deref;
use std::time::Duration;

use http::{HeaderMap, HeaderValue};

use super::{
    Read, Record, SESSION_FORMAT, SessionData, SessionType, Sessions, Updated, decode_data, millis, now_millis,
};
use crate::state::cookie;
use crate::{ErrorKind, Result, SessionId};

/// Whether [`App::read_session`](crate::App::read_session) keeps the session from its idle timeout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionRenewal {
    /// The session ends as if it had not been read: for what is asked without the user, as an API that is polled.
    Leave,
    /// The read counts as the user's activity, and renews the idle timeout, at most once a minute.
    Renew,
}

/// The data of a session as [`App::read_session`](crate::App::read_session) read it.
pub struct ReadSession<S> {
    data: S,
    renewal_cookie: Option<HeaderValue>,
}

impl<S> ReadSession<S> {
    /// The data alone.
    pub fn into_data(self) -> S {
        self.data
    }

    /// The `Set-Cookie` header the answer must carry for the session to be renewed, when the browser keeps it, as with
    /// a [`SealedSessionStore`](crate::SealedSessionStore); `None` when there is nothing to send.
    pub fn renewal_cookie(&self) -> Option<&HeaderValue> {
        self.renewal_cookie.as_ref()
    }
}

impl<S> Deref for ReadSession<S> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.data
    }
}

impl<S: fmt::Debug> fmt::Debug for ReadSession<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.data.fmt(f)
    }
}

impl Sessions {
    /// The session `headers` bring, for [`App::read_session`](crate::App::read_session). One that ended is left for the
    /// application's next request or its sweep to take, which tell the session listeners and let its pages go.
    pub(crate) async fn read<S: SessionData>(
        &self,
        headers: &HeaderMap,
        renewal: SessionRenewal,
    ) -> Result<Option<ReadSession<S>>> {
        SessionType::check::<S>(self.ty)?;
        let Some(sent) = self.sent(headers) else {
            return Ok(None);
        };
        let carried = cookie(headers, self.data_cookie()).filter(|value| !value.is_empty());
        let bytes = match self.store.load(&sent.id, carried).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(None),
            // The session's cookie was changed, or is another session's.
            Err(error) if error.kind() == ErrorKind::Forbidden => return Ok(None),
            Err(error) => return Err(error),
        };
        let now = now_millis();
        let record = match Record::decode(&bytes, SESSION_FORMAT) {
            Read::Known(record, _) if !self.expired(&record, now) => *record,
            Read::Newer(format) => {
                self.found_newer(format);
                return Ok(None);
            }
            Read::Known(..) | Read::Unreadable(_) => return Ok(None),
        };
        let Some(data) = decode_data(record.data.as_deref()) else {
            tracing::debug!("the session's data no longer fits its type, so it is not read");
            return Ok(None);
        };
        let renewal_cookie = match renewal {
            SessionRenewal::Renew if now.saturating_sub(record.seen) >= self.renew_every() => {
                match self.renew(&sent.id, record, now).await? {
                    Updated::Kept(value) => value.map(|value| self.carried_cookie(&value)).transpose()?,
                    // It ended since it was read (#1660).
                    Updated::Ended => return Ok(None),
                }
            }
            SessionRenewal::Renew | SessionRenewal::Leave => None,
        };
        Ok(Some(ReadSession { data, renewal_cookie }))
    }

    /// Writes `record`, as it is, again at `now`, unless the session ended meanwhile.
    async fn renew(&self, id: &SessionId, mut record: Record, now: u64) -> Result<Updated> {
        record.seen = now;
        let left = millis(self.absolute).saturating_sub(now.saturating_sub(record.created));
        let ttl = self.idle.min(Duration::from_millis(left));
        self.store.update(id, record.encode(self.format)?, ttl).await
    }
}
