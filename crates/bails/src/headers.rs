//! Security headers (#188): what every answer of the application tells the browser about how to treat it, set once,
//! on the [`AppBuilder`](crate::AppBuilder) with [`security_headers`](crate::AppBuilder::security_headers).
//!
//! By default, [`SecurityHeaders::default`], Bails sends:
//!
//! - `X-Content-Type-Options: nosniff`, on every answer: the browser takes the type the answer says, and never runs a
//!   file it guessed is a script or a page.
//! - `Referrer-Policy: strict-origin-when-cross-origin`, on every answer: another site's requests carry only the
//!   origin, never the path or the query.
//! - `X-Frame-Options: SAMEORIGIN`, on HTML answers: only the application's own pages may show its pages in a frame,
//!   so another site cannot lay them under its own to steal clicks.
//! - `Cross-Origin-Opener-Policy: same-origin`, on HTML answers: a page of another site that opened the application's,
//!   or that it opened, gets no hold on its window.
//! - `Strict-Transport-Security`: none, but when asked, with [`Hsts`].
//!
//! HTML answers are those whose `Content-Type` is `text/html` or `application/xhtml+xml`: pages, error pages and
//! resources that answer HTML. Framing and the opener act on documents only. Other answers keep without them, so a PDF
//! or an image a resource serves can still be shown inside another site's page.
//!
//! The headers go on every answer, whatever made it: pages, their Ajax answers, the `303` after an event, error pages
//! and the answers to panics, mounted resources and components' resources, the assets under `/_bails/`, the stream of
//! pushes (#13), the socket's handshake (#14) and the handoff of its cookies.
//!
//! # Keys in URLs
//!
//! A link followed without the client sends its event by `GET` (#131): its URL, `?s=7f3a.4&e=next.click~<key>`, holds a
//! key made for the session, the page and the event. Two things keep such a key out of other sites' `Referer`. The
//! answer to that `GET` is a `303` to the page's new version, whose URL holds no key, so the address bar never shows it.
//! And the `Referrer-Policy` sends another site only the application's origin, never a path or a query.
//! `strict-origin-when-cross-origin`, the default, keeps the origin for other sites. Some need it, such as embedded
//! YouTube videos, which refuse to play without one, and the payment pages and CDNs that check where a request comes
//! from. [`ReferrerPolicy::SameOrigin`] or [`ReferrerPolicy::NoReferrer`] send them nothing.
//!
//! # Changing them
//!
//! Each header can be changed, or turned off with `None`:
//!
//! ```
//! use std::time::Duration;
//!
//! use bails::App;
//! use bails::headers::{Framing, Hsts, OpenerPolicy, ReferrerPolicy, SecurityHeaders};
//!
//! let app = App::builder()
//!     .security_headers(
//!         SecurityHeaders::default()
//!             .referrer_policy(ReferrerPolicy::SameOrigin)
//!             .framing(Framing::Deny)
//!             // A "sign in with…" popup needs to talk to the page that opened it.
//!             .opener_policy(OpenerPolicy::SameOriginAllowPopups)
//!             .hsts(Hsts::max_age(Duration::from_secs(2 * 365 * 24 * 60 * 60)).include_subdomains()),
//!     )
//!     .build();
//!
//! // A proxy in front of the application sends its own.
//! let behind_a_proxy = App::builder().security_headers(SecurityHeaders::none()).build();
//! ```
//!
//! The application's own header wins over Bails' default: Bails adds a header only to an answer that does not have it
//! yet. A resource sets its own with [`Answer::header`](crate::Answer::header). An HTML resource meant to be shown in
//! other sites' frames can send `Content-Security-Policy: frame-ancestors https://partner.example`. Browsers that know
//! `frame-ancestors` follow it and ignore `X-Frame-Options`. A `tower` layer in front of the application sees Bails'
//! answer, with these headers, and changes them as it likes.
//!
//! # HSTS
//!
//! `Strict-Transport-Security` tells the browser to reach the site only over HTTPS for `max-age`. A mistake there locks
//! users out of a site that later serves plain HTTP, so it is sent only when the application asks for it, with
//! [`SecurityHeaders::hsts`], and only on answers to requests that came over HTTPS. Bails knows those by:
//!
//! - the request's URI, whose scheme is `https`, as HTTP/2 brings it;
//! - or the proxy that ended TLS in front of the application: `Forwarded: proto=https`, or `X-Forwarded-Proto: https`.
//!   The first proxy, the one the browser reached, is the one read.
//!
//! A client can forge those headers, but browsers ignore `Strict-Transport-Security` that comes over plain HTTP (RFC
//! 6797, 8.1), so a forged one changes nothing. It is never sent to `localhost` or a name under it, such as
//! `app.localhost`, so a developer's machine is not held to HTTPS for months. The name read is the one the browser
//! asked for: the `Host` with TLS ended by the server, or the proxy's `Forwarded: host=` or `X-Forwarded-Host`. A proxy
//! that sends its own name in `Host`, such as `localhost:3000`, does not stop the header.

