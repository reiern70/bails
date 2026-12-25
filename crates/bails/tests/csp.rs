//! The Content Security Policy (#183): the strict policy on HTML answers, with a nonce of each answer's on every
//! `<script>` and `<style>` Bails, a template or a component writes, on the error pages too; Ajax answers with none;
//! the policy changed by directive, report-only or off; and Bails' own endpoint for the reports, when asked.

use std::net::{IpAddr, Ipv4Addr};

use bails::ajax::{AJAX_HEADER, ERROR_PAGE_HEADER, client_url};
use bails::app::{AjaxErrors, PeerAddress};
use bails::headers::{Csp, Directive, Framing, PagePolicy, SecurityHeaders};
use bails::https::Https;
use bails::{
    App, AppBuilder, Component, ComponentExt, Error, ErrorKind, ErrorPage, Handle, Head, Label, Link, Markup, Mode,
    Page, PageContext, RenderContext, Result, template,
};
use bytes::Bytes;
use http::header::{
    ACCEPT, CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY_REPORT_ONLY, CONTENT_TYPE, COOKIE, HOST, ORIGIN,
    SET_COOKIE, X_FRAME_OPTIONS,
};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const NOTE: Handle = Handle::new();
const THEME: Handle = Handle::new();

// The application.

#[template("templates/policy.html")]
struct PolicyView;

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    count: u32,
}

/// The page's theme, chosen by a script of its own before the page draws, with the answer's nonce.
struct Theme;

impl<S> Component<S> for Theme {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if let Some(nonce) = cx.nonce() {
            cx.set_attribute("nonce", nonce);
        }
        cx.open_tag(markup);
        cx.out().markup("document.documentElement.dataset.theme = 'dark';");
        cx.close_tag(markup);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style("/theme.css").script("/theme.js");
        Ok(())
    }
}

struct PolicyPage;

impl Page for PolicyPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes::default())
    }

    fn build(_state: &Notes) -> Box<dyn Component<Notes>> {
        Box::new(PolicyView {
            note: Label::new(|notes: &Notes| notes.count).handle(NOTE),
            theme: Theme.handle(THEME),
            more: Link::new(|notes: &mut Notes, cx| {
                notes.count += 1;
                cx.add(&NOTE);
                cx.add(&THEME);
            }),
        })
    }
}

/// A page that panics.
struct BrokenPage;

impl Page for BrokenPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        panic!("the page is broken");
    }

    fn build(_state: &Notes) -> Box<dyn Component<Notes>> {
        unreachable!("the page never inits")
    }
}

/// Error pages with a style of their own, which carries the answer's nonce.
fn error_page(page: &ErrorPage<'_>) -> String {
    let nonce = page
        .nonce()
        .map(|nonce| format!(" nonce=\"{nonce}\""))
        .unwrap_or_default();
    format!(
        "<!DOCTYPE html><html><head><style{nonce}>h1 {{ color: red; }}</style></head><body><h1>{}</h1></body></html>",
        page.status()
    )
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<PolicyPage>("/policy")
        .mount::<BrokenPage>("/broken")
        .error_pages(error_page)
}

// A browser, in memory, that builds its requests by hand.

struct Browser {
    app: App,
    cookie: Option<String>,
}

struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answered {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(|value| value.to_str().unwrap())
    }

    /// The nonce the answer's enforced policy names.
    #[track_caller]
    fn nonce(&self) -> String {
        let policy = self
            .header(CONTENT_SECURITY_POLICY.as_str())
            .unwrap_or_else(|| panic!("no policy: {:?}", self.headers));
        let from = policy.find("'nonce-").unwrap() + "'nonce-".len();
        policy[from..].split('\'').next().unwrap().to_owned()
    }

    /// How many times the answer's HTML holds `nonce="<nonce>"`, and whether it holds any other nonce.
    fn nonces(&self, nonce: &str) -> (usize, usize) {
        let own = self.body.matches(&format!("nonce=\"{nonce}\"")).count();
        (own, self.body.matches("nonce=\"").count() - own)
    }

    /// The content of the `<meta name="…">` element.
    fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = self.body.find(&start).unwrap_or_else(|| panic!("no meta {name}")) + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }
}

