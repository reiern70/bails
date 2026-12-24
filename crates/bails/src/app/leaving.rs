//! The events sent as a page is left (#1219), which the same page, asked for again right after, waits for.
//!
//! A page may send several at once, one for each of its widgets, and all save over the same version: they run one after
//! the other (#1704), each from what the one before saved, or the last to save would undo the others.
//!
//! The page asked for again may come before the events, on another connection, so it brings their ids in a cookie
//! (#1704), and waits a moment for those this server has not got.
//!
//! Such an event saves over the version the page's URL names. A store that keeps the state in the token, as a
//! [`SealedStore`](crate::SealedStore), gives what it saved another token, which no page hears of (#1289): this server
//! remembers it, bounded, and finds it under the token of the version left.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::{Exchange, Inner};
use crate::ajax::LEAVING_COOKIE;
use crate::clock;
use crate::push::Timer;
use crate::{SessionId, StateToken};

/// The first pause between two looks, which doubles up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: Duration = Duration::from_millis(2);

const LONGEST_PAUSE: Duration = Duration::from_millis(50);

/// How long a page asked for again waits for an event its cookie names to come (#1704): one lost, or that went to another
/// server, never does.
const ARRIVAL_WAIT: Duration = Duration::from_secs(1);

/// How many events the cookie may name.
const MOST_NAMED: usize = 16;

/// The longest id of an event.
const LONGEST_ID: usize = 64;

/// How long the ids of the events that came are kept, longer than the cookie that names them lasts.
const ARRIVED_FOR: Duration = Duration::from_secs(20);

/// How many such ids are kept in all.
const MOST_ARRIVED: usize = 4096;

/// How many versions left this server remembers for each session.
const LEFT_PER_SESSION: usize = 16;

/// How many bytes the tokens of the versions left take in all.
const LEFT_BYTES: usize = 16 * 1024 * 1024;

/// What an entry takes besides its token, about.
const LEFT_ENTRY: usize = 256;

/// The versions left whose events run or wait, each with its events in the order they came.
#[derive(Clone, Default)]
pub(crate) struct Leavings(Arc<Mutex<Queues>>);

#[derive(Default)]
struct Queues {
    of: HashMap<(SessionId, StateToken), VecDeque<u64>>,
    last: u64,
    /// The ids of the events that came (#1704), the oldest first.
    arrived: VecDeque<(Instant, SessionId, String)>,
}

impl Queues {
    fn leave(&mut self, key: &(SessionId, StateToken), id: u64) {
        if let Some(events) = self.of.get_mut(key) {
            events.retain(|event| *event != id);
            if events.is_empty() {
                self.of.remove(key);
            }
        }
    }
}

/// One event sent as its page was left, which runs or waits for its turn, until dropped.
pub(crate) struct Leaving {
    of: Leavings,
    key: (SessionId, StateToken),
    id: u64,
}

impl Leavings {
    fn queues(&self) -> MutexGuard<'_, Queues> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes an event of the version `token` finds, after those that came before it, and that `named` came.
    fn start(&self, session: SessionId, token: StateToken, named: Option<&str>) -> Leaving {
        let key = (session, token);
        let mut queues = self.queues();
        if let Some(named) = named.filter(|id| is_id(id)) {
            let now = Instant::now();
            while queues.arrived.len() >= MOST_ARRIVED
                || queues
                    .arrived
                    .front()
                    .is_some_and(|(at, ..)| now.duration_since(*at) > ARRIVED_FOR)
            {
                queues.arrived.pop_front();
            }
            queues.arrived.push_back((now, key.0.clone(), named.to_owned()));
        }
        queues.last += 1;
        let id = queues.last;
        queues.of.entry(key.clone()).or_default().push_back(id);
        drop(queues);
        Leaving {
            of: self.clone(),
            key,
            id,
        }
    }

    fn has(&self, key: &(SessionId, StateToken)) -> bool {
        self.queues().of.contains_key(key)
    }

    /// Whether all of `named`, events of `session`, came.
    fn came(&self, session: &SessionId, named: &[&str]) -> bool {
        named.is_empty() || {
            let queues = self.queues();
            named.iter().all(|id| {
                queues
                    .arrived
                    .iter()
                    .rev()
                    .any(|(_, of, arrived)| arrived == id && of == session)
            })
        }
    }
}

