//! Cookies an application sets on its answers (#239): a [`Cookie`], which an event's handler, a page's
//! [`load`](crate::DataPage::load) or `init`, and a resource set with
//! [`EventContext::set_cookie`](crate::EventContext::set_cookie),
//! [`PageContext::set_cookie`](crate::PageContext::set_cookie) and
//! [`ResourceContext::set_cookie`](crate::ResourceContext::set_cookie), and read with their `cookie`.
//!
//! A cookie is safe unless the application says otherwise: `HttpOnly`, so the page's scripts cannot read it;
//! `SameSite=Lax`, so another site's requests do not carry it but its links do; `Secure`, as the session's cookie is;
//! `Path=/`; and gone when the browser closes, without a [`max_age`](Cookie::max_age). Each loosening is a call of its
//! own, and a request that came over HTTPS, as [`SecurityHeaders`](crate::SecurityHeaders) judges it (#188), always
//! sets its cookies `Secure`.
//!
//! The cookies a request sets reach its answer when it succeeds or redirects: a page, an Ajax answer, a redirect, a
//! resource's answer or a download's. A request that fails, or whose event is refused, sets none, as it keeps nothing
//! else (#176). An event sent over the page's WebSocket (#14) has no HTTP answer of its own: its cookies go with the
//! socket's answer, sealed, and the client sets them through [`COOKIE_PATH`](crate::socket::COOKIE_PATH), as it does
//! the session's.
//!
//! A cookie's [`domain`](Cookie::domain) must be one the application named with
//! [`AppBuilder::cookie_domain`](crate::AppBuilder::cookie_domain), never one a request brings. It is written only when
//! the request's host is that domain or under it, where the browser takes it; elsewhere, as on `localhost` in
//! development, the cookie stays the host's own. So `example.com`, named so, keeps a choice across `shop.example.com`
//! and `blog.example.com`.
//!
//! # Under a base path
//!
//! An application under a [base path](crate::AppBuilder::base_path) (#199), `/shop`, has only its part of the site, so
//! a cookie's [`path`](Cookie::path) is a path of the application's: `/` is the base path itself, `Path=/shop`, and
//! `/orders` is `Path=/shop/orders`. The language cookie and the downloads' outcomes take the base path too. A
//! `__Host-` cookie, whose path must be the whole site's, is refused there; `__Secure-` is not.
//!
//! A cookie's path keeps it from the requests of other paths, not from their pages: a page of `/blog`, of the same
//! host, can still read or set a cookie of `/shop` through a frame of it or a cookie of its own with that path. Two
//! applications that must not trust each other belong on hosts of their own. The session's cookies stay `__Host-`, so
//! no other host of the domain can plant one, and each application's has its own name, `__Host-bails-session.shop`,
//! so two applications of the host never take or overwrite each other's session.
//!
//! The names of Bails' own cookies are refused: the session's (`bails-session…`), the sign-in's (`bails-sign-in…`),
//! the downloads' outcomes (`bails-download-…`), and any `__Host-bails…` or `__Secure-bails…`. A name or a value must be what RFC 6265 allows,
//! the two at most 4 KiB, and an answer sets at most [`MAX_COOKIES`]. A name that starts with `__Host-` or
//! `__Secure-` takes the rules browsers hold it to: `Secure`, and for `__Host-` no domain and the path `/`. A cookie
//! that breaks one of these rules is an error of kind [`Internal`](crate::ErrorKind::Internal) where it is set, a
//! mistake of the application's.
//!
//! ```
//! use std::time::Duration;
//!
//! use bails::cookie::Cookie;
//! use bails::{EventContext, Result};
//!
//! fn remember(cx: &mut EventContext<'_>) -> Result<()> {
//!     cx.set_cookie(Cookie::new("units", "metric").max_age(Duration::from_secs(180 * 24 * 60 * 60)))
//! }
//! ```

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use http::header::{COOKIE, HOST};
use http::request::Parts;
use http::{HeaderMap, HeaderValue};

use crate::app::base::BasePath;
use crate::session::{SESSION_DATA_COOKIE, SIGN_IN_COOKIE};
use crate::{Error, ErrorKind, Language, Result};

/// The most cookies one answer sets: more is a mistake of the application's, which browsers would cut anyway.
pub const MAX_COOKIES: usize = 16;

/// The most bytes of a cookie's name and value together, which browsers keep no more of.
const MAX_SIZE: usize = 4096;

/// The most bytes of a cookie's path.
const MAX_PATH: usize = 1024;

/// A cookie an answer sets, built from its name and value with safe defaults: see [the module](self).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    name: String,
    value: String,
    path: String,
    domain: Option<String>,
    max_age: Option<Duration>,
    same_site: SameSite,
    http_only: bool,
    secure: bool,
}