impl Browser {
    fn new(app: App) -> Self {
        Self { app, cookie: None }
    }

    async fn send(&mut self, request: http::request::Builder, body: String) -> Answered {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let request = request.body(Full::new(Bytes::from(body))).unwrap();
        let response = self.app.call(request).await.unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        Answered {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap(),
        }
    }

    async fn get(&mut self, url: &str) -> Answered {
        self.send(Request::get(url).header(ACCEPT, "text/html"), String::new())
            .await
    }

    /// Gets `url` from `peer`, with `headers` besides.
    async fn get_from(&mut self, url: &str, peer: &str, headers: &[(&str, &str)]) -> Answered {
        let mut request = Request::get(url)
            .header(ACCEPT, "text/html")
            .extension(PeerAddress(peer.parse().unwrap()));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.send(request, String::new()).await
    }

    /// Posts the event `event` of `page` at `url` by Ajax, with its tokens, from the page's own site.
    async fn fire(&mut self, page: &Answered, url: &str, event: &str) -> Answered {
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &page.meta("bails-state"))
            .append_pair("bails-token", &page.meta("bails-token"))
            .finish();
        let request = Request::post(format!("{url}?e={event}"))
            .header(ORIGIN, "http://app.test")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(AJAX_HEADER, "1");
        self.send(request, body).await
    }

    async fn report(&mut self, kind: &str, body: &str) -> Answered {
        self.send(
            Request::post("/_bails/csp-report").header(CONTENT_TYPE, kind),
            body.to_owned(),
        )
        .await
    }
}

// The tests.

#[tokio::test]
async fn every_script_and_style_of_a_page_carries_its_answer_s_nonce() {
    let mut browser = Browser::new(builder().build());
    let page = browser.get("/policy").await;

    assert_eq!(page.status, StatusCode::OK);
    let nonce = page.nonce();
    assert_eq!(
        page.header(CONTENT_SECURITY_POLICY.as_str()).unwrap(),
        format!(
            "default-src 'self'; script-src 'self' 'nonce-{nonce}'; style-src 'self' 'nonce-{nonce}'; \
             img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'self'"
        )
    );
    for element in [
        format!("<script src=\"{}\" nonce=\"{nonce}\"></script>", client_url()),
        format!("<link rel=\"stylesheet\" href=\"/theme.css\" data-bails-head=\"/theme.css\" nonce=\"{nonce}\">"),
        format!("<script type=\"module\" src=\"/theme.js\" data-bails-head=\"/theme.js\" nonce=\"{nonce}\"></script>"),
        format!("<style nonce=\"{nonce}\">p {{ color: navy; }}</style>"),
        format!("<script src=\"/classic.js\" nonce=\"{nonce}\"></script>"),
        format!("<style nonce=\"{nonce}\">b {{ font-weight: bold; }}</style>"),
        format!(
            "<script nonce=\"{nonce}\" id=\"bails-theme\">document.documentElement.dataset.theme = 'dark';</script>"
        ),
        format!("<script nonce=\"{nonce}\">document.body.dataset.ready = 'yes';</script>"),
    ] {
        assert!(page.body.contains(&element), "{element} in {}", page.body);
    }
    assert_eq!(page.nonces(&nonce), (8, 0), "{}", page.body);
    assert_eq!(
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &nonce)
            .unwrap()
            .len(),
        16,
        "128 bits"
    );

    let again = browser.get("/policy").await;
    assert_ne!(again.nonce(), nonce, "each answer has a nonce of its own");
    assert_eq!(again.nonces(&again.nonce()), (8, 0));
}

#[tokio::test]
async fn an_ajax_answer_carries_no_nonce_and_no_policy() {
    let mut browser = Browser::new(builder().build());
    let page = browser.get("/policy").await;

    let answer = browser.fire(&page, "/policy", "more.click").await;

    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.header(CONTENT_SECURITY_POLICY.as_str()), None);
    assert!(answer.body.contains("bails-theme"), "{}", answer.body);
    assert!(!answer.body.contains("nonce"), "{}", answer.body);
}

