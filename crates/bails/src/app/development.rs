//! An application in [`Mode::Development`](crate::Mode::Development) answers only the machines near it (#272): those
//! of loopback, private and link-local addresses. Its error pages show the details of what failed, and it will read its
//! templates, texts and assets from disk again (#255), so it must not face the internet by mistake.
//!
//! Bails does not bind the server's socket, so it cannot check the address the server listens on. It checks the peer
//! of each request instead, the [`PeerAddress`] a server's adapter puts into its extensions: `bails-axum` copies it from
//! Axum's `ConnectInfo<SocketAddr>`, there when the router is served with
//! `into_make_service_with_connect_info::<SocketAddr>()`. Any other peer is answered with `403 Forbidden` and a line of
//! text, logged once; a request without the peer's address is answered, with a warning logged once, since the
//! application cannot tell where it came from. [`AppBuilder::development_from_anywhere`] lifts the guard, for a
//! development server reached on purpose through a tunnel or from a public test host. In
//! [`Mode::Production`](crate::Mode::Production) the guard does nothing.
//!
//! [`AppBuilder::development_from_anywhere`]: crate::AppBuilder::development_from_anywhere

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};

use http::header::{CACHE_CONTROL, CONTENT_TYPE};
use http::{Extensions, HeaderValue, Response, StatusCode};

use crate::Body;

/// The address of the other end of a request's connection, which a server's adapter puts into the request's
/// extensions: `bails-axum` copies Axum's `ConnectInfo<SocketAddr>` into it. An application in
/// [`Mode::Development`](crate::Mode::Development) answers only loopback, private and link-local peers (#272).
///
/// It is the connection's peer, not the browser's: behind a proxy on the same machine, every request comes from
/// loopback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PeerAddress(pub SocketAddr);

/// The address of the client a request came from (#1130), which Bails puts into its extensions, for every context and
/// listener that gives them: the [`PeerAddress`]'s, or, when the peer is a proxy the application trusts
/// ([`Https::behind_proxy`](crate::https::Https::behind_proxy)), the one the proxies say. A request without a
/// [`PeerAddress`] has none, nor has one whose `X-Forwarded-For` and `Forwarded` name different clients, or cannot be
/// read, as the browser may have sent one of them: let the proxy remove the header it does not write.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClientAddress(pub IpAddr);

/// The text of the answer to a peer a development application refuses.
pub(crate) const REFUSED: &str = "Forbidden: this application runs in development mode, which answers only loopback, \
                                  private and link-local addresses.\n";

/// The guard of an application in development mode, which refuses public peers.
#[derive(Debug)]
pub(crate) struct Guard {
    /// Whether it refuses public peers: in development mode, unless told to answer anyone.
    on: bool,
    /// Whether a refusal was logged.
    refused: AtomicBool,
    /// Whether a request without the peer's address was logged.
    unknown: AtomicBool,
}

impl Guard {
    /// The guard of an application in `development` mode, unless it answers `from_anywhere`.
    pub(crate) fn new(development: bool, from_anywhere: bool) -> Self {
        Self {
            on: development && !from_anywhere,
            refused: AtomicBool::new(false),
            unknown: AtomicBool::new(false),
        }
    }

    /// The answer to a request whose `extensions` say it comes from a peer the application does not answer; `None`
    /// for the rest.
    pub(crate) fn check(&self, extensions: &Extensions) -> Option<Response<Body>> {
        if !self.on {
            return None;
        }
        let Some(PeerAddress(peer)) = extensions.get::<PeerAddress>() else {
            if !self.unknown.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "the application runs in development mode, which answers only loopback, private and link-local \
                     addresses, but a request came without its peer's address, so it cannot tell where requests come \
                     from: serve it with Axum's `into_make_service_with_connect_info::<SocketAddr>()`, or put a \
                     `bails::app::PeerAddress` into each request's extensions"
                );
            }
            return None;
        };
        if is_near(peer.ip()) {
            return None;
        }
        if !self.refused.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                peer = %peer.ip(),
                "a request from a public address was refused: the application runs in development mode, which \
                 answers only loopback, private and link-local addresses; `AppBuilder::development_from_anywhere` \
                 lifts this"
            );
        }
        let mut response = Response::new(Body::from(REFUSED));
        *response.status_mut() = StatusCode::FORBIDDEN;
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        Some(response)
    }
}

/// Whether `ip` is a loopback, private or link-local address: an IPv4 one of `127.0.0.0/8`, `10.0.0.0/8`,
/// `172.16.0.0/12`, `192.168.0.0/16` or `169.254.0.0/16`, or an IPv6 one of `::1`, `fc00::/7` or `fe80::/10`. An
/// IPv4-mapped IPv6 address, `::ffff:192.168.0.2`, is read as its IPv4 address.
pub(crate) fn is_near(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_near_v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(mapped) => is_near_v4(mapped),
            None => is_near_v6(ip),
        },
    }
}

fn is_near_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

fn is_near_v6(ip: Ipv6Addr) -> bool {
    ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn near_addresses_are_loopback_private_and_link_local() {
        for near in [
            "127.0.0.1",
            "127.1.2.3",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.152",
            "169.254.10.20",
            "::1",
            "fd12:3456:789a::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.1.1",
        ] {
            assert!(is_near(ip(near)), "{near}");
        }
        for far in [
            "8.8.8.8",
            "172.32.0.1",
            "172.15.255.255",
            "192.169.0.1",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "2001:4860:4860::8888",
            "::",
            "::ffff:8.8.8.8",
            "fec0::1",
        ] {
            assert!(!is_near(ip(far)), "{far}");
        }
    }

    fn extensions(peer: Option<&str>) -> Extensions {
        let mut extensions = Extensions::new();
        if let Some(peer) = peer {
            extensions.insert(PeerAddress(peer.parse().unwrap()));
        }
        extensions
    }

    #[test]
    fn development_refuses_public_peers_only() {
        let guard = Guard::new(true, false);
        let refused = guard.check(&extensions(Some("203.0.113.9:4000"))).unwrap();
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        assert_eq!(refused.headers()[CONTENT_TYPE], "text/plain; charset=utf-8");
        assert!(guard.check(&extensions(Some("[2001:db8::1]:4000"))).is_some());
        assert!(guard.check(&extensions(Some("127.0.0.1:4000"))).is_none());
        assert!(guard.check(&extensions(Some("[::1]:4000"))).is_none());
        assert!(guard.check(&extensions(Some("192.168.0.152:4000"))).is_none());
        // Without the peer's address, it cannot tell, and answers.
        assert!(guard.check(&extensions(None)).is_none());
    }

    #[test]
    fn production_and_from_anywhere_refuse_nobody() {
        for guard in [
            Guard::new(false, false),
            Guard::new(false, true),
            Guard::new(true, true),
        ] {
            assert!(guard.check(&extensions(Some("203.0.113.9:4000"))).is_none());
            assert!(guard.check(&extensions(None)).is_none());
        }
    }
}
