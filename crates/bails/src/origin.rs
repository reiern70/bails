//! The origin a request came to (#475), its scheme, host and port, which makes a full URL of a path, as Wicket's
//! `UrlRenderer.renderFullUrl`.

use http::uri::Authority;
use http::{Extensions, Request, header::HOST};

use crate::https::Https;

/// The longest host and port a request's origin takes.
const MAX_AUTHORITY: usize = 255;

/// The origin of the request, in its extensions: `https://example.com` or `http://127.0.0.1:9080`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) url: String,
    /// Whether the application is configured with it, so the request had no say.
    pub(crate) public: bool,
}

/// The application's public origin, `public`, as an origin writes it.
///
/// # Panics
///
/// When `public` is not `http://` or `https://`, a host and maybe a port, without a user, a path, a query or a
/// fragment: a mistake of the code or of its configuration, found at startup.
pub(crate) fn public(public: &str) -> String {
    let refused = || -> ! {
        panic!("`{public}` is no public origin: write the scheme, the host and maybe the port, `https://example.com`")
    };
    let (scheme, rest) = public.split_once("://").unwrap_or_else(|| refused());
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        refused();
    }
    let authority = authority(rest.strip_suffix('/').unwrap_or(rest)).unwrap_or_else(|| refused());
    format!("{}://{authority}", scheme.to_ascii_lowercase())
}

/// The origin `request` came to: the public one when the application has it; else `https` when it came over HTTPS, as
/// `secure` says, or `http`, with the host and port a trusted proxy forwarded ([`Https::behind_proxy`]), or else its
/// own, from its URI or its `Host`. `None` for a request without a host that can be read.
pub(crate) fn of<B>(request: &Request<B>, public: Option<&str>, https: Option<&Https>, secure: bool) -> Option<Origin> {
    if let Some(public) = public {
        return Some(Origin {
            url: public.to_owned(),
            public: true,
        });
    }
    let forwarded = https.and_then(|https| https.forwarded_host(request));
    let own = || {
        request
            .uri()
            .authority()
            .map(|authority| authority.as_str().to_owned())
            .or_else(|| request.headers().get(HOST)?.to_str().ok().map(str::to_owned))
    };
    let host = authority(&forwarded.or_else(own)?)?;
    Some(Origin {
        url: format!("{}://{host}", if secure { "https" } else { "http" }),
        public: false,
    })
}

/// The full URL of `url`, a path such as `url_of` writes, with the origin in `extensions`: `url` as it is when it is
/// no path, as a full URL already, or when the request has no origin.
pub(crate) fn full_url(extensions: &Extensions, url: &str) -> String {
    match extensions.get::<Origin>() {
        Some(origin) if is_path(url) => format!("{}{url}", origin.url),
        _ => url.to_owned(),
    }
}

/// The full URL of the path `url` with the application's public origin: `None` without one, or when `url` is no path.
pub(crate) fn public_url(extensions: &Extensions, url: &str) -> Option<String> {
    let origin = extensions.get::<Origin>().filter(|origin| origin.public)?;
    is_path(url).then(|| format!("{}{url}", origin.url))
}

fn is_path(url: &str) -> bool {
    url.starts_with('/') && !url.starts_with("//")
}

