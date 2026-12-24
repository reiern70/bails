//! The `Content-Security-Policy` of HTML and XML answers (#183), with a nonce per answer; see
//! [Content Security Policy](super#content-security-policy).

use std::fmt;
use std::sync::{Arc, OnceLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::app::base::BasePath;
use crate::state::random_bytes;

/// The path of Bails' own endpoint for the reports of violations, when the policy asks for it with
/// [`Csp::log_reports`].
pub(crate) const REPORT_PATH: &str = "/_bails/csp-report";

/// The name of Bails' own endpoint in the policy's `report-to` and in `Reporting-Endpoints` (#202), when the policy
/// asks for it with [`Csp::log_reports`]. Not `default`: browsers send that group their reports of other kinds too.
pub(crate) const REPORT_GROUP: &str = "bails-csp";

/// The Trusted Types policy of the client, as `client/src/trusted.ts` names it (#984).
const CLIENT_TYPES: &str = "bails";

/// How long the name of a group of `report-to` may be, at most.
const GROUP_LIMIT: usize = 64;

/// How many random bytes a nonce holds: 128 bits.
const NONCE_BYTES: usize = 16;

/// The `Content-Security-Policy` Bails sends on HTML and XML answers (#183), set with
/// [`SecurityHeaders::csp`](super::SecurityHeaders::csp): which scripts, style sheets, images and the like a page may
/// load, and from where. See [Content Security Policy](super#content-security-policy).
///
/// [`Csp::strict`], the default, is:
///
/// ```text
/// default-src 'self'; script-src 'self' 'nonce-…'; style-src 'self' 'nonce-…'; img-src 'self' data:;
/// object-src 'none'; base-uri 'self'; frame-ancestors 'self'
/// ```
///
/// Each answer gets a nonce of its own, which Bails writes on the `<script>` and `<style>` elements it writes, and adds
/// to `script-src` and `style-src`. `frame-ancestors` is written from [`Framing`](super::Framing), the same setting
/// as `X-Frame-Options`, so it is no [`Directive`] of the policy.
///
/// ```
/// use bails::headers::{Csp, Directive};
///
/// let csp = Csp::strict()
///     // A CDN's modules and style sheets.
///     .allow(Directive::ScriptSrc, "https://cdn.example")
///     .allow(Directive::StyleSrc, "https://cdn.example")
///     // An analytics host the pages send to.
///     .allow(Directive::ConnectSrc, "https://stats.example")
///     .set(Directive::FormAction, ["'self'"]);
///
/// assert_eq!(
///     csp.to_string(),
///     "default-src 'self'; script-src 'self' https://cdn.example 'nonce-…'; \
///      style-src 'self' https://cdn.example 'nonce-…'; img-src 'self' data:; object-src 'none'; \
///      base-uri 'self'; connect-src 'self' https://stats.example; form-action 'self'"
/// );
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Csp {
    /// The directives, in the order they were first set, each with its sources.
    directives: Vec<(Directive, Vec<String>)>,
    report_only: bool,
    report_uris: Vec<String>,
    log_reports: bool,
    /// The group of the policy's `report-to` and its URL, given by the application (#202).
    report_to: Option<(String, String)>,
    /// The URL the reports the application logs go to: [`REPORT_PATH`], below the application's base path (#199).
    own_report: Option<String>,
}

impl Default for Csp {
    /// [`Csp::strict`].
    fn default() -> Self {
        Self::strict()
    }
}

impl Csp {
    /// The strict policy, the default: `default-src 'self'`, `script-src 'self' 'nonce-…'`,
    /// `style-src 'self' 'nonce-…'`, `img-src 'self' data:`, `object-src 'none'` and `base-uri 'self'`, enforced.
    ///
    /// Scripts and style sheets come from the application's own origin, or carry the answer's nonce. No inline event
    /// handler (`onclick="…"`), no `style="…"` attribute, no `javascript:` URL and no `eval` runs. Images come from the
    /// origin or are `data:` URLs, as the widgets' style sheets draw some; plugins (`<object>`, `<embed>`) never load;
    /// and a `<base>` cannot send the page's relative URLs elsewhere.
    pub fn strict() -> Self {
        Self {
            directives: vec![
                (Directive::DefaultSrc, vec!["'self'".into()]),
                (Directive::ScriptSrc, vec!["'self'".into()]),
                (Directive::StyleSrc, vec!["'self'".into()]),
                (Directive::ImgSrc, vec!["'self'".into(), "data:".into()]),
                (Directive::ObjectSrc, vec!["'none'".into()]),
                (Directive::BaseUri, vec!["'self'".into()]),
            ],
            report_only: false,
            report_uris: Vec::new(),
            log_reports: false,
            report_to: None,
            own_report: None,
        }
    }

    /// Adds `source` to `directive`: a host (`https://cdn.example`, `*.example.com`), a scheme (`https:`, `data:`), a
    /// keyword (`'self'`, `'strict-dynamic'`) or a hash (`'sha256-…'`). A directive the policy does not have yet starts
    /// with the sources of the one it followed, `default-src` for most: what it allowed, it still allows, and `source`
    /// too. A source it has already is not added twice.
    ///
    /// # Panics
    ///
    /// When `source` is not one: it is empty, or holds white space, `;`, `,`, a control or a character beyond ASCII
    /// (a host is written in its ASCII form, `xn--…`); or when it is a nonce, which Bails writes itself. A mistake of
    /// the code, found at startup.
    pub fn allow(mut self, directive: Directive, source: impl Into<String>) -> Self {
        let source = source.into();
        check_source(directive, &source);
        let sources = self.sources_mut(directive);
        if !sources.contains(&source) {
            sources.push(source);
        }
        self
    }

    /// Sets `directive` to `sources` alone, in place of what it had; with no sources, a directive that takes none,
    /// such as `upgrade-insecure-requests`, or none at all, as `'none'` would: `script-src` and `style-src` then allow
    /// what carries the answer's nonce, and nothing else.
    ///
    /// # Panics
    ///
    /// As [`allow`](Self::allow), for each source.
    pub fn set<I>(mut self, directive: Directive, sources: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let sources: Vec<String> = sources.into_iter().map(Into::into).collect();
        for source in &sources {
            check_source(directive, source);
        }
        *self.sources_mut(directive) = sources;
        self
    }

    /// Removes `directive` from the policy: what it governed follows `default-src` again, or is free without one.
    pub fn remove(mut self, directive: Directive) -> Self {
        self.directives.retain(|(other, _)| *other != directive);
        self
    }

    /// Requires Trusted Types (#984): `require-trusted-types-for 'script'`, and `trusted-types bails`, the client's own
    /// policy, through which the HTML of Ajax answers and the URLs of their scripts go. A script that writes a string
    /// where the DOM takes HTML or code then fails. Off by default, as it breaks other libraries that do so; one with a
    /// policy of its own is let through with `.allow(Directive::TrustedTypes, "its-name")`.
    ///
    /// ```
    /// use bails::headers::Csp;
    ///
    /// let csp = Csp::strict().trusted_types();
    /// assert!(csp.to_string().ends_with("; require-trusted-types-for 'script'; trusted-types bails"));
    /// ```
    pub fn trusted_types(self) -> Self {
        self.allow(Directive::RequireTrustedTypesFor, "'script'")
            .allow(Directive::TrustedTypes, CLIENT_TYPES)
    }

    /// The sources of `directive`, `None` when the policy does not have it.
    pub fn sources(&self, directive: Directive) -> Option<&[String]> {
        self.directives
            .iter()
            .find(|(other, _)| *other == directive)
            .map(|(_, sources)| sources.as_slice())
    }

    /// Adds `origins`, those of the other sites the browser may be sent to (#372), to `form-action`, when the policy
    /// has it: browsers check the redirect after a form's submit against it too, so a form posted without the client
    /// whose answer is a `303` to one of them would be held. A policy without `form-action` lets the forms go anywhere,
    /// and stays so; one whose `form-action` is `'none'`, or has no source, lets them go nowhere, and stays so too.
    pub(crate) fn allow_form_targets(&mut self, origins: &[String]) {
        let Some((_, sources)) = self
            .directives
            .iter_mut()
            .find(|(directive, _)| *directive == Directive::FormAction)
        else {
            return;
        };
        if sources.is_empty() || sources.iter().any(|source| source.eq_ignore_ascii_case("'none'")) {
            return;
        }
        for origin in origins {
            if !sources.contains(origin) {
                sources.push(origin.clone());
            }
        }
    }

    /// Adds `source` to `directive` for a page (#1592), when the policy restricts what it governs; `'none'` gives way.
    pub(super) fn add(&mut self, directive: Directive, source: &str) {
        let governed = std::iter::once(&directive)
            .chain(directive.fallbacks())
            .any(|directive| self.sources(*directive).is_some());
        if !governed {
            return;
        }
        let sources = self.sources_mut(directive);
        sources.retain(|other| !other.eq_ignore_ascii_case("'none'"));
        if !sources.iter().any(|other| other == source) {
            sources.push(source.to_owned());
        }
    }

    /// Sends the policy as `Content-Security-Policy-Report-Only`: the browser lets through what the policy refuses, and
    /// only reports it, to the console and to the policy's report URLs ([`log_reports`](Self::log_reports),
    /// [`report_uri`](Self::report_uri)). For trying a policy out on a running application before enforcing it.
    ///
    /// The framing of the pages stays enforced: by `X-Frame-Options`, and, for [`Framing::Sites`](super::Framing),
    /// by a `Content-Security-Policy` of its own that holds only `frame-ancestors`.
    pub fn report_only(mut self) -> Self {
        self.report_only = true;
        self
    }

    /// Whether the policy is sent as `Content-Security-Policy-Report-Only`.
    pub fn is_report_only(&self) -> bool {
        self.report_only
    }

    /// Sends the reports of violations to `uri` too, a collector of another service: `report-uri <uri>`.
    ///
    /// # Panics
    ///
    /// When `uri` is empty, or holds white space, `;`, `,`, a control or a character beyond ASCII.
    pub fn report_uri(mut self, uri: impl Into<String>) -> Self {
        let uri = uri.into();
        assert!(
            is_token(&uri),
            "`{uri}` cannot be a report URI of a Content-Security-Policy"
        );
        if !self.report_uris.contains(&uri) {
            self.report_uris.push(uri);
        }
        self
    }

    /// Sends the reports of violations to Bails' own endpoint, `/_bails/csp-report`, which logs each one with
    /// `tracing` (target `bails::csp`, at `WARN`); off by default. The policy names it in `report-uri`, and, on answers
    /// over HTTPS, as the group `bails-csp` of `report-to` and `Reporting-Endpoints`, unless
    /// [`report_to`](Self::report_to) names a group of the application's. See [Reports](super#reports).
    pub fn log_reports(mut self) -> Self {
        self.log_reports = true;
        self
    }

    /// Sends the reports of violations through the Reporting API to `url`, a collector of another service, as the
    /// policy's group `group`: `report-to <group>`, with `Reporting-Endpoints: <group>="<url>"` next to the policy
    /// (#202). Bails writes both only on answers to requests that came over HTTPS; see [Reports](super#reports).
    ///
    /// A policy has one group: a second call replaces the first, and the application's group takes the place of
    /// `bails-csp`, Bails' own, which [`log_reports`](Self::log_reports) writes; Chromium browsers then send their
    /// reports there alone, and Bails logs those of the browsers that only know `report-uri`. `url` is a path of the
    /// application's own origin, `/csp-reports`, or an `https:` URL; a collector of another origin answers the
    /// browser's CORS preflight itself.
    ///
    /// ```
    /// use bails::headers::Csp;
    ///
    /// let csp = Csp::strict().report_to("csp", "https://collector.example/reports");
    /// assert!(csp.to_string().ends_with("; base-uri 'self'; report-to csp"));
    /// ```
    ///
    /// # Panics
    ///
    /// When `group` is not a name of lowercase ASCII letters, digits, `-`, `_` and `.` that starts with a letter, of
    /// at most 64; or when `url` is neither a path that starts with a single `/` nor an `https:` URL with a host, or
    /// holds white space, `"`, `\`, `,`, `;`, a control or a character beyond ASCII. A mistake of the code, found at
    /// startup.
    pub fn report_to(mut self, group: impl Into<String>, url: impl Into<String>) -> Self {
        let (group, url) = (group.into(), url.into());
        assert!(
            is_group(&group),
            "`{group}` cannot be a group of report-to: lowercase ASCII letters, digits, `-`, `_` and `.`, from a letter, \
             of at most {GROUP_LIMIT}"
        );
        assert!(
            is_endpoint(&url),
            "`{url}` cannot be the URL of a group of report-to: a path of the application's own origin, or an https: URL"
        );
        self.report_to = Some((group, url));
        self
    }

    /// Whether Bails' own endpoint takes the reports of violations.
    pub(crate) fn logs_reports(&self) -> bool {
        self.log_reports
    }

    /// The URL of Bails' own endpoint, which `report-uri` and `Reporting-Endpoints` name: [`REPORT_PATH`], below the
    /// application's base path (#199).
    fn own_report_url(&self) -> &str {
        self.own_report.as_deref().unwrap_or(REPORT_PATH)
    }

    /// The group of the policy's `report-to` and its URL, which `Reporting-Endpoints` names on answers over HTTPS: the
    /// application's, else Bails' own when it logs the reports.
    pub(crate) fn endpoint(&self) -> Option<(&str, &str)> {
        match &self.report_to {
            Some((group, url)) => Some((group, url)),
            None => self.log_reports.then(|| (REPORT_GROUP, self.own_report_url())),
        }
    }

    /// The sources of `directive`; when the policy does not have it, it gets those of the directive it followed.
    fn sources_mut(&mut self, directive: Directive) -> &mut Vec<String> {
        let at = match self.directives.iter().position(|(other, _)| *other == directive) {
            Some(at) => at,
            None => {
                let followed = directive
                    .fallbacks()
                    .iter()
                    .find_map(|fallback| self.sources(*fallback))
                    .map(<[String]>::to_vec)
                    .unwrap_or_else(|| match directive {
                        Directive::TrustedTypes => vec![CLIENT_TYPES.into()],
                        _ => Vec::new(),
                    });
                self.directives.push((directive, followed));
                self.directives.len() - 1
            }
        };
        &mut self.directives[at].1
    }

    /// Writes the policy with `nonce` in `script-src` and `style-src`, and `frame-ancestors` from `ancestors`; with
    /// `report-to` for an answer `over_https`, as browsers send the reports of the Reporting API only to `https:` URLs,
    /// and Chromium's, given a group, no longer send to `report-uri`.
    ///
    /// A policy without `script-src` or `style-src`, but with `default-src`, gets them as copies of `default-src` with
    /// the nonce: what `default-src` meant for them, and the nonce too. A directive that is `'none'` gets no nonce.
    ///
    /// Without a nonce, for an answer of XML, `style-src` gets `'unsafe-inline'` in its place, unless it is `'none'`.
    fn write(
        &self,
        out: &mut impl fmt::Write,
        nonce: Option<&str>,
        ancestors: Option<&str>,
        over_https: bool,
    ) -> fmt::Result {
        let mut first = true;
        let mut directive = |out: &mut dyn fmt::Write, name: &str, sources: &[String], own: Option<Directive>| {
            if !first {
                out.write_str("; ")?;
            }
            first = false;
            out.write_str(name)?;
            for source in sources {
                write!(out, " {source}")?;
            }
            let none = sources.len() == 1 && sources[0].eq_ignore_ascii_case("'none'");
            match (own.filter(|own| own.takes_nonce() && !none), nonce) {
                (Some(_), Some(nonce)) => write!(out, " 'nonce-{nonce}'")?,
                (Some(Directive::StyleSrc | Directive::StyleSrcElem), None) => out.write_str(" 'unsafe-inline'")?,
                _ => {}
            }
            Ok(())
        };
        for (name, sources) in &self.directives {
            directive(out, name.as_str(), sources, Some(*name))?;
            if *name == Directive::DefaultSrc {
                for implied in [Directive::ScriptSrc, Directive::StyleSrc] {
                    if self.sources(implied).is_none() {
                        directive(out, implied.as_str(), sources, Some(implied))?;
                    }
                }
            }
        }
        if let Some(ancestors) = ancestors {
            directive(out, "frame-ancestors", &[ancestors.to_owned()], None)?;
        }
        let mut uris: Vec<&str> = self.report_uris.iter().map(String::as_str).collect();
        if self.log_reports {
            uris.insert(0, self.own_report_url());
        }
        if !uris.is_empty() {
            let uris: Vec<String> = uris.into_iter().map(str::to_owned).collect();
            directive(out, "report-uri", &uris, None)?;
        }
        if over_https && let Some((group, _)) = self.endpoint() {
            directive(out, "report-to", &[group.to_owned()], None)?;
        }
        Ok(())
    }

    /// Sends the reports the application logs below its base path `base` (#199).
    pub(crate) fn under(&mut self, base: &BasePath) {
        self.own_report = Some(base.join(REPORT_PATH));
    }

    /// The policy's value for an answer whose nonce is `nonce`, `None` for one of XML, with `frame-ancestors` from
    /// `ancestors`, and `report-to` when the answer goes `over_https`.
    pub(crate) fn value(&self, nonce: Option<&str>, ancestors: Option<&str>, over_https: bool) -> String {
        let mut value = String::with_capacity(256);
        self.write(&mut value, nonce, ancestors, over_https)
            .expect("a String takes what is written");
        value
    }
}

impl fmt::Display for Csp {
    /// The policy as an answer over HTTPS gets it, with `…` for its nonce and without `frame-ancestors`, which comes
    /// from [`Framing`](super::Framing).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, Some("…"), None, true)
    }
}

