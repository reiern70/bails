//! The URLs Bails writes as paths of the application's never start with `//` or `/\`, which a browser takes for another
//! host's (#339): a request's path that begins with `/\`, as `/\evil.example` does for a page mounted at `/{slug}`,
//! comes back in the page's links, its redirects and the error page's link with the backslash written `%5C`, with a
//! base path or without; and a request listener's redirect to `//host` is refused, as one to `javascript:` is (#372),
//! while one to `https://host`, of an origin the application lists (#374), is written as it is, and sends the host no
//! `Referer`.

use std::time::Duration;

use bails::lifecycle::{FailureInfo, Mapped, RequestInfo, RequestListener};
use bails::{App, AppBuilder, Component, ExpiredPages, Label, Link, Mode, Page, PageContext, Result, template};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::{LOCATION, REFERRER_POLICY};
use http::{Request, Response};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/protocol_relative.html")]
struct PostView;

#[derive(Serialize, Deserialize)]
struct Slug {
    slug: String,
}

#[derive(Serialize, Deserialize)]
struct Post {
    slug: String,
    count: u32,
}

/// A page mounted at `/{slug}`, whose one segment may be anything but empty: `\evil.example` too.
struct PostPage;

impl Page for PostPage {
    type Params = Slug;
    type State = Post;

    async fn init(params: Slug, _cx: &PageContext<'_>) -> Result<Post> {
        Ok(Post {
            slug: params.slug,
            count: 0,
        })
    }

    fn build(_post: &Post) -> Box<dyn Component<Post>> {
        Box::new(PostView {
            slug: Label::new(|post: &Post| post.slug.clone()),
            count: Label::new(|post: &Post| post.count),
            go: Link::new(|post: &mut Post, _cx| post.count += 1),
        })
    }
}

/// Maps a failure to a redirect of the application's own, to the URL the request's `Away` header names.
struct Away;

