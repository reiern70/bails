//! The other sites an event's handler or a page sends the browser to (#372), with
//! [`EventContext::redirect_to_site`](crate::EventContext::redirect_to_site) and
//! [`PageContext::redirect_to_site`](crate::PageContext::redirect_to_site): only those of the origins the application
//! allows, [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins), so that a URL taken from the request,
//! a `?return=` parameter, never sends the browser to a site the application did not name: no open redirect.
//!
//! A URL is parsed as the browser parses it, by the URL Standard, never matched as text, and Bails sends it as it was
//! parsed, written anew: the browser goes where the check looked, whatever tabs, backslashes, upper case letters or
//! default ports the text held. Its origin, scheme, host in its ASCII form and port, equals one the application allows,
//! whole: no suffix, no subdomain and no wildcard, so a host that only looks like an allowed one, `pay.example.evil`,
//! `xn--py-8cd.example` for a Cyrillic `а`, or `pay.example.` with a dot at its end, is another.
//!
//! Every redirect Bails answers with, to another site or not, is checked too (#339, #372, #374), with [`Sites::fit`],
//! at the last moment, wherever its URL came from: never one that a browser takes for another host's without a scheme,
//! `//…` or `/\…`, never one to what is not a page, `javascript:`, `data:`, and one written whole only to an allowed
//! origin, as it was parsed. So Bails never sends the browser to an origin the application did not list, but for the
//! HTTPS host it is configured to move plain requests to ([`Https`](crate::https::Https)). The `303` to another site
//! carries `Referrer-Policy: no-referrer`, so the page's URL, with its state token, never reaches it; the client leaves
//! the page the same way, without a `Referer`.

use url::{Origin, Url};

use crate::{Error, ErrorKind, Mode, Result};

/// The most bytes of the URL of another site Bails sends the browser to: more than enough for a payment page or a
/// sign-in with its signed parameters, and what the proxies in front of an application take in a header.
pub(crate) const MAX_URL_LENGTH: usize = 8 * 1024;

/// The most characters of a URL an error names: the start of a URL is what tells where it went, and its end may hold
/// a key.
const SHOWN_LENGTH: usize = 100;

/// The origins of the other sites the application sends the browser to (#372), as
/// [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins) gave them.
#[derive(Debug, Default)]
pub(crate) struct Sites {
    origins: Vec<Origin>,
    /// Whether a URL of `http://` goes, as in development.
    plain: bool,
}

impl Sites {
    /// The sites of `origins`, for an application that runs in `mode`.
    ///
    /// # Panics
    ///
    /// When an origin is `http://` and the application does not run in development: a production site sends the
    /// browser to `https://` alone.
    pub(crate) fn new(origins: Vec<Origin>, mode: Mode) -> Self {
        let plain = mode == Mode::Development;
        if let Some(origin) = origins.iter().find(|origin| !plain && is_plain(origin)) {
            panic!(
                "the redirect origin `{}` is `http://`, which goes only in development: another site is sent to over \
                 `https://`",
                origin.ascii_serialization()
            );
        }
        Self { origins, plain }
    }

    /// The origins, as a Content Security Policy names them: `https://pay.example`, `http://localhost:8107`.
    pub(crate) fn sources(&self) -> Vec<String> {
        self.origins.iter().map(Origin::ascii_serialization).collect()
    }