/// Panics when `source` cannot be a source of `directive`.
pub(super) fn check_source(directive: Directive, source: &str) {
    assert!(
        is_token(source),
        "`{source}` cannot be a source of {directive}: a source holds no white space, `;`, `,` or control, and is ASCII"
    );
    assert!(
        !source.to_ascii_lowercase().starts_with("'nonce-"),
        "`{source}`: Bails writes the nonce of each answer itself, into script-src and style-src"
    );
}

/// Whether `text` is one token of a policy: not empty, ASCII, and without white space, `;`, `,` or controls.
fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b';' && byte != b',')
}

/// Whether `group` can name a group of `report-to` and a key of `Reporting-Endpoints`: lowercase ASCII letters, digits,
/// `-`, `_` and `.`, from a letter, of at most [`GROUP_LIMIT`]; what both a token of the policy and a key of a
/// structured header take.
fn is_group(group: &str) -> bool {
    group.len() <= GROUP_LIMIT
        && group.bytes().next().is_some_and(|first| first.is_ascii_lowercase())
        && group
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.'))
}

/// Whether `url` can be the URL of a group of `report-to`, written in `Reporting-Endpoints` as a string: a token of the
/// policy without `"` or `\`, which a string would escape and browsers read as `/` in a URL; and a path of the
/// application's own origin, which starts with one `/`, or an `https:` URL with a host.
fn is_endpoint(url: &str) -> bool {
    let https = url
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"));
    let path = url.starts_with('/') && !url.starts_with("//");
    let host = |url: &str| !url[8..].is_empty() && !url[8..].starts_with(['/', '?', '#', '@', ':']);
    is_token(url) && !url.contains(['"', '\\']) && (path || (https && host(url)))
}

