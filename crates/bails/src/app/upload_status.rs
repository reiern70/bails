//! How much of the submits with files that are read now came (#1347), kept in memory per session, and the answer at
//! `/_bails/upload`, which a page polls while the browser posts its form whole.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};

use super::{Inner, push};
use crate::Body;
use crate::ajax::UPLOAD_PARAM;
use crate::state::SessionId;

/// How many uploads of a session are counted at once, at most.
const MAX_COUNTED: usize = 8;

/// The longest an upload's id may be.
const MAX_ID: usize = 64;

/// The uploads of each session read now.
#[derive(Debug, Default)]
pub(crate) struct UploadsRead(Mutex<HashMap<SessionId, HashMap<String, Read>>>);

#[derive(Debug)]
struct Read {
    bytes: Arc<AtomicU64>,
    total: u64,
}

impl UploadsRead {
    /// Counts the upload `id` of `session`, of `total` bytes, of which `bytes` came, until the answer is dropped;
    /// `None` for an id that is malformed or counted already, and past [`MAX_COUNTED`].
    pub(crate) fn count(
        self: &Arc<Self>,
        session: &SessionId,
        id: &str,
        bytes: Arc<AtomicU64>,
        total: u64,
    ) -> Option<Counted> {
        let wellformed =
            (1..=MAX_ID).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        if !wellformed || total == 0 {
            return None;
        }
        let mut sessions = self.sessions();
        let reads = sessions.entry(session.clone()).or_default();
        if reads.len() >= MAX_COUNTED || reads.contains_key(id) {
            return None;
        }
        reads.insert(id.to_owned(), Read { bytes, total });
        Some(Counted {
            uploads: Arc::clone(self),
            session: session.clone(),
            id: id.to_owned(),
        })
    }

    /// The bytes read of the upload `id` of `session`, and its total.
    fn of(&self, session: &SessionId, id: &str) -> Option<(u64, u64)> {
        let sessions = self.sessions();
        let read = sessions.get(session)?.get(id)?;
        Some((read.bytes.load(Ordering::Relaxed).min(read.total), read.total))
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<SessionId, HashMap<String, Read>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// An upload counted, until it is dropped.
#[derive(Debug)]
pub(crate) struct Counted {
    uploads: Arc<UploadsRead>,
    session: SessionId,
    id: String,
}

impl Drop for Counted {
    fn drop(&mut self) {
        let mut sessions = self.uploads.sessions();
        if let Some(reads) = sessions.get_mut(&self.session) {
            reads.remove(&self.id);
            if reads.is_empty() {
                sessions.remove(&self.session);
            }
        }
    }
}

impl Inner {
    /// Answers [`UPLOAD_PATH`](crate::ajax::UPLOAD_PATH): `{"loaded":1024,"total":4096}` for an upload this server
    /// reads for the session of the request's cookie, `{}` for any other. It opens no session, and makes none.
    pub(super) fn upload_status(&self, parts: &Parts) -> Response<Body> {
        if parts.method != Method::GET {
            let mut response = push::plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response.headers_mut().insert(ALLOW, HeaderValue::from_static("GET"));
            return response;
        }
        let read = self.sessions.sent(&parts.headers).and_then(|sent| {
            let (_, id) = form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                .find(|(name, _)| name == UPLOAD_PARAM)?;
            self.uploads_read.of(&sent.id, &id)
        });
        let body = match read {
            Some((loaded, total)) => format!("{{\"loaded\":{loaded},\"total\":{total}}}"),
            None => "{}".to_owned(),
        };
        let mut response = Response::new(Body::from(body));
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_is_counted_for_its_session_until_it_ends() {
        let uploads = Arc::new(UploadsRead::default());
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let bytes = Arc::new(AtomicU64::new(0));
        let counted = uploads.count(&ana, "a-1", Arc::clone(&bytes), 100).unwrap();
        bytes.store(40, Ordering::Relaxed);
        assert_eq!(uploads.of(&ana, "a-1"), Some((40, 100)));
        assert_eq!(uploads.of(&luis, "a-1"), None);
        assert_eq!(uploads.of(&ana, "a-2"), None);
        bytes.store(200, Ordering::Relaxed);
        assert_eq!(uploads.of(&ana, "a-1"), Some((100, 100)), "never more than the total");
        drop(counted);
        assert!(uploads.sessions().is_empty());
    }

    #[test]
    fn the_uploads_counted_and_their_ids_are_bounded() {
        let uploads = Arc::new(UploadsRead::default());
        let session = SessionId::generate();
        let count = |id: &str| uploads.count(&session, id, Arc::default(), 1);
        for id in ["", "a b", "é", &"a".repeat(MAX_ID + 1)] {
            assert!(count(id).is_none(), "{id}");
        }
        assert!(uploads.count(&session, "a", Arc::default(), 0).is_none());
        let first = count("a").unwrap();
        assert!(count("a").is_none(), "its id is taken");
        assert_eq!(uploads.of(&session, "a"), Some((0, 1)), "and stays the first's");
        let others: Vec<_> = (1..MAX_COUNTED).map(|n| count(&n.to_string()).unwrap()).collect();
        assert!(count("more").is_none());
        drop((first, others));
        assert!(uploads.sessions().is_empty());
    }
}