#[tokio::test]
async fn error_pages_get_their_answer_s_nonce() {
    let mut browser = Browser::new(builder().build());

    for url in ["/nowhere", "/broken"] {
        let page = browser.get(url).await;
        assert!(page.status.is_client_error() || page.status.is_server_error());
        let nonce = page.nonce();
        assert!(
            page.body.contains(&format!("<style nonce=\"{nonce}\">h1")),
            "{url}: {}",
            page.body
        );
    }
}

#[tokio::test]
async fn development_enforces_the_same_policy() {
    let page = Browser::new(builder().mode(Mode::Development).build())
        .get("/policy")
        .await;

    let nonce = page.nonce();
    assert!(
        page.header(CONTENT_SECURITY_POLICY.as_str())
            .unwrap()
            .starts_with("default-src 'self'; script-src 'self' 'nonce-")
    );
    assert_eq!(page.nonces(&nonce).1, 0);
    assert_eq!(page.header(CONTENT_SECURITY_POLICY_REPORT_ONLY.as_str()), None);
}

#[tokio::test]
async fn the_policy_takes_sources_by_directive() {
    let headers = SecurityHeaders::default().csp(
        Csp::strict()
            .allow(Directive::ScriptSrc, "https://cdn.example")
            .allow(Directive::ConnectSrc, "wss://push.example")
            .set(Directive::FormAction, ["'self'"]),
    );
    let page = Browser::new(builder().security_headers(headers).build())
        .get("/policy")
        .await;

    let nonce = page.nonce();
    assert_eq!(
        page.header(CONTENT_SECURITY_POLICY.as_str()).unwrap(),
        format!(
            "default-src 'self'; script-src 'self' https://cdn.example 'nonce-{nonce}'; \
             style-src 'self' 'nonce-{nonce}'; img-src 'self' data:; object-src 'none'; base-uri 'self'; \
             connect-src 'self' wss://push.example; form-action 'self'; frame-ancestors 'self'"
        )
    );
}

#[tokio::test]
async fn a_report_only_policy_reports_and_the_framing_stays_enforced() {
    let headers = SecurityHeaders::default()
        .csp(Csp::strict().report_only().log_reports())
        .framing(Framing::Sites(vec!["https://portal.partner.example".into()]));
    let page = Browser::new(builder().security_headers(headers).build())
        .get("/policy")
        .await;

    let reported = page.header(CONTENT_SECURITY_POLICY_REPORT_ONLY.as_str()).unwrap();
    assert!(
        reported.ends_with("; base-uri 'self'; report-uri /_bails/csp-report"),
        "{reported}"
    );
    assert_eq!(
        page.header(CONTENT_SECURITY_POLICY.as_str()),
        Some("frame-ancestors 'self' https://portal.partner.example")
    );
    assert_eq!(page.header(X_FRAME_OPTIONS.as_str()), Some("SAMEORIGIN"));
    let from = reported.find("'nonce-").unwrap() + "'nonce-".len();
    let nonce = reported[from..].split('\'').next().unwrap();
    assert_eq!(page.nonces(nonce), (8, 0), "the nonce is the report-only policy's");
}