/// A directive of a [`Csp`], as the policy names it: `script-src`.
///
/// `frame-ancestors` is not one: it is written from [`Framing`](super::Framing). Nor are `report-uri` and
/// `report-to`: [`Csp::report_uri`], [`Csp::report_to`] and [`Csp::log_reports`] write them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Directive {
    /// `default-src`: what the fetch directives the policy does not have allow.
    DefaultSrc,
    /// `script-src`: scripts, their elements and their inline event handlers. Gets the answer's nonce.
    ScriptSrc,
    /// `script-src-elem`: `<script>` elements, in place of `script-src`. Gets the answer's nonce.
    ScriptSrcElem,
    /// `script-src-attr`: inline event handlers, in place of `script-src`.
    ScriptSrcAttr,
    /// `style-src`: style sheets, `<style>` elements and `style` attributes. Gets the answer's nonce.
    StyleSrc,
    /// `style-src-elem`: style sheets and `<style>` elements, in place of `style-src`. Gets the answer's nonce.
    StyleSrcElem,
    /// `style-src-attr`: `style` attributes, in place of `style-src`. `'unsafe-inline'` here lets them through, which
    /// the nonce of `style-src` does not.
    StyleSrcAttr,
    /// `img-src`: images and favicons.
    ImgSrc,
    /// `font-src`: fonts.
    FontSrc,
    /// `connect-src`: what scripts fetch: `fetch`, `XMLHttpRequest`, `EventSource`, `WebSocket`.
    ConnectSrc,
    /// `media-src`: `<audio>`, `<video>` and their tracks.
    MediaSrc,
    /// `object-src`: `<object>` and `<embed>`.
    ObjectSrc,
    /// `frame-src`: what the page's frames show.
    FrameSrc,
    /// `child-src`: frames and workers, where `frame-src` or `worker-src` are not set.
    ChildSrc,
    /// `worker-src`: workers and service workers.
    WorkerSrc,
    /// `manifest-src`: the web app manifest.
    ManifestSrc,
    /// `base-uri`: what a `<base>` may name.
    BaseUri,
    /// `form-action`: where forms may be sent.
    FormAction,
    /// `sandbox`: the page as a sandboxed frame, with the flags given (`allow-scripts`, …) as its sources.
    Sandbox,
    /// `require-trusted-types-for`: where the DOM takes no plain string, `'script'`; see [`Csp::trusted_types`].
    RequireTrustedTypesFor,
    /// `trusted-types`: the names of the Trusted Types policies the page's scripts may make. [`Csp::allow`] starts it
    /// with `bails`, the client's; [`Csp::set`] has to name it.
    TrustedTypes,
    /// `upgrade-insecure-requests`: the page's `http:` URLs are fetched over HTTPS. Takes no sources.
    UpgradeInsecureRequests,
}