use std::fmt;
use std::time::Duration;

use http::header::{
    CONTENT_TYPE, FORWARDED, HOST, REFERRER_POLICY, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use http::uri::Scheme;
use http::{HeaderMap, HeaderName, HeaderValue, Request, Uri};

/// The response header `Cross-Origin-Opener-Policy`.
const CROSS_ORIGIN_OPENER_POLICY: HeaderName = HeaderName::from_static("cross-origin-opener-policy");

/// The request header `X-Forwarded-Proto`, with which a proxy says how the browser reached it.
const X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");

/// The request header `X-Forwarded-Host`, with which a proxy says the name the browser asked for.
const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");

/// The least `max-age` the HSTS preload list takes: a year.
const PRELOAD_MAX_AGE: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// The security headers the application sends on its answers (#188); see the [module](self) for what each does.
///
/// [`SecurityHeaders::default`] sends `X-Content-Type-Options`, `Referrer-Policy`, `X-Frame-Options` and
/// `Cross-Origin-Opener-Policy`, and no `Strict-Transport-Security`; [`SecurityHeaders::none`] sends none of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityHeaders {
    nosniff: bool,
    referrer_policy: Option<ReferrerPolicy>,
    /// Who may show the pages in a frame: the one setting `X-Frame-Options` is written from, and the
    /// `frame-ancestors` of the `Content-Security-Policy` too, once Bails sends one (#183).
    framing: Option<Framing>,
    opener_policy: Option<OpenerPolicy>,
    hsts: Option<Hsts>,
}

impl Default for SecurityHeaders {
    /// `X-Content-Type-Options: nosniff` and `Referrer-Policy: strict-origin-when-cross-origin` on every answer, and
    /// `X-Frame-Options: SAMEORIGIN` and `Cross-Origin-Opener-Policy: same-origin` on HTML answers; no HSTS.
    fn default() -> Self {
        Self {
            nosniff: true,
            referrer_policy: Some(ReferrerPolicy::StrictOriginWhenCrossOrigin),
            framing: Some(Framing::SameOrigin),
            opener_policy: Some(OpenerPolicy::SameOrigin),
            hsts: None,
        }
    }
}

impl SecurityHeaders {
    /// None of the headers: for an application whose proxy, or a `tower` layer in front of it, sends its own. Each can
    /// be turned on again.
    pub fn none() -> Self {
        Self {
            nosniff: false,
            referrer_policy: None,
            framing: None,
            opener_policy: None,
            hsts: None,
        }
    }

    /// Whether every answer carries `X-Content-Type-Options: nosniff`; it does by default.
    pub fn nosniff(mut self, nosniff: bool) -> Self {
        self.nosniff = nosniff;
        self
    }

    /// The `Referrer-Policy` of every answer, or none with `None`;
    /// [`StrictOriginWhenCrossOrigin`](ReferrerPolicy::StrictOriginWhenCrossOrigin) by default.
    pub fn referrer_policy(mut self, policy: impl Into<Option<ReferrerPolicy>>) -> Self {
        self.referrer_policy = policy.into();
        self
    }

    /// Who may show the application's pages in a frame, or anyone with `None`; [`Framing::SameOrigin`] by default.
    pub fn framing(mut self, framing: impl Into<Option<Framing>>) -> Self {
        self.framing = framing.into();
        self
    }