/// Which requests of other sites carry a cookie: its `SameSite` attribute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SameSite {
    /// None: only the site's own requests carry it.
    Strict,
    /// The links that lead to the site, and its own requests; not the forms, frames and scripts of other sites. The
    /// default.
    #[default]
    Lax,
    /// Every request, from any site; the cookie must be `Secure`.
    None,
}

impl SameSite {
    fn as_str(self) -> &'static str {
        match self {
            SameSite::Strict => "Strict",
            SameSite::Lax => "Lax",
            SameSite::None => "None",
        }
    }
}

impl Cookie {
    /// The cookie `name` holding `value`, with the defaults: `Path=/`, `HttpOnly`, `SameSite=Lax`, `Secure`, until the
    /// browser closes.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            path: "/".to_owned(),
            domain: None,
            max_age: None,
            same_site: SameSite::Lax,
            http_only: true,
            secure: true,
        }
    }

    /// What removes the cookie `name`: empty, and gone at once. The browser removes the cookie of the same name, path
    /// and domain, so a cookie set with a [`path`](Self::path) or a [`domain`](Self::domain) is removed with the same.
    pub fn removal(name: impl Into<String>) -> Self {
        Self::new(name, "").max_age(Duration::ZERO)
    }

    /// The cookie's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The cookie's value.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Sent only to the URLs under `path`; `/`, the whole site, by default. Under a base path (#199), `path` is below
    /// it, and `/` is the base path itself: see [the module](self#under-a-base-path).
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    /// Sent to `domain` and the hosts under it, when the request's host is one of them; one the application named
    /// with [`AppBuilder::cookie_domain`](crate::AppBuilder::cookie_domain). See [the module](self).
    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    /// Kept for `max_age`, across the browser's restarts; [`Duration::ZERO`] removes it. Without it, the cookie is gone
    /// when the browser closes. Whole seconds count.
    pub fn max_age(mut self, max_age: Duration) -> Self {
        self.max_age = Some(max_age);
        self
    }

    /// Which requests of other sites carry it; [`SameSite::Lax`] by default.
    pub fn same_site(mut self, same_site: SameSite) -> Self {
        self.same_site = same_site;
        self
    }

    /// Whether the page's scripts cannot read it, `HttpOnly`; `true` by default. `false` lets them.
    pub fn http_only(mut self, http_only: bool) -> Self {
        self.http_only = http_only;
        self
    }

    /// Whether the browser sends it only over HTTPS, `Secure`; `true` by default. `false` leaves it off over plain
    /// HTTP, in development on a host other than `localhost`, whose browsers drop a `Secure` cookie sent so; a request
    /// that came over HTTPS sets it all the same.
    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = secure;
        self
    }

    /// Whether the cookie keeps the rules, its domain taken for one of the application's: an error that says which it
    /// breaks.
    pub(crate) fn check(&self) -> Result<()> {
        let domains: Vec<String> = self
            .domain
            .iter()
            .map(|domain| domain.trim_start_matches('.').to_ascii_lowercase())
            .collect();
        self.header(&domains, domains.first().map(String::as_str), false)
            .map(drop)
    }

    /// The `Set-Cookie` header's value for a request to `host`, over HTTPS when `https`, when the cookie keeps the
    /// rules and its domain is one of `domains`; an error that says which rule it breaks otherwise.
    fn header(&self, domains: &[String], host: Option<&str>, https: bool) -> Result<String> {
        let refuse = |why: String| Err(Error::new(ErrorKind::Internal, why));
        let name = &self.name;
        if name.is_empty() || !name.bytes().all(is_token) {
            return refuse(format!(
                "`{name}` cannot be a cookie's name: it must be a token of RFC 6265"
            ));
        }
        if is_reserved(name) {
            return refuse(format!("`{name}` is the name of a cookie of Bails' own"));
        }
        if !self.value.bytes().all(is_cookie_octet) {
            return refuse(format!(
                "the value of the cookie `{name}` holds a character RFC 6265 does not allow: a space, a quote, a \
                 comma, a semicolon, a backslash or a control"
            ));
        }
        if name.len() + self.value.len() > MAX_SIZE {
            return refuse(format!("the cookie `{name}` is longer than {MAX_SIZE} bytes"));
        }
        if !self.path.starts_with('/')
            || self.path.len() > MAX_PATH
            || !self
                .path
                .bytes()
                .all(|byte| (0x20..0x7f).contains(&byte) && byte != b';')
        {
            return refuse(format!(
                "`{}` cannot be the path of the cookie `{name}`: it starts with `/`, with no control and no `;`",
                self.path
            ));
        }
        let domain = match &self.domain {
            None => None,
            Some(domain) => {
                let domain = domain.trim_start_matches('.').to_ascii_lowercase();
                if !domains.contains(&domain) {
                    return refuse(format!(
                        "`{domain}`, the domain of the cookie `{name}`, is not one the application named with \
                         AppBuilder::cookie_domain"
                    ));
                }
                host.filter(|host| is_under(host, &domain)).map(|_| domain)
            }
        };
        let secure = self.secure || https;
        let lowered = name.to_ascii_lowercase();
        if lowered.starts_with("__host-") && (!self.secure || self.domain.is_some() || self.path != "/") {
            return refuse(format!(
                "the cookie `{name}` must be secure, with no domain and the path `/`"
            ));
        }
        if (lowered.starts_with("__secure-") || self.same_site == SameSite::None) && !self.secure {
            return refuse(format!("the cookie `{name}` must be secure"));
        }
        let mut header = format!("{name}={}; Path={}", self.value, self.path);
        if let Some(domain) = domain {
            header.push_str("; Domain=");
            header.push_str(&domain);
        }
        if let Some(max_age) = self.max_age {
            header.push_str(&format!("; Max-Age={}", max_age.as_secs()));
        }
        if secure {
            header.push_str("; Secure");
        }
        if self.http_only {
            header.push_str("; HttpOnly");
        }
        header.push_str("; SameSite=");
        header.push_str(self.same_site.as_str());
        Ok(header)
    }
}