#[tokio::test]
async fn a_second_policy_is_tried_while_the_first_protects() {
    let headers = SecurityHeaders::default().csp_report_only(
        Csp::strict()
            .set(Directive::ImgSrc, ["'self'"])
            .set(Directive::FormAction, ["'self'"])
            .log_reports(),
    );
    let app = builder()
        .base_path("/shop")
        .redirect_origins(["https://pay.example"])
        .security_headers(headers)
        .build();
    let mut browser = Browser::new(app);
    let page = browser.get("/shop/policy").await;

    let nonce = page.nonce();
    assert_eq!(page.nonces(&nonce), (8, 0));
    let trial = page.header(CONTENT_SECURITY_POLICY_REPORT_ONLY.as_str()).unwrap();
    assert!(trial.contains(&format!("'nonce-{nonce}'")), "{trial}");
    assert!(
        trial.ends_with("; form-action 'self' https://pay.example; report-uri /shop/_bails/csp-report"),
        "{trial}"
    );
    let enforced = page.header(CONTENT_SECURITY_POLICY.as_str()).unwrap();
    assert!(!enforced.contains("report-uri"), "{enforced}");

    let report = Request::post("/shop/_bails/csp-report").header(CONTENT_TYPE, "application/csp-report");
    let taken = browser
        .send(report, r#"{"csp-report": {"disposition": "report"}}"#.to_owned())
        .await;
    assert_eq!(taken.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn without_a_policy_nothing_carries_a_nonce() {
    let headers = SecurityHeaders::default().csp(None);
    let page = Browser::new(builder().security_headers(headers).build())
        .get("/policy")
        .await;

    assert_eq!(page.header(CONTENT_SECURITY_POLICY.as_str()), None);
    assert_eq!(page.header(CONTENT_SECURITY_POLICY_REPORT_ONLY.as_str()), None);
    assert!(!page.body.contains("nonce"), "{}", page.body);
    assert!(
        page.body
            .contains(&format!("<script src=\"{}\"></script>", client_url()))
    );

    let none = Browser::new(builder().security_headers(SecurityHeaders::none()).build())
        .get("/policy")
        .await;
    assert_eq!(none.header(CONTENT_SECURITY_POLICY.as_str()), None);
    assert!(!none.body.contains("nonce"));
}

#[tokio::test]
async fn bails_takes_the_reports_only_when_asked() {
    let report = r#"{"csp-report": {"document-uri": "http://app.test/policy", "violated-directive": "style-src-attr",
        "blocked-uri": "inline", "disposition": "enforce"}}"#;

    let mut silent = Browser::new(builder().build());
    let refused = silent.report("application/csp-report", report).await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND);

    let headers = SecurityHeaders::default().csp(Csp::strict().log_reports());
    let mut browser = Browser::new(builder().security_headers(headers).build());
    let page = browser.get("/policy").await;
    assert!(
        page.header(CONTENT_SECURITY_POLICY.as_str())
            .unwrap()
            .ends_with("; frame-ancestors 'self'; report-uri /_bails/csp-report")
    );

    let taken = browser.report("application/csp-report", report).await;
    assert_eq!(taken.status, StatusCode::NO_CONTENT);
    assert_eq!(taken.body, "");
    assert_eq!(taken.headers.get(SET_COOKIE), None, "a report opens no session");
    let wrong = browser.report("text/plain", report).await;
    assert_eq!(wrong.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let read = browser.get("/_bails/csp-report").await;
    assert_eq!(read.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn the_reporting_api_names_bails_endpoint_only_over_https() {
    const ENDPOINTS: &str = "reporting-endpoints";
    let headers = SecurityHeaders::default().csp(Csp::strict().log_reports());
    let mut browser = Browser::new(builder().security_headers(headers.clone()).build());

    let plain = browser.get("/policy").await;
    assert!(
        plain
            .header(CONTENT_SECURITY_POLICY.as_str())
            .unwrap()
            .ends_with("; frame-ancestors 'self'; report-uri /_bails/csp-report")
    );
    assert_eq!(plain.header(ENDPOINTS), None, "browsers send no reports to http: URLs");

    let secure = browser.get("https://app.test/policy").await;
    assert!(
        secure
            .header(CONTENT_SECURITY_POLICY.as_str())
            .unwrap()
            .ends_with("; report-uri /_bails/csp-report; report-to bails-csp")
    );
    assert_eq!(secure.header(ENDPOINTS), Some("bails-csp=\"/_bails/csp-report\""));

    // Behind a proxy the application trusts, only what the proxy says counts, as for its redirects to HTTPS (#184).
    let proxied = builder()
        .security_headers(headers)
        .https(Https::host("app.test").behind_proxy([IpAddr::V4(Ipv4Addr::LOCALHOST)]))
        .build();
    let mut browser = Browser::new(proxied);
    let says_https = [("x-forwarded-proto", "https")];
    let through_proxy = browser.get_from("/policy", "127.0.0.1:40000", &says_https).await;
    assert_eq!(through_proxy.status, StatusCode::OK);
    assert!(
        through_proxy
            .header(CONTENT_SECURITY_POLICY.as_str())
            .unwrap()
            .ends_with("; report-to bails-csp")
    );
    assert_eq!(
        through_proxy.header(ENDPOINTS),
        Some("bails-csp=\"/_bails/csp-report\"")
    );
    let spoofed = browser.get_from("/policy", "203.0.113.9:5000", &says_https).await;
    assert_eq!(spoofed.status, StatusCode::OK);
    assert!(
        !spoofed
            .header(CONTENT_SECURITY_POLICY.as_str())
            .unwrap()
            .contains("report-to"),
        "a browser that says it came over HTTPS itself did not"
    );
    assert_eq!(spoofed.header(ENDPOINTS), None);
}

#[tokio::test]
async fn the_application_s_collector_takes_the_reporting_api_s_reports() {
    let headers = SecurityHeaders::default().csp(
        Csp::strict()
            .report_only()
            .log_reports()
            .report_to("csp", "https://collector.example/reports"),
    );
    let mut browser = Browser::new(builder().security_headers(headers).build());
    let page = browser.get("https://app.test/policy").await;
    assert!(
        page.header(CONTENT_SECURITY_POLICY_REPORT_ONLY.as_str())
            .unwrap()
            .ends_with("; base-uri 'self'; report-uri /_bails/csp-report; report-to csp")
    );
    assert_eq!(
        page.header("reporting-endpoints"),
        Some("csp=\"https://collector.example/reports\"")
    );

    let batch = r#"[{"age": 3, "type": "csp-violation", "url": "https://app.test/policy", "user_agent": "Chrome",
        "body": {"documentURL": "https://app.test/policy?s=abc", "effectiveDirective": "style-src-attr",
        "blockedURL": "inline", "disposition": "report"}}, {"type": "deprecation", "body": {}}]"#;
    let taken = browser.report("application/reports+json", batch).await;
    assert_eq!(
        taken.status,
        StatusCode::NO_CONTENT,
        "Bails' endpoint still takes what comes to it"
    );
    assert_eq!(taken.body, "");
    assert_eq!(taken.headers.get(SET_COOKIE), None, "a report opens no session");
}

// A page's own policy (#1592).

/// A page with a partner's payment frame, which the partner's portal shows in one; it breaks with `?broken=true`.
struct PaymentPage;

#[derive(Serialize, Deserialize)]
struct Payment {
    #[serde(default)]
    broken: bool,
}

const PORTAL: &str = "https://portal.partner.example";

impl Page for PaymentPage {
    type Params = Payment;
    type State = Notes;

    async fn init(payment: Payment, _cx: &PageContext<'_>) -> Result<Notes> {
        assert!(!payment.broken, "the page is broken");
        Ok(Notes::default())
    }

    fn build(_state: &Notes) -> Box<dyn Component<Notes>> {
        Box::new(PolicyView {
            note: Label::new(|notes: &Notes| notes.count).with_markup_id(),
            theme: Theme.with_markup_id(),
            more: Link::new(|_: &mut Notes, cx| cx.fail(Error::new(ErrorKind::Unavailable, "busy"))),
        })
    }

    fn policy() -> PagePolicy {
        PagePolicy::new()
            .allow(Directive::FrameSrc, "https://pay.example")
            .framing(Framing::Sites(vec![PORTAL.into()]))
    }
}

/// The page of the errors, with a picture of another site's.
struct SorryPage;

impl Page for SorryPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes::default())
    }

    fn build(state: &Notes) -> Box<dyn Component<Notes>> {
        PolicyPage::build(state)
    }

    fn policy() -> PagePolicy {
        PagePolicy::new()
            .allow(Directive::ImgSrc, "https://images.example")
            .framing(Framing::Deny)
    }
}