    /// The `Cross-Origin-Opener-Policy` of HTML answers, or none with `None`; [`OpenerPolicy::SameOrigin`] by default.
    pub fn opener_policy(mut self, policy: impl Into<Option<OpenerPolicy>>) -> Self {
        self.opener_policy = policy.into();
        self
    }

    /// Sends `Strict-Transport-Security` on the answers to requests that came over HTTPS, or never with `None`, as by
    /// default. See [HSTS](self#hsts).
    ///
    /// # Panics
    ///
    /// When `hsts` asks for the [preload list](Hsts::preload) without `includeSubDomains` or with a `max-age` under a
    /// year, which the list refuses: a mistake of the code, found at startup.
    pub fn hsts(mut self, hsts: impl Into<Option<Hsts>>) -> Self {
        let hsts = hsts.into();
        if let Some(hsts) = &hsts
            && hsts.preload
        {
            assert!(
                hsts.include_subdomains && hsts.max_age >= PRELOAD_MAX_AGE,
                "the HSTS preload list takes only `includeSubDomains` and a `max-age` of a year at least"
            );
        }
        self.hsts = hsts;
        self
    }

    /// The `Strict-Transport-Security` value for the answer to `request`: the application's, when the request came over
    /// HTTPS to another host than `localhost`; read before the request is answered.
    pub(crate) fn transport<B>(&self, request: &Request<B>) -> Option<HeaderValue> {
        let hsts = self.hsts.as_ref()?;
        let host = secure_host(request)?;
        (!is_localhost(host.as_deref())).then(|| hsts.value())
    }

    /// Adds the headers to the answer of `headers`, but those it has already; with `transport`, the
    /// `Strict-Transport-Security` of [`transport`](Self::transport).
    pub(crate) fn apply(&self, headers: &mut HeaderMap, transport: Option<HeaderValue>) {
        if self.nosniff {
            add(headers, X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        }
        if let Some(policy) = self.referrer_policy {
            add(headers, REFERRER_POLICY, HeaderValue::from_static(policy.as_str()));
        }
        if let Some(transport) = transport {
            add(headers, STRICT_TRANSPORT_SECURITY, transport);
        }
        if !is_html(headers) {
            return;
        }
        // The `frame-ancestors` of the Content-Security-Policy (#183) is to be written from the same setting; this
        // header stays for the browsers that do not know it.
        if let Some(framing) = self.framing {
            add(
                headers,
                X_FRAME_OPTIONS,
                HeaderValue::from_static(framing.frame_options()),
            );
        }
        if let Some(policy) = self.opener_policy {
            add(
                headers,
                CROSS_ORIGIN_OPENER_POLICY,
                HeaderValue::from_static(policy.as_str()),
            );
        }
    }
}

/// Sets header `name` to `value`, unless the answer has it already: the application's own wins.
fn add(headers: &mut HeaderMap, name: HeaderName, value: HeaderValue) {
    headers.entry(name).or_insert(value);
}

/// What the `Referer` of the requests a page makes, and of the pages it links to, holds: the `Referrer-Policy` header.
/// See [Keys in URLs](self#keys-in-urls) for why the default is
/// [`StrictOriginWhenCrossOrigin`](Self::StrictOriginWhenCrossOrigin).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferrerPolicy {
    /// `no-referrer`: never a `Referer`.
    NoReferrer,
    /// `no-referrer-when-downgrade`: the whole URL, but none from HTTPS to HTTP. It hands the keys in URLs to other
    /// sites.
    NoReferrerWhenDowngrade,
    /// `origin`: only the origin, to every site.
    Origin,
    /// `origin-when-cross-origin`: the whole URL to the same site, the origin to others, even from HTTPS to HTTP.
    OriginWhenCrossOrigin,
    /// `same-origin`: the whole URL to the same site, nothing to others.
    SameOrigin,
    /// `strict-origin`: only the origin, and none from HTTPS to HTTP.
    StrictOrigin,
    /// `strict-origin-when-cross-origin`, the default: the whole URL to the same site, the origin to others, and none
    /// from HTTPS to HTTP.
    StrictOriginWhenCrossOrigin,
    /// `unsafe-url`: the whole URL to every site, even from HTTPS to HTTP. It hands the keys in URLs to other sites.
    UnsafeUrl,
}

