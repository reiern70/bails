//! Security headers (#188): `X-Content-Type-Options` and `Referrer-Policy` on every answer, `X-Frame-Options` and
//! `Cross-Origin-Opener-Policy` on HTML answers, HSTS over HTTPS when asked, each changed or turned off on the
//! builder, and the application's own header winning.
//!
//! Every kind of answer is asked for by hand, as a browser would: pages, Ajax answers, redirects, error pages and
//! panics, mounted resources and components' resources, assets, the push stream, the socket's handshake and the
//! handoff of its cookies.

use std::time::Duration;

use bails::ajax::{AJAX_HEADER, client_url};
use bails::headers::{Framing, Hsts, OpenerPolicy, ReferrerPolicy, SecurityHeaders};
use bails::push::{PUSH_ATTRIBUTE, PUSH_PATH, TOKEN_PARAM, TopicOf};
use bails::socket::{COOKIE_PATH, SOCKET_PATH, Upgrades};
use bails::{
    Answer, App, AppBuilder, Component, ComponentExt, Handle, Label, Link, Page, PageContext, Resource,
    ResourceContext, Result, template,
};
use bytes::Bytes;
use http::header::{
    ACCEPT, CONNECTION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, REFERRER_POLICY,
    SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, SET_COOKIE, STRICT_TRANSPORT_SECURITY, UPGRADE, X_CONTENT_TYPE_OPTIONS,
    X_FRAME_OPTIONS,
};
use http::{HeaderMap, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

const OPENER_POLICY: &str = "cross-origin-opener-policy";

// The application.

#[template("templates/counter.html")]
struct CounterView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

/// A page whose count is subscribed to pushes and answers for a resource, and whose link adds to it.
struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(CounterView {
            count: Label::new(|counter: &Counter| counter.count)
                .subscribe_to(NEWS)
                .with_resource("total", |_params, counter: &mut Counter, _cx| {
                    Answer::json(&counter.count)
                })
                .handle(COUNT),
            increment: Link::new(|counter: &mut Counter, cx| {
                counter.count += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

/// A page that panics.
struct BrokenPage;

impl Page for BrokenPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        panic!("the page is broken");
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        unreachable!("the page never inits")
    }
}

/// A JSON resource.
struct Report;

impl Resource for Report {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Answer::json(&[1, 2, 3])
    }
}

/// An HTML resource.
struct Preview;

impl Resource for Preview {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::bytes("text/html; charset=utf-8", "<p>preview</p>"))
    }
}

/// An SVG image with a script in it.
struct Drawing;

impl Resource for Drawing {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::bytes(
            "image/svg+xml",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
        ))
    }
}

/// An HTML resource with headers of its own, to be shown in a partner's frames.
struct Widget;

impl Resource for Widget {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::bytes("text/html", "<p>widget</p>")
            .header(REFERRER_POLICY, "no-referrer".parse().unwrap())
            .header(X_FRAME_OPTIONS, "DENY".parse().unwrap())
            .header(
                "content-security-policy".parse().unwrap(),
                "frame-ancestors https://partner.example".parse().unwrap(),
            ))
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<CounterPage>("/counter")
        .mount::<BrokenPage>("/broken")
        .mount_resource::<Report>("/report")
        .mount_resource::<Preview>("/preview")
        .mount_resource::<Drawing>("/drawing.svg")
        .mount_resource::<Widget>("/widget")
        .websockets()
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

    /// Whether it carries the headers of every answer, as the defaults have them, and no HSTS.
    #[track_caller]
    fn assert_every_answer_s(&self) -> &Self {
        assert_eq!(
            self.header(X_CONTENT_TYPE_OPTIONS.as_str()),
            Some("nosniff"),
            "{:?}",
            self.headers
        );
        assert_eq!(
            self.header(REFERRER_POLICY.as_str()),
            Some("strict-origin-when-cross-origin"),
            "{:?}",
            self.headers
        );
        assert_eq!(
            self.header(STRICT_TRANSPORT_SECURITY.as_str()),
            None,
            "{:?}",
            self.headers
        );
        self
    }

    /// Whether it carries the headers of HTML answers, as the defaults have them.
    #[track_caller]
    fn assert_html_s(&self) -> &Self {
        assert_eq!(
            self.header(X_FRAME_OPTIONS.as_str()),
            Some("SAMEORIGIN"),
            "{:?}",
            self.headers
        );
        assert_eq!(self.header(OPENER_POLICY), Some("same-origin"), "{:?}", self.headers);
        // The strict Content Security Policy, with the answer's nonce and the framing's frame-ancestors (#183).
        let policy = self.header(CONTENT_SECURITY_POLICY.as_str()).unwrap_or_default();
        assert!(
            policy.starts_with("default-src 'self'; script-src 'self' 'nonce-")
                && policy.ends_with("; frame-ancestors 'self'"),
            "{:?}",
            self.headers
        );
        self
    }

    /// Whether it carries none of the headers of HTML answers.
    #[track_caller]
    fn assert_not_html_s(&self) -> &Self {
        assert_eq!(self.header(X_FRAME_OPTIONS.as_str()), None, "{:?}", self.headers);
        assert_eq!(self.header(OPENER_POLICY), None, "{:?}", self.headers);
        assert_eq!(
            self.header(CONTENT_SECURITY_POLICY.as_str()),
            None,
            "{:?}",
            self.headers
        );
        self
    }

    /// The content of the `<meta name="…">` element.
    fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = self.body.find(&start).unwrap_or_else(|| panic!("no meta {name}")) + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }

    /// The `href` of the link that sends `event` without the client (#131).
    fn link(&self, event: &str) -> String {
        let key = format!("e={event}~");
        self.body
            .split("href=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().replace("&amp;", "&"))
            .find(|href| href.contains(&key))
            .unwrap_or_else(|| panic!("no link sends {event} in {}", self.body))
    }

    /// The value of the first attribute `name`.
    fn attribute(&self, name: &str) -> String {
        let start = format!("{name}=\"");
        let from = self.body.find(&start).unwrap_or_else(|| panic!("no {name}")) + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }
}

