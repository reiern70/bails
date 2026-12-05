//! The `Content-Security-Policy` of HTML answers (#183), with a nonce per answer; see
//! [Content Security Policy](super#content-security-policy).

use std::fmt;
use std::sync::{Arc, OnceLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::state::random_bytes;

/// The path of Bails' own endpoint for the reports of violations, when the policy asks for it with
/// [`Csp::log_reports`].
pub(crate) const REPORT_PATH: &str = "/_bails/csp-report";

/// How many random bytes a nonce holds: 128 bits.
const NONCE_BYTES: usize = 16;

/// The `Content-Security-Policy` Bails sends on HTML answers (#183), set with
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

    /// The sources of `directive`, `None` when the policy does not have it.
    pub fn sources(&self, directive: Directive) -> Option<&[String]> {
        self.directives
            .iter()
            .find(|(other, _)| *other == directive)
            .map(|(_, sources)| sources.as_slice())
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
    /// `tracing` (target `bails::csp`, at `WARN`); off by default. See [Reports](super#reports).
    pub fn log_reports(mut self) -> Self {
        self.log_reports = true;
        self
    }

    /// Whether Bails' own endpoint takes the reports of violations.
    pub(crate) fn logs_reports(&self) -> bool {
        self.log_reports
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
                    .unwrap_or_default();
                self.directives.push((directive, followed));
                self.directives.len() - 1
            }
        };
        &mut self.directives[at].1
    }

    /// Writes the policy with `nonce` in `script-src` and `style-src`, and `frame-ancestors` from `ancestors`.
    ///
    /// A policy without `script-src` or `style-src`, but with `default-src`, gets them as copies of `default-src` with
    /// the nonce: what `default-src` meant for them, and the nonce too. A directive that is `'none'` gets no nonce.
    fn write(&self, out: &mut impl fmt::Write, nonce: &str, ancestors: Option<&str>) -> fmt::Result {
        let mut first = true;
        let mut directive = |out: &mut dyn fmt::Write, name: &str, sources: &[String], with_nonce: bool| {
            if !first {
                out.write_str("; ")?;
            }
            first = false;
            out.write_str(name)?;
            for source in sources {
                write!(out, " {source}")?;
            }
            let none = sources.len() == 1 && sources[0].eq_ignore_ascii_case("'none'");
            if with_nonce && !none {
                write!(out, " 'nonce-{nonce}'")?;
            }
            Ok(())
        };
        for (name, sources) in &self.directives {
            directive(out, name.as_str(), sources, name.takes_nonce())?;
            if *name == Directive::DefaultSrc {
                for implied in [Directive::ScriptSrc, Directive::StyleSrc] {
                    if self.sources(implied).is_none() {
                        directive(out, implied.as_str(), sources, true)?;
                    }
                }
            }
        }
        if let Some(ancestors) = ancestors {
            directive(out, "frame-ancestors", &[ancestors.to_owned()], false)?;
        }
        let mut uris: Vec<&str> = self.report_uris.iter().map(String::as_str).collect();
        if self.log_reports {
            uris.insert(0, REPORT_PATH);
        }
        if !uris.is_empty() {
            let uris: Vec<String> = uris.into_iter().map(str::to_owned).collect();
            directive(out, "report-uri", &uris, false)?;
        }
        Ok(())
    }

    /// The policy's value for an answer whose nonce is `nonce`, with `frame-ancestors` from `ancestors`.
    pub(crate) fn value(&self, nonce: &str, ancestors: Option<&str>) -> String {
        let mut value = String::with_capacity(256);
        self.write(&mut value, nonce, ancestors)
            .expect("a String takes what is written");
        value
    }
}

impl fmt::Display for Csp {
    /// The policy as an answer gets it, with `…` for its nonce and without `frame-ancestors`, which comes from
    /// [`Framing`](super::Framing).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, "…", None)
    }
}

/// Panics when `source` cannot be a source of `directive`.
fn check_source(directive: Directive, source: &str) {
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

/// A directive of a [`Csp`], as the policy names it: `script-src`.
///
/// `frame-ancestors` is not one: it is written from [`Framing`](super::Framing). Nor are `report-uri` and
/// `report-to`: [`Csp::report_uri`] and [`Csp::log_reports`] write the first.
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
            Self::DefaultSrc | Self::BaseUri | Self::FormAction | Self::Sandbox | Self::UpgradeInsecureRequests => &[],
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
            Csp::strict().value("abc", Some("'self'")),
            "default-src 'self'; script-src 'self' 'nonce-abc'; style-src 'self' 'nonce-abc'; \
             img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'self'"
        );
        assert_eq!(Csp::default(), Csp::strict());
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
            csp.value("n", None),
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
    fn script_and_style_src_follow_default_src_with_the_nonce_when_left_out() {
        let csp = Csp::strict()
            .remove(Directive::ScriptSrc)
            .remove(Directive::StyleSrc)
            .set(Directive::ScriptSrcElem, ["'self'"]);
        assert_eq!(
            csp.value("n", None),
            "default-src 'self'; script-src 'self' 'nonce-n'; style-src 'self' 'nonce-n'; img-src 'self' data:; \
             object-src 'none'; base-uri 'self'; script-src-elem 'self' 'nonce-n'"
        );

        let open = Csp::strict().remove(Directive::DefaultSrc).remove(Directive::StyleSrc);
        assert_eq!(
            open.value("n", None),
            "script-src 'self' 'nonce-n'; img-src 'self' data:; object-src 'none'; base-uri 'self'",
            "without default-src, styles are free"
        );

        let none = Csp::strict().set(Directive::ScriptSrc, ["'none'"]);
        assert!(
            none.value("n", None).contains("script-src 'none';"),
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
            csp.value("n", None)
                .ends_with("; report-uri /_bails/csp-report https://collector.example/csp")
        );
        assert!(!Csp::strict().to_string().contains("report-uri"));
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