fn is_id(id: &str) -> bool {
    (1..=LONGEST_ID).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The events the value of the cookie [`LEAVING_COOKIE`] names.
fn named(cookie: Option<&str>) -> Vec<&str> {
    cookie
        .into_iter()
        .flat_map(|value| value.split('.'))
        .filter(|id| is_id(id))
        .take(MOST_NAMED)
        .collect()
}

impl Leaving {
    fn is_first(&self) -> bool {
        self.of.queues().of.get(&self.key).and_then(VecDeque::front) == Some(&self.id)
    }

    /// Waits among the events of the version `token` finds instead, never seen under neither.
    fn follow(&mut self, token: StateToken) {
        let key = (self.key.0.clone(), token);
        let mut queues = self.of.queues();
        queues.of.entry(key.clone()).or_default().push_back(self.id);
        queues.leave(&self.key, self.id);
        drop(queues);
        self.key = key;
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        self.of.queues().leave(&self.key, self.id);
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

    /// Notes an event sent as its page, the version `token` finds, was left, and waits for its turn (#1704): until those
    /// of the version that came before it ended, for up to the [stale wait](crate::AppBuilder::stale_wait), with the
    /// runtime's [`Timer`]; without one, not at all. The turn lasts until what it gives is dropped. `named` is the
    /// event's id, if it brought one.
    pub(crate) async fn leave(&self, exchange: &Exchange, token: &StateToken, named: Option<&str>) -> Leaving {
        // The browser may drop the connection as the page goes.
        self.detach(exchange);
        let session = exchange.session_id();
        let mut leaving = self
            .leavings
            .start(session.clone(), self.left_versions.now(&session, token), named);
        let timer = exchange.parts.extensions.get::<Timer>();
        let deadline = Instant::now() + self.stale_wait;
        let mut pause = FIRST_PAUSE;
        loop {
            if leaving.is_first() {
                // The one before may have saved it under another token (#1289), whose events may run already.
                let now = self.left_versions.now(&session, &leaving.key.1);
                if now == leaving.key.1 {
                    return leaving;
                }
                leaving.follow(now);
                continue;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(timer) = timer.filter(|_| !left.is_zero()) else {
                return leaving;
            };
            timer.sleep(pause.min(left)).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }

    /// Waits for the events of the version `token` finds that were sent as its page was left, for up to the
    /// [stale wait](crate::AppBuilder::stale_wait), with the runtime's [`Timer`]; without one, not at all.
    /// Those the request's cookie names that did not come yet, it waits for too (#1704), a moment. Gives the token of what
    /// the version is then (#1289).
    pub(crate) async fn left(&self, exchange: &Exchange, token: &StateToken) -> StateToken {
        let session = exchange.session_id();
        let mut key = (session.clone(), self.left_versions.now(&session, token));
        let Some(timer) = exchange.parts.extensions.get::<Timer>() else {
            return key.1;
        };
        let named = named(crate::state::cookie(&exchange.parts.headers, LEAVING_COOKIE));
        let arrival = Instant::now() + self.stale_wait.min(ARRIVAL_WAIT);
        let mut pause = FIRST_PAUSE;
        while !self.leavings.came(&session, &named) {
            let left = arrival.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            timer.sleep(pause.min(left)).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
        key.1 = self.left_versions.now(&session, &key.1);
        let deadline = Instant::now() + self.stale_wait;
        pause = FIRST_PAUSE;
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
    fn the_events_of_a_version_left_take_their_turns_in_the_order_they_came() {
        let (leavings, session) = (Leavings::default(), SessionId::generate());
        let key = |name: &str| (session.clone(), token(name));
        let first = leavings.start(session.clone(), token("a"), Some("one"));
        let mut second = leavings.start(session.clone(), token("a"), Some("no.id"));
        let third = leavings.start(session.clone(), token("a"), None);
        let other = leavings.start(SessionId::generate(), token("a"), Some("other"));
        assert!(first.is_first() && !second.is_first() && !third.is_first() && other.is_first());

        // One that gives up its place holds nobody.
        drop(third);
        drop(first);
        assert!(second.is_first());

        let newer = leavings.start(session.clone(), token("b"), Some("two"));
        second.follow(token("b"));
        assert!(!leavings.has(&key("a")) && newer.is_first() && !second.is_first());
        drop(newer);
        assert!(second.is_first());
        drop((second, other));
        assert!(leavings.queues().of.is_empty());

        // The ids of those that came stay, each in its session.
        assert!(leavings.came(&session, &["two", "one"]) && leavings.came(&session, &[]));
        assert!(!leavings.came(&session, &["one", "other"]) && !leavings.came(&session, &["no.id"]));
        for i in 0..MOST_ARRIVED {
            drop(leavings.start(session.clone(), token("c"), Some(&format!("{i}"))));
        }
        assert_eq!(leavings.queues().arrived.len(), MOST_ARRIVED);
        assert!(!leavings.came(&session, &["two"]));
    }

    #[test]
    fn the_cookie_names_a_few_events() {
        assert_eq!(named(None), Vec::<&str>::new());
        assert_eq!(named(Some("a-1..b_2.c d.é")), ["a-1", "b_2"]);
        assert_eq!(named(Some(&"x".repeat(LONGEST_ID + 1))), Vec::<&str>::new());
        assert_eq!(named(Some(&["a"; 40].join("."))).len(), MOST_NAMED);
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
