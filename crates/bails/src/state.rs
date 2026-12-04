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
#![allow(unused_variables)] // Stubs of #1: #5 fills in the bodies.

use std::fmt;
use std::time::Duration;

use bytes::Bytes;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{BoxFuture, Result};

/// The session a page belongs to: a random id, kept in the session cookie (`Secure`, `HttpOnly`, `SameSite=Lax`).
///
/// Its `Debug` output hides the id, so it does not end up in logs.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SessionId(String);

impl SessionId {
    /// A new, random session id.
    pub fn generate() -> Self {
        todo!("#5")
    }

    /// A session id read from the session cookie.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id, as the cookie holds it.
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

/// Keeps the versions of pages' states between requests.
///
/// Stores to come: in memory and in the page itself (#5), PostgreSQL and Redis (#15).
pub trait StateStore: Send + Sync {
    /// Keeps `state` under `key` for at least `ttl`, and gives back the token that finds it again.
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>>;

    /// The state that `token` points at, within `session`.
    ///
    /// `None` when it is gone (expired or evicted) or belongs to another session: the page then shows as expired. A
    /// token that was tampered with is an error of kind [`Forbidden`](crate::ErrorKind::Forbidden).
    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>>;
}

/// Encodes a page's state for a [`StateStore`]; an error when it is larger than `limit` bytes.
pub fn encode<T: Serialize + ?Sized>(state: &T, limit: usize) -> Result<Bytes> {
    todo!("#5")
}

/// Decodes a page's state that [`encode`] wrote.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    todo!("#5")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_id_stays_out_of_debug_output() {
        let session = SessionId::new("s3cr3t");

        assert_eq!(format!("{session:?}"), "SessionId(..)");
        assert_eq!(session.as_str(), "s3cr3t");
    }
}
