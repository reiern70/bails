//! The pages served over HTTPS only (#184): a request over plain HTTP for a page that requires it, or for anything
//! with `Https::everywhere`, goes to the configured host with a `308` when it is a `GET` or a `HEAD`, and is refused
//! with a `403` otherwise; the forwarded protocol is read only from the proxies the application trusts, and HSTS
//! follows the same judgment. And the fallback (#184), which answers the paths nothing is mounted at before the page not
//! found, but never Bails' own.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bails::app::PeerAddress;
use bails::headers::{Hsts, SecurityHeaders};
use bails::https::{Https, Tls};
use bails::lifecycle::{Mapped, RequestEnd, RequestInfo, RequestListener, Resolved};
use bails::stats::{RequestKind, RequestStats};
use bails::{Answer, App, AppBuilder, BoxFuture, Component, Label, Mode, Page, PageContext, Result, template};
use bytes::Bytes;
use http::header::{AUTHORIZATION, COOKIE, HOST, LOCATION, STRICT_TRANSPORT_SECURITY};
use http::{HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use tower_service::Service;

#[template("templates/https_page.html")]
struct PageView;

/// A page anyone may see over plain HTTP.
struct OpenPage;

impl Page for OpenPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(PageView {
            text: Label::new(|_: &()| "open"),
        })
    }
}

/// A page that requires HTTPS.
struct AccountPage;

impl Page for AccountPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(PageView {
            text: Label::new(|_: &()| "account"),
        })
    }
}

/// The proxy in front of the application, on the same machine.
const PROXY: &str = "127.0.0.1:40000";

fn builder(https: Https) -> AppBuilder {
    App::builder()
        .mode(Mode::Production)
        .mount::<OpenPage>("/open")
        .mount::<AccountPage>("/account/{id}")
        .https(https)
        .require_https::<AccountPage>()
        .security_headers(SecurityHeaders::default().hsts(Hsts::max_age(Duration::from_secs(600))))
}

fn behind_proxy() -> Https {
    Https::host("app.example").behind_proxy([IpAddr::V4(Ipv4Addr::LOCALHOST)])
}