impl Directive {
    /// The directive's name: `script-src`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DefaultSrc => "default-src",
            Self::ScriptSrc => "script-src",
            Self::ScriptSrcElem => "script-src-elem",
            Self::ScriptSrcAttr => "script-src-attr",
            Self::StyleSrc => "style-src",
            Self::StyleSrcElem => "style-src-elem",
            Self::StyleSrcAttr => "style-src-attr",
            Self::ImgSrc => "img-src",
            Self::FontSrc => "font-src",
            Self::ConnectSrc => "connect-src",
            Self::MediaSrc => "media-src",
            Self::ObjectSrc => "object-src",
            Self::FrameSrc => "frame-src",
            Self::ChildSrc => "child-src",
            Self::WorkerSrc => "worker-src",
            Self::ManifestSrc => "manifest-src",
            Self::BaseUri => "base-uri",
            Self::FormAction => "form-action",
            Self::Sandbox => "sandbox",
            Self::RequireTrustedTypesFor => "require-trusted-types-for",
            Self::TrustedTypes => "trusted-types",
            Self::UpgradeInsecureRequests => "upgrade-insecure-requests",
        }
    }

    /// The directives whose sources this one follows when the policy does not have it, the nearest first.
    fn fallbacks(self) -> &'static [Directive] {
        match self {
            Self::ScriptSrcElem | Self::ScriptSrcAttr => &[Self::ScriptSrc, Self::DefaultSrc],
            Self::StyleSrcElem | Self::StyleSrcAttr => &[Self::StyleSrc, Self::DefaultSrc],
            Self::WorkerSrc => &[Self::ChildSrc, Self::ScriptSrc, Self::DefaultSrc],
            Self::FrameSrc => &[Self::ChildSrc, Self::DefaultSrc],
            Self::ScriptSrc
            | Self::StyleSrc
            | Self::ImgSrc
            | Self::FontSrc
            | Self::ConnectSrc
            | Self::MediaSrc
            | Self::ObjectSrc
            | Self::ChildSrc
            | Self::ManifestSrc => &[Self::DefaultSrc],
            Self::DefaultSrc
            | Self::BaseUri
            | Self::FormAction
            | Self::Sandbox
            | Self::RequireTrustedTypesFor
            | Self::TrustedTypes
            | Self::UpgradeInsecureRequests => &[],
        }
    }

    /// Whether the answer's nonce goes into the directive: those of the elements `<script>` and `<style>`.
    fn takes_nonce(self) -> bool {
        matches!(
            self,
            Self::ScriptSrc | Self::ScriptSrcElem | Self::StyleSrc | Self::StyleSrcElem
        )
    }
}

