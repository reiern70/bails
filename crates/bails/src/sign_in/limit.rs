//! The limit on the attempts to sign in: [`SignInLimit`], and the attempts it lets through, [`SignInAttempt`].

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::clock::Instant;

/// The most counts kept at once; past it, the oldest goes.
const MAX_COUNTS: usize = 10_000;

/// How many times the failures of one name an address may have, whatever the names.
const NAMES_PER_ADDRESS: u32 = 10;

/// A limit on the failed attempts to sign in (#1593), for [`SignInPanel::limit`](super::SignInPanel::limit): so many
/// for a user name from an address, and ten times as many from an address whatever the names, within a window that
/// starts with the first. Past it, even the right password is refused until the window ends.
///
/// Its clones share their counts, which are this server's alone, in memory. A page is built anew for each request, so
/// the application makes one limit and keeps it, as in a `static`:
///
/// ```
/// use std::sync::LazyLock;
/// use std::time::Duration;
/// use bails::sign_in::SignInLimit;
///
/// static LIMIT: LazyLock<SignInLimit> = LazyLock::new(|| SignInLimit::new(5, Duration::from_secs(15 * 60)));
/// ```
///
/// The address is the [`ClientAddress`](crate::app::ClientAddress), so behind a proxy the application says so with
/// [`Https::behind_proxy`](crate::https::Https::behind_proxy), or all its users share the proxy's, as do the
/// requests whose client the proxy's headers leave in doubt. An IPv6 address counts by its first 64 bits. Without an
/// address, a name is counted alone, and anyone can use its attempts up.
#[derive(Clone, Debug)]
pub struct SignInLimit {
    failures: u32,
    window: Duration,
    counts: Arc<Mutex<HashMap<Key, Count>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    client: Option<IpAddr>,
    /// The hash of the name, `None` for every name of the address.
    name: Option<[u8; 32]>,
}

#[derive(Clone, Copy, Debug)]
struct Count {
    failures: u32,
    since: Instant,
}

/// An attempt to sign in that a [`SignInLimit`] let through (#1664): it counts as failed, dropped or not, until
/// [`succeeded`](Self::succeeded) or [`unchecked`](Self::unchecked) says otherwise.
#[derive(Debug)]
#[must_use = "the attempt counts as failed until it is told that it succeeded"]
pub struct SignInAttempt {
    limit: SignInLimit,
    name: Key,
    address: Option<Key>,
}

impl SignInAttempt {
    /// Forgets the failures of its name, whose user signed in; those of other names from its address stay.
    pub fn succeeded(self) {
        let mut counts = self.limit.lock();
        counts.remove(&self.name);
        if let Some(address) = self.address {
            uncount(&mut counts, address);
        }
    }

    /// Takes it back, as it could not be checked: the database did not answer.
    pub fn unchecked(self) {
        let mut counts = self.limit.lock();
        uncount(&mut counts, self.name);
        if let Some(address) = self.address {
            uncount(&mut counts, address);
        }
    }
}

impl SignInLimit {
    /// A limit of `failures` failed attempts for a name from an address, within `window`.
    ///
    /// # Panics
    ///
    /// When `failures` or `window` is zero.
    pub fn new(failures: u32, window: Duration) -> Self {
        assert!(failures > 0, "a limit lets one attempt through at least");
        assert!(!window.is_zero(), "the window of a limit lasts some time");
        Self {
            failures,
            window,
            counts: Arc::default(),
        }
    }

    /// Counts an attempt to sign in as `name` from `client` before it is checked, so that many at once do not pass
    /// together; `None` when there were too many. For a sign-in form of the application's own, as
    /// [`SignInPanel`](super::SignInPanel) does it for its:
    ///
    /// ```
    /// use bails::EventContext;
    /// use bails::app::{ClientAddress, PeerAddress};
    /// use bails::sign_in::SignInLimit;
    ///
    /// # fn check(name: &str, password: &str) -> bool { false }
    /// fn sign_in(limit: &SignInLimit, name: &str, password: &str, cx: &mut EventContext<'_>) {
    ///     // A client whose address the proxies do not say for certain counts by its proxy's, never by none.
    ///     let client = cx
    ///         .extension::<ClientAddress>()
    ///         .map(|client| client.0)
    ///         .or_else(|| cx.extension::<PeerAddress>().map(|peer| peer.0.ip()));
    ///     let Some(attempt) = limit.begin(client, name) else {
    ///         return cx.error("Too many attempts. Wait a while before you try again.");
    ///     };
    ///     if !check(name, password) {
    ///         return cx.error("The name or the password is wrong.");
    ///     }
    ///     attempt.succeeded();
    ///     cx.renew_session();
    /// }
    /// ```
    pub fn begin(&self, client: Option<IpAddr>, name: &str) -> Option<SignInAttempt> {
        let client = client.map(network);
        let attempt = SignInAttempt {
            limit: self.clone(),
            name: Key {
                client,
                name: Some(Sha256::digest(name.trim().to_lowercase()).into()),
            },
            address: client.is_some().then_some(Key { client, name: None }),
        };
        let mut counts = self.lock();
        let now = Instant::now();
        let failures = |key: &Key| {
            let count = counts.get(key).filter(|count| self.is_running(count, now));
            count.map_or(0, |count| count.failures)
        };
        let of_address = self.failures.saturating_mul(NAMES_PER_ADDRESS);
        if failures(&attempt.name) >= self.failures
            || attempt.address.as_ref().is_some_and(|key| failures(key) >= of_address)
        {
            return None;
        }
        self.count(&mut counts, attempt.name, now);
        if let Some(address) = attempt.address {
            self.count(&mut counts, address, now);
        }
        Some(attempt)
    }

