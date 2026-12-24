//! Security headers (#188): what every answer of the application tells the browser about how to treat it, set once,
//! on the [`AppBuilder`](crate::AppBuilder) with [`security_headers`](crate::AppBuilder::security_headers).
//!
//! By default, [`SecurityHeaders::default`], Bails sends:
//!
//! - `X-Content-Type-Options: nosniff`, on every answer: the browser takes the type the answer says, and never runs a
//!   file it guessed is a script or a page.
//! - `Referrer-Policy: strict-origin-when-cross-origin`, on every answer: another site's requests carry only the
//!   origin, never the path or the query.
//! - `X-Frame-Options: SAMEORIGIN`, on HTML and XML answers: only the application's own pages may show its pages in a
//!   frame, so another site cannot lay them under its own to steal clicks.
//! - `Cross-Origin-Opener-Policy: same-origin`, on HTML and XML answers: a page of another site that opened the
//!   application's, or that it opened, gets no hold on its window.
//! - `Content-Security-Policy`, strict, with a nonce of its own, on HTML answers (#183): only the application's own
//!   scripts and style sheets run, and those Bails gave the answer's nonce. XML answers get it without the nonce. See
//!   [Content Security Policy](self#content-security-policy).
//! - `Strict-Transport-Security`: none, but when asked, with [`Hsts`].
//!
//! HTML answers are those whose `Content-Type` is `text/html` or `application/xhtml+xml`: pages, error pages and
//! resources that answer HTML. XML answers are those of `text/xml`, `application/xml`, `text/xsl` or a type that ends
//! in `+xml`, such as an SVG image, `image/svg+xml`: opened by itself or in a frame, it is a document that runs
//! scripts, as HTML does (#1667). Framing, the opener and the policy act on documents only. Other answers keep without
//! them, so a PDF or a PNG image a resource serves can still be shown inside another site's page, and so can an SVG
//! image in an `<img>`.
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
//! The browser sent to another site by a redirect, as
//! [`EventContext::redirect_to_site`](crate::EventContext::redirect_to_site) answers, sends it nothing at all, whatever
//! the policy (#372): the `303` carries `Referrer-Policy: no-referrer`, which the browser follows for the request it
//! makes next, and the client adds `<meta name="referrer" content="no-referrer">` to the page before it leaves for
//! another origin.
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
//! yet. A resource sets its own with [`Answer::header`](crate::Answer::header): an HTML resource with a
//! `Content-Security-Policy` of its own gets none of Bails', nor its `frame-ancestors`. Pages shown in a partner's
//! frames are [`Framing::Sites`]. A `tower` layer in front of the application sees Bails' answer, with these headers,
//! and changes them as it likes.
//!
//! # Content Security Policy
//!
//! A `Content-Security-Policy` tells the browser which scripts, style sheets, images and the like a page may load, and
//! from where. Markup an attacker slipped into a page, past the escaping, then runs nothing: its `<script>`, its
//! `onclick="…"` and its `javascript:` link are refused. [`Csp::strict`], the default, lets the pages load scripts and
//! style sheets from the application's own origin and those that carry the answer's nonce; images from the origin and
//! `data:` URLs; no plugins; and no `<base>` elsewhere. It is enforced in development too, so what a page breaks shows
//! on the developer's machine first.
//!
//! Each HTML answer gets a nonce of its own: 128 bits from the operating system's random source, in base64, made when
//! the answer needs it and never again. It is never put in a page's state, and a page's answer is not cached. Bails
//! writes it on the `<script>` and `<style>` elements it writes: the client, the scripts and style sheets the
//! components ask for with [`Head`](crate::Head), the plain `<script>` and `<style>` of a template, and the error
//! pages'. A template writes no `nonce` of its own: the macro refuses it. A component of a
//! `<script bails:id="…">` or `<style bails:id="…">` writes its element itself, with
//! [`RenderContext::nonce`](crate::RenderContext::nonce); an error page of the application's, with
//! [`ErrorPage::nonce`](crate::ErrorPage::nonce).
//!
//! An XML answer, such as an SVG image, gets the policy without a nonce, as it can hold none, and with
//! `'unsafe-inline'` in `style-src`, as SVG images carry styles of their own: under the strict policy no script written
//! in it runs.
//!
//! The policy goes on HTML and XML answers only. It governs a document, the page the browser shows; a script, a style
//! sheet, a PNG image or the JSON of an Ajax answer is no document, and the policy on it would govern nothing. An Ajax
//! answer so carries no policy and no nonce: the page keeps the policy it loaded with, and the client gives the scripts
//! and style sheets an answer brings the page's nonce, which it read from its own `<script>`. Browsers hide a page's
//! nonces once it has loaded: its elements show `nonce=""`, so a script of the page cannot read the nonce out of its
//! markup. The client's `Bails.nonce` gives it (`docs/ajax-protocol.md`, "Content Security Policy"), for a script that
//! adds elements whose URLs the application controls; never for elements made from data read out of the page or the
//! request, as that runs whatever an attacker put there.
//!
//! What the strict policy refuses, and what to do instead:
//!
//! - an inline event handler, `onclick="…"`: [`ComponentExt::on`](crate::ComponentExt::on), or a listener added by a
//!   script;
//! - a `style="…"` attribute, in a page or in the markup of an Ajax update: a class from a style sheet, or the
//!   element's `style` set by a script, as `element.style.width = …`;
//! - a `javascript:` URL: a link with a handler;
//! - `eval`, `new Function` and strings passed to `setTimeout`: plain functions;
//! - a script or style sheet of another origin: allow it, as below.
//!
//! `bails-test`'s `Tester` fails a test for a page, or an Ajax update of it, that the policy would refuse, and says
//! what to do; the browser tests fail on any violation the browser reports.
//!
//! A policy is changed with [`Csp::allow`], [`Csp::set`] and [`Csp::remove`]:
//!
//! ```
//! use bails::App;
//! use bails::headers::{Csp, Directive, SecurityHeaders};
//!
//! let app = App::builder()
//!     .security_headers(
//!         SecurityHeaders::default().csp(
//!             Csp::strict()
//!                 .allow(Directive::ScriptSrc, "https://cdn.example")
//!                 .allow(Directive::ImgSrc, "https://images.example")
//!                 .allow(Directive::ConnectSrc, "https://stats.example"),
//!         ),
//!     )
//!     .build();
//!
//! // Only what carries the answer's nonce runs: not even the application's own files.
//! const NONCE_ALONE: [&str; 0] = [];
//! let nonces = Csp::strict().set(Directive::ScriptSrc, NONCE_ALONE);
//!
//! // Without a policy, as a proxy in front sends its own.
//! let without = App::builder().security_headers(SecurityHeaders::default().csp(None)).build();
//! ```
//!
//! The strict policy has no `form-action`, on purpose: browsers hold the redirect after a submit to it too, so
//! `form-action 'self'` would stop a form posted without the client whose answer is a `303` to another site, such as a
//! payment page. An application whose forms post only to itself adds it with `allow`, or [`Csp::set`]; Bails then adds
//! to it the origins the application sends the browser to,
//! [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins), so that such a form's `303` to one of them
//! goes (#372). A `form-action` of `'none'`, or with no source, stays as it is. `connect-src` falls back to
//! `default-src 'self'`, which covers the socket's `ws:` or `wss:` URL of the same origin in current browsers (Safari
//! since 15.4); for an older Safari, `connect-src` names the `wss:` URL itself.
//!
//! `frame-ancestors` is written from [`Framing`], the setting `X-Frame-Options` is written from too: a page whose
//! framing is [`Framing::Sites`] gets `frame-ancestors 'self'` and the sites, which `X-Frame-Options` cannot say. A
//! policy that [only reports](Csp::report_only) goes as `Content-Security-Policy-Report-Only`, where browsers ignore
//! `frame-ancestors`, so the framing stays enforced: by `X-Frame-Options`, and for the sites by a
//! `Content-Security-Policy` that holds `frame-ancestors` alone.
//!
//! # A page's own policy
//!
//! A page that needs one more source, such as a partner's payment frame, adds it for itself with
//! [`Page::policy`](crate::Page::policy) (#1592), and says there who may frame it; the other pages stay strict:
//!
//! ```
//! # use bails::{Component, Page, PageContext, Result};
//! use bails::headers::{Directive, Framing, PagePolicy};
//!
//! struct PaymentPage;
//!
//! impl Page for PaymentPage {
//!     # type Params = ();
//!     # type State = ();
//!     # async fn init(_: (), _: &PageContext<'_>) -> Result<()> { Ok(()) }
//!     # fn build(_: &()) -> Box<dyn Component<()>> { unimplemented!() }
//!     fn policy() -> PagePolicy {
//!         PagePolicy::new()
//!             .allow(Directive::FrameSrc, "https://pay.example")
//!             .framing(Framing::Sites(vec!["https://portal.partner.example".into()]))
//!     }
//! }
//! ```
//!
//! It adds to each policy the application sends, the one that [only reports](SecurityHeaders::csp_report_only) too; it
//! cannot take a source away or turn a policy off, and an application without a policy stays without one. The error
//! pages of a request that reached the page follow its policy, with what the mounted page of the error adds to it for
//! itself; so does the page of an [Ajax error](crate::app::AjaxErrors::Page).
//!
//! # Reports
//!
//! Browsers send the reports of the policy's violations two ways. Firefox and Safari post each one to the URIs of the
//! policy's `report-uri`: those of [`Csp::report_uri`], and Bails' own endpoint, `/_bails/csp-report`, with
//! [`Csp::log_reports`]; below the [base path](crate::AppBuilder::base_path), `/shop/_bails/csp-report`, in
//! `report-uri` and `Reporting-Endpoints` alike (#199). Chromium browsers send them through the Reporting API (#202),
//! to the group the policy's `report-to` names, whose URL the answer's `Reporting-Endpoints` header gives: Bails'
//! endpoint as the group `bails-csp`, with [`Csp::log_reports`], or a collector of the application's in its place, with
//! [`Csp::report_to`]. They send them as `application/reports+json`, in batches of all they hold for the group, up to a
//! minute after the violation, and with the page's cookies when the URL is of its origin.
//!
//! Bails writes `report-to` and `Reporting-Endpoints` only on the answers to requests that came over HTTPS, as it
//! judges them for the cookies (see [which requests came over HTTPS](crate::https#which-requests-came-over-https)),
//! `localhost` too: Chrome sends the reports of the Reporting API to `https:` URLs alone, and, once a policy names a
//! group, no longer to `report-uri`, so over plain HTTP, on a developer's machine, a group would silence them. There the
//! policy keeps `report-uri` alone. An answer that has a `Reporting-Endpoints` of the application's keeps it, and
//! Bails adds its group in a line of its own, unless the application's names that group already; an answer with a
//! policy of the application's own gets no group of Bails'.
//!
//! A policy that only reports, with reports, tries a stricter policy on the users' browsers before it is enforced:
//! alone, as here, or beside the one that is enforced, with [`SecurityHeaders::csp_report_only`].
//!
//! ```
//! use bails::headers::{Csp, Directive, SecurityHeaders};
//!
//! let trial = SecurityHeaders::default().csp(
//!     Csp::strict()
//!         .set(Directive::ScriptSrc, ["'self'"])
//!         .report_only()
//!         .log_reports(),
//! );
//!
//! // Over HTTPS, Chromium's reports go to another service; those of `report-uri`, to Bails' log.
//! let collected = SecurityHeaders::default().csp(
//!     Csp::strict()
//!         .log_reports()
//!         .report_to("csp", "https://collector.example/reports"),
//! );
//! ```
//!
//! Bails' endpoint takes `POST`s only: of `application/csp-report`, a report of at most 8 KiB, or of
//! `application/reports+json`, a batch of at most 128 KiB, which comes whole within 10 seconds. It logs at most 20
//! reports at once and 60 a minute on each server, and ten of a batch: a body takes one before it is read, and each
//! other report of it logged one more; it drops the rest and counts them. It logs each `csp-violation` with `tracing`,
//! target `bails::csp`, at `WARN`: the page, the directive, what was blocked and where, each cut short, without
//! controls and the characters that turn text, and each URL without its query, its fragment and its user, as anyone
//! can post there and a page's URL may hold the key of its state. The reports of the other kinds of the Reporting API,
//! such as `deprecation`, `intervention` or `crash`, which browsers send only to the group `default`, are not logged.
//! It answers `204` without a body: nothing of a report is ever written back, into a page or anywhere else. The
//! endpoint answers only when the policy asks for it; without [`Csp::log_reports`], `/_bails/csp-report` is a page not
//! found.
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
//! 6797, 8.1), so a forged one changes nothing. An application with [`AppBuilder::https`](crate::AppBuilder::https)
//! judges it as its redirects to HTTPS do (#184): the forwarded protocol is then read only from the proxies it trusts,
//! and the header is sent unless its configured host is `localhost`; see [which requests came over
//! HTTPS](crate::https#which-requests-came-over-https). It is never sent to `localhost` or a name under it, such as
//! `app.localhost`, so a developer's machine is not held to HTTPS for months. The name read is the one the browser
//! asked for: the `Host` with TLS ended by the server, or the proxy's `Forwarded: host=` or `X-Forwarded-Host`. A proxy
//! that sends its own name in `Host`, such as `localhost:3000`, does not stop the header.