    /// `url` as Bails sends the browser to it, parsed and written anew, when it is the URL of a page of an allowed
    /// origin; else an error of kind [`Internal`](ErrorKind::Internal) that says why, a mistake of the code that called
    /// it: a relative URL, one that a browser takes for another host's, `//…`, one of another scheme than `https`,
    /// `http` too in development, one with credentials, one of another origin, or one longer than [`MAX_URL_LENGTH`].
    pub(crate) fn check(&self, url: &str) -> Result<String> {
        if url.len() > MAX_URL_LENGTH {
            return Err(refused(
                &named(url),
                format_args!("it is longer than {MAX_URL_LENGTH} bytes"),
            ));
        }
        let parsed = match Url::parse(url) {
            Ok(parsed) => parsed,
            Err(url::ParseError::RelativeUrlWithoutBase) => {
                return Err(refused(
                    &named(url),
                    "it is not written whole, `https://…`; a page of the application's own is sent to with `redirect`",
                ));
            }
            Err(error) => return Err(refused(&named(url), format_args!("it is not a URL: {error}"))),
        };
        let origin = parsed.origin();
        // The origin alone, never the rest: the path and the query of a payment page may hold its key.
        let site = format!("{}/…", origin.ascii_serialization());
        match parsed.scheme() {
            "https" => {}
            "http" if self.plain => {}
            "http" => {
                return Err(refused(
                    &site,
                    "`http://` goes only in development; another site is sent to over `https://`",
                ));
            }
            scheme => {
                return Err(refused(
                    &named(url),
                    format_args!("its scheme is `{scheme}`, and another site's URL is `https://`"),
                ));
            }
        }
        if !self.origins.contains(&origin) {
            return Err(refused(
                &site,
                format_args!(
                    "its origin, `{}`, is not one the application allows with `AppBuilder::redirect_origins`",
                    origin.ascii_serialization()
                ),
            ));
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(refused(&site, "it holds credentials, `user:password@`"));
        }
        let written = String::from(parsed);
        if written.len() > MAX_URL_LENGTH {
            return Err(refused(
                &site,
                format_args!("it is longer than {MAX_URL_LENGTH} bytes once written"),
            ));
        }
        Ok(written)
    }

    /// `url` as any redirect of Bails' sends the browser to it (#374): a path or a query, the application's own, as it
    /// is; another site's URL, written whole, as [`check`](Self::check) gives it, parsed and written anew, when its
    /// origin is allowed. An error of kind [`Internal`](ErrorKind::Internal) for one that a browser takes for another
    /// host's, `//…`, one of what is not a page, `javascript:` (#339, #372), and one that `check` refuses.
    pub(crate) fn fit(&self, url: &str) -> Result<String> {
        if let Some(problem) = unfit(url) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("cannot redirect to `{}`: {problem}", named(url).escape_debug()),
            ));
        }
        if is_absolute(url) {
            self.check(url)
        } else {
            Ok(url.to_owned())
        }
    }
}

/// The sites of an application that allows none: what a redirect of an answer Bails makes outside any application, as
/// an asset's, is checked against.
pub(crate) static NONE: Sites = Sites {
    origins: Vec::new(),
    plain: false,
};

/// `text` as an origin of another site the application sends the browser to (#372), or what is wrong with it: it is a
/// URL of `https://` or `http://` written whole, with a host and maybe a port and nothing else, no credentials, no
/// path but `/`, no query and no fragment, and no `*`, as no wildcard is matched. A host beyond ASCII is kept in its
/// ASCII form, `xn--…`, which the URLs are compared in.
pub(crate) fn origin(text: &str) -> std::result::Result<Origin, String> {
    if text.contains('*') {
        return Err("it holds `*`, and no wildcard is matched: each origin is named whole".into());
    }
    let url = Url::parse(text).map_err(|error| format!("it is not a URL written whole, `https://…`: {error}"))?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err(format!("its scheme is `{}`, not `https`", url.scheme()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("it holds credentials, `user:password@`".into());
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("it holds more than a scheme, a host and a port: a path, a query or a fragment".into());
    }
    Ok(url.origin())
}

/// What is wrong with `url` as where a redirect sends the browser, whoever wrote it (#339, #372): one that a browser
/// takes for another host's URL without a scheme, `//…` or `/\…`, or one written with a scheme of what is not a page,
/// `javascript:`, `data:`, `mailto:`. `None` for a path, and for a URL of `https://` or `http://`.
pub(crate) fn unfit(url: &str) -> Option<String> {
    if crate::app::base::is_protocol_relative(url) {
        return Some(
            "a browser takes it for another host's URL; another site's is written whole, `https://…`".to_owned(),
        );
    }
    match Url::parse(url) {
        Ok(parsed) if !is_web(&parsed) => Some(format!(
            "its scheme is `{}`, of what is not a page; another site's URL is `https://…`",
            parsed.scheme()
        )),
        _ => None,
    }
}

/// Whether `url` is written whole, with its scheme: another site's, as Bails writes the URLs of the application's own
/// as paths.
pub(crate) fn is_absolute(url: &str) -> bool {
    Url::parse(url).is_ok()
}

fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "http")
}