/// `cookie`, set by an application under `base` (#199), with its path below the base path: `/shop` for `/`,
/// `/shop/orders` for `/orders`. A path that does not start with `/` stays as it is, for [`Cookie::header`] to refuse;
/// a `__Host-` cookie is refused, as its path must be `/`, the whole site's, of which the application has a part only.
fn based_cookie(cookie: &Cookie, base: &BasePath) -> Result<Cookie> {
    if cookie.name.to_ascii_lowercase().starts_with("__host-") {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the cookie `{}` cannot be set under the base path `{}`: a `__Host-` cookie's path is `/`, the whole \
                 site's, and an application under a base path has only its own part of the site; drop the prefix, or \
                 use `__Secure-`",
                cookie.name,
                base.as_str()
            ),
        ));
    }
    let mut based = cookie.clone();
    if cookie.path.starts_with('/') {
        based.path = base.cookie_path(&cookie.path);
    }
    Ok(based)
}

/// Whether `byte` may be in a token, a cookie's name: a visible character but the separators.
fn is_token(byte: u8) -> bool {
    byte.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?={}".contains(&byte)
}

/// Whether `byte` may be in a cookie's value: a visible character but a quote, a comma, a semicolon and a backslash.
fn is_cookie_octet(byte: u8) -> bool {
    byte.is_ascii_graphic() && !matches!(byte, b'"' | b',' | b';' | b'\\')
}

/// Whether `name` is that of a cookie of Bails' own, or could pass for one.
fn is_reserved(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let prefixed = name.strip_prefix("__host-").or_else(|| name.strip_prefix("__secure-"));
    prefixed.is_some_and(|rest| rest.starts_with("bails"))
        || name.starts_with(crate::state::SESSION_COOKIE)
        || name.starts_with(SESSION_DATA_COOKIE)
        || name.starts_with(SIGN_IN_COOKIE)
        || name.starts_with(crate::ajax::DOWNLOAD_COOKIE_PREFIX)
}

/// `host` without its port, a trailing `:` and digits. An IPv6 literal keeps its brackets, `[::1]`, so no domain is
/// ever its.
fn without_port(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) => name,
        _ => host,
    }
}

/// Whether `host` is `domain` or a host under it.
fn is_under(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
}

/// Whether `domain` can be a cookie's domain: a host name of letters, digits and hyphens, with a dot between its
/// labels.
pub(crate) fn is_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.len() <= 253
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

/// The values of the cookie `name` that the request of `headers` brings, in the order they come: a browser sends the
/// one of the longer path first, then the older one, and the host's own and a domain's of the same name both.
pub fn values<'h>(headers: &'h HeaderMap, name: &str) -> impl Iterator<Item = &'h str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(move |(found, _)| *found == name)
        .map(|(_, value)| value.trim())
}

/// The value of the cookie `name` that the request of `headers` brings; the first, when it brings several.
pub fn value<'h>(headers: &'h HeaderMap, name: &str) -> Option<&'h str> {
    values(headers, name).next()
}

/// The most bytes of a language a [`LanguageCookie`] holds, which is more than a language the application speaks needs:
/// `es`, `pt-BR`, `zh-Hant-TW`.
const MAX_LANGUAGE: usize = 16;

/// How long a [`LanguageCookie`] keeps a choice by default: 180 days.
const LANGUAGE_MAX_AGE: Duration = Duration::from_secs(180 * 24 * 60 * 60);