impl fmt::Display for Directive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The nonce of one answer's policy (#183): 128 bits from the operating system's random source, in base64, made the
/// first time it is read, so an answer that needs none, an asset or JSON, costs nothing. It lives in the request's
/// extensions while the request is answered, and in the answer's HTML and header: never in a page's state, a session
/// or a cache.
#[derive(Clone, Debug, Default)]
pub(crate) struct CspNonce(Arc<OnceLock<String>>);

impl CspNonce {
    /// The nonce, made now if it was not yet.
    pub(crate) fn value(&self) -> &str {
        self.0.get_or_init(|| STANDARD.encode(random_bytes::<NONCE_BYTES>()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strict_policy_puts_the_nonce_into_script_and_style_src() {
        assert_eq!(
            Csp::strict().value(Some("abc"), Some("'self'"), false),
            "default-src 'self'; script-src 'self' 'nonce-abc'; style-src 'self' 'nonce-abc'; \
             img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'self'"
        );
        assert_eq!(Csp::default(), Csp::strict());
    }

    #[test]
    fn the_sites_the_browser_is_sent_to_join_form_action_when_the_policy_has_it() {
        let origins = ["https://pay.example".to_owned(), "http://localhost:8107".to_owned()];

        let mut own = Csp::strict().set(Directive::FormAction, ["'self'", "https://pay.example"]);
        own.allow_form_targets(&origins);
        assert_eq!(
            own.sources(Directive::FormAction),
            Some(
                &[
                    "'self'".to_owned(),
                    "https://pay.example".to_owned(),
                    "http://localhost:8107".to_owned()
                ][..]
            )
        );

        // Without `form-action`, the forms go anywhere; with `'none'` or no source, nowhere: both stay.
        let mut strict = Csp::strict();
        strict.allow_form_targets(&origins);
        assert_eq!(strict, Csp::strict());
        for closed in [vec!["'none'"], vec!["'NONE'"], vec![]] {
            let mut csp = Csp::strict().set(Directive::FormAction, closed.clone());
            csp.allow_form_targets(&origins);
            assert_eq!(csp, Csp::strict().set(Directive::FormAction, closed));
        }
    }

    #[test]
    fn sources_are_added_set_and_removed_by_directive() {
        let csp = Csp::strict()
            .allow(Directive::ScriptSrc, "https://cdn.example")
            .allow(Directive::ScriptSrc, "https://cdn.example")
            .allow(Directive::FontSrc, "https://fonts.example")
            .set(Directive::ImgSrc, ["'self'", "https:"])
            .set(Directive::UpgradeInsecureRequests, Vec::<String>::new())
            .remove(Directive::BaseUri);

        assert_eq!(
            csp.value(Some("n"), None, false),
            "default-src 'self'; script-src 'self' https://cdn.example 'nonce-n'; style-src 'self' 'nonce-n'; \
             img-src 'self' https:; object-src 'none'; font-src 'self' https://fonts.example; upgrade-insecure-requests"
        );
        assert_eq!(
            csp.sources(Directive::FontSrc),
            Some(&["'self'".to_owned(), "https://fonts.example".to_owned()][..])
        );
        let worker = Csp::strict().allow(Directive::WorkerSrc, "blob:");
        assert_eq!(
            worker.sources(Directive::WorkerSrc),
            Some(&["'self'".to_owned(), "blob:".to_owned()][..])
        );
        let open = Csp::strict()
            .remove(Directive::DefaultSrc)
            .allow(Directive::FontSrc, "https://fonts.example");
        assert_eq!(
            open.sources(Directive::FontSrc),
            Some(&["https://fonts.example".to_owned()][..])
        );
        assert_eq!(csp.sources(Directive::BaseUri), None);
    }

    #[test]
    fn trusted_types_name_the_client_s_policy_and_those_allowed() {
        let csp = Csp::strict().trusted_types().trusted_types();
        let more = Csp::strict().allow(Directive::TrustedTypes, "dompurify");

        assert!(
            csp.value(Some("n"), None, false)
                .ends_with("; base-uri 'self'; require-trusted-types-for 'script'; trusted-types bails")
        );
        assert!(
            more.value(Some("n"), None, false)
                .ends_with("; base-uri 'self'; trusted-types bails dompurify")
        );
    }

    #[test]
    fn script_and_style_src_follow_default_src_with_the_nonce_when_left_out() {
        let csp = Csp::strict()
            .remove(Directive::ScriptSrc)
            .remove(Directive::StyleSrc)
            .set(Directive::ScriptSrcElem, ["'self'"]);
        assert_eq!(
            csp.value(Some("n"), None, false),
            "default-src 'self'; script-src 'self' 'nonce-n'; style-src 'self' 'nonce-n'; img-src 'self' data:; \
             object-src 'none'; base-uri 'self'; script-src-elem 'self' 'nonce-n'"
        );

        let open = Csp::strict().remove(Directive::DefaultSrc).remove(Directive::StyleSrc);
        assert_eq!(
            open.value(Some("n"), None, false),
            "script-src 'self' 'nonce-n'; img-src 'self' data:; object-src 'none'; base-uri 'self'",
            "without default-src, styles are free"
        );

        let none = Csp::strict().set(Directive::ScriptSrc, ["'none'"]);
        assert!(
            none.value(Some("n"), None, false).contains("script-src 'none';"),
            "'none' takes no nonce"
        );
    }

    #[test]
    fn reports_go_to_bails_and_to_other_collectors() {
        let csp = Csp::strict()
            .log_reports()
            .report_uri("https://collector.example/csp")
            .report_only();
        assert!(csp.is_report_only());
        assert!(
            csp.value(Some("n"), None, false)
                .ends_with("; report-uri /_bails/csp-report https://collector.example/csp")
        );
        assert!(!Csp::strict().to_string().contains("report-uri"));
    }

    #[test]
    fn report_to_names_a_group_only_over_https() {
        let logged = Csp::strict().log_reports();
        assert!(
            logged
                .value(Some("n"), None, false)
                .ends_with("; base-uri 'self'; report-uri /_bails/csp-report"),
            "plain HTTP keeps report-uri alone"
        );
        assert!(
            logged
                .value(Some("n"), None, true)
                .ends_with("; report-uri /_bails/csp-report; report-to bails-csp")
        );
        assert_eq!(logged.endpoint(), Some(("bails-csp", "/_bails/csp-report")));

        let collected = Csp::strict()
            .log_reports()
            .report_to("old", "/old")
            .report_to("csp-1.a_b", "https://collector.example/reports?app=1");
        assert!(
            collected
                .value(Some("n"), None, true)
                .ends_with("; report-uri /_bails/csp-report; report-to csp-1.a_b"),
            "the application's group takes the place of Bails' own, report-uri keeps both"
        );
        assert_eq!(
            collected.endpoint(),
            Some(("csp-1.a_b", "https://collector.example/reports?app=1"))
        );
        assert!(!collected.value(Some("n"), None, false).contains("report-to"));

        let alone = Csp::strict().report_to("csp", "/csp-reports");
        assert!(
            alone
                .value(Some("n"), None, true)
                .ends_with("; base-uri 'self'; report-to csp")
        );
        assert!(alone.value(Some("n"), None, false).ends_with("; base-uri 'self'"));
        assert_eq!(Csp::strict().endpoint(), None);
    }

    #[test]
    fn what_cannot_be_a_group_or_its_url_is_refused() {
        for group in [
            "",
            "Csp",
            "1csp",
            "-csp",
            "csp reports",
            "csp,a",
            "csp;a",
            "csp=a",
            "c\"sp",
            "*",
            "ç",
            &"a".repeat(65),
        ] {
            let set = std::panic::catch_unwind(|| Csp::strict().report_to(group, "/r"));
            assert!(set.is_err(), "{group:?}");
        }
        assert!(std::panic::catch_unwind(|| Csp::strict().report_to("a".repeat(64), "/r")).is_ok());
        for url in [
            "",
            "r",
            "//evil.example/r",
            "/\\evil.example",
            "http://collector.example/r",
            "javascript:alert(1)",
            "data:,x",
            "https://",
            "https:///r",
            "https://@evil.example",
            "https://a.example/r\"x",
            "https://a.example/r\\",
            "https://a.example/r x",
            "https://a.example/r,b=\"https://b.example\"",
            "/r;report-to x",
            "/r\nInjected: 1",
            "/ré",
        ] {
            let set = std::panic::catch_unwind(|| Csp::strict().report_to("csp", url));
            assert!(set.is_err(), "{url:?}");
        }
        for url in [
            "/r",
            "/_reports/csp?app=1",
            "https://collector.example",
            "HTTPS://collector.example:8443/r",
        ] {
            assert!(
                std::panic::catch_unwind(|| Csp::strict().report_to("csp", url)).is_ok(),
                "{url:?}"
            );
        }
    }

    #[test]
    fn what_is_not_a_source_is_refused() {
        for source in [
            "",
            "https://a.example https://b.example",
            "'self';",
            "a,b",
            "'nonce-abc'",
            "'NONCE-x'",
            "ü.example",
        ] {
            let set = std::panic::catch_unwind(|| Csp::strict().allow(Directive::ScriptSrc, source));
            assert!(set.is_err(), "{source:?}");
        }
        assert!(std::panic::catch_unwind(|| Csp::strict().report_uri("/a b")).is_err());
    }

    #[test]
    fn each_nonce_is_128_random_bits_made_once() {
        let nonce = CspNonce::default();
        let value = nonce.value().to_owned();
        assert_eq!(STANDARD.decode(&value).unwrap().len(), 16);
        assert_eq!(nonce.clone().value(), value, "the clones share it");
        assert_ne!(CspNonce::default().value(), value);
    }
}
