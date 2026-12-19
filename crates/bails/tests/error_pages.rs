//! The mounted pages that answer the application's errors (#1029).

use bails::access::{Access, AccessContext};
use bails::{
    App, AppBuilder, Component, ComponentExt, Error, ErrorKind, ErrorPage, Label, Link, Mode, Page, PageContext,
    Result, template,
};
use bytes::Bytes;
use http::header::{ACCEPT, ALLOW, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/counter.html")]
struct FailedView;

#[derive(Serialize, Deserialize)]
struct Failed {
    text: String,
    clicks: u32,
}

#[derive(Serialize, Deserialize)]
struct Shape {
    shape: String,
}

/// The page of the errors, which fails itself in the shapes that say so.
struct FailedPage;

impl Page for FailedPage {
    type Params = Shape;
    type State = Failed;

    fn access(params: Option<&Shape>, _cx: &AccessContext<'_>) -> Access {
        match params {
            Some(params) if params.shape == "refused" => Access::Deny,
            _ => Access::Allow,
        }
    }

    async fn init(params: Shape, cx: &PageContext<'_>) -> Result<Failed> {
        match params.shape.as_str() {
            "failing" => return Err(Error::new(ErrorKind::Internal, "the page for the error failed")),
            "panicking" => panic!("the page for the error panicked"),
            "leaving" => assert!(cx.redirect::<WorkPage>(Work { what: "well".into() })?),
            _ => {}
        }
        let Some(error) = cx.error_page() else {
            return Ok(Failed {
                text: "no error".into(),
                clicks: 0,
            });
        };
        Ok(Failed {
            text: format!(
                "{} {:?} seen={} restart={} home={} details={}",
                error.status().as_u16(),
                error.kind(),
                cx.cookie("theme").unwrap_or("none"),
                error.restart_url().unwrap_or("none"),
                error.home_url().unwrap_or("none"),
                error.details().unwrap_or("none"),
            ),
            clicks: 0,
        })
    }

    fn build(_state: &Failed) -> Box<dyn Component<Failed>> {
        Box::new(FailedView {
            count: Label::new(|failed: &Failed| format!("{} clicks={}", failed.text, failed.clicks)),
            increment: Link::new(|failed: &mut Failed, _| failed.clicks += 1),
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Work {
    what: String,
}

struct WorkPage;

impl Page for WorkPage {
    type Params = Work;
    type State = Work;

    async fn init(params: Work, _cx: &PageContext<'_>) -> Result<Work> {
        match params.what.as_str() {
            "broken" => Err(Error::new(ErrorKind::Internal, "secret: the database is down")),
            "panic" => panic!("secret: a panic"),
            "forbidden" => Err(Error::new(ErrorKind::Forbidden, "secret: not yours")),
            _ => Ok(params),
        }
    }

    fn build(_state: &Work) -> Box<dyn Component<Work>> {
        Box::new(FailedView {
            count: Label::new(|work: &Work| work.what.clone()),
            increment: Link::new(|_: &mut Work, _| {}).visible_when(|_: &Work| true),
        })
    }
}

const KINDS: [ErrorKind; 5] = [
    ErrorKind::NotFound,
    ErrorKind::BadRequest,
    ErrorKind::Forbidden,
    ErrorKind::Expired,
    ErrorKind::Internal,
];

fn builder(shape: &str) -> AppBuilder {
    let builder = App::builder()
        .mount::<FailedPage>("/failed/{shape}")
        .mount::<WorkPage>("/work/{what}")
        .error_pages(|page: &ErrorPage<'_>| format!("plain {}", page.status().as_u16()));
    KINDS.into_iter().fold(builder, |builder, kind| {
        builder.error_page::<FailedPage>(kind, Shape { shape: shape.into() })
    })
}

async fn send(app: &mut App, method: Method, url: &str, headers: &[(&str, &str)], body: &str) -> Response<String> {
    let mut request = Request::builder().method(method).uri(url).header(HOST, "app.test");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(Full::new(Bytes::from(body.to_owned()))).unwrap();
    let (parts, body) = app.call(request).await.unwrap().into_parts();
    let body = body.collect().await.unwrap().to_bytes();
    Response::from_parts(parts, String::from_utf8(body.to_vec()).unwrap())
}

async fn get(app: &mut App, url: &str) -> Response<String> {
    send(app, Method::GET, url, &[], "").await
}

fn cookie(response: &Response<String>) -> String {
    let last = response.headers().get_all(SET_COOKIE).iter().next_back();
    last.expect("a cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

fn meta(html: &str, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let from = html.find(&start).expect("the meta element") + start.len();
    html[from..].split('"').next().unwrap().replace("&amp;", "&")
}

#[tokio::test]
async fn each_error_is_answered_by_the_page_with_its_status_and_without_details_in_production() {
    let mut app = builder("plain").build();
    for (url, status, shown) in [
        ("/nowhere", 404, "404 NotFound seen=dark restart=none"),
        ("/work/forbidden", 403, "403 Forbidden seen=dark restart=none"),
        ("/work/broken", 500, "500 Internal seen=dark restart=none"),
        ("/work/panic", 500, "500 Internal seen=dark restart=none"),
        ("/work/well?s=1.1", 410, "410 Expired seen=dark restart=/work/well home"),
    ] {
        let answer = send(&mut app, Method::GET, url, &[("cookie", "theme=dark")], "").await;
        let html = answer.body();

        assert_eq!(answer.status().as_u16(), status, "{url}");
        assert!(answer.headers().get(LOCATION).is_none(), "{url}");
        assert!(html.contains(shown), "{html}");
        assert!(html.contains("details=none"), "{html}");
        assert!(!html.contains("secret"), "{html}");
    }
}

#[tokio::test]
async fn the_details_show_in_development() {
    let mut app = builder("plain").mode(Mode::Development).build();

    let answer = get(&mut app, "/work/broken").await;

    assert!(
        answer.body().contains("secret: the database is down"),
        "{}",
        answer.body()
    );
}

#[tokio::test]
async fn the_page_takes_events_at_its_own_url() {
    let mut app = builder("plain").mode(Mode::Development).build();
    let shown = get(&mut app, "/nowhere").await;
    let cookie = cookie(&shown);
    let html = shown.body();
    assert!(html.contains("/failed/plain?"), "{html}");

    let form = form_urlencoded::Serializer::new(String::new())
        .append_pair("bails-state", &meta(html, "bails-state"))
        .append_pair("bails-token", &meta(html, "bails-token"))
        .finish();
    let headers = [
        (COOKIE.as_str(), cookie.as_str()),
        (ORIGIN.as_str(), "http://app.test"),
        (CONTENT_TYPE.as_str(), "application/x-www-form-urlencoded"),
    ];
    let went = send(
        &mut app,
        Method::POST,
        "/failed/plain?e=increment.click",
        &headers,
        &form,
    )
    .await;
    assert_eq!(went.status(), StatusCode::SEE_OTHER, "{}", went.body());

    let url = went.headers()[LOCATION].to_str().unwrap().to_owned();
    let again = send(&mut app, Method::GET, &url, &headers[..1], "").await;
    assert_eq!(again.status(), StatusCode::OK);
    assert!(again.body().contains("404 NotFound"), "{}", again.body());
    assert!(again.body().contains("clicks=1"), "{}", again.body());
}

#[tokio::test]
async fn a_page_that_fails_gives_way_to_the_plain_error_page() {
    for shape in ["failing", "panicking", "refused", "leaving"] {
        let mut app = builder(shape).build();

        let answer = get(&mut app, "/nowhere").await;

        assert_eq!(answer.status(), StatusCode::NOT_FOUND, "{shape}");
        assert_eq!(answer.body(), "plain 404", "{shape}");
        assert!(answer.headers().get(SET_COOKIE).is_none(), "{shape}");
    }
}

#[tokio::test]
async fn a_request_that_shows_no_page_gets_none() {
    let mut app = builder("plain").build();

    let picture = send(
        &mut app,
        Method::GET,
        "/no.png",
        &[(ACCEPT.as_str(), "image/avif,*/*;q=0.8")],
        "",
    )
    .await;
    assert_eq!((picture.status().as_u16(), picture.body().as_str()), (404, "plain 404"));
    assert!(picture.headers().get(SET_COOKIE).is_none());

    let ajax = send(&mut app, Method::GET, "/nowhere", &[("bails-ajax", "1")], "").await;
    assert!(!ajax.body().contains("404 NotFound"), "{}", ajax.body());
}

#[tokio::test]
async fn a_post_from_another_site_makes_no_session() {
    let mut app = builder("plain").build();

    let foreign = send(
        &mut app,
        Method::POST,
        "/work/well?e=increment.click",
        &[("origin", "http://evil.test")],
        "",
    )
    .await;
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    assert_eq!(foreign.body(), "plain 403");
    assert!(foreign.headers().get(SET_COOKIE).is_none());

    let own = send(
        &mut app,
        Method::POST,
        "/work/well",
        &[("origin", "http://app.test")],
        "",
    )
    .await;
    assert_eq!(own.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(own.headers()[ALLOW], "GET, HEAD");
    assert!(own.body().contains("405 BadRequest"), "{}", own.body());
}

#[tokio::test]
async fn under_a_base_path_the_page_writes_its_own_url_below_it() {
    let mut app = builder("plain").base_path("/shop").mode(Mode::Development).build();

    let answer = get(&mut app, "/shop/nowhere").await;

    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    assert!(answer.body().contains("\"/shop/failed/plain?"), "{}", answer.body());
}

#[test]
#[should_panic(expected = "cannot make the page for the errors of kind NotFound")]
fn a_page_that_is_not_mounted_is_refused_at_startup() {
    let _ = App::builder()
        .error_page::<FailedPage>(ErrorKind::NotFound, Shape { shape: "plain".into() })
        .build();
}