fn is_plain(origin: &Origin) -> bool {
    matches!(origin, Origin::Tuple(scheme, _, _) if scheme == "http")
}

/// What an error names of `url` (#374): the origin of a page's URL written whole, the scheme of one of what is not a
/// page, the host of one a browser takes for another host's, `//host/…`, and the path of any other, at most its start;
/// never a query or a fragment, nor another site's path, which may hold a key.
fn named(url: &str) -> String {
    match Url::parse(url) {
        Ok(parsed) if is_web(&parsed) => format!("{}/…", parsed.origin().ascii_serialization()),
        Ok(parsed) => format!("{}:…", parsed.scheme()),
        Err(_) => {
            let kept: String = url.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
            let kept = kept.trim_start_matches(|c: char| c <= ' ');
            let end = |c: &char| matches!(c, '?' | '#');
            if crate::app::base::is_protocol_relative(kept) {
                let host: String = kept
                    .trim_start_matches(['/', '\\'])
                    .chars()
                    .take_while(|c| !end(c) && !matches!(c, '/' | '\\'))
                    .collect();
                format!("//{}/…", shown(&host).trim_end_matches('…'))
            } else if let Some((scheme, rest)) = kept.split_once("://") {
                // Written whole, though no URL: its authority alone.
                let authority: String = rest
                    .chars()
                    .take_while(|c| !end(c) && !matches!(c, '/' | '\\'))
                    .collect();
                format!("{}://{}/…", shown(scheme), shown(&authority).trim_end_matches('…'))
            } else {
                let path: String = kept.chars().take_while(|c| !end(c)).collect();
                let mut named = shown(&path);
                if path.len() < kept.len() && !named.ends_with('…') {
                    named.push('…');
                }
                named
            }
        }
    }
}

/// The start of `url`, as an error names it.
fn shown(url: &str) -> String {
    let mut shown: String = url.chars().take(SHOWN_LENGTH).collect();
    if shown.len() < url.len() {
        shown.push('…');
    }
    shown
}