/// The cookie that keeps the language a user chose (#224), given to
/// [`AppBuilder::language_cookie`](crate::AppBuilder::language_cookie): across sessions, which end within the hour,
/// and, with a [`domain`](Self::domain), across the hosts under it, such as the examples of a site at hosts of their
/// own.
///
/// [`EventContext::set_language`](crate::EventContext::set_language) writes it with the language chosen, one the
/// application speaks, or removes it when the choice is forgotten. A request's language is then the cookie's, when it
/// holds one of the application's languages exactly; else the session's choice; else the one its `Accept-Language`
/// asks for. The cookie wins over the session, so a choice made at another host is not hidden by an older one of this
/// host's session. Its value is never written into a page: only the application's language it names is.
///
/// It is `HttpOnly`, `SameSite=Lax`, `Secure` and `Path=/`, kept for 180 days unless [`max_age`](Self::max_age) says
/// otherwise. When it is written for its domain, the host's own cookie of the same name is removed, so an older one
/// cannot shadow it; should a request bring both, the first that holds one of the application's languages counts.
///
/// ```
/// use bails::App;
/// use bails::cookie::LanguageCookie;
///
/// let app = App::builder().language_cookie(LanguageCookie::new("lang").domain("example.com"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageCookie {
    name: String,
    domain: Option<String>,
    max_age: Duration,
}

impl LanguageCookie {
    /// The cookie `name`, of the host it is set by, for 180 days.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            domain: None,
            max_age: LANGUAGE_MAX_AGE,
        }
    }

    /// Shared by `domain` and the hosts under it, when the request's host is one of them; see [`Cookie::domain`].
    /// [`AppBuilder::language_cookie`](crate::AppBuilder::language_cookie) adds it to the application's cookie domains.
    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into().trim_start_matches('.').to_ascii_lowercase());
        self
    }

    /// Kept for `max_age` rather than 180 days.
    pub fn max_age(mut self, max_age: Duration) -> Self {
        self.max_age = max_age;
        self
    }

    /// The cookie's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its domain, when it has one.
    pub(crate) fn domain_name(&self) -> Option<&str> {
        self.domain.as_deref()
    }

    /// The language the request of `headers` keeps in the cookie, when it is exactly one of `languages`, such as the
    /// application's ([`Texts::languages`](crate::Texts::languages)): of several cookies of its name, as a host's own
    /// and its domain's, the first that holds one. A value that is no language, longer than a language needs, or one
    /// not among `languages` counts as none.
    pub fn read<'l>(&self, headers: &HeaderMap, languages: impl IntoIterator<Item = &'l Language>) -> Option<Language> {
        let languages: Vec<&Language> = languages.into_iter().collect();
        values(headers, &self.name)
            .filter(|value| value.len() <= MAX_LANGUAGE)
            .filter_map(Language::parse)
            .find(|language| languages.contains(&language))
    }

    /// The cookie that keeps `language`.
    pub fn cookie(&self, language: &Language) -> Cookie {
        let cookie = Cookie::new(self.name.clone(), language.to_string()).max_age(self.max_age);
        match &self.domain {
            Some(domain) => cookie.domain(domain.clone()),
            None => cookie,
        }
    }

    /// The cookie that forgets the choice: the cookie of its domain, or the host's own without one.
    pub fn removal(&self) -> Cookie {
        let cookie = Cookie::removal(self.name.clone());
        match &self.domain {
            Some(domain) => cookie.domain(domain.clone()),
            None => cookie,
        }
    }
}

/// The cookies a request's handlers set, which its answer gets when it succeeds or redirects, and what they may be: the
/// application's domains, the request's host and whether it came over HTTPS.
#[derive(Debug, Default)]
pub(crate) struct AnswerCookies {
    domains: Arc<[String]>,
    host: Option<String>,
    https: bool,
    set: Mutex<Vec<Set>>,
    /// The cookie the application keeps the language a user chose in (#224).
    language: Option<Arc<LanguageCookie>>,
    /// The language the request's cookie holds, or the one a handler chose since.
    chosen: Mutex<Option<Language>>,
    /// The application's base path (#199), which the cookies' paths are below.
    base: Option<BasePath>,
}

/// A cookie set on the answer: what tells it from another, its name, domain and path, and its `Set-Cookie` header.
#[derive(Debug)]
struct Set {
    name: String,
    domain: Option<String>,
    path: String,
    header: String,
}

impl AnswerCookies {
    /// The cookies of the request of `parts`, for an application whose cookies may name `domains`.
    pub(crate) fn new(domains: Arc<[String]>, parts: &Parts) -> Self {
        let host = parts
            .uri
            .host()
            .or_else(|| parts.headers.get(HOST)?.to_str().ok().map(without_port))
            .map(|host| host.trim_end_matches('.').to_ascii_lowercase());
        Self {
            domains,
            host,
            https: crate::headers::is_https(parts),
            set: Mutex::new(Vec::new()),
            language: None,
            chosen: Mutex::new(None),
            base: None,
        }
    }

