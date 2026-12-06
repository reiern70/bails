//! Page state as data, and where it is kept between requests (#5).
//!
//! Only a page's state is stored, never its components: a plain `serde` struct ([`Page::State`](crate::Page::State)),
//! encoded with [`encode`] and kept by a [`StateStore`] under a [`StateKey`]. Each handled event makes a new version
//! of the state, and the last versions are kept, so the browser's back button works.
//!
//! A page finds its state again through a [`StateToken`], which it carries in its URL (`?s=`), its forms and its Ajax
//! requests. The token is opaque to everyone but the store: a store on the server makes it from the key
//! (`<instance>.<version>`), while a store that keeps the state in the page itself makes it from the state, signed and
//! optionally encrypted. So both kinds of store fit the same trait.
//!
//! Two stores come with Bails: [`MemoryStore`], bounded and least recently used out first, and [`SealedStore`], which
//! keeps the state in the page and needs no storage on the server at all. Two more come in crates of their own, so the
//! core needs no database driver (#15): `bails-sqlx`, in a SQL database, and `bails-redis`, in Redis. A
//! [`CachedStore`] in front of either keeps what the server saved and loaded in its memory for a while, so the next
//! request it answers finds it without a round trip.
//!
//! Each render of a version has an id, and the first event of a render spends it (#176): a store on the server does it
//! in one atomic step with [`StateStore::spend`], which also gives the number of the version the event makes, higher
//! than every version of the page instance before it, so a version never replaces another. See [`RenderKey`]. A store
//! that keeps the state in the page spends nothing: the application keeps the spent renders in its memory, or, for
//! several servers without sticky sessions, in a [`SpentSet`] they share (#198).
//!
//! Each version Bails stores starts with the number of its format, [`PAGE_STATE_FORMAT`] (#233), so servers of two
//! versions of Bails share a store in a rolling deploy: see [rolling deploys](crate::session#rolling-deploys). The
//! spent renders are kept in the stores' own structures, columns in SQL and sorted sets in Redis, with nothing encoded
//! in them, and need no format: a change to them is one of the tables or the keys, which the changelog says.

mod cached;
mod memory;
mod sealed;
mod spent;

use std::fmt;
use std::time::Duration;

use bytes::Bytes;
use http::HeaderMap;
use http::header::COOKIE;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use cached::CachedStore;
pub use memory::{MemoryStore, MemoryStoreLimits};
pub use sealed::{SealedStore, SealingKey};
pub use spent::{SPENT_NOTE_LIMIT, SpentId, SpentSet};

use crate::{BoxFuture, Error, ErrorKind, Result};

/// The name of the session id's cookie in [`Mode::Development`](crate::Mode::Development).
pub const SESSION_COOKIE: &str = "bails-session";

/// The name of the session id's cookie in [`Mode::Production`](crate::Mode::Production) (#236): with the `__Host-`
/// prefix, which a browser takes only from the host itself, `Secure`, with `Path=/` and without a `Domain`, so another
/// site under the same domain cannot set it. A cookie of the bare name is ignored there. Under a
/// [base path](crate::AppBuilder::base_path), the name ends with it (#199): see
/// [`App::session_cookie_name`](crate::App::session_cookie_name).
pub const HOST_SESSION_COOKIE: &str = "__Host-bails-session";

/// The session a page belongs to: a random id, kept in the session id's cookie (`Secure`, `HttpOnly`,
/// `SameSite=Lax`), signed with the application's secret (#236): see [the sessions](crate::session).
///
/// Its `Debug` output hides the id, so it does not end up in logs.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SessionId(String);

impl SessionId {
    /// A new, random session id: 128 bits from the operating system, as 32 hexadecimal digits.
    pub fn generate() -> Self {
        Self(hex(&random_bytes::<16>()))
    }

    /// A session id, as a store keeps it.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id, as a store keeps it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionId(..)")
    }
}

/// One instance of a page within a session: each fresh visit to a page's URL makes a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub u64);

impl InstanceId {
    /// A new, random instance id.
    pub fn generate() -> Self {
        Self(u64::from_le_bytes(random_bytes::<8>()))
    }
}