impl ReferrerPolicy {
    /// The header's value: `strict-origin-when-cross-origin`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoReferrer => "no-referrer",
            Self::NoReferrerWhenDowngrade => "no-referrer-when-downgrade",
            Self::Origin => "origin",
            Self::OriginWhenCrossOrigin => "origin-when-cross-origin",
            Self::SameOrigin => "same-origin",
            Self::StrictOrigin => "strict-origin",
            Self::StrictOriginWhenCrossOrigin => "strict-origin-when-cross-origin",
            Self::UnsafeUrl => "unsafe-url",
        }
    }
}

impl fmt::Display for ReferrerPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Who may show the application's pages in a frame; anyone, without one ([`SecurityHeaders::framing`] with `None`).
///
/// It is written as `X-Frame-Options` now. With the `Content-Security-Policy` of #183, the same setting is written as
/// its `frame-ancestors` too: `'self'` for [`SameOrigin`](Self::SameOrigin), `'none'` for [`Deny`](Self::Deny). Only
/// `frame-ancestors` can name other sites, so the choice of those will come with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Framing {
    /// Only the application's own pages, the default: `X-Frame-Options: SAMEORIGIN`.
    SameOrigin,
    /// No page at all, the application's own neither: `X-Frame-Options: DENY`.
    Deny,
}

impl Framing {
    fn frame_options(self) -> &'static str {
        match self {
            Self::SameOrigin => "SAMEORIGIN",
            Self::Deny => "DENY",
        }
    }
}

/// What a page of another site that opens the application's page, or that it opens, may do with its window: the
/// `Cross-Origin-Opener-Policy` header. Without one ([`SecurityHeaders::opener_policy`] with `None`), they share a
/// browsing context group, and each can reach the other through `window.opener`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OpenerPolicy {
    /// `same-origin`, the default: the page shares its window group only with pages of its own site.
    SameOrigin,
    /// `same-origin-allow-popups`: as [`SameOrigin`](Self::SameOrigin), but the windows the page opens keep their
    /// `window.opener`, as a "sign in with…" or a payment popup of another site needs to answer the page.
    SameOriginAllowPopups,
}

impl OpenerPolicy {
    /// The header's value: `same-origin`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SameOrigin => "same-origin",
            Self::SameOriginAllowPopups => "same-origin-allow-popups",
        }
    }
}

impl fmt::Display for OpenerPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The `Strict-Transport-Security` the application sends over HTTPS, when it asks with [`SecurityHeaders::hsts`]:
/// reach this site only over HTTPS, for `max-age`. See [HSTS](self#hsts).
///
/// ```
/// use std::time::Duration;
///
/// use bails::headers::Hsts;
///
/// let two_years = Duration::from_secs(2 * 365 * 24 * 60 * 60);
/// assert_eq!(Hsts::max_age(two_years).to_string(), "max-age=63072000");
/// assert_eq!(
///     Hsts::max_age(two_years).include_subdomains().preload().to_string(),
///     "max-age=63072000; includeSubDomains; preload"
/// );
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Hsts {
    max_age: Duration,
    include_subdomains: bool,
    preload: bool,
}

impl Hsts {
    /// HTTPS only, for `max_age`, in whole seconds; a `max_age` of 0 tells browsers to forget it. Start with a short
    /// one, minutes, and lengthen it once the whole site works over HTTPS: browsers keep the longest they saw.
    pub fn max_age(max_age: Duration) -> Self {
        Self {
            max_age,
            include_subdomains: false,
            preload: false,
        }
    }

    /// For every name under the site's too: `includeSubDomains`.
    pub fn include_subdomains(mut self) -> Self {
        self.include_subdomains = true;
        self
    }

    /// Asks to be on the preload list browsers are built with: `preload`. The list takes only `includeSubDomains`
    /// and a `max-age` of a year at least, and leaving it takes months: see <https://hstspreload.org>.
    pub fn preload(mut self) -> Self {
        self.preload = true;
        self
    }

