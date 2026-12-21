//! What each address may ask of the site: requests, refilled at a steady rate, and new visitors, within a window.
//!
//! The address is the last entry of `X-Forwarded-For`, which Caddy sets, ignoring a client's own value, as it trusts no
//! proxy before it; without that header, the peer's address, as when the site runs on a developer's machine. An IPv6
//! address counts by its `/64`, which one machine usually has whole. Everything is kept in memory only, bounded, and
//! an address idle for [`FORGET_AFTER`] is forgotten.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::header::{CONTENT_TYPE, RETRY_AFTER};
use http::{HeaderValue, StatusCode};

/// How long an address that asks nothing is remembered.
pub const FORGET_AFTER: Duration = Duration::from_secs(30 * 60);

/// How many addresses are remembered at most; past it, the one idle longest goes.
const ADDRESSES: usize = 10_000;

/// The address a request is counted by, which the limit puts into its extensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClientAddress(pub IpAddr);

impl ClientAddress {
    /// The address of `request`: the last entry of its `X-Forwarded-For`, else the peer's, else the unspecified one.
    pub fn of(request: &Request) -> Self {
        let forwarded = request
            .headers()
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit(',').next())
            .and_then(|last| last.trim().parse::<IpAddr>().ok());
        let peer = || {
            request
                .extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(peer)| peer.ip())
        };
        let address = forwarded
            .or_else(peer)
            .unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
        Self(counted(address))
    }
}

/// An IPv4 address as it is, an IPv4 one mapped to IPv6 as IPv4, and an IPv6 one as its `/64`.
fn counted(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V4(_) => address,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let segments = v6.segments();
                IpAddr::V6(Ipv6Addr::new(
                    segments[0],
                    segments[1],
                    segments[2],
                    segments[3],
                    0,
                    0,
                    0,
                    0,
                ))
            }
        },
    }
}

/// What the site allows each address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowance {
    /// Requests an address may make at once.
    pub burst: u32,
    /// Requests it gets back each second, up to `burst`.
    pub per_second: u32,
    /// New visitors it may start within `visitor_window`.
    pub new_visitors: usize,
    /// The window of `new_visitors`.
    pub visitor_window: Duration,
}

impl Default for Allowance {
    /// 600 requests at once and 10 more a second, and 20 new visitors in 10 minutes, as Advanced Widgets' site allows.
    fn default() -> Self {
        Self {
            burst: 600,
            per_second: 10,
            new_visitors: 20,
            visitor_window: Duration::from_secs(10 * 60),
        }
    }
}

/// The addresses' counts.
#[derive(Debug)]
pub struct Limits {
    allowance: Allowance,
    addresses: Mutex<HashMap<IpAddr, Count>>,
}

#[derive(Debug)]
struct Count {
    /// The requests left, refilled since `refilled`.
    tokens: f64,
    refilled: Instant,
    /// When its visitors of the window started, oldest first.
    visitors: VecDeque<Instant>,
}

impl Limits {
    /// The counts of `allowance`, none yet.
    pub fn new(allowance: Allowance) -> Self {
        Self {
            allowance,
            addresses: Mutex::default(),
        }
    }

    /// Takes a request of `address` at `now`; when it has none left, how long until it has one.
    pub fn request(&self, address: ClientAddress, now: Instant) -> Result<(), Duration> {
        let burst = f64::from(self.allowance.burst.max(1));
        let rate = f64::from(self.allowance.per_second.max(1));
        let mut addresses = self.addresses.lock().unwrap_or_else(PoisonError::into_inner);
        let count = Self::count(&mut addresses, address.0, burst, now);
        let elapsed = now.saturating_duration_since(count.refilled).as_secs_f64();
        count.tokens = (count.tokens + elapsed * rate).min(burst);
        count.refilled = now;
        if count.tokens >= 1.0 {
            count.tokens -= 1.0;
            Ok(())
        } else {
            Err(Duration::from_secs_f64((1.0 - count.tokens) / rate))
        }
    }

    /// Takes a new visitor of `address` at `now`; when it started all it may within the window, how long until it may
    /// start another.
    pub fn visitor(&self, address: ClientAddress, now: Instant) -> Result<(), Duration> {
        let window = self.allowance.visitor_window;
        let burst = f64::from(self.allowance.burst.max(1));
        let mut addresses = self.addresses.lock().unwrap_or_else(PoisonError::into_inner);
        let count = Self::count(&mut addresses, address.0, burst, now);
        while count
            .visitors
            .front()
            .is_some_and(|started| now.saturating_duration_since(*started) >= window)
        {
            count.visitors.pop_front();
        }
        if count.visitors.len() < self.allowance.new_visitors {
            count.visitors.push_back(now);
            Ok(())
        } else {
            let oldest = count.visitors.front().copied().unwrap_or(now);
            Err(window.saturating_sub(now.saturating_duration_since(oldest)))
        }
    }

