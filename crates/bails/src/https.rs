//! Pages served over HTTPS only (#184), as Wicket's `HttpsConfig`, `HttpsMapper` and `@RequireHttps`.
//!
//! [`AppBuilder::https`](crate::AppBuilder::https) names the host, and the port when it is not 443, that the
//! application is reached at over HTTPS. A request that came over plain HTTP for a page
//! [`AppBuilder::require_https`](crate::AppBuilder::require_https) names, or for anything at all with
//! [`Https::everywhere`], is then answered before Bails reads it, as the development guard does (#272), so no request
//! listener, session or page sees it:
//!
//! - a `GET` or a `HEAD` with `308 Permanent Redirect` to `https://<host>[:<port>]<path>?<query>`: the host and the port
//!   are the configured ones, never the request's `Host` header, so a forged `Host` cannot send the browser elsewhere;
//! - any other method with `403 Forbidden` and a line of text, since a form posted over plain HTTP was already seen by
//!   whoever was on the way, and sending it again over HTTPS would hide that.
//!
//! Bails never sends a request served over HTTPS back to plain HTTP, as Wicket's `HttpsMapper` does for a page that
//! does not require HTTPS.
//!
//! # Which requests came over HTTPS
//!
//! Bails does not end TLS itself, nor bind the server's socket. A request came over HTTPS when:
//!
//! - its URI's scheme is `https`, as HTTP/2 brings it;
//! - or the server ended TLS itself and put [`Tls`] into the request's extensions: with Axum, add
//!   `axum::Extension(bails::https::Tls)` as a layer of the router its TLS listener serves, and not of the plain one;
//! - or a proxy the application trusts, [`Https::behind_proxy`], ended TLS in front of it and said so with
//!   `Forwarded: proto=https` or `X-Forwarded-Proto: https`. Its address is the request's
//!   [`PeerAddress`], which `bails-axum` copies from Axum's `ConnectInfo<SocketAddr>`. The value
//!   read of each header is the last one, the one the trusted proxy wrote, so the proxy must overwrite the header it
//!   sets, or append its value to the browser's, never leave it as the browser sent it. When both headers name a
//!   protocol, both must say `https`: a proxy that sets only `X-Forwarded-Proto` and passes on the browser's own
//!   `Forwarded: proto=https`, or the reverse, is not fooled by it; and a request with one of them that cannot be read,
//!   bytes beyond visible ASCII, is one over plain HTTP. The same headers from any other peer are ignored,
//!   since a browser can send them over plain HTTP. By default no proxy is trusted.
//!
//! With [`AppBuilder::https`](crate::AppBuilder::https), that judgment is also the one of
//! [HSTS](crate::headers#hsts), which is sent only to requests that came over HTTPS, and only when the configured host is
//! not `localhost`; of the `Secure` attribute Bails adds to the cookies an answer over HTTPS sets (#239); and of a
//! download's cookie (#179). Without
//! it, Bails reads the forwarded protocol from any peer for those, which is harmless there: browsers ignore
//! `Strict-Transport-Security` over plain HTTP, and do not keep a `Secure` cookie it sets.
//!
//! An application that runs in development over plain HTTP, on `http://localhost:8080`, does not call
//! [`AppBuilder::https`](crate::AppBuilder::https) there: it applies in every mode.
//!
//! ```
//! use std::net::{IpAddr, Ipv4Addr};
//!
//! use bails::https::Https;
//! use bails::{App, Mode};
//!
//! let app = App::builder()
//!     .mode(Mode::Production)
//!     .https(
//!         Https::host("app.example.com")
//!             .everywhere()
//!             .behind_proxy([IpAddr::V4(Ipv4Addr::LOCALHOST)]),
//!     )
//!     .build();
//! # drop(app);
//! ```

use std::any::TypeId;
use std::collections::HashSet;
use std::fmt;
use std::net::{IpAddr, SocketAddr};

use http::header::{CACHE_CONTROL, CONTENT_TYPE, FORWARDED, LOCATION};
use http::uri::{Authority, Scheme};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode};

use crate::Body;
use crate::app::PeerAddress;

/// The request header `X-Forwarded-Proto`.
const X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");

