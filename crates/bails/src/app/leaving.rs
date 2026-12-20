//! The events sent as a page is left (#1219), which the same page, asked for again right after, waits for.
//!
//! Such an event saves over the version the page's URL names. A store that keeps the state in the token, as a
//! [`SealedStore`](crate::SealedStore), gives what it saved another token, which no page hears of (#1289): this server
//! remembers it, bounded, and finds it under the token of the version left.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::{Exchange, Inner};
use crate::clock;
use crate::push::Timer;
use crate::{SessionId, StateToken};

/// The first pause between two looks, which doubles up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: Duration = Duration::from_millis(2);

const LONGEST_PAUSE: Duration = Duration::from_millis(50);

/// How many versions left this server remembers for each session.
const LEFT_PER_SESSION: usize = 16;

/// How many bytes the tokens of the versions left take in all.
const LEFT_BYTES: usize = 16 * 1024 * 1024;

/// What an entry takes besides its token, about.
const LEFT_ENTRY: usize = 256;

/// The versions whose last event runs, with how many of them do.
#[derive(Clone, Default)]
pub(crate) struct Leavings(Arc<Mutex<HashMap<(SessionId, StateToken), usize>>>);

/// One event that runs as its page is left, until dropped.
pub(crate) struct Leaving {
    of: Leavings,
    key: (SessionId, StateToken),
}

impl Leavings {
    /// Notes an event of the version `token` finds.
    pub(crate) fn start(&self, session: SessionId, token: StateToken) -> Leaving {
        let key = (session, token);
        *self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key.clone())
            .or_default() += 1;
        Leaving { of: self.clone(), key }
    }

    fn has(&self, key: &(SessionId, StateToken)) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).contains_key(key)
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        let mut running = self.of.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = running.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 {
                running.remove(&self.key);
            }
        }
    }
}

/// What the events sent as their pages were left saved under other tokens (#1289), the oldest first.
#[derive(Default)]
pub(crate) struct LeftVersions(Mutex<Left>);

#[derive(Default)]
struct Left {
    versions: VecDeque<LeftVersion>,
    bytes: usize,
}

struct LeftVersion {
    session: SessionId,
    /// The digest of the token of the version left, which may be as long as the state.
    from: [u8; 32],
    to: StateToken,
    expires: clock::Instant,
}

impl LeftVersion {
    fn size(&self) -> usize {
        LEFT_ENTRY + self.to.as_str().len()
    }
}

fn digest(token: &StateToken) -> [u8; 32] {
    Sha256::digest(token.as_str()).into()
}

impl Left {
    fn remove(&mut self, at: usize) {
        if let Some(gone) = self.versions.remove(at) {
            self.bytes -= gone.size();
        }
    }
}

impl LeftVersions {
    /// Remembers that the version of `from` is now the one of `to`, for `ttl`.
    fn note(&self, session: &SessionId, from: &StateToken, to: &StateToken, ttl: Duration) {
        let now = clock::Instant::now();
        let version = LeftVersion {
            session: session.clone(),
            from: digest(from),
            to: to.clone(),
            expires: now + ttl,
        };
        let newest = digest(to);
        let mut left = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // The newest version leads nowhere, so no two ever lead to each other.
        left.versions.retain(|old| {
            old.expires > now && !(old.session == *session && (old.from == version.from || old.from == newest))
        });
        left.bytes = left.versions.iter().map(LeftVersion::size).sum();
        if version.size() > LEFT_BYTES {
            return;
        }
        if left.versions.iter().filter(|old| old.session == *session).count() >= LEFT_PER_SESSION
            && let Some(oldest) = left.versions.iter().position(|old| old.session == *session)
        {
            left.remove(oldest);
        }
        while left.bytes + version.size() > LEFT_BYTES {
            left.remove(0);
        }
        left.bytes += version.size();
        left.versions.push_back(version);
    }

    /// The token of what the version of `token` is now: `token` itself unless an event saved over it as it was left.
    pub(crate) fn now(&self, session: &SessionId, token: &StateToken) -> StateToken {
        let left = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut token = token.clone();
        if !left.versions.iter().any(|version| version.session == *session) {
            return token;
        }
        for _ in 0..LEFT_PER_SESSION {
            let from = digest(&token);
            match left
                .versions
                .iter()
                .find(|version| version.session == *session && version.from == from)
            {
                Some(version) => token = version.to.clone(),
                None => break,
            }
        }
        token
    }
}

impl Inner {
    /// Notes that an event sent as its page was left saved the version of `from` under the token `to` (#1289), unless
    /// the store saved over it.
    pub(crate) fn note_left(&self, session: &SessionId, from: &StateToken, to: &StateToken) {
        if from != to {
            self.left_versions.note(session, from, to, self.state_ttl);
        }
    }

    /// Waits for the events of the version `token` finds that were sent as its page was left, for up to the
    /// [stale wait](crate::AppBuilder::stale_wait), with the runtime's [`Timer`]; without one, not at all.
    /// Gives the token of what the version is then (#1289).
    pub(crate) async fn left(&self, exchange: &Exchange, token: &StateToken) -> StateToken {
        let session = exchange.session_id();
        let mut key = (session.clone(), self.left_versions.now(&session, token));
        let Some(timer) = exchange.parts.extensions.get::<Timer>() else {
            return key.1;
        };
        let deadline = Instant::now() + self.stale_wait;
        let mut pause = FIRST_PAUSE;
        loop {
            if !self.leavings.has(&key) {
                let now = self.left_versions.now(&session, &key.1);
                if now == key.1 {
                    return now;
                }
                key.1 = now;
                continue;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return key.1;
            }
            timer.sleep(pause.min(left)).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TTL: Duration = Duration::from_secs(60);

    fn token(name: &str) -> StateToken {
        StateToken::new(name)
    }

    #[test]
    fn a_version_left_is_found_in_its_session_until_its_time_ends() {
        let (left, ours, other) = (LeftVersions::default(), SessionId::generate(), SessionId::generate());
        left.note(&ours, &token("a"), &token("b"), TTL);
        left.note(&ours, &token("b"), &token("c"), TTL);
        assert_eq!(left.now(&ours, &token("a")), token("c"));
        assert_eq!(left.now(&other, &token("a")), token("a"));

        // Back to a version left before: it leads nowhere.
        left.note(&ours, &token("c"), &token("a"), TTL);
        assert_eq!(left.now(&ours, &token("b")), token("a"));
        assert_eq!(left.now(&ours, &token("a")), token("a"));

        left.note(&other, &token("x"), &token("y"), Duration::ZERO);
        left.note(&ours, &token("d"), &token("e"), TTL);
        assert_eq!(left.now(&other, &token("x")), token("x"));
    }

    #[test]
    fn the_versions_left_stay_within_their_limits() {
        let left = LeftVersions::default();
        let session = SessionId::generate();
        for i in 0..=LEFT_PER_SESSION {
            left.note(&session, &token(&format!("{i}")), &token(&format!("{i}-now")), TTL);
        }
        assert_eq!(left.now(&session, &token("0")), token("0"));
        assert_eq!(left.now(&session, &token("1")), token("1-now"));

        let large = "x".repeat(LEFT_BYTES / 4);
        for _ in 0..6 {
            left.note(&SessionId::generate(), &token("from"), &token(&large), TTL);
        }
        assert_eq!(left.now(&session, &token("1")), token("1"));
        let kept = left.0.lock().unwrap();
        assert!(kept.bytes <= LEFT_BYTES);
        assert_eq!(kept.bytes, kept.versions.iter().map(LeftVersion::size).sum::<usize>());
    }
}
