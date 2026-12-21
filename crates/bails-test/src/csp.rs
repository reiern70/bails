//! What the Content Security Policy of a page (#183) refuses in its markup, as a browser would: inline event handlers
//! (`onclick="…"`), `style` attributes, `javascript:` URLs, and the inline `<script>` and `<style>` elements that do not
//! carry the page's nonce. The tester checks every page and every update it gets, so a test fails where the browser
//! would refuse, without a browser.
//!
//! It checks what the markup itself says. The URLs of scripts, style sheets and images, and what scripts do once they
//! run, are the browser's tests' to check (#16).

use http::HeaderMap;
use http::header::{CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY_REPORT_ONLY};

use crate::markup;

/// The policies of an answer: those it enforces, and those it only reports.
#[derive(Clone, Debug, Default)]
pub(crate) struct Policies {
    policies: Vec<Policy>,
}

/// One policy: its header, and its directives with their sources, in lower case.
#[derive(Clone, Debug)]
struct Policy {
    header: &'static str,
    directives: Vec<(String, Vec<String>)>,
}

/// What the markup holds that a policy may refuse.
#[derive(Clone, Copy)]
enum Inline {
    Handler,
    StyleAttribute,
    JavascriptUrl,
    Script,
    Style,
}

impl Inline {
    /// The directives that govern it, the first the policy has applying.
    fn directives(self) -> &'static [&'static str] {
        match self {
            Self::Handler => &["script-src-attr", "script-src", "default-src"],
            Self::Script | Self::JavascriptUrl => &["script-src-elem", "script-src", "default-src"],
            Self::StyleAttribute => &["style-src-attr", "style-src", "default-src"],
            Self::Style => &["style-src-elem", "style-src", "default-src"],
        }
    }

    /// What the author can do instead.
    fn hint(self) -> &'static str {
        match self {
            Self::Handler => {
                "listen from a script, or let a Bails behavior send the event, instead of an on… attribute"
            }
            Self::StyleAttribute => {
                "give the element a class from a style sheet, or set its style from a script through `element.style`"
            }
            Self::JavascriptUrl => "run the script from a listener, or make it a Bails link",
            Self::Script | Self::Style => {
                "write it in a template, whose plain <script> and <style> get the page's nonce, give it \
                 `RenderContext::nonce`, or load it from a URL as a head item"
            }
        }
    }
}

impl Policies {
    /// The policies of an answer with `headers`: none when it has no `Content-Security-Policy`.
    pub(crate) fn of(headers: &HeaderMap) -> Self {
        let mut policies = Vec::new();
        for (name, header) in [
            (CONTENT_SECURITY_POLICY, "Content-Security-Policy"),
            (
                CONTENT_SECURITY_POLICY_REPORT_ONLY,
                "Content-Security-Policy-Report-Only",
            ),
        ] {
            for value in headers.get_all(name) {
                let Ok(value) = value.to_str() else {
                    continue;
                };
                // A header may hold several policies, separated by commas.
                for text in value.split(',') {
                    policies.push(Policy::parse(header, text));
                }
            }
        }
        Self { policies }
    }

    /// The nonce the policies name for the page's scripts, `'nonce-…'`.
    pub(crate) fn nonce(&self) -> Option<&str> {
        self.policies.iter().find_map(|policy| {
            policy
                .directives
                .iter()
                .flat_map(|(_, sources)| sources)
                .find_map(|source| source.strip_prefix("'nonce-")?.strip_suffix('\''))
        })
    }

    /// Checks the markup of a whole page, `html`, with its nonce `nonce`: the panic's message says what a policy
    /// refuses, where, and what to do instead.
    pub(crate) fn check_page(&self, html: &str, nonce: Option<&str>, place: &str) {
        self.check(html, nonce, true, place);
    }

    /// Checks the markup of an update of the page, `html`. Its `<script>`s never run, as the client puts it in place,
    /// and its `<style>`s are those of the page, which keeps its own: only its attributes are checked.
    pub(crate) fn check_update(&self, html: &str, place: &str) {
        self.check(html, None, false, place);
    }