/// `app`'s answer to `method` of `url`, from `peer` when given, with `headers`, marked as over TLS when `tls`.
async fn send(
    app: &App,
    method: Method,
    url: &str,
    peer: Option<&str>,
    headers: &[(&str, &str)],
    tls: bool,
) -> (Response<()>, String) {
    let mut request = Request::builder().method(method).uri(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    if let Some(peer) = peer {
        request = request.extension(PeerAddress(peer.parse().unwrap()));
    }
    if tls {
        request = request.extension(Tls);
    }
    let response = app
        .clone()
        .call(request.body(Full::new(Bytes::new())).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (Response::from_parts(parts, ()), body)
}

async fn get(app: &App, url: &str, peer: Option<&str>, headers: &[(&str, &str)]) -> (Response<()>, String) {
    send(app, Method::GET, url, peer, headers, false).await
}

#[tokio::test]
async fn a_page_that_requires_https_goes_there_from_plain_http() {
    let app = builder(Https::host("app.example").port(8443)).build();
    let (response, _) = get(&app, "/account/7?tab=orders", None, &[(HOST.as_str(), "evil.example")]).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    // The configured host, never the request's.
    assert_eq!(
        response.headers()[LOCATION],
        "https://app.example:8443/account/7?tab=orders"
    );
    let (head, _) = send(&app, Method::HEAD, "/account/7", None, &[], false).await;
    assert_eq!(head.status(), StatusCode::PERMANENT_REDIRECT);
    // An absolute URI names another host: the redirect still goes to the configured one.
    let (absolute, _) = get(&app, "http://evil.example/account/7", None, &[]).await;
    assert_eq!(absolute.headers()[LOCATION], "https://app.example:8443/account/7");
    // What is posted over plain HTTP is refused, not sent on.
    let (posted, body) = send(&app, Method::POST, "/account/7", None, &[], false).await;
    assert_eq!(posted.status(), StatusCode::FORBIDDEN);
    assert!(posted.headers().get(LOCATION).is_none());
    assert_eq!(body, "Forbidden: this page is served over HTTPS only.\n");
    // The page that does not require it is served over plain HTTP, and the one that does over HTTPS.
    let (open, body) = get(&app, "/open", None, &[]).await;
    assert_eq!(open.status(), StatusCode::OK);
    assert!(body.contains("open"));
    let (secure, body) = send(&app, Method::GET, "/account/7", None, &[], true).await;
    assert_eq!(secure.status(), StatusCode::OK);
    assert!(body.contains("account"));
    let (secure, _) = get(&app, "https://app.example:8443/account/7", None, &[]).await;
    assert_eq!(secure.status(), StatusCode::OK);
}

#[tokio::test]
async fn everywhere_sends_every_plain_request_to_https() {
    let app = builder(Https::host("app.example").everywhere()).build();
    for url in ["/open", "/nothing/here", "/_bails/client.js"] {
        let (response, _) = get(&app, url, None, &[]).await;
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT, "{url}");
        assert_eq!(response.headers()[LOCATION], format!("https://app.example{url}"));
    }
    let (open, _) = send(&app, Method::GET, "/open", None, &[], true).await;
    assert_eq!(open.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_forwarded_protocol_is_believed_from_trusted_proxies_only() {
    let app = builder(behind_proxy()).build();
    let says_https = [("x-forwarded-proto", "https")];
    let (through_proxy, _) = get(&app, "/account/7", Some(PROXY), &says_https).await;
    assert_eq!(through_proxy.status(), StatusCode::OK);
    let (forwarded, _) = get(
        &app,
        "/account/7",
        Some(PROXY),
        &[("forwarded", "for=192.0.2.1;proto=https")],
    )
    .await;
    assert_eq!(forwarded.status(), StatusCode::OK);
    // A browser that says so itself, straight or through a proxy that adds its own value, is still over plain HTTP.
    let (spoofed, _) = get(&app, "/account/7", Some("203.0.113.9:5000"), &says_https).await;
    assert_eq!(spoofed.status(), StatusCode::PERMANENT_REDIRECT);
    let (unknown_peer, _) = get(&app, "/account/7", None, &says_https).await;
    assert_eq!(unknown_peer.status(), StatusCode::PERMANENT_REDIRECT);
    let (appended, _) = get(&app, "/account/7", Some(PROXY), &[("x-forwarded-proto", "https, http")]).await;
    assert_eq!(appended.status(), StatusCode::PERMANENT_REDIRECT);
    // A proxy that sets one header and passes on the browser's own other one: each that names a protocol must say so.
    let mixed = [("forwarded", "proto=https"), ("x-forwarded-proto", "http")];
    let (browsers_forwarded, _) = get(&app, "/account/7", Some(PROXY), &mixed).await;
    assert_eq!(browsers_forwarded.status(), StatusCode::PERMANENT_REDIRECT);
    let mixed = [("x-forwarded-proto", "https"), ("forwarded", "for=1.2.3.4;proto=http")];
    let (browsers_proto, _) = get(&app, "/account/7", Some(PROXY), &mixed).await;
    assert_eq!(browsers_proto.status(), StatusCode::PERMANENT_REDIRECT);
    let (posted, _) = send(&app, Method::POST, "/account/7", Some(PROXY), &mixed, false).await;
    assert_eq!(posted.status(), StatusCode::FORBIDDEN);
    // A header that cannot be read makes the request one over plain HTTP: it may hide what the proxy wrote.
    let mut unreadable = Request::get("/account/7").extension(PeerAddress(PROXY.parse().unwrap()));
    unreadable = unreadable
        .header(
            "forwarded",
            HeaderValue::from_bytes(b"for=\xff, for=1.2.3.4;proto=http").unwrap(),
        )
        .header("x-forwarded-proto", "https");
    let response = app
        .clone()
        .call(unreadable.body(Full::new(Bytes::new())).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    // A last element of `Forwarded` that names no protocol does not count.
    let agreeing = [
        ("forwarded", "proto=https, for=1.2.3.4"),
        ("x-forwarded-proto", "https"),
    ];
    let (agreeing, _) = get(&app, "/account/7", Some(PROXY), &agreeing).await;
    assert_eq!(agreeing.status(), StatusCode::OK);
    // No proxy is trusted by default.
    let untrusting = builder(Https::host("app.example")).build();
    let (spoofed, _) = get(&untrusting, "/account/7", Some(PROXY), &says_https).await;
    assert_eq!(spoofed.status(), StatusCode::PERMANENT_REDIRECT);
}

#[tokio::test]
async fn hsts_follows_the_same_judgment() {
    let app = builder(behind_proxy()).build();
    let (secure, _) = get(&app, "/open", Some(PROXY), &[("x-forwarded-proto", "https")]).await;
    assert_eq!(secure.headers()[STRICT_TRANSPORT_SECURITY], "max-age=600");
    let (tls, _) = send(&app, Method::GET, "/open", None, &[], true).await;
    assert_eq!(tls.headers()[STRICT_TRANSPORT_SECURITY], "max-age=600");
    // The same header from a peer that is not trusted is not believed.
    let (spoofed, _) = get(
        &app,
        "/open",
        Some("203.0.113.9:5000"),
        &[("x-forwarded-proto", "https")],
    )
    .await;
    assert!(spoofed.headers().get(STRICT_TRANSPORT_SECURITY).is_none());
    let (plain, _) = get(&app, "/open", Some(PROXY), &[]).await;
    assert!(plain.headers().get(STRICT_TRANSPORT_SECURITY).is_none());
    // Never to `localhost`, the configured host.
    let local = builder(Https::host("localhost")).build();
    let (tls, _) = send(&local, Method::GET, "/open", None, &[], true).await;
    assert_eq!(tls.status(), StatusCode::OK);
    assert!(tls.headers().get(STRICT_TRANSPORT_SECURITY).is_none());
}

#[test]
#[should_panic(expected = "pages require HTTPS, but the application has no `AppBuilder::https`")]
fn requiring_https_needs_a_host_to_send_to() {
    App::builder()
        .mount::<AccountPage>("/account/{id}")
        .require_https::<AccountPage>()
        .build();
}

// The fallback.

/// What the listener heard: the requests the fallback was asked about.
#[derive(Clone, Default)]
struct Heard(Arc<AtomicUsize>);

impl RequestListener for Heard {
    fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, _end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        if matches!(request.resolved(), Resolved::Fallback) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        Box::pin(std::future::ready(()))
    }
}

/// An application whose fallback sends the old site's pages to `/open`, answers `/teapot` itself, and leaves the rest
/// to the page not found; it counts what it was asked about.
fn with_fallback(asked: Arc<AtomicUsize>) -> AppBuilder {
    App::builder()
        .mode(Mode::Production)
        .mount::<OpenPage>("/open")
        .fallback(move |request| {
            asked.fetch_add(1, Ordering::Relaxed);
            async move {
                // It never hears the credentials the request brought.
                assert!(request.header("cookie").is_none());
                assert!(
                    request
                        .headers()
                        .all(|(name, _)| name != COOKIE && name != AUTHORIZATION)
                );
                if request.path().ends_with(".php") {
                    let open = request.url_of::<OpenPage>(&()).ok()?;
                    return Some(Mapped::Redirect(format!(
                        "{open}?from={}",
                        request.query().unwrap_or("")
                    )));
                }
                if request.path() == "/teapot" {
                    let answer = Answer::text("short and stout").with_status(StatusCode::IM_A_TEAPOT);
                    return Some(Mapped::Answer(answer));
                }
                None
            }
        })
}

#[tokio::test]
async fn the_fallback_answers_what_nothing_is_mounted_at_before_the_page_not_found() {
    let asked = Arc::new(AtomicUsize::new(0));
    let app = with_fallback(Arc::clone(&asked)).build();
    let credentials = [("cookie", "a=b"), ("authorization", "Bearer secret")];
    let (old, _) = get(&app, "/news.php?id=7", None, &credentials).await;
    assert_eq!(old.status(), StatusCode::SEE_OTHER);
    assert_eq!(old.headers()[LOCATION], "/open?from=id=7");
    let (teapot, body) = get(&app, "/teapot", None, &[]).await;
    assert_eq!(teapot.status(), StatusCode::IM_A_TEAPOT);
    assert_eq!(body, "short and stout");
    let (missing, _) = get(&app, "/nothing/here", None, &[]).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert_eq!(asked.load(Ordering::Relaxed), 3);
    // The mounted pages come first, and Bails' own paths never reach it.
    let (open, _) = get(&app, "/open", None, &[]).await;
    assert_eq!(open.status(), StatusCode::OK);
    for own in ["/_bails/nothing.php", "/_bails/teapot", "/_bails"] {
        let (response, _) = get(&app, own, None, &[]).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{own}");
    }
    assert_eq!(asked.load(Ordering::Relaxed), 3);
}

#[tokio::test]
async fn the_listeners_and_the_statistics_see_the_fallback() {
    let heard = Heard::default();
    let stats = RequestStats::new();
    let app = with_fallback(Arc::new(AtomicUsize::new(0)))
        .request_listener(heard.clone())
        .request_stats(stats.clone())
        .build();
    get(&app, "/teapot", None, &[]).await;
    get(&app, "/nothing/here", None, &[]).await;
    get(&app, "/_bails/teapot", None, &[]).await;
    assert_eq!(heard.0.load(Ordering::Relaxed), 2);
    let snapshot = app.request_stats().unwrap();
    let fallback = snapshot
        .routes()
        .iter()
        .find(|route| route.kind() == RequestKind::Fallback)
        .unwrap();
    assert_eq!(fallback.count(), 2);
    assert!(fallback.route().is_none());
    // Without a fallback, nothing mounted is a page not found to them.
    let plain = App::builder()
        .mode(Mode::Production)
        .request_listener(heard.clone())
        .build();
    get(&plain, "/teapot", None, &[]).await;
    assert_eq!(heard.0.load(Ordering::Relaxed), 2);
}
