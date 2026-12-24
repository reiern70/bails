//! What a page adds to the application's Content Security Policy (#1592).

use std::sync::{Arc, OnceLock};

use super::csp::check_source;
use super::{Directive, Framing};
use crate::app::routes::MountId;

/// What a page adds to the application's [`Csp`](super::Csp) for itself, and who may frame it (#1592): the answer of
/// [`Page::policy`](crate::Page::policy). See [A page's own policy](super#a-pages-own-policy).
///
/// It is asked once, as the page is mounted, so it comes from the code, never from a request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagePolicy {
    pub(super) sources: Vec<(Directive, String)>,
    pub(super) framing: Option<Framing>,
}

impl PagePolicy {
    /// The application's policy, unchanged.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `source` to `directive` on this page, beside those the application's policies allow, as
    /// [`Csp::allow`](super::Csp::allow) does. A directive that restricts nothing in a policy, as `form-action` in the
    /// strict one, stays so. [`Directive::ChildSrc`] adds to `frame-src` and `worker-src`.
    ///
    /// # Panics
    ///
    /// As [`Csp::allow`](super::Csp::allow), and for what would restrict the page instead: `'none'`,
    /// `'strict-dynamic'`, [`Directive::RequireTrustedTypesFor`] and [`Directive::UpgradeInsecureRequests`]. A mistake
    /// of the code, found at startup.
    pub fn allow(mut self, directive: Directive, source: impl Into<String>) -> Self {
        let source = source.into();
        check_source(directive, &source);
        assert!(
            !["'none'", "'strict-dynamic'"]
                .iter()
                .any(|keyword| source.eq_ignore_ascii_case(keyword))
                && !matches!(
                    directive,
                    Directive::RequireTrustedTypesFor | Directive::UpgradeInsecureRequests
                ),
            "a page only adds to the application's policy: `{directive} {source}` would restrict it"
        );
        let directives: &[Directive] = match directive {
            // A `child-src` of its own would take the workers from the `script-src` they followed.
            Directive::ChildSrc => &[Directive::FrameSrc, Directive::WorkerSrc],
            _ => &[directive],
        };
        self.sources
            .extend(directives.iter().map(|directive| (*directive, source.clone())));
        self
    }

    /// Who may show this page in a frame, in place of the application's
    /// [`framing`](super::SecurityHeaders::framing).
    ///
    /// # Panics
    ///
    /// As [`SecurityHeaders::framing`](super::SecurityHeaders::framing).
    pub fn framing(mut self, framing: Framing) -> Self {
        framing.check();
        self.framing = Some(framing);
        self
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.framing.is_none()
    }
}

/// The pages whose policies the answer to a request follows, in the request's extensions while it is answered: the
/// one it reached, and the mounted page that shows its error (#1029).
#[derive(Clone, Debug, Default)]
pub(crate) struct AnsweredPages(Arc<[OnceLock<MountId>; 2]>);

impl AnsweredPages {
    pub(crate) fn reach(&self, page: MountId) {
        let _ = self.0[0].set(page);
    }

    pub(crate) fn show_error(&self, page: MountId) {
        let _ = self.0[1].set(page);
    }

    pub(crate) fn reached(&self) -> Option<MountId> {
        self.0[0].get().copied()
    }

    pub(crate) fn error(&self) -> Option<MountId> {
        self.0[1].get().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headers::{Csp, SecurityHeaders};

    fn policy(app: Csp, page: PagePolicy) -> String {
        let headers = SecurityHeaders::default().csp(app).with_page(&page, true);
        headers.csp.unwrap().to_string()
    }

    #[test]
    fn a_page_adds_to_what_the_directive_allowed() {
        let page = PagePolicy::new()
            .allow(Directive::FrameSrc, "https://pay.example")
            .allow(Directive::ScriptSrc, "https://pay.example")
            .allow(Directive::ObjectSrc, "https://pay.example");
        assert_eq!(
            policy(Csp::strict(), page),
            "default-src 'self'; script-src 'self' https://pay.example 'nonce-…'; style-src 'self' 'nonce-…'; \
             img-src 'self' data:; object-src https://pay.example; base-uri 'self'; \
             frame-src 'self' https://pay.example"
        );
    }

    #[test]
    fn a_directive_that_restricts_nothing_stays_so() {
        let page = PagePolicy::new()
            .allow(Directive::FormAction, "https://pay.example")
            .allow(Directive::TrustedTypes, "pay");
        assert_eq!(policy(Csp::strict(), page), Csp::strict().to_string());
    }

    #[test]
    fn child_src_keeps_what_the_workers_followed() {
        let app = Csp::strict().allow(Directive::ScriptSrc, "https://cdn.example");
        let page = PagePolicy::new().allow(Directive::ChildSrc, "https://pay.example");
        assert!(policy(app, page).ends_with(
            "; frame-src 'self' https://pay.example; worker-src 'self' https://cdn.example https://pay.example"
        ));
    }

    #[test]
    fn what_would_restrict_the_page_is_refused() {
        for (directive, source) in [
            (Directive::FrameSrc, "'none'"),
            (Directive::ScriptSrc, "'Strict-Dynamic'"),
            (Directive::ScriptSrc, "'nonce-abc'"),
            (Directive::FrameSrc, "https://a.example; script-src *"),
            (Directive::RequireTrustedTypesFor, "'script'"),
            (Directive::UpgradeInsecureRequests, "x"),
        ] {
            let allowed = std::panic::catch_unwind(|| PagePolicy::new().allow(directive, source));
            assert!(allowed.is_err(), "{directive} {source}");
        }
        let framing = Framing::Sites(vec!["https://a.example/path".into()]);
        assert!(std::panic::catch_unwind(|| PagePolicy::new().framing(framing)).is_err());
    }
}