    fn check(&self, html: &str, nonce: Option<&str>, page: bool, place: &str) {
        if self.policies.is_empty() {
            return;
        }
        for (name, attributes) in markup::start_tags(html) {
            let value = |wanted: &str| {
                attributes
                    .iter()
                    .find(|(attribute, _)| attribute == wanted)
                    .map(|(_, value)| markup::unescape(value))
            };
            for (attribute, raw) in &attributes {
                let what = if is_handler(attribute) {
                    Some(Inline::Handler)
                } else if attribute == "style" {
                    Some(Inline::StyleAttribute)
                } else if is_url_attribute(attribute) && is_javascript_url(&markup::unescape(raw)) {
                    Some(Inline::JavascriptUrl)
                } else {
                    None
                };
                if let Some(what) = what {
                    self.refuse(what, None, &format!("`<{name} {attribute}=\"{raw}\">`"), place);
                }
            }
            if !page {
                continue;
            }
            let inline = match name.as_str() {
                "script" if value("src").is_none() && is_script_type(value("type").as_deref()) => Inline::Script,
                "style" => Inline::Style,
                _ => continue,
            };
            let carried = value("nonce");
            let own = carried.as_deref().filter(|carried| Some(*carried) == nonce);
            self.refuse(inline, own, &format!("an inline <{name}>"), place);
        }
    }

    /// Panics when a policy refuses `what`, which carries the page's nonce when `nonce` is given.
    fn refuse(&self, what: Inline, nonce: Option<&str>, shown: &str, place: &str) {
        for policy in &self.policies {
            let Some((directive, sources)) = what
                .directives()
                .iter()
                .find_map(|wanted| policy.directives.iter().find(|(name, _)| name == wanted))
            else {
                continue;
            };
            if allows(
                sources,
                nonce,
                matches!(what, Inline::Script | Inline::JavascriptUrl | Inline::Handler),
            ) {
                continue;
            }
            let verb = if policy.header == "Content-Security-Policy" {
                "blocked"
            } else {
                "reported"
            };
            panic!(
                "{shown} in {place} is {verb} by the Content Security Policy: its {} has `{directive} {}`; {}",
                policy.header,
                sources.join(" "),
                what.hint()
            );
        }
    }
}

impl Policy {
    fn parse(header: &'static str, text: &str) -> Self {
        let mut directives: Vec<(String, Vec<String>)> = Vec::new();
        for directive in text.split(';') {
            let mut tokens = directive.split_ascii_whitespace();
            let Some(name) = tokens.next() else {
                continue;
            };
            let name = name.to_ascii_lowercase();
            // The first of a directive given twice counts.
            if directives.iter().any(|(other, _)| *other == name) {
                continue;
            }
            let sources = tokens
                .map(|token| {
                    // A nonce keeps its case; the rest of the policy is not case-sensitive.
                    if token.len() > 7 && token[..7].eq_ignore_ascii_case("'nonce-") {
                        format!("'nonce-{}", &token[7..])
                    } else {
                        token.to_ascii_lowercase()
                    }
                })
                .collect();
            directives.push((name, sources));
        }
        Self { header, directives }
    }
}

/// Whether `sources` let inline code through: its element carries a nonce they name, or they hold `'unsafe-inline'`,
/// which a nonce or a hash among them, or for scripts `'strict-dynamic'`, makes the browser ignore.
fn allows(sources: &[String], nonce: Option<&str>, script: bool) -> bool {
    if let Some(nonce) = nonce
        && sources.iter().any(|source| *source == format!("'nonce-{nonce}'"))
    {
        return true;
    }
    let ignores_unsafe_inline = sources.iter().any(|source| {
        source.starts_with("'nonce-")
            || source.starts_with("'sha256-")
            || source.starts_with("'sha384-")
            || source.starts_with("'sha512-")
            || (script && source == "'strict-dynamic'")
    });
    !ignores_unsafe_inline && sources.iter().any(|source| source == "'unsafe-inline'")
}

/// Whether `attribute` is an inline event handler: `onclick`.
fn is_handler(attribute: &str) -> bool {
    attribute.len() > 2 && attribute.starts_with("on") && attribute.bytes().all(|byte| byte.is_ascii_lowercase())
}

/// Whether `attribute` holds a URL the browser may follow or load.
fn is_url_attribute(attribute: &str) -> bool {
    matches!(attribute, "href" | "src" | "action" | "formaction" | "xlink:href")
}