/// Where a version of a page's state is kept: the session, the page instance and the version.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StateKey {
    /// The session the page belongs to.
    pub session: SessionId,
    /// The page instance.
    pub instance: InstanceId,
    /// The version: each handled event makes a new one.
    pub version: u32,
}

/// What a page carries to find its state again: in its URL (`?s=`), its forms and its Ajax requests. Opaque to all but
/// the [`StateStore`] that made it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StateToken(String);

impl StateToken {
    /// A token, as a store makes it or a request brings it.
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The token as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StateToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A version of a page's state, as a [`StateStore`] gives it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredState {
    /// Where it was kept.
    pub key: StateKey,
    /// The encoded state.
    pub state: Bytes,
}

/// One render of a version of a page (#176): the first event that comes from it spends it, with
/// [`StateStore::spend`].
///
/// Each time a version renders, whole or in an Ajax answer, the render gets an id of its own, random, which the page's
/// forms, links and Ajax requests bring back with the version's token. An event of a render spent already runs no
/// handler: a double click, or a second tab showing the same render, is answered with the version the first event made.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RenderKey {
    /// The session the page belongs to.
    pub session: SessionId,
    /// The page instance.
    pub instance: InstanceId,
    /// The version that rendered.
    pub version: u32,
    /// The render's id.
    pub render: u64,
}

/// What [`StateStore::spend`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spend {
    /// The render's first event: its handler runs, and the version it makes is saved as `version`, a number no other
    /// version of the instance has had.
    First {
        /// The number of the version the event makes.
        version: u32,
    },
    /// An earlier event spent the render: its handler does not run again. The earlier one makes the version `version`,
    /// which `token` finds once it is saved.
    Spent {
        /// The number of the version the earlier event makes.
        version: u32,
        /// The token of that version.
        token: StateToken,
    },
}

/// Keeps the versions of pages' states between requests.
///
/// Bails' stores: in memory and in the page itself (#5), in a SQL database (the crate `bails-sqlx`) and in Redis
/// (`bails-redis`, #15), and a [`CachedStore`] in front of another. Each passes the suite in `bails_test::stores`.
pub trait StateStore: Send + Sync {
    /// Keeps `state` under `key` for at least `ttl`, and gives back the token that finds it again.
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>>;

    /// The state that `token` points at, within `session`.
    ///
    /// `None` when it is gone (expired or evicted) or belongs to another session: the page then shows as expired. A
    /// token that was tampered with is an error of kind [`Forbidden`](crate::ErrorKind::Forbidden).
    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>>;

    /// Forgets every state of `session`, which has ended: at logout, or when a login gave it a new id (#28).
    ///
    /// By default it forgets nothing, and the states expire with their `ttl`: a store that keeps them in the page
    /// cannot reach them, and finds none of them for the session's new id. A store on the server removes them, so
    /// the ended session's cookie, if someone kept it, finds them no more.
    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        let _ = session;
        Box::pin(std::future::ready(Ok(())))
    }

    /// Whether the store spends the renders of its pages itself, with [`spend`](Self::spend) (#176).
    ///
    /// By default it does not, and the application keeps the spent renders, and the numbers of the versions, in its own
    /// memory: right on one server, and on several only while each page's requests reach the same one. A store on the
    /// server that several servers share spends them itself, as Bails' memory, SQL and Redis stores do. A store that
    /// keeps the state in the page, as [`SealedStore`] does, keeps nothing on the server to spend them in: the servers
    /// then share a [`SpentSet`] (#198).
    fn spends_renders(&self) -> bool {
        false
    }

    /// Spends `render` and takes the number of the version its event makes, in one atomic step (#176), for a store that
    /// [`spends_renders`](Self::spends_renders); the application calls it once for each event, before its handler runs.
    ///
    /// The first call for a render is [`Spend::First`], with a number higher than that of every version of the instance
    /// the store keeps, the rendered one's included, and than every number it gave the instance that it still
    /// remembers: so a version never replaces another, even when an event acts on an older version, after the back
    /// button or in another tab. Every later call for the same render, also one at the same time on another server, is
    /// [`Spend::Spent`], with the same number and the token of that version. The store remembers a spent render for at least `ttl`, the time a version is kept;
    /// it may forget it sooner when the page has had many renders spent since, or is gone.
    ///
    /// By default an error: a store that does not spend renders is never asked to.
    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        let _ = (render, ttl);
        Box::pin(std::future::ready(Err(Error::new(
            ErrorKind::Internal,
            "this state store does not spend renders",
        ))))
    }
}