impl RequestListener for Away {
    fn map_failure(&self, request: &RequestInfo<'_>, _failure: &FailureInfo<'_>) -> Option<Mapped> {
        let to = request.header("away")?.to_str().ok()?;
        Some(Mapped::Redirect(to.to_owned()))
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<PostPage>("/{slug}")
        .request_listener(Away)
        .redirect_origins(["https://other.example"])
        .mode(Mode::Development)
}

/// Whether a browser takes `url` for another host's: it starts with two of `/` and `\`, once the tabs and line breaks
/// it ignores, and the controls and spaces before it, are dropped.
fn protocol_relative(url: &str) -> bool {
    let kept: String = url.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let kept = kept.trim_start_matches(|c: char| c <= ' ');
    matches!(kept.as_bytes(), [b'/' | b'\\', b'/' | b'\\', ..])
}

/// The `Location` of `response`, which must be a redirect to a path of the host's.
#[track_caller]
fn location(status: StatusCode, location: Option<&str>) -> String {
    assert_eq!(status, StatusCode::SEE_OTHER);
    let location = location.expect("a redirect has a Location").to_owned();
    assert!(!protocol_relative(&location), "another host's: {location}");
    location
}

/// The answer of `app` to `request`, and its body.
async fn call(app: &App, request: Request<Full<Bytes>>) -> (Response<bails::Body>, String) {
    let response = app.clone().call(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    (
        Response::from_parts(parts, bails::Body::empty()),
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

fn get(uri: &str) -> Request<Full<Bytes>> {
    Request::get(uri).body(Full::new(Bytes::new())).unwrap()
}

/// A request for a path no page is mounted at, whose failure [`Away`] maps to a redirect to `to`; by Ajax when `ajax`.
fn away(to: &str, ajax: bool) -> Request<Full<Bytes>> {
    let request = Request::get("/nothing/here").header("away", to);
    let request = if ajax {
        request.header("Bails-Ajax", "1")
    } else {
        request
    };
    request.body(Full::new(Bytes::new())).unwrap()
}

#[test]
fn the_check_of_the_tests_knows_what_a_browser_takes_for_another_host() {
    for url in ["//x", "/\\x", "\\\\x", "\\/x", "/\t/x", "/\n\\x", " //x", "\u{1}//x"] {
        assert!(protocol_relative(url), "{url:?}");
    }
    for url in ["/x", "/", "", "/%2Fx", "/%5Cx", "https://x/", "x//y", "/x//y"] {
        assert!(!protocol_relative(url), "{url:?}");
    }
}

#[tokio::test]
async fn a_path_that_begins_with_a_backslash_comes_back_on_the_host() {
    let mut tester = Tester::new(builder().build());
    tester.set_javascript(false);
    tester.get("/\\evil.example").await;
    tester.assert_page::<PostPage>().assert_text("slug", "\\evil.example");

    // The link a browser without the client follows.
    let href = tester
        .element("go")
        .and_then(|go| go.attribute("href").map(str::to_owned))
        .expect("the link's href");
    assert!(href.starts_with("/%5Cevil.example?"), "{href}");

    // Its answer: the page's new version, at the same page's URL.
    let fetched = tester.fetch_url(href).await;
    let location = location(fetched.status(), fetched.header(LOCATION));
    assert!(location.starts_with("/%5Cevil.example?s="), "{location}");
    tester.get(&location).await;
    tester
        .assert_page::<PostPage>()
        .assert_text("slug", "\\evil.example")
        .assert_text("count", "1");
}

#[tokio::test]
async fn the_error_page_starts_the_page_again_on_the_host() {
    let app = builder().build();
    let (response, body) = call(&app, get("/\\evil.example?s=gone.1")).await;
    assert_eq!(response.status(), StatusCode::GONE);
    assert!(body.contains("<a href=\"/%5Cevil.example\">"), "{body}");
    assert!(!body.contains("href=\"/\\"), "{body}");
}

#[tokio::test]
async fn an_expired_event_without_the_client_goes_back_on_the_host() {
    let app = builder()
        .expired_pages(ExpiredPages::Recreate { notice: false })
        .state_ttl(Duration::from_millis(100))
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(false);
    tester.get("/\\evil.example").await;
    let href = tester
        .element("go")
        .and_then(|go| go.attribute("href").map(str::to_owned))
        .expect("the link's href");
    tokio::time::sleep(Duration::from_millis(250)).await;

    let fetched = tester.fetch_url(href).await;
    let location = location(fetched.status(), fetched.header(LOCATION));
    assert!(location.starts_with("/%5Cevil.example"), "{location}");
}

#[tokio::test]
async fn under_a_base_path_the_backslash_is_written_so_too() {
    let mut tester = Tester::new(builder().base_path("/shop").build());
    tester.set_javascript(false);
    tester.get("/shop/\\evil.example").await;
    tester.assert_page::<PostPage>().assert_text("slug", "\\evil.example");
    let href = tester
        .element("go")
        .and_then(|go| go.attribute("href").map(str::to_owned))
        .expect("the link's href");
    assert!(href.starts_with("/shop/%5Cevil.example?"), "{href}");
    let fetched = tester.fetch_url(href).await;
    let location = location(fetched.status(), fetched.header(LOCATION));
    assert!(location.starts_with("/shop/%5Cevil.example?s="), "{location}");
}

#[tokio::test]
async fn a_request_listener_s_redirect_to_another_host_goes_only_whole() {
    let app = builder().build();

    // Another site's URL, written whole on purpose, of an origin the application lists (#374); the site gets no
    // `Referer` (#372).
    let (response, _) = call(&app, away("https://other.example/", false)).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "https://other.example/");
    assert_eq!(response.headers()[REFERRER_POLICY], "no-referrer");
    let (_, body) = call(&app, away("https://other.example/", true)).await;
    assert!(body.contains("\"redirect\":\"https://other.example/\""), "{body}");

    // A URL a browser would take for another host's is refused, by Ajax too: the failure's own answer goes. So is one
    // of what is not a page (#372).
    for to in [
        "//evil.example/",
        "/\\evil.example/",
        "\\\\evil.example/",
        "javascript:alert('evil.example')",
        "data:text/html,evil.example",
    ] {
        let (response, _) = call(&app, away(to, false)).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{to}");
        assert!(response.headers().get(LOCATION).is_none(), "{to}");
        let (response, body) = call(&app, away(to, true)).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{to}");
        assert!(!body.contains("evil.example"), "{to}: {body}");
    }
}