fn payments() -> AppBuilder {
    builder()
        .mount::<PaymentPage>("/pay")
        .mount_also::<PaymentPage>("/old-pay")
}

fn policy(answered: &Answered) -> &str {
    answered.header(CONTENT_SECURITY_POLICY.as_str()).unwrap()
}

const PAYS: &str = "; frame-src 'self' https://pay.example; frame-ancestors 'self' https://portal.partner.example";

#[tokio::test]
async fn a_page_s_own_policy_is_its_alone() {
    let mut browser = Browser::new(payments().build());
    for url in ["/pay", "/old-pay"] {
        let page = browser.get(url).await;
        assert_eq!(page.status, StatusCode::OK);
        let nonce = page.nonce();
        assert_eq!(
            policy(&page),
            format!(
                "default-src 'self'; script-src 'self' 'nonce-{nonce}'; style-src 'self' 'nonce-{nonce}'; \
                 img-src 'self' data:; object-src 'none'; base-uri 'self'{PAYS}"
            )
        );
        assert_eq!(page.nonces(&nonce).1, 0);
    }
    for url in ["/policy", "/pay/none"] {
        let other = browser.get(url).await;
        assert!(
            policy(&other).ends_with("; base-uri 'self'; frame-ancestors 'self'"),
            "{url}"
        );
    }
}