impl Browser {
    fn new(app: App) -> Self {
        Self { app, cookie: None }
    }

    async fn send(&mut self, request: http::request::Builder, body: String) -> Answered {
        self.send_with(request, body, |_| {}).await
    }

    async fn send_with(
        &mut self,
        request: http::request::Builder,
        body: String,
        extend: impl FnOnce(&mut Request<Full<Bytes>>),
    ) -> Answered {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let mut request = request.body(Full::new(Bytes::from(body))).unwrap();
        extend(&mut request);
        let response = self.app.call(request).await.unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        // The push stream does not end: only its head is read.
        let streamed = parts
            .headers
            .get(CONTENT_TYPE)
            .is_some_and(|kind| kind.as_bytes().starts_with(b"text/event-stream"));
        let body = if streamed || parts.status == StatusCode::SWITCHING_PROTOCOLS {
            String::new()
        } else {
            String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap()
        };
        Answered {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }

    async fn get(&mut self, url: &str) -> Answered {
        self.send(Request::get(url).header(ACCEPT, "text/html"), String::new())
            .await
    }

    /// Posts the event `event` of `page` at `url`, with its tokens, from the page's own site; by Ajax when `ajax`.
    async fn fire(&mut self, page: &Answered, url: &str, event: &str, ajax: bool) -> Answered {
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &page.meta("bails-state"))
            .append_pair("bails-token", &page.meta("bails-token"))
            .finish();
        let mut request = Request::post(format!("{url}?e={event}"))
            .header(ORIGIN, "http://app.test")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        if ajax {
            request = request.header(AJAX_HEADER, "1");
        }
        self.send(request, body).await
    }
}

// The tests.

#[tokio::test]
async fn a_page_carries_every_header_but_hsts() {
    let page = Browser::new(builder().build()).get("/counter").await;

    assert_eq!(page.status, StatusCode::OK);
    page.assert_every_answer_s().assert_html_s();
}

#[tokio::test]
async fn an_ajax_answer_carries_those_of_every_answer() {
    let mut browser = Browser::new(builder().build());
    let page = browser.get("/counter").await;

    let answer = browser.fire(&page, "/counter", "increment.click", true).await;

    assert_eq!(answer.status, StatusCode::OK);
    assert!(answer.header("content-type").unwrap().starts_with("application/json"));
    answer.assert_every_answer_s().assert_not_html_s();

    let refused = browser
        .send(
            Request::post("/counter?e=increment.click")
                .header(AJAX_HEADER, "1")
                .header(ORIGIN, "http://app.test"),
            String::new(),
        )
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    refused.assert_every_answer_s().assert_not_html_s();
}