/// The request header `X-Forwarded-For`.
const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");

/// The request header `X-Forwarded-Host`.
const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");

/// The text of the answer to a request over plain HTTP that is not a `GET` or a `HEAD`.
pub(crate) const REFUSED: &str = "Forbidden: this page is served over HTTPS only.\n";

/// Where an application is reached over HTTPS, and which of its requests must come that way (#184): see the
/// [module](self).
#[derive(Clone)]
pub struct Https {
    /// The host, lowercase, as a URL writes it: `[::1]` for an IPv6 address.
    host: String,
    /// The port, when it is not 443.
    port: Option<u16>,
    /// Whether every request must come over HTTPS, not only those for the pages that require it.
    everywhere: bool,
    /// The peers whose forwarded protocol is read.
    proxies: Vec<IpAddr>,
}

impl Https {
    /// The application is reached over HTTPS at `host`, a name or an IP address, on port 443.
    ///
    /// # Panics
    ///
    /// When `host` is not a host: empty, or with a port, a path, a user or a character a host cannot hold. A mistake of
    /// the code or of its configuration, found at startup.
    pub fn host(host: &str) -> Self {
        let authority: Authority = host
            .parse()
            .unwrap_or_else(|error| panic!("`{host}` is not a host for HTTPS: {error}"));
        if host.is_empty() || authority.as_str() != authority.host() || authority.host().is_empty() {
            panic!("`{host}` is not a host for HTTPS: write the name or the address alone, and the port with `port`");
        }
        Self {
            host: authority.host().to_ascii_lowercase(),
            port: None,
            everywhere: false,
            proxies: Vec::new(),
        }
    }

    /// The port the application is reached at over HTTPS, written into the redirects' URLs when it is not 443.
    pub fn port(mut self, port: u16) -> Self {
        self.port = (port != 443).then_some(port);
        self
    }

    /// Every request must come over HTTPS: those for the pages, the resources, the assets and the connections of the
    /// pushes and the sockets, not only those for the pages that
    /// [require it](crate::AppBuilder::require_https).
    pub fn everywhere(mut self) -> Self {
        self.everywhere = true;
        self
    }

    /// Trusts the proxies at `proxies` to say, with `Forwarded: proto=` or `X-Forwarded-Proto`, whether a request came
    /// over HTTPS, and with `Forwarded: for=` or `X-Forwarded-For`, the
    /// [address of its client](crate::app::ClientAddress): the addresses of the proxies that reach the application, as the
    /// [`PeerAddress`] of their requests holds them, not those of the browsers. Called again,
    /// it adds to them.
    ///
    /// They also say, with `X-Forwarded-Host` or `Forwarded: host=`, the host of the full URLs the application writes
    /// when it has no [`public_origin`](crate::AppBuilder::public_origin). Each proxy must overwrite these headers, or
    /// remove those it does not set: one it passes on as the browser sent it lets the browser choose that host. An
    /// application reached at one origin sets `public_origin`, and no request then has a say.
    ///
    /// See [which requests came over HTTPS](self#which-requests-came-over-https).
    pub fn behind_proxy(mut self, proxies: impl IntoIterator<Item = IpAddr>) -> Self {
        self.proxies
            .extend(proxies.into_iter().map(|proxy| proxy.to_canonical()));
        self
    }

    /// The host and the port of the redirects' URLs: `example.com`, or `example.com:8443`.
    fn authority(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }

    /// Whether the request of `request` came over HTTPS: see [which requests came over
    /// HTTPS](self#which-requests-came-over-https).
    pub(crate) fn over_https<B>(&self, request: &Request<B>) -> bool {
        if request.uri().scheme() == Some(&Scheme::HTTPS) || request.extensions().get::<Tls>().is_some() {
            return true;
        }
        let Some(PeerAddress(peer)) = request.extensions().get::<PeerAddress>() else {
            return false;
        };
        self.proxies.contains(&peer.ip().to_canonical()) && forwarded_https(request.headers())
    }