fn refused(shown: &str, why: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorKind::Internal,
        format!("cannot send the browser to `{}`, as {why} (#372)", shown.escape_debug()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites(origins: &[&str], mode: Mode) -> Sites {
        Sites::new(origins.iter().map(|text| origin(text).unwrap()).collect(), mode)
    }

    fn production() -> Sites {
        sites(&["https://pay.example", "https://login.example:8443"], Mode::Production)
    }

    #[test]
    fn a_url_of_an_allowed_origin_goes_as_it_was_parsed() {
        let sites = production();
        for (url, sent) in [
            (
                "https://pay.example/checkout?order=7#top",
                "https://pay.example/checkout?order=7#top",
            ),
            ("https://pay.example", "https://pay.example/"),
            ("HTTPS://PAY.Example:443/a", "https://pay.example/a"),
            ("https:pay.example/a", "https://pay.example/a"),
            ("https:\\\\pay.example\\a", "https://pay.example/a"),
            (" https://pay.exa\tmple/a\n", "https://pay.example/a"),
            ("https://pay.example/a b?c=d e", "https://pay.example/a%20b?c=d%20e"),
            ("https://pay.example/ñ", "https://pay.example/%C3%B1"),
            (
                "https://login.example:8443/authorize",
                "https://login.example:8443/authorize",
            ),
        ] {
            assert_eq!(sites.check(url).unwrap(), sent, "{url}");
        }
    }

    #[test]
    fn a_url_of_any_other_origin_is_refused() {
        let sites = production();
        for url in [
            "https://evil.example/",
            "https://pay.example.evil/",
            "https://evilpay.example/",
            "https://sub.pay.example/",
            "https://pay.example./",
            "https://pay.example:444/",
            "https://login.example/",
            "https://pаy.example/",
            "https://evil.example/?https://pay.example/",
            "https://evil.example\\@pay.example/",
            "https://pay.example@evil.example/",
            "https://127.0.0.1/",
        ] {
            let error = sites.check(url).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{url}");
            assert!(
                error.to_string().contains("is not one the application allows"),
                "{url}: {error}"
            );
        }
    }

    #[test]
    fn a_url_that_is_not_another_sites_page_written_whole_is_refused() {
        let sites = production();
        for (url, why) in [
            ("/checkout", "is not written whole"),
            ("checkout", "is not written whole"),
            ("?a=b", "is not written whole"),
            ("//pay.example/", "is not written whole"),
            ("/\\pay.example/", "is not written whole"),
            ("\\\\pay.example/", "is not written whole"),
            ("", "is not written whole"),
            ("https://", "is not a URL"),
            ("https://pay.example:99999/", "is not a URL"),
            ("http://pay.example/", "`http://` goes only in development"),
            ("javascript:alert(1)", "its scheme is `javascript`"),
            (" JavaScript:alert(1)", "its scheme is `javascript`"),
            ("data:text/html,x", "its scheme is `data`"),
            ("ftp://pay.example/", "its scheme is `ftp`"),
            ("https://user:secret@pay.example/", "it holds credentials"),
            ("https://user@pay.example/", "it holds credentials"),
        ] {
            let error = sites.check(url).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{url}");
            assert!(error.to_string().contains(why), "{url}: {error}");
        }
        let error = sites.check("https://user:secret@pay.example/").unwrap_err();
        assert!(!error.to_string().contains("secret"), "{error}");
    }

    #[test]
    fn a_url_too_long_is_refused_and_named_by_its_origin() {
        let sites = production();
        let start = "https://pay.example/?k=";
        let longest = format!("{start}{}", "a".repeat(MAX_URL_LENGTH - start.len()));
        assert_eq!(longest.len(), MAX_URL_LENGTH);
        assert_eq!(sites.check(&longest).unwrap(), longest);

        let error = sites.check(&format!("{longest}a")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(error.to_string().contains("longer than 8192 bytes"), "{error}");
        assert!(error.to_string().len() < 300, "{error}");

        // What the parser escapes counts too.
        let spaced = format!("{start}{}.", " ".repeat(MAX_URL_LENGTH - start.len() - 1));
        let error = sites.check(&spaced).unwrap_err();
        assert!(error.to_string().contains("once written"), "{error}");
    }

    #[test]
    fn http_goes_only_in_development() {
        let development = sites(&["http://127.0.0.1:8107", "https://pay.example"], Mode::Development);
        assert_eq!(
            development.check("http://127.0.0.1:8107/back").unwrap(),
            "http://127.0.0.1:8107/back"
        );
        assert_eq!(
            development.check("https://pay.example/a").unwrap(),
            "https://pay.example/a"
        );
        assert!(development.check("http://pay.example/a").is_err());
        assert!(development.check("https://127.0.0.1:8107/back").is_err());
    }

    #[test]
    #[should_panic(
        expected = "the redirect origin `http://127.0.0.1:8107` is `http://`, which goes only in development"
    )]
    fn an_http_origin_is_refused_in_production() {
        sites(&["http://127.0.0.1:8107"], Mode::Production);
    }

    #[test]
    fn an_origin_is_a_scheme_a_host_and_a_port() {
        for (text, written) in [
            ("https://pay.example", "https://pay.example"),
            ("https://pay.example/", "https://pay.example"),
            ("HTTPS://Pay.Example:443", "https://pay.example"),
            ("https://pay.example:8443", "https://pay.example:8443"),
            ("http://localhost:8107", "http://localhost:8107"),
            ("https://bücher.example", "https://xn--bcher-kva.example"),
            ("https://[::1]:8443", "https://[::1]:8443"),
        ] {
            assert_eq!(origin(text).unwrap().ascii_serialization(), written, "{text}");
        }
        for (text, why) in [
            ("pay.example", "not a URL written whole"),
            ("//pay.example", "not a URL written whole"),
            ("https://", "not a URL written whole"),
            ("https://*.pay.example", "no wildcard"),
            ("ftp://pay.example", "its scheme is `ftp`"),
            ("'self'", "not a URL written whole"),
            ("https://user@pay.example", "credentials"),
            ("https://pay.example/checkout", "a path, a query or a fragment"),
            ("https://pay.example/?a", "a path, a query or a fragment"),
            ("https://pay.example/#a", "a path, a query or a fragment"),
        ] {
            let error = origin(text).unwrap_err();
            assert!(error.contains(why), "{text}: {error}");
        }
    }

    #[test]
    fn an_error_names_no_query_and_no_path_of_another_site() {
        for (url, named) in [
            ("https://evil.example/a/key?key=k#k", "https://evil.example/…"),
            ("https://user:pass@evil.example:8443/k", "https://evil.example:8443/…"),
            ("javascript:alert(document.cookie)", "javascript:…"),
            ("data:text/html,key", "data:…"),
            ("//evil.example/key?k", "//evil.example/…"),
            (" /\\evil.example\\key", "//evil.example/…"),
            ("/reset?token=key", "/reset…"),
            ("/orders/7", "/orders/7"),
            ("https://evil.example:99999/key?k", "https://evil.example:99999/…"),
        ] {
            assert_eq!(super::named(url), named, "{url}");
        }
    }

    #[test]
    fn any_redirect_goes_to_a_path_as_it_is_and_to_another_site_only_of_an_allowed_origin() {
        let sites = production();
        for url in ["/a", "/shop/a?s=1.2", "?s=1", "a b", ""] {
            assert_eq!(sites.fit(url).unwrap(), url, "{url}");
            assert_eq!(NONE.fit(url).unwrap(), url, "{url}");
        }
        assert_eq!(sites.fit("HTTPS://PAY.Example:443/a").unwrap(), "https://pay.example/a");
        for (sites, url, why) in [
            (
                &sites,
                "https://evil.example/a?key=secret",
                "is not one the application allows",
            ),
            (
                &sites,
                "https://pay.example.evil/?key=secret",
                "is not one the application allows",
            ),
            (
                &NONE,
                "https://pay.example/a?key=secret",
                "is not one the application allows",
            ),
            (&sites, "http://pay.example/a?key=secret", "goes only in development"),
            (&sites, "//pay.example/", "another host's URL"),
            (&sites, "/\\pay.example/", "another host's URL"),
            (&sites, "javascript:alert(1)", "`javascript`"),
            (&sites, "data:text/html,x", "`data`"),
        ] {
            let error = sites.fit(url).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{url}");
            assert!(error.to_string().contains(why), "{url}: {error}");
            assert!(!error.to_string().contains("secret"), "{url}: {error}");
        }
    }

    #[test]
    fn a_redirect_goes_to_a_path_or_to_a_page_written_whole() {
        for url in [
            "/a",
            "/shop/a?s=1.2",
            "?s=1",
            "https://other.example/a",
            "http://localhost/a",
            "",
        ] {
            assert_eq!(unfit(url), None, "{url}");
        }
        for url in ["//evil.example/", "/\\evil.example/", " \t//evil.example"] {
            assert!(unfit(url).unwrap().contains("another host's URL"), "{url}");
        }
        for (url, scheme) in [
            ("javascript:alert(1)", "javascript"),
            ("java\tscript:alert(1)", "javascript"),
            ("data:text/html,x", "data"),
            ("mailto:someone@example.com", "mailto"),
        ] {
            assert!(unfit(url).unwrap().contains(&format!("`{scheme}`")), "{url}");
        }
        assert!(is_absolute("https://other.example/a"));
        assert!(!is_absolute("/a"));
        assert!(!is_absolute("?s=1"));
    }
}