#[tokio::test]
async fn a_redirect_carries_those_of_every_answer() {
    let mut browser = Browser::new(builder().build());
    let page = browser.get("/counter").await;

    let posted = browser.fire(&page, "/counter", "increment.click", false).await;
    assert_eq!(posted.status, StatusCode::SEE_OTHER);
    posted.assert_every_answer_s().assert_not_html_s();

    // A link followed without the client brings its key in the URL; the address bar gets the page's new version,
    // whose URL holds no key, so no later `Referer` can hand it on.
    let link = page.link("increment.click");
    let followed = browser.get(&link).await;
    assert_eq!(followed.status, StatusCode::SEE_OTHER);
    followed.assert_every_answer_s().assert_not_html_s();
    let location = followed.header(LOCATION.as_str()).unwrap();
    assert!(location.starts_with("/counter?s="), "{location}");
    assert!(!location.contains("e=") && !location.contains('~'), "{location}");
}

#[tokio::test]
async fn an_error_page_and_a_panic_carry_every_header() {
    let mut browser = Browser::new(builder().build());

    let missing = browser.get("/nowhere").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    missing.assert_every_answer_s().assert_html_s();

    let panicked = browser.get("/broken").await;
    assert_eq!(panicked.status, StatusCode::INTERNAL_SERVER_ERROR);
    panicked.assert_every_answer_s().assert_html_s();

    let plain = browser
        .send(Request::get("/nowhere").header(AJAX_HEADER, "1"), String::new())
        .await;
    assert_eq!(plain.status, StatusCode::NOT_FOUND);
    plain.assert_every_answer_s().assert_not_html_s();
}

#[tokio::test]
async fn resources_carry_those_of_their_kind() {
    let mut browser = Browser::new(builder().build());

    let report = browser.get("/report").await;
    assert_eq!(report.body, "[1,2,3]");
    report.assert_every_answer_s().assert_not_html_s();

    let preview = browser.get("/preview").await;
    assert_eq!(preview.body, "<p>preview</p>");
    preview.assert_every_answer_s().assert_html_s();

    let drawing = browser.get("/drawing.svg").await;
    drawing.assert_every_answer_s();
    assert_eq!(drawing.header(X_FRAME_OPTIONS.as_str()), Some("SAMEORIGIN"));
    assert_eq!(drawing.header(OPENER_POLICY), Some("same-origin"));
    let policy = drawing.header(CONTENT_SECURITY_POLICY.as_str()).unwrap();
    assert!(policy.contains("; script-src 'self'; "), "{policy}");

    let page = browser.get("/counter").await;
    let total = browser
        .get(&format!("/counter?s={}&r=count.total", page.meta("bails-state")))
        .await;
    assert_eq!((total.status, total.body.as_str()), (StatusCode::OK, "0"));
    total.assert_every_answer_s().assert_not_html_s();

    let client = browser.get(client_url()).await;
    assert_eq!(client.status, StatusCode::OK);
    client.assert_every_answer_s().assert_not_html_s();

    let other = browser.get("/_bails/nothing.js").await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);
    other.assert_every_answer_s();
}

#[tokio::test]
async fn the_application_s_own_headers_win() {
    let widget = Browser::new(builder().build()).get("/widget").await;

    assert_eq!(widget.header(REFERRER_POLICY.as_str()), Some("no-referrer"));
    assert_eq!(widget.header(X_FRAME_OPTIONS.as_str()), Some("DENY"));
    assert_eq!(
        widget.header("content-security-policy"),
        Some("frame-ancestors https://partner.example")
    );
    assert_eq!(widget.header(X_CONTENT_TYPE_OPTIONS.as_str()), Some("nosniff"));
    assert_eq!(widget.header(OPENER_POLICY), Some("same-origin"));
    assert_eq!(widget.headers.get_all(REFERRER_POLICY).iter().count(), 1);
}