    /// The host and port a trusted proxy says the request came to (#475), from the last value of `X-Forwarded-Host` or
    /// of `Forwarded: host=`: `None` from a peer that is no trusted proxy, without either, or when both name one and
    /// differ, since one may be the browser's own, passed on (#1677).
    pub(crate) fn forwarded_host<B>(&self, request: &Request<B>) -> Option<String> {
        let PeerAddress(peer) = request.extensions().get::<PeerAddress>()?;
        if !self.proxies.contains(&peer.ip().to_canonical()) {
            return None;
        }
        let headers = request.headers();
        let plain = last(headers, &X_FORWARDED_HOST)?;
        if plain.is_none() && is_lossy(request) {
            return None;
        }
        let forwarded =
            last(headers, &FORWARDED)?.and_then(|element| element.split(';').find_map(|pair| pair_value(pair, "host")));
        match (plain, forwarded) {
            (Some(plain), Some(forwarded)) if !plain.eq_ignore_ascii_case(forwarded) => None,
            (plain, forwarded) => plain.or(forwarded).map(str::to_owned),
        }
    }

    /// Whether `address` is a trusted proxy's.
    fn trusts(&self, address: IpAddr) -> bool {
        self.proxies.contains(&address)
    }

    /// Whether `Strict-Transport-Security` may be sent: not to `localhost` nor a name under it.
    pub(crate) fn hsts_host(&self) -> bool {
        !crate::headers::is_localhost(Some(&self.host))
    }
}

impl fmt::Debug for Https {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Https")
            .field("authority", &self.authority())
            .field("everywhere", &self.everywhere)
            .field("proxies", &self.proxies)
            .finish()
    }
}

/// The mark a server that ends TLS itself puts into the extensions of the requests that came over it: see [which
/// requests came over HTTPS](self#which-requests-came-over-https).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tls;

/// The mark a server puts into the extensions of its requests when it drops the headers whose value is no UTF-8, as
/// Rocket does, instead of handing them on unread. A dropped header may be the one the proxy wrote, after bytes the
/// browser sent to have it dropped. So of a marked request behind a [trusted proxy](Https::behind_proxy), `Forwarded`
/// alone names no client and no host, since it may be the browser's own, and without `X-Forwarded-For` the client is not
/// known, where it would be the proxy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LossyHeaders;

/// Whether the server that took `request` drops the headers it cannot read.
fn is_lossy<B>(request: &Request<B>) -> bool {
    request.extensions().get::<LossyHeaders>().is_some()
}

/// Whether the request came over HTTPS, as [`Https`] judged it, in its extensions: what the cookies and the downloads
/// read then.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OverHttps(pub(crate) bool);

/// What sends the requests that came over plain HTTP to HTTPS, in an application with [`Https`].
#[derive(Debug)]
pub(crate) struct Guard {
    https: Https,
    /// The pages that require HTTPS.
    pages: HashSet<TypeId>,
}

impl Guard {
    pub(crate) fn new(https: Https, pages: HashSet<TypeId>) -> Self {
        Self { https, pages }
    }

    pub(crate) fn https(&self) -> &Https {
        &self.https
    }

    /// Whether a request over plain HTTP for the page or resource `mounted`, of that type, must come over HTTPS.
    pub(crate) fn requires(&self, mounted: Option<TypeId>) -> bool {
        self.https.everywhere || mounted.is_some_and(|page| self.pages.contains(&page))
    }

    /// The answer to the request of `method` and `uri`, which came over plain HTTP and must come over HTTPS: a `308` to
    /// the same path and query on the configured host for a `GET` or a `HEAD`, else a `403`.
    pub(crate) fn refuse(&self, method: &Method, uri: &http::Uri) -> Response<Body> {
        let mut response = Response::new(Body::empty());
        let target = uri.path_and_query().map_or("/", |path| path.as_str());
        let location = if matches!(*method, Method::GET | Method::HEAD) && target.starts_with('/') {
            HeaderValue::from_str(&format!("https://{}{target}", self.https.authority())).ok()
        } else {
            None
        };
        match location {
            Some(location) => {
                *response.status_mut() = StatusCode::PERMANENT_REDIRECT;
                response.headers_mut().insert(LOCATION, location);
            }
            None => {
                *response.body_mut() = Body::from(REFUSED);
                *response.status_mut() = StatusCode::FORBIDDEN;
                response
                    .headers_mut()
                    .insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            }
        }
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }
}