mod csp;
mod page;

use std::fmt;
use std::time::Duration;

use http::header::{
    CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY_REPORT_ONLY, CONTENT_TYPE, FORWARDED, HOST, REFERRER_POLICY,
    STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use http::uri::Scheme;
use http::{HeaderMap, HeaderName, HeaderValue, Request, Uri};

pub use csp::{Csp, Directive};
pub(crate) use csp::{CspNonce, REPORT_PATH};
pub(crate) use page::AnsweredPages;
pub use page::PagePolicy;

/// The `Reporting-Endpoints` header (#202): the groups of the Reporting API, each with its URL.
const REPORTING_ENDPOINTS: HeaderName = HeaderName::from_static("reporting-endpoints");

/// The response header `Cross-Origin-Opener-Policy`.
const CROSS_ORIGIN_OPENER_POLICY: HeaderName = HeaderName::from_static("cross-origin-opener-policy");

/// The response header `Cross-Origin-Embedder-Policy`.
const CROSS_ORIGIN_EMBEDDER_POLICY: HeaderName = HeaderName::from_static("cross-origin-embedder-policy");

/// The response header `Cross-Origin-Embedder-Policy-Report-Only`.
const CROSS_ORIGIN_EMBEDDER_POLICY_REPORT_ONLY: HeaderName =
    HeaderName::from_static("cross-origin-embedder-policy-report-only");

/// The request header `X-Forwarded-Proto`, with which a proxy says how the browser reached it.
const X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");

/// The request header `X-Forwarded-Host`, with which a proxy says the name the browser asked for.
const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");

/// The least `max-age` the HSTS preload list takes: a year.
const PRELOAD_MAX_AGE: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// The security headers the application sends on its answers (#188); see the [module](self) for what each does.
///
/// [`SecurityHeaders::default`] sends `X-Content-Type-Options`, `Referrer-Policy`, `X-Frame-Options`,
/// `Cross-Origin-Opener-Policy` and the strict `Content-Security-Policy`, and no `Strict-Transport-Security`;
/// [`SecurityHeaders::none`] sends none of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityHeaders {
    nosniff: bool,
    referrer_policy: Option<ReferrerPolicy>,
    /// Who may show the pages in a frame: the one setting `X-Frame-Options` and the `frame-ancestors` of the
    /// `Content-Security-Policy` are written from (#183).
    framing: Option<Framing>,
    opener_policy: Option<OpenerPolicy>,
    embedder_policy: Option<EmbedderPolicy>,
    /// The embedder policy browsers report the breaches of, and do not enforce.
    embedder_trial: Option<EmbedderPolicy>,
    hsts: Option<Hsts>,
    csp: Option<Csp>,
    /// The policy that only reports, beside `csp` (#1132).
    csp_trial: Option<Csp>,
}