    /// The same cookies, for an application under `base` (#199): their paths are below it, and `/` is the base path
    /// itself.
    pub(crate) fn under(mut self, base: Option<BasePath>) -> Self {
        self.base = base;
        self
    }

    /// The same cookies, for an application that keeps the language a user chose in `cookie` (#224), which holds
    /// `chosen` in the request.
    pub(crate) fn with_language(mut self, cookie: Option<Arc<LanguageCookie>>, chosen: Option<Language>) -> Self {
        self.language = cookie;
        self.chosen = Mutex::new(chosen);
        self
    }

    /// The language the request's language cookie holds, one of the application's, or the one a handler chose since;
    /// `None` without either.
    pub(crate) fn chosen_language(&self) -> Option<Language> {
        self.chosen.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Keeps `language`, one the application speaks, in the language cookie, or removes the cookie for `None`: nothing
    /// when the application keeps no language cookie. When the cookie is written for its domain, the host's own
    /// cookie of its name goes, so it cannot shadow the domain's.
    pub(crate) fn keep_language(&self, language: Option<&Language>) -> Result<()> {
        let Some(cookie) = &self.language else {
            return Ok(());
        };
        let shared = cookie
            .domain_name()
            .is_some_and(|domain| self.host.as_deref().is_some_and(|host| is_under(host, domain)));
        if shared {
            self.set(&Cookie::removal(cookie.name()))?;
        }
        match language {
            Some(language) => self.set(&cookie.cookie(language))?,
            None => self.set(&cookie.removal())?,
        }
        *self.chosen.lock().unwrap_or_else(PoisonError::into_inner) = language.cloned();
        Ok(())
    }

    /// Sets `cookie` on the answer, in place of one of the same name, domain and path set before; an error when it
    /// breaks a rule, or the answer has [`MAX_COOKIES`] already. Under a base path (#199), its path is below the base
    /// path, and a `__Host-` cookie, whose path is the whole site's, is refused.
    pub(crate) fn set(&self, cookie: &Cookie) -> Result<()> {
        let based;
        let cookie = match &self.base {
            None => cookie,
            Some(base) => {
                based = based_cookie(cookie, base)?;
                &based
            }
        };
        let header = cookie.header(&self.domains, self.host.as_deref(), self.https)?;
        let domain = cookie
            .domain
            .as_deref()
            .map(|domain| domain.trim_start_matches('.').to_ascii_lowercase());
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = set
            .iter_mut()
            .find(|found| found.name == cookie.name && found.domain == domain && found.path == cookie.path)
        {
            found.header = header;
            return Ok(());
        }
        if set.len() >= MAX_COOKIES {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("an answer sets at most {MAX_COOKIES} cookies"),
            ));
        }
        set.push(Set {
            name: cookie.name.clone(),
            domain,
            path: cookie.path.clone(),
            header,
        });
        Ok(())
    }

    /// The `Set-Cookie` headers of the cookies set, which are forgotten.
    pub(crate) fn take(&self) -> Vec<HeaderValue> {
        std::mem::take(&mut *self.set.lock().unwrap_or_else(PoisonError::into_inner))
            .into_iter()
            .filter_map(|set| HeaderValue::from_str(&set.header).ok())
            .collect()
    }

    /// Forgets the cookies set, as the request failed.
    pub(crate) fn clear(&self) {
        self.set.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(cookie: &Cookie) -> Result<String> {
        cookie.header(&["example.com".to_owned()], Some("shop.example.com"), false)
    }

    fn refused(cookie: &Cookie) -> String {
        let error = header(cookie).expect_err("the cookie is refused");
        assert_eq!(error.kind(), ErrorKind::Internal);
        error.to_string()
    }

    #[test]
    fn a_cookie_is_safe_by_default() {
        assert_eq!(
            header(&Cookie::new("units", "metric")).unwrap(),
            "units=metric; Path=/; Secure; HttpOnly; SameSite=Lax"
        );
    }

    #[test]
    fn each_loosening_is_asked_for() {
        let cookie = Cookie::new("units", "metric")
            .path("/shop")
            .max_age(Duration::from_secs(90))
            .same_site(SameSite::Strict)
            .http_only(false)
            .secure(false);
        assert_eq!(
            header(&cookie).unwrap(),
            "units=metric; Path=/shop; Max-Age=90; SameSite=Strict"
        );
    }

    #[test]
    fn a_request_over_https_sets_its_cookies_secure() {
        let cookie = Cookie::new("units", "metric").secure(false);
        assert_eq!(
            cookie.header(&[], None, true).unwrap(),
            "units=metric; Path=/; Secure; HttpOnly; SameSite=Lax"
        );
    }

    #[test]
    fn a_removal_empties_the_cookie_at_once() {
        assert_eq!(
            header(&Cookie::removal("units")).unwrap(),
            "units=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax"
        );
    }

    #[test]
    fn a_domain_is_written_for_a_host_under_it_alone() {
        let cookie = Cookie::new("units", "metric").domain(".Example.com");
        let domains = ["example.com".to_owned()];
        for host in ["example.com", "shop.example.com", "a.b.example.com"] {
            assert_eq!(
                cookie.header(&domains, Some(host), false).unwrap(),
                "units=metric; Path=/; Domain=example.com; Secure; HttpOnly; SameSite=Lax",
                "{host}"
            );
        }
        for host in [
            Some("localhost"),
            Some("badexample.com"),
            Some("example.com.evil"),
            None,
        ] {
            assert_eq!(
                cookie.header(&domains, host, false).unwrap(),
                "units=metric; Path=/; Secure; HttpOnly; SameSite=Lax",
                "{host:?}"
            );
        }
    }

    #[test]
    fn a_domain_the_application_did_not_name_is_refused() {
        let message = refused(&Cookie::new("units", "metric").domain("evil.com"));
        assert!(message.contains("cookie_domain"), "{message}");
        let message = refused(&Cookie::new("units", "metric").domain("com"));
        assert!(message.contains("cookie_domain"), "{message}");
    }

    #[test]
    fn names_and_values_keep_to_rfc_6265() {
        for name in ["", "a b", "a;b", "a=b", "a,b", "ä", "a\tb", "a\"b"] {
            refused(&Cookie::new(name, "1"));
        }
        for value in ["a b", "a;b", "a,b", "a\"b", "a\\b", "a\r\nSet-Cookie: x=1", "ä"] {
            refused(&Cookie::new("units", value));
        }
        assert!(header(&Cookie::new("a.b_c-d!", "x=y:z/1")).is_ok());
        let long = "x".repeat(MAX_SIZE);
        refused(&Cookie::new("units", long));
        refused(&Cookie::new("units", "metric").path("shop"));
        refused(&Cookie::new("units", "metric").path("/a;Domain=evil.com"));
        refused(&Cookie::new("units", "metric").path("/a\nb"));
    }

    #[test]
    fn the_names_of_bails_own_cookies_are_refused() {
        for name in [
            "bails-session",
            "bails-session-data",
            "BAILS-SESSION",
            "bails-sessions",
            "bails-download-0123456789abcdef",
            "__Host-bails-session",
            "__Secure-bails-anything",
            "__host-Bails",
        ] {
            let message = refused(&Cookie::new(name, "1"));
            assert!(message.contains("Bails' own"), "{name}: {message}");
        }
        assert!(header(&Cookie::new("bails-look", "blue.compact")).is_ok());
    }

    #[test]
    fn prefixed_names_keep_the_rules_browsers_hold_them_to() {
        assert!(header(&Cookie::new("__Host-units", "1")).is_ok());
        refused(&Cookie::new("__Host-units", "1").secure(false));
        refused(&Cookie::new("__Host-units", "1").domain("example.com"));
        refused(&Cookie::new("__Host-units", "1").path("/shop"));
        assert!(header(&Cookie::new("__Secure-units", "1").path("/shop")).is_ok());
        refused(&Cookie::new("__Secure-units", "1").secure(false));
        refused(&Cookie::new("units", "1").same_site(SameSite::None).secure(false));
        assert_eq!(
            header(&Cookie::new("units", "1").same_site(SameSite::None)).unwrap(),
            "units=1; Path=/; Secure; HttpOnly; SameSite=None"
        );
    }

    fn parts(uri: &str, host: Option<&str>) -> Parts {
        let mut request = http::Request::builder().uri(uri);
        if let Some(host) = host {
            request = request.header(HOST, host);
        }
        request.body(()).unwrap().into_parts().0
    }

    #[test]
    fn an_answer_keeps_the_last_of_a_cookie_and_at_most_sixteen() {
        let cookies = AnswerCookies::new(
            Arc::from(["example.com".to_owned()]),
            &parts("/", Some("Shop.Example.com:8080")),
        );
        cookies.set(&Cookie::new("units", "metric")).unwrap();
        cookies.set(&Cookie::new("units", "imperial")).unwrap();
        cookies
            .set(&Cookie::new("units", "metric").domain("example.com"))
            .unwrap();
        cookies
            .set(&Cookie::new("units", "metric").domain(".Example.com"))
            .unwrap();
        let headers = cookies.take();
        assert_eq!(
            headers,
            [
                "units=imperial; Path=/; Secure; HttpOnly; SameSite=Lax",
                "units=metric; Path=/; Domain=example.com; Secure; HttpOnly; SameSite=Lax",
            ]
        );
        assert!(cookies.take().is_empty());
        for n in 0..MAX_COOKIES {
            cookies.set(&Cookie::new(format!("c{n}"), "1")).unwrap();
        }
        cookies.set(&Cookie::new("c0", "2")).unwrap();
        let error = cookies.set(&Cookie::new("more", "1")).unwrap_err();
        assert!(error.to_string().contains("at most 16"), "{error}");
        cookies.clear();
        assert!(cookies.take().is_empty());
    }

    #[test]
    fn under_a_base_path_a_cookies_path_is_below_it() {
        let shop = BasePath::new("/shop").unwrap();
        let cookies =
            AnswerCookies::new(Arc::from([]), &parts("/shop/", Some("example.com"))).under(Some(shop.clone()));
        cookies.set(&Cookie::new("units", "metric")).unwrap();
        cookies.set(&Cookie::new("tab", "2").path("/orders")).unwrap();
        cookies.set(&Cookie::removal("old")).unwrap();
        // The same cookie again replaces the first, its path compared as the browser gets it.
        cookies.set(&Cookie::new("units", "imperial")).unwrap();
        assert_eq!(
            cookies.take(),
            [
                "units=imperial; Path=/shop; Secure; HttpOnly; SameSite=Lax",
                "tab=2; Path=/shop/orders; Secure; HttpOnly; SameSite=Lax",
                "old=; Path=/shop; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
            ]
        );
        // A path that is no path is refused as it is, not hidden behind the base path.
        let error = cookies.set(&Cookie::new("tab", "2").path("orders")).unwrap_err();
        assert!(error.to_string().contains("`orders` cannot be the path"), "{error}");
        let admin = AnswerCookies::new(Arc::from([]), &parts("/", Some("example.com")))
            .under(Some(BasePath::new("/shop/admin").unwrap()));
        admin.set(&Cookie::new("units", "1")).unwrap();
        assert_eq!(
            admin.take(),
            ["units=1; Path=/shop/admin; Secure; HttpOnly; SameSite=Lax"]
        );
    }

    #[test]
    fn under_a_base_path_a_host_cookie_is_refused() {
        let cookies = AnswerCookies::new(Arc::from([]), &parts("/", Some("example.com")))
            .under(Some(BasePath::new("/shop").unwrap()));
        for name in ["__Host-cart", "__host-cart", "__HOST-cart"] {
            let error = cookies.set(&Cookie::new(name, "1")).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal);
            assert!(error.to_string().contains("under the base path `/shop`"), "{error}");
        }
        cookies.set(&Cookie::new("__Secure-cart", "1")).unwrap();
        assert_eq!(
            cookies.take(),
            ["__Secure-cart=1; Path=/shop; Secure; HttpOnly; SameSite=Lax"]
        );
        // Without a base path, the same cookie is the site's.
        let site = AnswerCookies::new(Arc::from([]), &parts("/", Some("example.com")));
        site.set(&Cookie::new("__Host-cart", "1")).unwrap();
        assert_eq!(site.take(), ["__Host-cart=1; Path=/; Secure; HttpOnly; SameSite=Lax"]);
    }

    #[test]
    fn under_a_base_path_the_language_cookie_is_below_it() {
        let es = Language::parse("es").unwrap();
        let cookies = AnswerCookies::new(
            Arc::from(["example.com".to_owned()]),
            &parts("/", Some("shop.example.com")),
        )
        .with_language(Some(Arc::new(LanguageCookie::new("lang").domain("example.com"))), None)
        .under(Some(BasePath::new("/shop").unwrap()));
        cookies.keep_language(Some(&es)).unwrap();
        assert_eq!(
            cookies.take(),
            [
                "lang=; Path=/shop; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
                "lang=es; Path=/shop; Domain=example.com; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax",
            ]
        );
    }

    #[test]
    fn the_host_comes_from_the_uri_or_else_the_host_header() {
        let domains: Arc<[String]> = Arc::from(["example.com".to_owned()]);
        let cookie = Cookie::new("units", "1").domain("example.com");
        for (uri, host) in [
            ("https://shop.example.com/", None),
            ("https://shop.example.com:8443/", None),
            ("/", Some("shop.example.com")),
            ("/", Some("Shop.Example.com:443")),
            ("/", Some("example.com.:443")),
        ] {
            let cookies = AnswerCookies::new(Arc::clone(&domains), &parts(uri, host));
            cookies.set(&cookie).unwrap();
            let header = cookies.take().remove(0);
            assert!(
                header.to_str().unwrap().contains("; Domain=example.com;"),
                "{uri} {host:?}: {header:?}"
            );
        }
        for host in [
            None,
            Some("[::1]"),
            Some("[::1]:8080"),
            Some("example.com:"),
            Some("example.com:x"),
        ] {
            let cookies = AnswerCookies::new(Arc::clone(&domains), &parts("/", host));
            cookies.set(&cookie).unwrap();
            let header = cookies.take().remove(0);
            assert!(!header.to_str().unwrap().contains("Domain"), "{host:?}: {header:?}");
        }
        assert_eq!(without_port("example.com:443"), "example.com");
        assert_eq!(without_port("[::1]:443"), "[::1]");
        assert_eq!(without_port("[::1]"), "[::1]");
        assert_eq!(without_port("example.com"), "example.com");
    }

    #[test]
    fn the_values_of_a_cookie_come_in_their_order() {
        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static("a=1; units=metric; b=2"));
        headers.append(COOKIE, HeaderValue::from_static("units=imperial"));
        assert_eq!(values(&headers, "units").collect::<Vec<_>>(), ["metric", "imperial"]);
        assert_eq!(value(&headers, "units"), Some("metric"));
        assert_eq!(value(&headers, "unit"), None);
    }

    fn languages(names: &[&str]) -> Vec<Language> {
        names.iter().map(|name| Language::parse(name).unwrap()).collect()
    }

    fn cookie_header(value: &'static str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static(value));
        headers
    }

    #[test]
    fn a_language_cookie_holds_one_of_the_languages_exactly() {
        let cookie = LanguageCookie::new("lang");
        let spoken = languages(&["en", "es", "fr", "de"]);
        let read = |value: &'static str| cookie.read(&cookie_header(value), &spoken).map(|l| l.to_string());
        assert_eq!(read("lang=es"), Some("es".into()));
        assert_eq!(read("a=1; lang=DE"), Some("de".into()));
        for value in [
            "lang=",
            "lang=es-PA",
            "lang=pt",
            "lang=xx-not-a-language-at-all",
            "lang=<script>",
            "langs=es",
            "LANG=es",
            "lang=e s",
        ] {
            assert_eq!(read(value), None, "{value}");
        }
    }

    #[test]
    fn of_two_language_cookies_the_first_that_holds_a_language_counts() {
        let cookie = LanguageCookie::new("lang");
        let spoken = languages(&["en", "es", "fr"]);
        let read = |value: &'static str| cookie.read(&cookie_header(value), &spoken).map(|l| l.to_string());
        assert_eq!(read("lang=fr; lang=es"), Some("fr".into()));
        assert_eq!(read("lang=zz; lang=es"), Some("es".into()));
        assert_eq!(read("lang=; lang=es"), Some("es".into()));
        let mut headers = cookie_header("lang=pt");
        headers.append(COOKIE, HeaderValue::from_static("lang=es"));
        assert_eq!(cookie.read(&headers, &spoken), Some(Language::parse("es").unwrap()));
    }

    #[test]
    fn a_language_kept_for_a_domain_removes_the_hosts_own_cookie() {
        let es = Language::parse("es").unwrap();
        let domains: Arc<[String]> = Arc::from(["example.com".to_owned()]);
        let cookie = Arc::new(LanguageCookie::new("lang").domain(".Example.com"));
        let cookies = AnswerCookies::new(Arc::clone(&domains), &parts("/", Some("shop.example.com")))
            .with_language(Some(Arc::clone(&cookie)), None);
        cookies.keep_language(Some(&es)).unwrap();
        assert_eq!(cookies.chosen_language(), Some(es.clone()));
        assert_eq!(
            cookies.take(),
            [
                "lang=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
                "lang=es; Path=/; Domain=example.com; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax",
            ]
        );
        cookies.keep_language(None).unwrap();
        assert_eq!(cookies.chosen_language(), None);
        assert_eq!(
            cookies.take(),
            [
                "lang=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
                "lang=; Path=/; Domain=example.com; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
            ]
        );

        // On a host outside the domain, the cookie is the host's own, written once.
        let cookies =
            AnswerCookies::new(domains, &parts("/", Some("localhost:3000"))).with_language(Some(cookie), None);
        cookies.keep_language(Some(&es)).unwrap();
        assert_eq!(
            cookies.take(),
            ["lang=es; Path=/; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"]
        );
    }

    #[test]
    fn without_a_language_cookie_a_choice_sets_none() {
        let cookies = AnswerCookies::new(Arc::from([]), &parts("/", Some("example.com")));
        cookies.keep_language(Some(&Language::parse("es").unwrap())).unwrap();
        assert!(cookies.take().is_empty());
        assert_eq!(cookies.chosen_language(), None);
    }

    #[test]
    fn a_domain_is_a_host_name() {
        for domain in ["example.com", "bails.example.org", "localhost", "a-b.c"] {
            assert!(is_domain(domain), "{domain}");
        }
        for domain in [
            "", ".", "a..b", "-a.com", "a-.com", "a b.com", "a;b", "ä.com", "a.com:80",
        ] {
            assert!(!is_domain(domain), "{domain}");
        }
    }
}