    /// How many addresses are remembered.
    pub fn len(&self) -> usize {
        self.addresses.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// Whether no address is remembered.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The count of `address`, new and full when it has none; making room first, by forgetting the idle addresses,
    /// and then the one idle longest.
    fn count(addresses: &mut HashMap<IpAddr, Count>, address: IpAddr, burst: f64, now: Instant) -> &mut Count {
        if !addresses.contains_key(&address) && addresses.len() >= ADDRESSES {
            addresses.retain(|_, count| now.saturating_duration_since(count.last_seen()) < FORGET_AFTER);
            if addresses.len() >= ADDRESSES
                && let Some(idle) = addresses
                    .iter()
                    .min_by_key(|(_, count)| count.last_seen())
                    .map(|(address, _)| *address)
            {
                addresses.remove(&idle);
            }
        }
        addresses.entry(address).or_insert_with(|| Count {
            tokens: burst,
            refilled: now,
            visitors: VecDeque::new(),
        })
    }
}

impl Count {
    fn last_seen(&self) -> Instant {
        self.visitors
            .back()
            .map_or(self.refilled, |visitor| (*visitor).max(self.refilled))
    }
}

/// The middleware that counts each request against its address, puts the [`ClientAddress`] into its extensions, and
/// answers `429 Too Many Requests` with `Retry-After` when the address has no request left.
pub async fn limit(State(limits): State<std::sync::Arc<Limits>>, mut request: Request, next: Next) -> Response {
    let address = ClientAddress::of(&request);
    if let Err(wait) = limits.request(address, tokio::time::Instant::now().into_std()) {
        return too_many(wait);
    }
    request.extensions_mut().insert(address);
    next.run(request).await
}

/// `429 Too Many Requests`, to be asked again after `wait`, at least a second.
pub fn too_many(wait: Duration) -> Response {
    let seconds = wait.as_secs_f64().ceil().max(1.0) as u64;
    (
        StatusCode::TOO_MANY_REQUESTS,
        [
            (RETRY_AFTER, HeaderValue::from(seconds)),
            (CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8")),
        ],
        "Too many requests: try again in a moment.\n",
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> ClientAddress {
        ClientAddress(counted(text.parse().unwrap()))
    }

    fn allowance(burst: u32, per_second: u32, new_visitors: usize) -> Allowance {
        Allowance {
            burst,
            per_second,
            new_visitors,
            visitor_window: Duration::from_secs(600),
        }
    }

    #[test]
    fn an_address_gets_its_burst_then_its_rate() {
        let limits = Limits::new(allowance(3, 2, 1));
        let start = Instant::now();
        let ana = address("203.0.113.7");
        for _ in 0..3 {
            limits.request(ana, start).unwrap();
        }
        let wait = limits.request(ana, start).unwrap_err();
        assert_eq!(wait, Duration::from_millis(500));
        limits.request(address("203.0.113.8"), start).unwrap();
        limits.request(ana, start + Duration::from_millis(500)).unwrap();
        limits.request(ana, start + Duration::from_millis(500)).unwrap_err();
    }

    #[test]
    fn an_address_starts_its_visitors_within_the_window() {
        let limits = Limits::new(allowance(10, 1, 2));
        let start = Instant::now();
        let ana = address("203.0.113.7");
        limits.visitor(ana, start).unwrap();
        limits.visitor(ana, start + Duration::from_secs(60)).unwrap();
        let wait = limits.visitor(ana, start + Duration::from_secs(120)).unwrap_err();
        assert_eq!(wait, Duration::from_secs(480));
        limits.visitor(ana, start + Duration::from_secs(600)).unwrap();
    }

    #[test]
    fn an_ipv6_address_counts_by_its_64() {
        assert_eq!(address("2001:db8:1:2:aaaa::1"), address("2001:db8:1:2:bbbb::2"));
        assert_ne!(address("2001:db8:1:2::1"), address("2001:db8:1:3::1"));
        assert_eq!(address("::ffff:203.0.113.7"), address("203.0.113.7"));
    }

    #[test]
    fn the_address_is_the_last_forwarded_one() {
        let request = Request::builder()
            .header("x-forwarded-for", "198.51.100.1, 203.0.113.7")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(ClientAddress::of(&request), address("203.0.113.7"));
        let request = Request::builder()
            .header("x-forwarded-for", "198.51.100.1")
            .header("x-forwarded-for", "203.0.113.9")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(ClientAddress::of(&request), address("203.0.113.9"));
        let mut request = Request::builder().body(axum::body::Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4000))));
        assert_eq!(ClientAddress::of(&request), address("192.0.2.1"));
    }

    #[test]
    fn the_addresses_kept_are_bounded() {
        let limits = Limits::new(allowance(1, 1, 1));
        let start = Instant::now();
        for n in 0..ADDRESSES + 5 {
            let octets = u32::try_from(n).unwrap().to_be_bytes();
            let address = ClientAddress(IpAddr::from(octets));
            limits
                .request(address, start + Duration::from_millis(n as u64))
                .unwrap();
        }
        assert_eq!(limits.len(), ADDRESSES);
    }
}