#[tokio::test]
async fn a_page_s_error_pages_follow_its_policy() {
    let mut browser = Browser::new(payments().build());
    let broken = browser.get("/pay?broken=true").await;
    assert_eq!(broken.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(policy(&broken).ends_with(PAYS), "{}", policy(&broken));

    let app = payments()
        .mount::<SorryPage>("/sorry")
        .error_page::<SorryPage>(ErrorKind::Internal, ())
        .error_page::<SorryPage>(ErrorKind::NotFound, ());
    let mut browser = Browser::new(app.build());
    let broken = browser.get("/pay?broken=true").await;
    assert_eq!(broken.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(policy(&broken).ends_with(PAYS), "{}", policy(&broken));
    assert!(policy(&broken).contains("; img-src 'self' data: https://images.example;"));
    assert_eq!(broken.header(X_FRAME_OPTIONS.as_str()), Some("SAMEORIGIN"));

    let missing = browser.get("/none").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert!(policy(&missing).ends_with("; frame-ancestors 'none'"));
    assert_eq!(missing.header(X_FRAME_OPTIONS.as_str()), Some("DENY"));
}

#[tokio::test]
async fn the_page_of_an_ajax_error_follows_the_policy_of_the_page_it_failed_on() {
    let mut browser = Browser::new(payments().ajax_errors(AjaxErrors::Page).build());
    let page = browser.get("/pay").await;
    let failed = browser.fire(&page, "/pay", "more.click").await;
    assert_eq!(failed.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(failed.header(CONTENT_SECURITY_POLICY.as_str()), None);
    let url = failed.header(ERROR_PAGE_HEADER).unwrap().to_owned();
    let error = browser.get(&url).await;
    assert_eq!(error.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(policy(&error).ends_with(PAYS), "{}", policy(&error));
}

#[tokio::test]
async fn a_page_adds_to_the_policies_that_only_report_and_to_none() {
    let trial = Csp::strict()
        .set(Directive::FrameSrc, ["'none'"])
        .report_to("csp", "/reports");
    let headers = SecurityHeaders::default().csp(None).csp_report_only(trial);
    let mut browser = Browser::new(payments().security_headers(headers).build());
    let page = browser
        .get_from("/pay", "127.0.0.1:4000", &[("x-forwarded-proto", "https")])
        .await;
    let reported = page.header(CONTENT_SECURITY_POLICY_REPORT_ONLY.as_str()).unwrap();
    assert!(
        reported.ends_with("; frame-src https://pay.example; report-to csp"),
        "{reported}"
    );
    assert_eq!(page.header("reporting-endpoints"), Some("csp=\"/reports\""));
    assert_eq!(policy(&page), format!("frame-ancestors 'self' {PORTAL}"));

    let headers = SecurityHeaders::none();
    let page = Browser::new(payments().security_headers(headers).build())
        .get("/pay")
        .await;
    assert_eq!(policy(&page), format!("frame-ancestors 'self' {PORTAL}"));
}
