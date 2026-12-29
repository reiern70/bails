//! The limits on attempts: [`AttemptLimit`], where each one counts, and [`SignInLimit`], where those that fail do, with
//! the attempts it lets through, [`SignInAttempt`].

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

/// A limit on the attempts at anything a form does (#1874), such as sending an email: so many for a key, as the email's
/// address, from a client's address, and so many from that address whatever the keys, within a window that starts with
/// the first. Each attempt it lets through counts, whatever comes of it; for a sign-in, where only the failed ones do,
/// there is [`SignInLimit`].
///
/// ```
/// use std::sync::LazyLock;
/// use std::time::Duration;
/// use bails::EventContext;
/// use bails::sign_in::{AttemptLimit, too_many_attempts};
///
/// static LIMIT: LazyLock<AttemptLimit> = LazyLock::new(|| AttemptLimit::new(3, 20, Duration::from_secs(60 * 60)));
///
/// fn send_link(email: &str, cx: &mut EventContext<'_>) {
///     if !LIMIT.admits(cx.counted_address(), email) {
///         return cx.error(too_many_attempts());
///     }
///     // Send the email.
/// }
/// ```
///
/// Its clones share their counts, which are this server's alone, in memory: the application makes one limit and keeps
/// it. The client's address is the one [`EventContext::counted_address`](crate::EventContext::counted_address) gives,
/// so behind a proxy the application says so with [`Https::behind_proxy`](crate::https::Https::behind_proxy). An IPv6
/// address counts by its first 64 bits. Without an address, a key is counted alone, and anyone can use its attempts up.
#[derive(Clone, Debug)]
pub struct AttemptLimit {
    of_key: u32,
    of_address: u32,
    window: Duration,
    counts: Arc<Mutex<HashMap<Key, Count>>>,
}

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
pub struct SignInLimit(AttemptLimit);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    client: Option<IpAddr>,
    /// The hash of the application's key, `None` for every key of the address.
    of: Option<[u8; 32]>,
}

#[derive(Clone, Copy, Debug)]
struct Count {
    attempts: u32,
    since: Instant,
}

/// An attempt to sign in that a [`SignInLimit`] let through (#1664): it counts as failed, dropped or not, until
/// [`succeeded`](Self::succeeded) or [`unchecked`](Self::unchecked) says otherwise.
#[derive(Debug)]
#[must_use = "the attempt counts as failed until it is told that it succeeded"]
pub struct SignInAttempt {
    limit: AttemptLimit,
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

impl AttemptLimit {
    /// A limit of `of_key` attempts for a key from an address, and of `of_address` from an address whatever the keys,
    /// within `window`.
    ///
    /// # Panics
    ///
    /// When `of_key`, `of_address` or `window` is zero.
    pub fn new(of_key: u32, of_address: u32, window: Duration) -> Self {
        assert!(
            of_key > 0 && of_address > 0,
            "a limit lets one attempt through at least"
        );
        assert!(!window.is_zero(), "the window of a limit lasts some time");
        Self {
            of_key,
            of_address,
            window,
            counts: Arc::default(),
        }
    }

    /// Whether an attempt at `key` from `client` is within the limit, and counts it then; one refused does not count.
    /// Keys that differ in case, or in the spaces around them, are the same.
    #[must_use = "an attempt past the limit is the caller's to refuse"]
    pub fn admits(&self, client: Option<IpAddr>, key: &str) -> bool {
        self.take(client, key).is_some()
    }

    /// Counts an attempt; the keys it counts by, that of `key` and that of the address, or `None` past the limit.
    fn take(&self, client: Option<IpAddr>, key: &str) -> Option<(Key, Option<Key>)> {
        let client = client.map(network);
        let of_key = Key {
            client,
            of: Some(Sha256::digest(key.trim().to_lowercase()).into()),
        };
        let of_address = client.is_some().then_some(Key { client, of: None });
        let mut counts = self.lock();
        let now = Instant::now();
        let attempts = |key: &Key| {
            let count = counts.get(key).filter(|count| self.is_running(count, now));
            count.map_or(0, |count| count.attempts)
        };
        if attempts(&of_key) >= self.of_key || of_address.is_some_and(|key| attempts(&key) >= self.of_address) {
            return None;
        }
        self.count(&mut counts, of_key, now);
        if let Some(address) = of_address {
            self.count(&mut counts, address, now);
        }
        Some((of_key, of_address))
    }

    fn count(&self, counts: &mut HashMap<Key, Count>, key: Key, now: Instant) {
        if let Some(count) = counts.get_mut(&key).filter(|count| self.is_running(count, now)) {
            count.attempts = count.attempts.saturating_add(1);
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
                attempts: 1,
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

impl SignInLimit {
    /// A limit of `failures` failed attempts for a name from an address, within `window`.
    ///
    /// # Panics
    ///
    /// When `failures` or `window` is zero.
    pub fn new(failures: u32, window: Duration) -> Self {
        Self(AttemptLimit::new(
            failures,
            failures.saturating_mul(NAMES_PER_ADDRESS),
            window,
        ))
    }

    /// Counts an attempt to sign in as `name` from `client` before it is checked, so that many at once do not pass
    /// together; `None` when there were too many. For a sign-in form of the application's own, as
    /// [`SignInPanel`](super::SignInPanel) does it for its:
    ///
    /// ```
    /// use bails::EventContext;
    /// use bails::sign_in::{SignInLimit, too_many_attempts};
    ///
    /// # fn check(name: &str, password: &str) -> bool { false }
    /// fn sign_in(limit: &SignInLimit, name: &str, password: &str, cx: &mut EventContext<'_>) {
    ///     let Some(attempt) = limit.begin(cx.counted_address(), name) else {
    ///         return cx.error(too_many_attempts());
    ///     };
    ///     if !check(name, password) {
    ///         return cx.error("The name or the password is wrong.");
    ///     }
    ///     attempt.succeeded();
    ///     cx.renew_session();
    /// }
    /// ```
    pub fn begin(&self, client: Option<IpAddr>, name: &str) -> Option<SignInAttempt> {
        let (name, address) = self.0.take(client, name)?;
        Some(SignInAttempt {
            limit: self.0.clone(),
            name,
            address,
        })
    }
}

fn uncount(counts: &mut HashMap<Key, Count>, key: Key) {
    if let Some(count) = counts.get_mut(&key) {
        count.attempts = count.attempts.saturating_sub(1);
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
    fn each_attempt_counts_by_its_key_and_by_its_address_with_a_number_of_its_own() {
        let limit = AttemptLimit::new(2, 3, Duration::from_secs(600));
        let here = address("203.0.113.9");
        assert!(limit.admits(here, "ana@example.com"));
        assert!(limit.clone().admits(here, " Ana@example.com "));
        assert!(!limit.admits(here, "ana@example.com"), "the key's are used up");
        assert!(limit.admits(here, "luis@example.com"), "one refused does not count");
        assert!(!limit.admits(here, "eva@example.com"), "the address's are used up");
        assert!(limit.admits(address("203.0.113.10"), "ana@example.com"));
        for k in 0..5 {
            assert!(
                limit.admits(None, &k.to_string()),
                "without an address, a key counts alone"
            );
        }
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
        assert_eq!(limit.0.lock().len(), MAX_COUNTS);
    }
}