#[tokio::test]
async fn the_push_stream_the_socket_and_its_cookies_carry_those_of_every_answer() {
    let mut browser = Browser::new(builder().build());
    let page = browser.get("/counter").await;
    let token = page.attribute(PUSH_ATTRIBUTE);
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair(TOKEN_PARAM, &token)
        .finish();

    let stream = browser
        .send(
            Request::get(format!("{PUSH_PATH}?{query}")).header(ACCEPT, "text/event-stream"),
            String::new(),
        )
        .await;
    assert_eq!(stream.status, StatusCode::OK);
    stream.assert_every_answer_s().assert_not_html_s();

    let handshake = Request::get(format!("{SOCKET_PATH}?{query}"))
        .header(ORIGIN, "http://app.test")
        .header(CONNECTION, "Upgrade")
        .header(UPGRADE, "websocket")
        .header(SEC_WEBSOCKET_VERSION, "13")
        .header(SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==");
    let socket = browser
        .send_with(handshake, String::new(), |request| {
            request.extensions_mut().insert(Upgrades);
        })
        .await;
    assert_eq!(socket.status, StatusCode::SWITCHING_PROTOCOLS);
    socket.assert_every_answer_s().assert_not_html_s();

    let refused = browser
        .send(Request::get(format!("{SOCKET_PATH}?{query}")), String::new())
        .await;
    assert_eq!(refused.status, StatusCode::UPGRADE_REQUIRED);
    refused.assert_every_answer_s();

    let cookies = browser
        .send(
            Request::post(COOKIE_PATH).header(ORIGIN, "http://app.test"),
            String::new(),
        )
        .await;
    assert_eq!(cookies.status, StatusCode::FORBIDDEN);
    cookies.assert_every_answer_s();
}

#[tokio::test]
async fn each_header_can_be_changed_or_turned_off() {
    let changed = builder()
        .security_headers(
            SecurityHeaders::default()
                .referrer_policy(ReferrerPolicy::SameOrigin)
                .framing(Framing::Deny)
                .opener_policy(OpenerPolicy::SameOriginAllowPopups),
        )
        .build();
    let page = Browser::new(changed).get("/counter").await;
    assert_eq!(page.header(REFERRER_POLICY.as_str()), Some("same-origin"));
    assert_eq!(page.header(X_FRAME_OPTIONS.as_str()), Some("DENY"));
    assert_eq!(page.header(OPENER_POLICY), Some("same-origin-allow-popups"));
    assert_eq!(page.header(X_CONTENT_TYPE_OPTIONS.as_str()), Some("nosniff"));

    let off = builder()
        .security_headers(
            SecurityHeaders::default()
                .referrer_policy(None)
                .framing(None)
                .opener_policy(None)
                .nosniff(false),
        )
        .build();
    let mut browser = Browser::new(off);
    for url in ["/counter", "/report", client_url()] {
        let answer = browser.get(url).await;
        assert_eq!(answer.status, StatusCode::OK, "{url}");
        for name in [
            X_CONTENT_TYPE_OPTIONS.as_str(),
            REFERRER_POLICY.as_str(),
            X_FRAME_OPTIONS.as_str(),
            OPENER_POLICY,
        ] {
            assert_eq!(answer.header(name), None, "{url}: {name}");
        }
    }

    let none = Browser::new(builder().security_headers(SecurityHeaders::none()).build())
        .get("/counter")
        .await;
    for name in [
        X_CONTENT_TYPE_OPTIONS.as_str(),
        REFERRER_POLICY.as_str(),
        X_FRAME_OPTIONS.as_str(),
        OPENER_POLICY,
        STRICT_TRANSPORT_SECURITY.as_str(),
    ] {
        assert_eq!(none.header(name), None, "{name}");
    }
}

#[tokio::test]
async fn hsts_goes_only_over_https_when_asked() {
    let year = Duration::from_secs(365 * 24 * 60 * 60);
    let strict = builder()
        .security_headers(SecurityHeaders::default().hsts(Hsts::max_age(year).include_subdomains()))
        .build();
    let mut browser = Browser::new(strict);
    let hsts = |answer: &Answered| answer.header(STRICT_TRANSPORT_SECURITY.as_str()).map(str::to_owned);

    let plain = browser.get("/counter").await;
    assert_eq!(hsts(&plain), None, "never over plain HTTP");

    let proxied = browser
        .send(
            Request::get("/report").header("x-forwarded-proto", "https"),
            String::new(),
        )
        .await;
    assert_eq!(hsts(&proxied).as_deref(), Some("max-age=31536000; includeSubDomains"));

    let forwarded = browser
        .send(
            Request::get("/nowhere").header("forwarded", "for=192.0.2.60;proto=https"),
            String::new(),
        )
        .await;
    assert_eq!(forwarded.status, StatusCode::NOT_FOUND);
    assert_eq!(hsts(&forwarded).as_deref(), Some("max-age=31536000; includeSubDomains"));

    let direct = browser.get("https://app.test/counter").await;
    assert_eq!(hsts(&direct).as_deref(), Some("max-age=31536000; includeSubDomains"));

    let local = browser
        .send(
            Request::get("/counter")
                .header("x-forwarded-proto", "https")
                .header("x-forwarded-host", "localhost:8443"),
            String::new(),
        )
        .await;
    assert_eq!(hsts(&local), None, "never to localhost");

    let not_asked = Browser::new(builder().build())
        .send(
            Request::get("/counter").header("x-forwarded-proto", "https"),
            String::new(),
        )
        .await;
    assert_eq!(hsts(&not_asked), None, "only when asked");
}