/// The newest format of the versions of the pages' states (#233): the one Bails writes, unless the application pins an
/// older one with [`AppBuilder::page_state_format`](crate::AppBuilder::page_state_format), and the newest it reads. A
/// version starts with the number of its format, one byte, before the bytes of the page's route, its state, its
/// feedback and what else the event that made it did, each encoded with `postcard`; a version of a format newer than
/// this version of Bails reads has expired for it. See [rolling deploys](crate::session#rolling-deploys).
///
/// - 1: the page's route, its state, its feedback, and what the event that made it did besides (#176), when it did.
pub const PAGE_STATE_FORMAT: u8 = 1;

/// Encodes a page's state for a [`StateStore`], with `postcard`; an error when it is larger than `limit` bytes.
pub fn encode<T: Serialize + ?Sized>(state: &T, limit: usize) -> Result<Bytes> {
    encode_after(Vec::new(), state, limit)
}

/// Encodes `state` after the bytes of `start`, as [`encode`] does, with them in `limit`.
pub(crate) fn encode_after<T: Serialize + ?Sized>(start: Vec<u8>, state: &T, limit: usize) -> Result<Bytes> {
    let bytes =
        postcard::to_extend(state, start).map_err(|error| Error::internal("cannot encode the page state", error))?;
    if bytes.len() > limit {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the page state takes {} bytes, more than the limit of {limit}",
                bytes.len()
            ),
        ));
    }
    Ok(Bytes::from(bytes))
}

/// Decodes a page's state that [`encode`] wrote. State that no longer fits the type, as after a release that changed
/// it, is an error of kind [`Expired`](crate::ErrorKind::Expired): the page starts again.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    postcard::from_bytes(bytes).map_err(|error| {
        Error::new(ErrorKind::Expired, "the stored state no longer fits the page's state").with_source(error)
    })
}

/// The value of the cookie `name` that the request brings; the first, when it brings several.
pub(crate) fn cookie<'h>(headers: &'h HeaderMap, name: &str) -> Option<&'h str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(found, _)| *found == name)
        .map(|(_, value)| value.trim())
}

pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    try_random_bytes().expect("the operating system gives random bytes")
}

/// `N` random bytes from the operating system's generator, or its error: for what an answer must not be written
/// without, as the pad of its request token and the nonce of its links' keys (#210), which have no fallback.
pub(crate) fn try_random_bytes<const N: usize>() -> Result<[u8; N], getrandom::Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[test]
    fn a_session_id_stays_out_of_debug_output() {
        let session = SessionId::new("s3cr3t");

        assert_eq!(format!("{session:?}"), "SessionId(..)");
        assert_eq!(session.as_str(), "s3cr3t");
    }

    #[test]
    fn generated_ids_are_random() {
        let (a, b) = (SessionId::generate(), SessionId::generate());

        assert_ne!(a, b);
        assert_eq!(a.as_str().len(), 32);
        assert_ne!(InstanceId::generate(), InstanceId::generate());
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Cart {
        customer: String,
        items: Vec<(u32, String)>,
    }

    #[test]
    fn state_round_trips_through_encode_and_decode() {
        let cart = Cart {
            customer: "Ana".into(),
            items: vec![(2, "pears".into())],
        };

        let bytes = encode(&cart, 1024).unwrap();

        assert_eq!(decode::<Cart>(&bytes).unwrap(), cart);
    }

    #[test]
    fn state_larger_than_the_limit_is_refused() {
        let cart = Cart {
            customer: "x".repeat(100),
            items: Vec::new(),
        };

        let error = encode(&cart, 50).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(error.to_string().contains("more than the limit of 50"), "{error}");
    }

    #[test]
    fn state_that_no_longer_fits_its_type_has_expired() {
        let bytes = encode(&(7u8,), 16).unwrap();

        assert_eq!(decode::<Cart>(&bytes).unwrap_err().kind(), ErrorKind::Expired);
    }
}