/// Whether `url` is a `javascript:` URL, as the browser reads it: leading white space and controls do not count, nor
/// tabs and new lines inside the scheme.
fn is_javascript_url(url: &str) -> bool {
    let scheme: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .take(11)
        .collect();
    scheme.eq_ignore_ascii_case("javascript:")
}

/// Whether a `<script>` of `type` is a script the browser runs, or an import map or rules the policy governs too, not a block of data such as JSON.
fn is_script_type(kind: Option<&str>) -> bool {
    let Some(kind) = kind.map(|kind| kind.trim().to_ascii_lowercase()) else {
        return true;
    };
    kind.is_empty()
        || kind == "module"
        || kind == "importmap"
        || kind == "speculationrules"
        || kind.contains("javascript")
        || kind.contains("ecmascript")
        || kind.contains("jscript")
}

#[cfg(test)]
mod tests {
    use http::HeaderValue;

    use super::*;

    fn policies(value: &'static str) -> Policies {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(value));
        Policies::of(&headers)
    }

    const STRICT: &str = "default-src 'self'; script-src 'self' 'nonce-AbC+/='; style-src 'self' 'nonce-AbC+/='";

    fn refused(policies: &Policies, html: &str) -> Option<String> {
        let checked = std::panic::catch_unwind(|| policies.check_page(html, policies.nonce(), "the page"));
        checked
            .err()
            .map(|panic| panic.downcast_ref::<String>().cloned().unwrap_or_default())
    }

    #[test]
    fn the_nonce_is_read_from_the_policy() {
        assert_eq!(policies(STRICT).nonce(), Some("AbC+/="));
        assert_eq!(policies("default-src 'self'").nonce(), None);
    }

    #[test]
    fn inline_handlers_style_attributes_and_javascript_urls_are_refused() {
        let strict = policies(STRICT);
        for html in [
            "<button onclick=\"go()\">Go</button>",
            "<p style=\"color: red\">x</p>",
            "<a href=\" JavaSc\tript:go()\">x</a>",
            "<form action=\"javascript:go()\"></form>",
        ] {
            let message = refused(&strict, html).unwrap_or_else(|| panic!("{html} passes"));
            assert!(
                message.contains("is blocked by the Content Security Policy"),
                "{message}"
            );
        }
        let message = refused(&strict, "<p style=\"color: red\">x</p>").unwrap();
        assert!(message.contains("`style-src 'self' 'nonce-AbC+/='`"), "{message}");
        assert!(message.contains("element.style"), "{message}");

        let ok =
            "<p class=\"one\" data-bails-on-click=\"/x\">x</p><a href=\"/javascript:x\">y</a><details open></details>";
        assert_eq!(refused(&strict, ok), None);
        assert_eq!(
            refused(
                &policies("default-src 'self'; style-src-attr 'unsafe-inline'"),
                "<p style=\"x\">"
            ),
            None
        );
        assert!(
            refused(&policies("style-src 'unsafe-inline' 'nonce-x'"), "<p style=\"x\">").is_some(),
            "a nonce makes 'unsafe-inline' count for nothing"
        );
        assert_eq!(
            refused(&Policies::default(), "<p style=\"x\" onclick=\"y\">"),
            None,
            "no policy, no refusal"
        );
    }

    #[test]
    fn inline_scripts_and_styles_need_the_page_s_nonce() {
        let strict = policies(STRICT);
        assert_eq!(
            refused(
                &strict,
                "<script nonce=\"AbC+/=\">go()</script><style nonce=\"AbC+/=\">p {}</style>\
                 <script src=\"/a.js\"></script><script type=\"application/json\">{}</script>"
            ),
            None
        );
        for html in [
            "<script>go()</script>",
            "<script type=\"module\" nonce=\"other\">go()</script>",
            "<style>p {}</style>",
        ] {
            assert!(refused(&strict, html).is_some(), "{html}");
        }
        assert!(
            std::panic::catch_unwind(|| strict.check_update("<script>go()</script><style>p {}</style>", "x")).is_ok(),
            "an update's scripts never run"
        );

        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_SECURITY_POLICY_REPORT_ONLY,
            HeaderValue::from_static("script-src 'self'"),
        );
        let message = refused(&Policies::of(&headers), "<script>go()</script>").unwrap();
        assert!(
            message.contains("is reported by the Content Security Policy"),
            "{message}"
        );
    }
}