impl Default for SecurityHeaders {
    /// `X-Content-Type-Options: nosniff` and `Referrer-Policy: strict-origin-when-cross-origin` on every answer, and
    /// `X-Frame-Options: SAMEORIGIN`, `Cross-Origin-Opener-Policy: same-origin` and the strict
    /// `Content-Security-Policy` ([`Csp::strict`]) on HTML and XML answers; no HSTS.
    fn default() -> Self {
        Self {
            nosniff: true,
            referrer_policy: Some(ReferrerPolicy::StrictOriginWhenCrossOrigin),
            framing: Some(Framing::SameOrigin),
            opener_policy: Some(OpenerPolicy::SameOrigin),
            embedder_policy: None,
            embedder_trial: None,
            hsts: None,
            csp: Some(Csp::strict()),
            csp_trial: None,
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
            embedder_policy: None,
            embedder_trial: None,
            hsts: None,
            csp: None,
            csp_trial: None,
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
    ///
    /// # Panics
    ///
    /// When a site of [`Framing::Sites`] is not an origin, `https://partner.example` (see there): a mistake of the
    /// code, found at startup.
    pub fn framing(mut self, framing: impl Into<Option<Framing>>) -> Self {
        let framing = framing.into();
        if let Some(framing) = &framing {
            framing.check();
        }
        self.framing = framing;
        self
    }

    /// The `Cross-Origin-Opener-Policy` of HTML and XML answers, or none with `None`; [`OpenerPolicy::SameOrigin`] by
    /// default.
    pub fn opener_policy(mut self, policy: impl Into<Option<OpenerPolicy>>) -> Self {
        self.opener_policy = policy.into();
        self
    }

    /// The `Cross-Origin-Embedder-Policy` of every answer (#1131), as a worker's script needs it too, or none with
    /// `None`, as by default. With [`OpenerPolicy::SameOrigin`], it isolates the pages from other sites', which some
    /// features of browsers ask for, as `SharedArrayBuffer`.
    pub fn embedder_policy(mut self, policy: impl Into<Option<EmbedderPolicy>>) -> Self {
        self.embedder_policy = policy.into();
        self
    }

    /// The `Cross-Origin-Embedder-Policy-Report-Only` of every answer, beside the enforced one, or none with `None`, as
    /// by default: browsers report what `policy` would block, and block nothing.
    pub fn embedder_policy_report_only(mut self, policy: impl Into<Option<EmbedderPolicy>>) -> Self {
        self.embedder_trial = policy.into();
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

    /// The `Content-Security-Policy` of HTML and XML answers, or none with `None`; [`Csp::strict`] by default. See
    /// [Content Security Policy](self#content-security-policy).
    pub fn csp(mut self, csp: impl Into<Option<Csp>>) -> Self {
        self.csp = csp.into();
        self
    }

    /// A second policy for the HTML and XML answers, sent as `Content-Security-Policy-Report-Only` beside
    /// [`csp`](Self::csp) (#1132), or none with `None`, the default: a stricter policy is tried while the current one
    /// protects the pages. It only reports, as with [`Csp::report_only`], has the answer's nonce, and its own report
    /// URLs. A group of `report-to` that both policies name has the URL the enforced one gives it.
    ///
    /// ```
    /// use bails::headers::{Csp, Directive, SecurityHeaders};
    ///
    /// let headers = SecurityHeaders::default().csp_report_only(
    ///     Csp::strict().set(Directive::ImgSrc, ["'self'"]).log_reports(),
    /// );
    /// ```
    pub fn csp_report_only(mut self, csp: impl Into<Option<Csp>>) -> Self {
        self.csp_trial = csp.into().map(Csp::report_only);
        self
    }

    /// Writes the URLs of Bails' own the headers name below the application's base path `base` (#199): the reports of
    /// the Content Security Policy.
    pub(crate) fn under(&mut self, base: &crate::app::base::BasePath) {
        for csp in self.csp.iter_mut().chain(&mut self.csp_trial) {
            csp.under(base);
        }
    }

    /// Lets the forms reach the other sites of `origins` the browser may be sent to (#372), when the policy has a
    /// `form-action`: see [`Csp`'s](Csp::allow_form_targets).
    pub(crate) fn allow_form_targets(&mut self, origins: &[String]) {
        for csp in self.csp.iter_mut().chain(&mut self.csp_trial) {
            csp.allow_form_targets(origins);
        }
    }

    /// The headers with what `page` adds to the policies (#1592), and, when it is `framed`, its framing.
    pub(crate) fn with_page(mut self, page: &PagePolicy, framed: bool) -> Self {
        for csp in self.csp.iter_mut().chain(&mut self.csp_trial) {
            for (directive, source) in &page.sources {
                csp.add(*directive, source);
            }
        }
        if framed && let Some(framing) = &page.framing {
            self.framing = Some(framing.clone());
        }
        self
    }

    /// The policies of HTML and XML answers, the one that only reports beside the other last.
    pub(crate) fn policies(&self) -> impl Iterator<Item = &Csp> {
        self.csp.iter().chain(&self.csp_trial)
    }

    /// The `Strict-Transport-Security` value for the answer to `request`: the application's, when the request came over
    /// HTTPS to another host than `localhost`; read before the request is answered.
    pub(crate) fn transport<B>(&self, request: &Request<B>) -> Option<HeaderValue> {
        let hsts = self.hsts.as_ref()?;
        let host = secure_host(request)?;
        (!is_localhost(host.as_deref())).then(|| hsts.value())
    }

    /// The `Strict-Transport-Security` value for an answer to a request that came over HTTPS to another host than
    /// `localhost`, which `secure` says, as the application's [`Https`](crate::https::Https) judges it (#184).
    pub(crate) fn transport_if(&self, secure: bool) -> Option<HeaderValue> {
        secure.then(|| self.hsts.as_ref().map(|hsts| hsts.value())).flatten()
    }

    /// Adds the headers to the answer of `headers`, but those it has already; with `transport`, the
    /// `Strict-Transport-Security` of [`transport`](Self::transport), and with `nonce`, the answer's, which its
    /// `Content-Security-Policy` names. The policy names its group of `report-to`, with `Reporting-Endpoints`, only
    /// on an answer to a request that came `over_https` (#202).
    pub(crate) fn apply(
        &self,
        headers: &mut HeaderMap,
        transport: Option<HeaderValue>,
        nonce: Option<&CspNonce>,
        over_https: bool,
    ) {
        if self.nosniff {
            add(headers, X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        }
        if let Some(policy) = self.referrer_policy {
            add(headers, REFERRER_POLICY, HeaderValue::from_static(policy.as_str()));
        }
        for (name, policy) in [
            (CROSS_ORIGIN_EMBEDDER_POLICY, self.embedder_policy),
            (CROSS_ORIGIN_EMBEDDER_POLICY_REPORT_ONLY, self.embedder_trial),
        ] {
            if let Some(policy) = policy {
                add(headers, name, HeaderValue::from_static(policy.as_str()));
            }
        }
        if let Some(transport) = transport {
            add(headers, STRICT_TRANSPORT_SECURITY, transport);
        }
        let nonce = match document(headers) {
            Some(Markup::Html) => nonce.map(|nonce| Some(nonce.value())),
            Some(Markup::Xml) => Some(None),
            None => return,
        };
        // The `frame-ancestors` of the Content-Security-Policy is written from the same setting (#183); this header
        // stays for the browsers that do not know it.
        if let Some(framing) = &self.framing {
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
        self.apply_csp(headers, nonce, over_https);
    }

    /// Adds the `Content-Security-Policy` to an HTML or XML answer, with `frame-ancestors` and `nonce`, which holds
    /// `None` for one of XML, and is `None` for an HTML answer without any; or, report-only, its
    /// `Content-Security-Policy-Report-Only`. The framing stays enforced: when no enforced policy carries
    /// `frame-ancestors` and the pages may be framed by other [sites](Framing::Sites), which `X-Frame-Options` cannot
    /// name, an enforced policy holds `frame-ancestors` alone. Over HTTPS, a policy Bails wrote with a group of
    /// `report-to` gets the group's `Reporting-Endpoints` too.
    fn apply_csp(&self, headers: &mut HeaderMap, nonce: Option<Option<&str>>, over_https: bool) {
        let ancestors = self.framing.as_ref().map(Framing::ancestors);
        let enforced = self.csp.as_ref().filter(|csp| !csp.is_report_only());
        let mut written = Vec::new();
        if !headers.contains_key(CONTENT_SECURITY_POLICY) {
            let value = match (enforced, nonce) {
                (Some(csp), Some(nonce)) => {
                    written.push(csp);
                    Some(csp.value(nonce, ancestors.as_deref(), over_https))
                }
                _ => match (&self.framing, ancestors) {
                    (Some(Framing::Sites(_)), Some(ancestors)) => Some(format!("frame-ancestors {ancestors}")),
                    _ => None,
                },
            };
            if let Some(value) = value {
                headers.insert(CONTENT_SECURITY_POLICY, policy_value(value));
            }
        }
        if let Some(nonce) = nonce
            && !headers.contains_key(CONTENT_SECURITY_POLICY_REPORT_ONLY)
        {
            for csp in self.policies().filter(|csp| csp.is_report_only()) {
                headers.append(
                    CONTENT_SECURITY_POLICY_REPORT_ONLY,
                    policy_value(csp.value(nonce, None, over_https)),
                );
                written.push(csp);
            }
        }
        if !over_https {
            return;
        }
        for (group, url) in written.into_iter().filter_map(Csp::endpoint) {
            if names_group(headers, group) {
                continue;
            }
            // A line of its own, after the application's: the lines of a dictionary are read as one (RFC 9651, 3.2).
            headers.append(
                REPORTING_ENDPOINTS,
                HeaderValue::try_from(format!("{group}=\"{url}\"")).expect("a group and its URL are ASCII tokens"),
            );
        }
    }
}

/// Whether the `Reporting-Endpoints` of `headers`, the application's own, name `group` already: the application's URL
/// for it then stands. Reads the keys of the dictionary's members, past their strings, which may hold `,` and `=`.
fn names_group(headers: &HeaderMap, group: &str) -> bool {
    headers.get_all(REPORTING_ENDPOINTS).iter().any(|value| {
        let mut keys = Vec::new();
        let (mut key, mut at_key, mut quoted, mut escaped) = (String::new(), true, false, false);
        for byte in value.as_bytes() {
            match (quoted, escaped, *byte) {
                (true, true, _) => escaped = false,
                (true, false, b'\\') => escaped = true,
                (true, false, b'"') => quoted = false,
                (true, false, _) => {}
                (false, _, b'"') => quoted = true,
                (false, _, b',') => {
                    keys.push(std::mem::take(&mut key));
                    at_key = true;
                }
                (false, _, b'=' | b';') => at_key = false,
                (false, _, byte) if at_key => key.push(char::from(byte)),
                _ => {}
            }
        }
        keys.push(key);
        keys.iter().any(|key| key.trim() == group)
    })
}

/// A policy as a header's value: ASCII, as its sources and sites were checked to be.
fn policy_value(value: String) -> HeaderValue {
    HeaderValue::try_from(value).expect("a policy is ASCII")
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
/// One setting gives both headers that say it: `X-Frame-Options`, and the `frame-ancestors` of the
/// `Content-Security-Policy` (#183): `'self'` for [`SameOrigin`](Self::SameOrigin), `'none'` for [`Deny`](Self::Deny),
/// and `'self'` with the sites for [`Sites`](Self::Sites). Browsers that know `frame-ancestors` follow it and ignore
/// `X-Frame-Options`.
///
/// ```
/// use bails::App;
/// use bails::headers::{Framing, SecurityHeaders};
///
/// // The partner's portal shows the application's pages in a frame.
/// let app = App::builder()
///     .security_headers(
///         SecurityHeaders::default().framing(Framing::Sites(vec!["https://portal.partner.example".into()])),
///     )
///     .build();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Framing {
    /// Only the application's own pages, the default: `X-Frame-Options: SAMEORIGIN`, `frame-ancestors 'self'`.
    SameOrigin,
    /// No page at all, the application's own neither: `X-Frame-Options: DENY`, `frame-ancestors 'none'`.
    Deny,
    /// The application's own pages, and those of these sites: `frame-ancestors 'self' https://partner.example`. Each
    /// site is an origin: `http` or `https`, `://`, the host, which may start with `*.` for every name under it, and a
    /// port or `:*` if need be; no path.
    ///
    /// Only `frame-ancestors` can name other sites, so it is sent enforced even when the policy is
    /// [report-only](Csp::report_only) or [off](SecurityHeaders::csp), as `Content-Security-Policy: frame-ancestors …`
    /// alone. `X-Frame-Options: SAMEORIGIN` stays for the old browsers that do not know `frame-ancestors`.
    Sites(Vec<String>),
}

impl Framing {
    /// Panics when a site of [`Sites`](Self::Sites) is not an origin.
    fn check(&self) {
        let Self::Sites(sites) = self else {
            return;
        };
        for site in sites {
            assert!(
                is_site(site),
                "`{site}` is not a site that may frame the pages: write its origin, `https://partner.example`, with a \
                 port or `*.` before the host if need be, and no path"
            );
        }
    }

    fn frame_options(&self) -> &'static str {
        match self {
            Self::SameOrigin | Self::Sites(_) => "SAMEORIGIN",
            Self::Deny => "DENY",
        }
    }

    /// The sources of `frame-ancestors`: `'self'`.
    fn ancestors(&self) -> String {
        match self {
            Self::SameOrigin => "'self'".to_owned(),
            Self::Deny => "'none'".to_owned(),
            Self::Sites(sites) => {
                let mut ancestors = "'self'".to_owned();
                for site in sites {
                    ancestors.push(' ');
                    ancestors.push_str(site);
                }
                ancestors
            }
        }
    }
}

/// Whether `site` is an origin [`Framing::Sites`] takes: `https://partner.example`, `https://*.partner.example`,
/// `http://partner.example:8080` or `https://partner.example:*`, in ASCII.
fn is_site(site: &str) -> bool {
    let Some(rest) = site.strip_prefix("https://").or_else(|| site.strip_prefix("http://")) else {
        return false;
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    let port_ok = port.is_none_or(|port| {
        port == "*" || (!port.is_empty() && port.len() <= 5 && port.bytes().all(|byte| byte.is_ascii_digit()))
    });
    let host = host.strip_prefix("*.").unwrap_or(host);
    let label_ok = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    port_ok && host.split('.').all(label_ok)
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

/// Which resources of other origins a page may load: the `Cross-Origin-Embedder-Policy` header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EmbedderPolicy {
    /// `require-corp`: only those that allow it, by CORS or with a `Cross-Origin-Resource-Policy`.
    RequireCorp,
    /// `credentialless`: those that do not allow it too, asked for without cookies.
    Credentialless,
}

impl EmbedderPolicy {
    /// The header's value: `require-corp`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RequireCorp => "require-corp",
            Self::Credentialless => "credentialless",
        }
    }
}

impl fmt::Display for EmbedderPolicy {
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

/// What a document that can run scripts is written in.
enum Markup {
    Html,
    Xml,
}

/// The markup of the answer of `headers`, by its `Content-Type`; `None` when a browser runs no script of it.
fn document(headers: &HeaderMap) -> Option<Markup> {
    let kind = headers.get(CONTENT_TYPE)?.to_str().ok()?.split(';').next()?.trim();
    match kind.to_ascii_lowercase().as_str() {
        "text/html" | "application/xhtml+xml" => Some(Markup::Html),
        "text/xml" | "application/xml" | "text/xsl" => Some(Markup::Xml),
        kind if kind.ends_with("+xml") => Some(Markup::Xml),
        _ => None,
    }
}

/// The host the browser asked for, when `request` came over HTTPS: `Some(None)` when it is not known, and `None` when
/// the request came over plain HTTP. With TLS ended by the server, the URI or `Host` names it; with TLS ended by a
/// proxy, only the proxy's headers do, as its `Host` may be the proxy's own name for the application.
fn secure_host<B>(request: &Request<B>) -> Option<Option<String>> {
    secure_host_of(request.uri(), request.headers())
}

/// Whether the request of `parts` came over HTTPS: as the application's [`Https`](crate::https::Https) judged it, when
/// it has one (#184); else as [`SecurityHeaders`] judges it for `Strict-Transport-Security`, from the URI's scheme or
/// the proxy's `Forwarded: proto=` or `X-Forwarded-Proto`. The cookie of a download's outcome is `Secure` only then
/// (#179), so it reaches a page served over plain HTTP in development; and the policy names its group of `report-to`
/// only then (#202).
pub(crate) fn is_https(parts: &http::request::Parts) -> bool {
    over_https(&parts.extensions, &parts.uri, &parts.headers)
}

/// [`is_https`], of a request's `extensions`, `uri` and `headers`.
pub(crate) fn over_https(extensions: &http::Extensions, uri: &Uri, headers: &HeaderMap) -> bool {
    match extensions.get::<crate::https::OverHttps>() {
        Some(over) => over.0,
        None => secure_host_of(uri, headers).is_some(),
    }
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
pub(crate) fn is_localhost(host: Option<&str>) -> bool {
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
    fn the_embedder_policy_goes_on_every_answer_when_asked() {
        let mut default = HeaderMap::new();
        SecurityHeaders::default().apply(&mut default, None, None, false);
        assert!(!default.contains_key(CROSS_ORIGIN_EMBEDDER_POLICY));
        assert!(!default.contains_key(CROSS_ORIGIN_EMBEDDER_POLICY_REPORT_ONLY));

        let isolated = SecurityHeaders::default()
            .embedder_policy(EmbedderPolicy::Credentialless)
            .embedder_policy_report_only(EmbedderPolicy::RequireCorp);
        for kind in ["text/html; charset=utf-8", "text/javascript"] {
            let mut headers = HeaderMap::new();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
            isolated.apply(&mut headers, None, None, false);
            assert_eq!(headers[CROSS_ORIGIN_EMBEDDER_POLICY], "credentialless");
            assert_eq!(headers[CROSS_ORIGIN_EMBEDDER_POLICY_REPORT_ONLY], "require-corp");
        }

        let mut own = HeaderMap::new();
        own.insert(CROSS_ORIGIN_EMBEDDER_POLICY, HeaderValue::from_static("unsafe-none"));
        isolated.apply(&mut own, None, None, false);
        assert_eq!(own[CROSS_ORIGIN_EMBEDDER_POLICY], "unsafe-none");

        let mut off = HeaderMap::new();
        isolated
            .embedder_policy(None)
            .embedder_policy_report_only(None)
            .apply(&mut off, None, None, false);
        assert!(!off.contains_key(CROSS_ORIGIN_EMBEDDER_POLICY));
        assert!(!off.contains_key(CROSS_ORIGIN_EMBEDDER_POLICY_REPORT_ONLY));
    }

    #[test]
    fn the_app_s_own_headers_win_and_framing_goes_on_html_only() {
        let mut html = HeaderMap::new();
        html.insert(CONTENT_TYPE, HeaderValue::from_static("Text/HTML; charset=utf-8"));
        html.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        let nonce = CspNonce::default();
        SecurityHeaders::default().apply(&mut html, None, Some(&nonce), false);
        assert_eq!(html[REFERRER_POLICY], "no-referrer");
        assert_eq!(html[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(html[X_FRAME_OPTIONS], "SAMEORIGIN");
        assert_eq!(html[CROSS_ORIGIN_OPENER_POLICY], "same-origin");
        assert!(!html.contains_key(STRICT_TRANSPORT_SECURITY));

        let mut pdf = HeaderMap::new();
        pdf.insert(CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
        SecurityHeaders::default().apply(
            &mut pdf,
            Some(HeaderValue::from_static("max-age=60")),
            Some(&nonce),
            false,
        );
        assert_eq!(pdf[REFERRER_POLICY], "strict-origin-when-cross-origin");
        assert_eq!(pdf[STRICT_TRANSPORT_SECURITY], "max-age=60");
        assert!(!pdf.contains_key(X_FRAME_OPTIONS));
        assert!(!pdf.contains_key(CROSS_ORIGIN_OPENER_POLICY));
        assert!(!pdf.contains_key(CONTENT_SECURITY_POLICY));

        let mut none = html.clone();
        none.remove(X_FRAME_OPTIONS);
        none.remove(CROSS_ORIGIN_OPENER_POLICY);
        none.remove(X_CONTENT_TYPE_OPTIONS);
        none.remove(CONTENT_SECURITY_POLICY);
        SecurityHeaders::none().apply(&mut none, None, None, false);
        assert_eq!(none.len(), 2, "{none:?}");
    }

    fn html() -> HeaderMap {
        let mut html = HeaderMap::new();
        html.insert(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
        html
    }

    #[test]
    fn html_answers_get_the_strict_policy_with_their_nonce_and_framing() {
        let nonce = CspNonce::default();
        let mut headers = html();
        SecurityHeaders::default().apply(&mut headers, None, Some(&nonce), false);
        let n = nonce.value();
        assert_eq!(
            headers[CONTENT_SECURITY_POLICY],
            format!(
                "default-src 'self'; script-src 'self' 'nonce-{n}'; style-src 'self' 'nonce-{n}'; \
                 img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'self'"
            )
            .as_str()
        );
        assert!(!headers.contains_key(CONTENT_SECURITY_POLICY_REPORT_ONLY));

        let mut deny = html();
        SecurityHeaders::default()
            .framing(Framing::Deny)
            .apply(&mut deny, None, Some(&nonce), false);
        assert!(
            deny[CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .ends_with("; frame-ancestors 'none'")
        );
        assert_eq!(deny[X_FRAME_OPTIONS], "DENY");

        let mut anyone = html();
        SecurityHeaders::default()
            .framing(None)
            .apply(&mut anyone, None, Some(&nonce), false);
        assert!(
            !anyone[CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("frame-ancestors")
        );
        assert!(!anyone.contains_key(X_FRAME_OPTIONS));
    }

    #[test]
    fn xml_answers_get_the_policy_without_a_nonce_and_the_framing() {
        let nonce = CspNonce::default();
        for kind in [
            "image/svg+xml",
            "Image/SVG+XML; charset=utf-8",
            "application/xml",
            "text/xml",
            "text/xsl",
            "application/rss+xml",
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
            SecurityHeaders::default().apply(&mut headers, None, Some(&nonce), false);
            assert_eq!(headers[X_FRAME_OPTIONS], "SAMEORIGIN", "{kind}");
            assert_eq!(headers[CROSS_ORIGIN_OPENER_POLICY], "same-origin", "{kind}");
            assert_eq!(
                headers[CONTENT_SECURITY_POLICY],
                "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                 object-src 'none'; base-uri 'self'; frame-ancestors 'self'",
                "{kind}"
            );
        }

        let mut own = HeaderMap::new();
        own.insert(CONTENT_TYPE, HeaderValue::from_static("image/svg+xml"));
        own.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox"));
        SecurityHeaders::default().apply(&mut own, None, Some(&nonce), false);
        assert_eq!(own[CONTENT_SECURITY_POLICY], "sandbox");
    }

    #[test]
    fn the_app_s_own_policy_wins() {
        let nonce = CspNonce::default();
        let mut headers = html();
        headers.insert(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("frame-ancestors https://partner.example"),
        );
        SecurityHeaders::default().apply(&mut headers, None, Some(&nonce), false);
        assert_eq!(
            headers.get_all(CONTENT_SECURITY_POLICY).iter().count(),
            1,
            "{headers:?}"
        );
        assert_eq!(
            headers[CONTENT_SECURITY_POLICY],
            "frame-ancestors https://partner.example"
        );
    }

    #[test]
    fn a_report_only_policy_keeps_the_framing_enforced() {
        let nonce = CspNonce::default();
        let report_only = SecurityHeaders::default().csp(Csp::strict().report_only().log_reports());
        let mut headers = html();
        report_only.apply(&mut headers, None, Some(&nonce), false);
        let value = headers[CONTENT_SECURITY_POLICY_REPORT_ONLY].to_str().unwrap();
        assert!(
            value.starts_with("default-src 'self'; script-src 'self' 'nonce-"),
            "{value}"
        );
        assert!(
            value.ends_with("; base-uri 'self'; report-uri /_bails/csp-report"),
            "{value}"
        );
        assert!(!headers.contains_key(CONTENT_SECURITY_POLICY), "XFO says it");
        assert_eq!(headers[X_FRAME_OPTIONS], "SAMEORIGIN");

        let sites = Framing::Sites(vec![
            "https://portal.partner.example".into(),
            "https://*.shop.example:8443".into(),
        ]);
        for headers_of in [
            report_only.framing(sites.clone()),
            SecurityHeaders::default().csp(None).framing(sites),
        ] {
            let mut headers = html();
            headers_of.apply(&mut headers, None, Some(&nonce), false);
            assert_eq!(
                headers[CONTENT_SECURITY_POLICY],
                "frame-ancestors 'self' https://portal.partner.example https://*.shop.example:8443"
            );
            assert_eq!(headers[X_FRAME_OPTIONS], "SAMEORIGIN");
        }

        let mut off = html();
        SecurityHeaders::default().csp(None).apply(&mut off, None, None, false);
        assert!(!off.contains_key(CONTENT_SECURITY_POLICY));
        assert!(!off.contains_key(CONTENT_SECURITY_POLICY_REPORT_ONLY));
    }

    #[test]
    fn a_second_policy_reports_beside_the_enforced_one() {
        let nonce = CspNonce::default();
        let both = SecurityHeaders::default()
            .csp(Csp::strict().log_reports())
            .csp_report_only(
                Csp::strict()
                    .remove(Directive::ImgSrc)
                    .report_to("trial", "https://collector.example/r"),
            );
        let mut headers = html();
        both.apply(&mut headers, None, Some(&nonce), true);
        let enforced = headers[CONTENT_SECURITY_POLICY].to_str().unwrap();
        let trial = headers[CONTENT_SECURITY_POLICY_REPORT_ONLY].to_str().unwrap();
        let named = format!("'nonce-{}'", nonce.value());
        assert!(
            enforced.contains(&named) && trial.contains(&named),
            "{enforced}\n{trial}"
        );
        assert!(
            enforced.contains("img-src") && enforced.ends_with("; report-to bails-csp"),
            "{enforced}"
        );
        assert!(
            !trial.contains("img-src") && !trial.contains("frame-ancestors"),
            "{trial}"
        );
        assert!(trial.ends_with("; report-to trial"), "{trial}");
        let endpoints: Vec<_> = headers.get_all(REPORTING_ENDPOINTS).iter().collect();
        assert_eq!(
            endpoints,
            [
                "bails-csp=\"/_bails/csp-report\"",
                "trial=\"https://collector.example/r\""
            ]
        );

        // Both with Bails' own endpoint: one group.
        let mut logged = html();
        SecurityHeaders::default()
            .csp(Csp::strict().log_reports())
            .csp_report_only(Csp::strict().log_reports())
            .apply(&mut logged, None, Some(&nonce), true);
        assert_eq!(logged.get_all(REPORTING_ENDPOINTS).iter().count(), 1);

        // The application's own stands.
        let mut own = html();
        own.insert(
            CONTENT_SECURITY_POLICY_REPORT_ONLY,
            HeaderValue::from_static("default-src 'none'"),
        );
        both.apply(&mut own, None, Some(&nonce), false);
        assert_eq!(own.get_all(CONTENT_SECURITY_POLICY_REPORT_ONLY).iter().count(), 1);
        assert_eq!(own[CONTENT_SECURITY_POLICY_REPORT_ONLY], "default-src 'none'");
        assert!(own.contains_key(CONTENT_SECURITY_POLICY));
    }

    #[test]
    fn over_https_the_policy_s_group_goes_with_its_reporting_endpoints() {
        let nonce = CspNonce::default();
        let logged = SecurityHeaders::default().csp(Csp::strict().log_reports());
        let mut plain = html();
        logged.apply(&mut plain, None, Some(&nonce), false);
        assert!(
            plain[CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .ends_with("; frame-ancestors 'self'; report-uri /_bails/csp-report")
        );
        assert!(
            !plain.contains_key(REPORTING_ENDPOINTS),
            "browsers send no reports to http: URLs"
        );

        let mut secure = html();
        logged.apply(&mut secure, None, Some(&nonce), true);
        assert!(
            secure[CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .ends_with("; frame-ancestors 'self'; report-uri /_bails/csp-report; report-to bails-csp")
        );
        assert_eq!(secure[REPORTING_ENDPOINTS], "bails-csp=\"/_bails/csp-report\"");

        let trial = SecurityHeaders::default().csp(
            Csp::strict()
                .report_only()
                .report_to("csp", "https://collector.example/r?a=1"),
        );
        let mut reported = html();
        trial.apply(&mut reported, None, Some(&nonce), true);
        assert!(
            reported[CONTENT_SECURITY_POLICY_REPORT_ONLY]
                .to_str()
                .unwrap()
                .ends_with("; base-uri 'self'; report-to csp")
        );
        assert_eq!(reported[REPORTING_ENDPOINTS], "csp=\"https://collector.example/r?a=1\"");

        let mut pdf = HeaderMap::new();
        pdf.insert(CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
        logged.apply(&mut pdf, None, Some(&nonce), true);
        assert!(!pdf.contains_key(REPORTING_ENDPOINTS), "on HTML answers only");

        let mut without = html();
        SecurityHeaders::default().apply(&mut without, None, Some(&nonce), true);
        assert!(!without.contains_key(REPORTING_ENDPOINTS), "no group, no endpoints");
    }

    #[test]
    fn the_app_s_own_reporting_endpoints_stay_and_bails_adds_its_group_in_a_line_of_its_own() {
        let nonce = CspNonce::default();
        let logged = SecurityHeaders::default().csp(Csp::strict().log_reports());

        let mut others = html();
        others.insert(
            REPORTING_ENDPOINTS,
            HeaderValue::from_static("default=\"https://errors.example/r?x=bails-csp,y\", nel=\"/nel\""),
        );
        logged.apply(&mut others, None, Some(&nonce), true);
        let lines: Vec<_> = others.get_all(REPORTING_ENDPOINTS).iter().collect();
        assert_eq!(
            lines,
            [
                "default=\"https://errors.example/r?x=bails-csp,y\", nel=\"/nel\"",
                "bails-csp=\"/_bails/csp-report\""
            ]
        );

        let mut own = html();
        own.insert(
            REPORTING_ENDPOINTS,
            HeaderValue::from_static("default=\"/errors\", bails-csp=\"https://collector.example/csp\""),
        );
        logged.apply(&mut own, None, Some(&nonce), true);
        assert_eq!(
            own.get_all(REPORTING_ENDPOINTS).iter().count(),
            1,
            "the application's URL for the group stands"
        );

        let mut policy = html();
        policy.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'self'"));
        logged.apply(&mut policy, None, Some(&nonce), true);
        assert!(
            !policy.contains_key(REPORTING_ENDPOINTS),
            "the application's own policy names no group of Bails'"
        );
    }

    #[test]
    fn the_keys_of_reporting_endpoints_are_read_past_their_strings() {
        let named = |value: &'static str, group: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(REPORTING_ENDPOINTS, HeaderValue::from_static(value));
            names_group(&headers, group)
        };
        assert!(named("bails-csp=\"/r\"", "bails-csp"));
        assert!(named("a=\"/a\";p=1, bails-csp=\"/r\"", "bails-csp"));
        assert!(named(" a = \"/a\" ,bails-csp=\"/r\"", "bails-csp"));
        assert!(!named("a=\"/a?bails-csp=1\"", "bails-csp"));
        assert!(!named("a=\"/a,bails-csp=1\"", "bails-csp"));
        assert!(
            !named("a=\"/a\\\",bails-csp=1\"", "bails-csp"),
            "an escaped quote stays in the string"
        );
        assert!(!named("a=\"/a\";bails-csp=1", "bails-csp"), "a parameter is no key");
        assert!(!named("bails-csp-2=\"/r\"", "bails-csp"));
    }

    #[test]
    fn the_sites_that_may_frame_the_pages_are_origins() {
        for site in [
            "https://partner.example",
            "http://partner.example:8080",
            "https://*.partner.example",
            "https://partner.example:*",
            "https://localhost",
        ] {
            assert!(is_site(site), "{site}");
        }
        for site in [
            "partner.example",
            "ftp://partner.example",
            "https://partner.example/",
            "https://partner.example/portal",
            "https://*",
            "https://a.*.example",
            "https://partner.example:80a",
            "https://partner.example:123456",
            "https://-partner.example",
            "https://partner..example",
            "https://partner.example; script-src *",
            "https://pärtner.example",
            "https://[::1]",
            "*",
        ] {
            assert!(!is_site(site), "{site}");
            let set =
                std::panic::catch_unwind(|| SecurityHeaders::default().framing(Framing::Sites(vec![site.to_owned()])));
            assert!(set.is_err(), "{site}");
        }
    }
}