/// `text` as a host and maybe a port, lowercase: `None` when it is longer than [`MAX_AUTHORITY`], holds a user, or is
/// no authority.
fn authority(text: &str) -> Option<String> {
    if text.is_empty() || text.len() > MAX_AUTHORITY || text.contains('@') {
        return None;
    }
    let authority: Authority = text.parse().ok()?;
    if authority.host().is_empty() {
        return None;
    }
    Some(authority.as_str().to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, SocketAddr};

    use super::*;
    use crate::app::PeerAddress;

    fn request(uri: &str, peer: &str, headers: &[(&str, &str)]) -> Request<()> {
        let mut builder = Request::builder().uri(uri);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let mut request = builder.body(()).expect("a request");
        request
            .extensions_mut()
            .insert(PeerAddress(peer.parse::<SocketAddr>().expect("an address")));
        request
    }

    fn origin_of(request: &Request<()>, public: Option<&str>, https: Option<&Https>, secure: bool) -> Option<String> {
        of(request, public, https, secure).map(|origin| origin.url)
    }

    #[test]
    fn a_public_origin_is_a_scheme_a_host_and_maybe_a_port() {
        assert_eq!(public("https://Example.com"), "https://example.com");
        assert_eq!(public("http://127.0.0.1:9080/"), "http://127.0.0.1:9080");
        assert_eq!(public("HTTPS://[::1]:8443"), "https://[::1]:8443");
        for refused in [
            "example.com",
            "ftp://example.com",
            "https://",
            "https://u@example.com",
            "https://a.b/c",
        ] {
            assert!(std::panic::catch_unwind(|| public(refused)).is_err(), "{refused}");
        }
    }

    #[test]
    fn the_public_origin_wins_over_the_request_s() {
        let request = request("/x", "203.0.113.9:4000", &[("host", "evil.example")]);
        assert_eq!(
            origin_of(&request, Some("https://shop.example"), None, false).as_deref(),
            Some("https://shop.example")
        );
    }

    #[test]
    fn the_request_s_own_host_and_scheme() {
        let plain = request("/x", "203.0.113.9:4000", &[("host", "127.0.0.1:9080")]);
        assert_eq!(
            origin_of(&plain, None, None, false).as_deref(),
            Some("http://127.0.0.1:9080")
        );
        assert_eq!(
            origin_of(&plain, None, None, true).as_deref(),
            Some("https://127.0.0.1:9080")
        );
        let two = request("https://app.example/x", "203.0.113.9:4000", &[]);
        assert_eq!(
            origin_of(&two, None, None, true).as_deref(),
            Some("https://app.example")
        );
        for host in ["", "a b", "u@evil.example", "evil.example/x"] {
            let bad = request("/x", "203.0.113.9:4000", &[("host", host)]);
            assert_eq!(origin_of(&bad, None, None, false), None, "{host}");
        }
        let none = request("/x", "203.0.113.9:4000", &[]);
        assert_eq!(origin_of(&none, None, None, false), None);
    }

    #[test]
    fn the_forwarded_host_is_read_from_trusted_proxies_only() {
        let https = Https::host("app.example").behind_proxy(["127.0.0.1".parse::<IpAddr>().expect("an address")]);
        let forwarded = [
            ("host", "10.0.0.5:8080"),
            ("x-forwarded-host", "evil.example, app.example"),
        ];
        let trusted = request("/x", "127.0.0.1:4000", &forwarded);
        assert_eq!(
            origin_of(&trusted, None, Some(&https), true).as_deref(),
            Some("https://app.example")
        );
        let standard = request(
            "/x",
            "127.0.0.1:4000",
            &[("forwarded", "for=1.2.3.4;host=\"app.example\";proto=https")],
        );
        assert_eq!(
            origin_of(&standard, None, Some(&https), true).as_deref(),
            Some("https://app.example")
        );
        let stranger = request("/x", "203.0.113.9:4000", &forwarded);
        assert_eq!(
            origin_of(&stranger, None, Some(&https), false).as_deref(),
            Some("http://10.0.0.5:8080")
        );
    }

    #[test]
    fn a_forwarded_host_the_headers_disagree_on_is_not_read() {
        let https = Https::host("app.example").behind_proxy(["127.0.0.1".parse::<IpAddr>().expect("an address")]);
        let origin = |plain: &str, standard: &str| {
            let headers = [
                ("host", "10.0.0.5:8080"),
                ("x-forwarded-host", plain),
                ("forwarded", standard),
            ];
            origin_of(&request("/x", "127.0.0.1:4000", &headers), None, Some(&https), true)
        };
        let own = Some("https://10.0.0.5:8080");
        assert_eq!(origin("evil.example", "host=app.example;proto=https").as_deref(), own);
        assert_eq!(origin("app.example", "host=evil.example").as_deref(), own);
        for standard in ["host=\"App.example\"", "for=1.2.3.4;proto=https"] {
            assert_eq!(
                origin("app.example", standard).as_deref(),
                Some("https://app.example"),
                "{standard}"
            );
        }
    }

    #[test]
    fn a_path_becomes_a_full_url() {
        let mut extensions = Extensions::new();
        assert_eq!(full_url(&extensions, "/files/a.json"), "/files/a.json");
        extensions.insert(Origin {
            url: "https://example.com".to_owned(),
            public: false,
        });
        assert_eq!(public_url(&extensions, "/files/a.json"), None);
        assert_eq!(
            full_url(&extensions, "/files/a.json?x=1"),
            "https://example.com/files/a.json?x=1"
        );
        assert_eq!(
            full_url(&extensions, "https://other.example/"),
            "https://other.example/"
        );
        assert_eq!(full_url(&extensions, "//other.example/"), "//other.example/");
        extensions.insert(Origin {
            url: "https://example.com".to_owned(),
            public: true,
        });
        assert_eq!(
            public_url(&extensions, "/files/a.json").as_deref(),
            Some("https://example.com/files/a.json")
        );
        assert_eq!(public_url(&extensions, "//other.example/"), None);
    }
}