/// Whether the proxy that reached the application says the request came over HTTPS: each of `Forwarded` and
/// `X-Forwarded-Proto` that names a protocol in its last value, the one the proxy wrote, names `https`, and one of them
/// at least does. A last element of `Forwarded` without `proto` names none. A browser's own header that the proxy
/// passes on untouched, beside the one it sets, so cannot make a request over plain HTTP count as HTTPS; nor can one
/// whose value cannot be read, which makes the request one over plain HTTP, since it may hide what the proxy wrote.
fn forwarded_https(headers: &HeaderMap) -> bool {
    let (Some(forwarded), Some(proto)) = (last(headers, &FORWARDED), last(headers, &X_FORWARDED_PROTO)) else {
        return false;
    };
    let forwarded = forwarded.and_then(|element| {
        element.split(';').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            key.trim()
                .eq_ignore_ascii_case("proto")
                .then(|| value.trim().trim_matches('"'))
        })
    });
    let mut named = [forwarded, proto].into_iter().flatten().peekable();
    named.peek().is_some() && named.all(|proto| proto.eq_ignore_ascii_case("https"))
}

/// The address of the client `request` came from (#1130): its peer's, or, when `https` trusts the peer as a proxy, the
/// first one from the right of `X-Forwarded-For` or `Forwarded: for=` that is no trusted proxy's. An entry that is no
/// address ends the search at the proxy that wrote it. When both headers name clients and differ, one may be the
/// browser's own, passed on, so the client is not known, as when one cannot be read: `None`, never the proxy's address,
/// which the browser would so take for its own (#1669). Nor is it known without `X-Forwarded-For` when the server
/// [drops](LossyHeaders) the headers it cannot read.
pub(crate) fn client_address<B>(request: &Request<B>, https: Option<&Https>) -> Option<IpAddr> {
    let PeerAddress(peer) = request.extensions().get::<PeerAddress>()?;
    let peer = peer.ip().to_canonical();
    let Some(https) = https.filter(|https| https.trusts(peer)) else {
        return Some(peer);
    };
    let headers = request.headers();
    let (Some(plain), Some(forwarded)) = (elements(headers, &X_FORWARDED_FOR), elements(headers, &FORWARDED)) else {
        return None;
    };
    if plain.is_empty() && is_lossy(request) {
        return None;
    }
    let past = |named: &mut dyn Iterator<Item = Option<&str>>| {
        let mut client = peer;
        while https.trusts(client)
            && let Some(next) = named.next()
        {
            let Some(next) = next.and_then(read_address) else { break };
            client = next;
        }
        client
    };
    let plain = (!plain.is_empty()).then(|| past(&mut plain.iter().rev().map(|entry| Some(*entry))));
    let named = |element: &'_ &str| element.split(';').any(|pair| pair_value(pair, "for").is_some());
    let forwarded = forwarded.last().is_some_and(named).then(|| {
        past(
            &mut forwarded
                .iter()
                .rev()
                .map(|element| element.split(';').find_map(|pair| pair_value(pair, "for"))),
        )
    });
    match (plain, forwarded) {
        (Some(plain), Some(forwarded)) if plain != forwarded => None,
        (plain, forwarded) => Some(plain.or(forwarded).unwrap_or(peer)),
    }
}

/// The value of `pair`, one of an element of `Forwarded`, when its key is `key`.
fn pair_value<'h>(pair: &'h str, key: &str) -> Option<&'h str> {
    let (name, value) = pair.split_once('=')?;
    name.trim()
        .eq_ignore_ascii_case(key)
        .then(|| value.trim().trim_matches('"'))
}

/// The address `entry` of a forwarded header names, with or without a port: `192.0.2.1`, `192.0.2.1:4711`,
/// `2001:db8::1`, `[2001:db8::1]` or `[2001:db8::1]:4711`.
fn read_address(entry: &str) -> Option<IpAddr> {
    let bare = entry.strip_prefix('[').and_then(|entry| entry.strip_suffix(']'));
    let address = match bare {
        Some(bare) => IpAddr::V6(bare.parse().ok()?),
        None => entry
            .parse()
            .or_else(|_| entry.parse::<SocketAddr>().map(|address| address.ip()))
            .ok()?,
    };
    Some(address.to_canonical())
}