    fn value(&self) -> HeaderValue {
        HeaderValue::from_str(&self.to_string()).expect("the HSTS value is ASCII")
    }
}

impl fmt::Display for Hsts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "max-age={}", self.max_age.as_secs())?;
        if self.include_subdomains {
            f.write_str("; includeSubDomains")?;
        }
        if self.preload {
            f.write_str("; preload")?;
        }
        Ok(())
    }
}

/// Whether the answer of `headers` is HTML: its `Content-Type` is `text/html` or `application/xhtml+xml`.
fn is_html(headers: &HeaderMap) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(str::trim)
        .is_some_and(|kind| {
            kind.eq_ignore_ascii_case("text/html") || kind.eq_ignore_ascii_case("application/xhtml+xml")
        })
}

/// The host the browser asked for, when `request` came over HTTPS: `Some(None)` when it is not known, and `None` when
/// the request came over plain HTTP. With TLS ended by the server, the URI or `Host` names it; with TLS ended by a
/// proxy, only the proxy's headers do, as its `Host` may be the proxy's own name for the application.
fn secure_host<B>(request: &Request<B>) -> Option<Option<String>> {
    secure_host_of(request.uri(), request.headers())
}

/// Whether the request of `uri` and `headers` came over HTTPS, as [`SecurityHeaders`] judges it for
/// `Strict-Transport-Security`: the URI's scheme, or the proxy's `Forwarded: proto=` or `X-Forwarded-Proto`. The cookie
/// of a download's outcome is `Secure` only then (#179), so it reaches a page served over plain HTTP in development.
pub(crate) fn is_https(uri: &Uri, headers: &HeaderMap) -> bool {
    secure_host_of(uri, headers).is_some()
}

fn secure_host_of(uri: &Uri, headers: &HeaderMap) -> Option<Option<String>> {
    if uri.scheme() == Some(&Scheme::HTTPS) {
        let host = uri
            .host()
            .map(str::to_owned)
            .or_else(|| first(headers, &HOST).map(str::to_owned));
        return Some(host);
    }
    if let Some(forwarded) = first(headers, &FORWARDED) {
        let pair = |name: &str| {
            forwarded.split(';').find_map(|pair| {
                let (key, value) = pair.split_once('=')?;
                key.trim()
                    .eq_ignore_ascii_case(name)
                    .then(|| value.trim().trim_matches('"').to_owned())
            })
        };
        if let Some(proto) = pair("proto") {
            return proto.eq_ignore_ascii_case("https").then(|| pair("host"));
        }
    }
    let proto = first(headers, &X_FORWARDED_PROTO)?;
    proto
        .eq_ignore_ascii_case("https")
        .then(|| first(headers, &X_FORWARDED_HOST).map(str::to_owned))
}