    fn count(&self, counts: &mut HashMap<Key, Count>, key: Key, now: Instant) {
        if let Some(count) = counts.get_mut(&key).filter(|count| self.is_running(count, now)) {
            count.failures = count.failures.saturating_add(1);
            return;
        }
        if counts.len() >= MAX_COUNTS {
            counts.retain(|_, count| self.is_running(count, now));
        }
        if counts.len() >= MAX_COUNTS
            && let Some(oldest) = counts.iter().min_by_key(|(_, count)| count.since).map(|(key, _)| *key)
        {
            counts.remove(&oldest);
        }
        counts.insert(
            key,
            Count {
                failures: 1,
                since: now,
            },
        );
    }

    fn is_running(&self, count: &Count, now: Instant) -> bool {
        now.saturating_duration_since(count.since) < self.window
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Key, Count>> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn uncount(counts: &mut HashMap<Key, Count>, key: Key) {
    if let Some(count) = counts.get_mut(&key) {
        count.failures = count.failures.saturating_sub(1);
    }
}

/// What an address counts by: itself, or the /64 network of an IPv6 one, which one client has whole.
fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6(Ipv6Addr::from_bits(address.to_bits() & (u128::MAX << 64))),
        address => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit() -> SignInLimit {
        SignInLimit::new(2, Duration::from_secs(600))
    }

    fn address(text: &str) -> Option<IpAddr> {
        Some(text.parse().unwrap())
    }

    #[test]
    fn a_name_from_an_address_has_its_own_attempts() {
        let limit = limit();
        let here = address("203.0.113.9");
        assert!(limit.begin(here, "ana").is_some());
        assert!(limit.clone().begin(here, " ANA ").is_some());
        assert!(limit.begin(here, "ana").is_none());
        assert!(limit.begin(here, "luis").is_some());
        assert!(limit.begin(address("203.0.113.10"), "ana").is_some());
    }

    #[test]
    fn an_address_has_ten_times_as_many_whatever_the_names_and_a_success_gives_back_its_own_alone() {
        let limit = limit();
        let here = address("203.0.113.9");
        for k in 0..19 {
            assert!(limit.begin(here, &format!("user{k}")).is_some());
        }
        let own = limit.begin(here, "mallory").unwrap();
        assert!(limit.begin(here, "ana").is_none());
        own.succeeded();
        assert!(limit.begin(here, "ana").is_some());
        assert!(limit.begin(here, "ana").is_none());
    }

    #[test]
    fn an_attempt_that_could_not_be_checked_does_not_count() {
        let limit = limit();
        for _ in 0..5 {
            let attempt = limit.begin(None, "ana").unwrap();
            attempt.unchecked();
        }
    }

    #[test]
    fn the_attempts_come_back_once_the_window_ends() {
        let limit = SignInLimit::new(1, Duration::from_millis(1));
        assert!(limit.begin(None, "ana").is_some());
        std::thread::sleep(Duration::from_millis(5));
        assert!(limit.begin(None, "ana").is_some());
    }

    #[test]
    fn an_ipv6_client_counts_by_its_network_and_a_mapped_one_by_its_ipv4_address() {
        let network = |text| super::network(address(text).unwrap()).to_string();
        assert_eq!(network("2001:db8:1:2:3:4:5:6"), "2001:db8:1:2::");
        assert_eq!(network("::ffff:203.0.113.9"), "203.0.113.9");
    }

    #[test]
    fn the_counts_kept_are_bounded() {
        let limit = limit();
        for k in 0..MAX_COUNTS + 10 {
            limit.begin(None, &k.to_string());
        }
        assert_eq!(limit.lock().len(), MAX_COUNTS);
    }
}