/// The comma-separated values of header `name`, in order, trimmed; `None` when one cannot be read as visible ASCII.
fn elements<'h>(headers: &'h HeaderMap, name: &HeaderName) -> Option<Vec<&'h str>> {
    let mut elements = Vec::new();
    for value in headers.get_all(name) {
        elements.extend(value.to_str().ok()?.split(',').map(str::trim));
    }
    Some(elements)
}

/// The last of the comma-separated values of header `name`, the one the nearest proxy wrote, trimmed: `Some(None)`
/// when the request has no such header, and `None` when one of its values cannot be read as visible ASCII.
fn last<'h>(headers: &'h HeaderMap, name: &HeaderName) -> Option<Option<&'h str>> {
    let mut last = None;
    for value in headers.get_all(name) {
        last = Some(value.to_str().ok()?);
    }
    Some(last.map(|value| value.rsplit(',').next().unwrap_or_default().trim()))
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use super::*;

    fn request(uri: &str, peer: Option<&str>, headers: &[(&str, &str)]) -> Request<()> {
        let mut builder = Request::builder().uri(uri);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let mut request = builder.body(()).unwrap();
        if let Some(peer) = peer {
            request
                .extensions_mut()
                .insert(PeerAddress(peer.parse::<SocketAddr>().unwrap()));
        }
        request
    }

    fn behind_loopback() -> Https {
        Https::host("app.example").behind_proxy(["127.0.0.1".parse().unwrap()])
    }

    #[test]
    fn hosts_are_checked_and_written_as_urls_write_them() {
        assert_eq!(Https::host("App.Example").authority(), "app.example");
        assert_eq!(Https::host("app.example").port(443).authority(), "app.example");
        assert_eq!(Https::host("app.example").port(8443).authority(), "app.example:8443");
        assert_eq!(Https::host("[::1]").authority(), "[::1]");
        for wrong in [
            "",
            "app.example:8443",
            "user@app.example",
            "app.example/path",
            "app example",
        ] {
            assert!(
                std::panic::catch_unwind(|| Https::host(wrong)).is_err(),
                "`{wrong}` was taken"
            );
        }
    }

    #[test]
    fn the_scheme_and_the_mark_of_tls_say_https() {
        let https = Https::host("app.example");
        assert!(https.over_https(&request("https://app.example/", None, &[])));
        assert!(!https.over_https(&request("/", None, &[])));
        let mut marked = request("/", None, &[]);
        marked.extensions_mut().insert(Tls);
        assert!(https.over_https(&marked));
    }

    #[test]
    fn the_forwarded_protocol_is_read_from_trusted_proxies_only() {
        let https = behind_loopback();
        let forwarded = [("x-forwarded-proto", "https")];
        assert!(https.over_https(&request("/", Some("127.0.0.1:4000"), &forwarded)));
        assert!(https.over_https(&request("/", Some("[::ffff:127.0.0.1]:4000"), &forwarded)));
        assert!(https.over_https(&request(
            "/",
            Some("127.0.0.1:4000"),
            &[("forwarded", "for=1.2.3.4;proto=https")]
        )));
        // A browser that sends the header itself, straight or through a proxy that is not trusted.
        assert!(!https.over_https(&request("/", Some("203.0.113.9:4000"), &forwarded)));
        assert!(!https.over_https(&request("/", None, &forwarded)));
        assert!(!Https::host("app.example").over_https(&request("/", Some("127.0.0.1:4000"), &forwarded)));
        // A browser's value the trusted proxy added its own to: the proxy's, the last, is read.
        assert!(!https.over_https(&request(
            "/",
            Some("127.0.0.1:4000"),
            &[("x-forwarded-proto", "https, http")]
        )));
        assert!(!https.over_https(&request(
            "/",
            Some("127.0.0.1:4000"),
            &[("forwarded", "proto=https, for=1.2.3.4;proto=http")]
        )));
        assert!(!https.over_https(&request("/", Some("127.0.0.1:4000"), &[("x-forwarded-proto", "http")])));
        // Both headers: each that names a protocol must say HTTPS, so the browser's own one, passed on, is not believed.
        let local = Some("127.0.0.1:4000");
        assert!(!https.over_https(&request(
            "/",
            local,
            &[("forwarded", "proto=https"), ("x-forwarded-proto", "http")]
        )));
        assert!(!https.over_https(&request(
            "/",
            local,
            &[("x-forwarded-proto", "https"), ("forwarded", "for=1.2.3.4;proto=http")]
        )));
        assert!(https.over_https(&request(
            "/",
            local,
            &[
                ("forwarded", "proto=https, for=1.2.3.4"),
                ("x-forwarded-proto", "https")
            ]
        )));
        assert!(!https.over_https(&request("/", local, &[("forwarded", "proto=https, for=1.2.3.4")])));
        // A value that names no protocol says something else than HTTPS.
        assert!(!https.over_https(&request("/", local, &[("x-forwarded-proto", "https, ")])));
    }

    #[test]
    fn a_forwarded_header_that_cannot_be_read_makes_the_request_plain() {
        let https = behind_loopback();
        for forwarded in [
            &b"for=\xff, for=1.2.3.4;proto=http"[..],
            b"for=\xff, for=1.2.3.4;proto=https",
        ] {
            let mut request = request("/", Some("127.0.0.1:4000"), &[("x-forwarded-proto", "https")]);
            request
                .headers_mut()
                .insert(FORWARDED, HeaderValue::from_bytes(forwarded).unwrap());
            assert!(!https.over_https(&request), "{forwarded:?}");
        }
        let mut request = request("/", Some("127.0.0.1:4000"), &[("forwarded", "proto=https")]);
        request
            .headers_mut()
            .append(X_FORWARDED_PROTO, HeaderValue::from_bytes(b"\xff").unwrap());
        assert!(!https.over_https(&request));
    }

    #[test]
    fn the_client_is_the_first_from_the_right_that_is_no_trusted_proxy() {
        let https = behind_loopback().behind_proxy(["10.0.0.2".parse().unwrap(), "2001:db8::2".parse().unwrap()]);
        let local = Some("127.0.0.1:4000");
        let client = |peer, headers: &[(&str, &str)]| {
            client_address(&request("/", peer, headers), Some(&https)).map(|client| client.to_string())
        };
        for (header, value, expected) in [
            ("x-forwarded-for", "203.0.113.9", "203.0.113.9"),
            ("x-forwarded-for", "6.6.6.6, 203.0.113.9, 10.0.0.2", "203.0.113.9"),
            ("x-forwarded-for", "203.0.113.9:4711", "203.0.113.9"),
            ("x-forwarded-for", "::ffff:203.0.113.9", "203.0.113.9"),
            ("x-forwarded-for", "2001:db8::9", "2001:db8::9"),
            // All of them trusted: the furthest.
            ("x-forwarded-for", "10.0.0.2", "10.0.0.2"),
            // What is no address ends it at the proxy that wrote it.
            ("x-forwarded-for", "6.6.6.6, unknown, 10.0.0.2", "10.0.0.2"),
            ("x-forwarded-for", "6.6.6.6, ", "127.0.0.1"),
            ("forwarded", "for=203.0.113.9;proto=https", "203.0.113.9"),
            (
                "forwarded",
                "for=6.6.6.6, For=\"[2001:db8::9]:4711\", for=\"[2001:db8::2]\"",
                "2001:db8::9",
            ),
            ("forwarded", "for=6.6.6.6, for=_hidden", "127.0.0.1"),
            ("forwarded", "for=6.6.6.6, proto=https", "127.0.0.1"),
        ] {
            assert_eq!(
                client(local, &[(header, value)]).as_deref(),
                Some(expected),
                "{header}: {value}"
            );
        }
        // Two headers that differ: one may be the browser's own.
        let both = [("x-forwarded-for", "203.0.113.9"), ("forwarded", "for=6.6.6.6")];
        assert_eq!(client(local, &both), None);
        for forged in ["for=127.0.0.1", "for=10.0.0.2", "for=unknown", "for=\"\""] {
            let both = [("x-forwarded-for", "203.0.113.9"), ("forwarded", forged)];
            assert_eq!(client(local, &both), None, "{forged}");
        }
        for forged in ["127.0.0.1", "10.0.0.2", "unknown", ""] {
            let both = [("x-forwarded-for", forged), ("forwarded", "for=203.0.113.9")];
            assert_eq!(client(local, &both), None, "{forged}");
        }
        let both = [("x-forwarded-for", "203.0.113.9"), ("forwarded", "for=203.0.113.9")];
        assert_eq!(client(local, &both).as_deref(), Some("203.0.113.9"));
        // Several lines of a header are one list.
        let lines = [("x-forwarded-for", "6.6.6.6"), ("x-forwarded-for", "203.0.113.9")];
        assert_eq!(client(local, &lines).as_deref(), Some("203.0.113.9"));
        // From any other peer, and without a trusted proxy, the peer's own.
        let forged = [("x-forwarded-for", "6.6.6.6"), ("forwarded", "for=6.6.6.6")];
        assert_eq!(
            client(Some("198.51.100.7:4000"), &forged).as_deref(),
            Some("198.51.100.7")
        );
        assert_eq!(client(None, &forged), None);
        let alone = client_address(&request("/", local, &forged), None);
        assert_eq!(alone.map(|client| client.to_string()).as_deref(), Some("127.0.0.1"));
        let mut unread = request("/", local, &[("forwarded", "for=6.6.6.6")]);
        unread
            .headers_mut()
            .insert(X_FORWARDED_FOR, HeaderValue::from_bytes(b"\xff").unwrap());
        assert_eq!(client_address(&unread, Some(&https)), None);
    }

    #[test]
    fn a_server_that_drops_headers_is_believed_for_the_ones_a_browser_cannot_have_dropped() {
        let https = behind_loopback();
        let lossy = |headers: &[(&str, &str)]| {
            let mut request = request("/", Some("127.0.0.1:4000"), headers);
            request.extensions_mut().insert(LossyHeaders);
            request
        };
        let client =
            |headers: &[(&str, &str)]| client_address(&lossy(headers), Some(&https)).map(|client| client.to_string());
        assert_eq!(
            client(&[("x-forwarded-for", "203.0.113.9")]).as_deref(),
            Some("203.0.113.9")
        );
        assert_eq!(
            client(&[("forwarded", "for=6.6.6.6")]),
            None,
            "it may be the browser's own"
        );
        assert_eq!(client(&[]), None, "not the proxy's");
        let host = |headers: &[(&str, &str)]| https.forwarded_host(&lossy(headers));
        assert_eq!(
            host(&[("x-forwarded-host", "app.example")]).as_deref(),
            Some("app.example")
        );
        assert_eq!(host(&[("forwarded", "host=evil.example")]), None);
        // From a peer that is no trusted proxy, the peer's own, as ever.
        let mut direct = request("/", Some("198.51.100.7:4000"), &[]);
        direct.extensions_mut().insert(LossyHeaders);
        let direct = client_address(&direct, Some(&https)).map(|client| client.to_string());
        assert_eq!(direct.as_deref(), Some("198.51.100.7"));
    }

    #[test]
    fn plain_requests_go_to_the_configured_host() {
        let guard = Guard::new(Https::host("app.example").port(8443), HashSet::new());
        let uri: http::Uri = "/orders/7?page=2".parse().unwrap();
        let redirect = guard.refuse(&Method::GET, &uri);
        assert_eq!(redirect.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(redirect.headers()[LOCATION], "https://app.example:8443/orders/7?page=2");
        let absolute: http::Uri = "http://evil.example//other.example/x".parse().unwrap();
        assert_eq!(
            guard.refuse(&Method::HEAD, &absolute).headers()[LOCATION],
            "https://app.example:8443//other.example/x"
        );
        let refused = guard.refuse(&Method::POST, &uri);
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        assert!(refused.headers().get(LOCATION).is_none());
    }
}