/// The first of the comma-separated values of header `name`, as the first proxy wrote it.
fn first<'h>(headers: &'h HeaderMap, name: &HeaderName) -> Option<&'h str> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Whether `host`, with or without its port, is `localhost` or a name under it; an unknown one is not.
fn is_localhost(host: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    let name = if host.starts_with('[') {
        host
    } else {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    };
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    name == "localhost" || name.ends_with(".localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(uri: &str, headers: &[(&str, &str)]) -> Request<()> {
        let mut request = Request::get(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.body(()).unwrap()
    }

    fn strict() -> SecurityHeaders {
        SecurityHeaders::default().hsts(Hsts::max_age(Duration::from_secs(600)))
    }

    #[test]
    fn hsts_goes_only_over_https() {
        let sent = |uri: &str, headers: &[(&str, &str)]| strict().transport(&request(uri, headers)).is_some();

        assert!(!sent("/", &[("host", "app.example")]));
        assert!(!sent("http://app.example/", &[]));
        assert!(sent("https://app.example/", &[]));
        assert!(sent("/", &[("host", "app.example"), ("x-forwarded-proto", "https")]));
        assert!(sent("/", &[("x-forwarded-proto", "HTTPS, http")]));
        assert!(!sent("/", &[("x-forwarded-proto", "http, https")]));
        assert!(sent(
            "/",
            &[("forwarded", "for=192.0.2.60;proto=https;by=203.0.113.43")]
        ));
        assert!(sent("/", &[("forwarded", "proto=\"https\", proto=http")]));
        assert!(!sent("/", &[("forwarded", "proto=http, proto=https")]));
        // A `Forwarded` with the protocol says it, whatever the older header says.
        assert!(!sent(
            "/",
            &[("forwarded", "proto=http"), ("x-forwarded-proto", "https")]
        ));
        assert!(sent(
            "/",
            &[("forwarded", "for=192.0.2.60"), ("x-forwarded-proto", "https")]
        ));

        assert!(
            SecurityHeaders::default()
                .transport(&request("https://app.example/", &[]))
                .is_none()
        );
    }

    #[test]
    fn hsts_never_goes_to_localhost() {
        let sent = |uri: &str, headers: &[(&str, &str)]| strict().transport(&request(uri, headers)).is_some();

        assert!(!sent("https://localhost:8443/", &[]));
        assert!(!sent("https://app.localhost/", &[]));
        assert!(!sent("https://LOCALHOST./", &[]));
        assert!(!sent(
            "/",
            &[("x-forwarded-proto", "https"), ("x-forwarded-host", "localhost:8443")]
        ));
        assert!(!sent("/", &[("forwarded", "proto=https;host=localhost")]));
        // A proxy's own name for the application is not the name the browser asked for.
        assert!(sent("/", &[("host", "localhost:3000"), ("x-forwarded-proto", "https")]));
        assert!(sent(
            "/",
            &[("x-forwarded-proto", "https"), ("x-forwarded-host", "shop.example")]
        ));
        assert!(sent("https://[::1]:8443/", &[]));
        assert!(sent("https://notlocalhost.example/", &[]));
    }

    #[test]
    fn the_preload_list_needs_subdomains_and_a_year() {
        let year = Duration::from_secs(365 * 24 * 60 * 60);
        let headers = SecurityHeaders::default().hsts(Hsts::max_age(year).preload().include_subdomains());
        assert_eq!(
            headers.transport(&request("https://app.example/", &[])).unwrap(),
            "max-age=31536000; includeSubDomains; preload"
        );

        for refused in [
            Hsts::max_age(year).preload(),
            Hsts::max_age(year - Duration::from_secs(1))
                .include_subdomains()
                .preload(),
        ] {
            let set = std::panic::catch_unwind(|| SecurityHeaders::default().hsts(refused.clone()));
            assert!(set.is_err(), "{refused}");
        }
    }

    #[test]
    fn the_app_s_own_headers_win_and_framing_goes_on_html_only() {
        let mut html = HeaderMap::new();
        html.insert(CONTENT_TYPE, HeaderValue::from_static("Text/HTML; charset=utf-8"));
        html.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        SecurityHeaders::default().apply(&mut html, None);
        assert_eq!(html[REFERRER_POLICY], "no-referrer");
        assert_eq!(html[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(html[X_FRAME_OPTIONS], "SAMEORIGIN");
        assert_eq!(html[CROSS_ORIGIN_OPENER_POLICY], "same-origin");
        assert!(!html.contains_key(STRICT_TRANSPORT_SECURITY));

        let mut pdf = HeaderMap::new();
        pdf.insert(CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
        SecurityHeaders::default().apply(&mut pdf, Some(HeaderValue::from_static("max-age=60")));
        assert_eq!(pdf[REFERRER_POLICY], "strict-origin-when-cross-origin");
        assert_eq!(pdf[STRICT_TRANSPORT_SECURITY], "max-age=60");
        assert!(!pdf.contains_key(X_FRAME_OPTIONS));
        assert!(!pdf.contains_key(CROSS_ORIGIN_OPENER_POLICY));

        let mut none = html.clone();
        none.remove(X_FRAME_OPTIONS);
        none.remove(CROSS_ORIGIN_OPENER_POLICY);
        none.remove(X_CONTENT_TYPE_OPTIONS);
        SecurityHeaders::none().apply(&mut none, None);
        assert_eq!(none.len(), 2, "{none:?}");
    }
}
