//! A form's fields are made only once its request token is checked (#1674): the body of a refused request, all short
//! fields, takes no more memory than its bytes. It is measured in a process of its own, hence a file of its own.
#![cfg(target_os = "linux")]

use bails::{App, Component, DuplicateTabs, Label, Link, Page, PageContext, Result, template};
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http::{Request, StatusCode};
use http_body_util::Full;
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/counter.html")]
struct PlainView;

#[derive(Default, Serialize, Deserialize)]
struct Plain;

struct PlainPage;

impl Page for PlainPage {
    type Params = ();
    type State = Plain;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Plain> {
        Ok(Plain)
    }

    fn build(_state: &Plain) -> Box<dyn Component<Plain>> {
        Box::new(PlainView {
            count: Label::new(|_: &Plain| 0),
            increment: Link::new(|_: &mut Plain, _| {}),
        })
    }
}

/// The most memory the process ever held, in KiB.
fn peak() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("VmHWM:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// Posts `body` as a form to `url`: the status of the answer.
async fn post(app: &mut App, url: &str, cookie: Option<&str>, body: impl Into<Bytes>) -> StatusCode {
    let mut request = Request::post(url)
        .header(HOST, "app.test")
        .header(ORIGIN, "http://app.test")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(cookie) = cookie {
        request = request.header(COOKIE, cookie);
    }
    let request = request.body(Full::new(body.into())).unwrap();
    app.call(request).await.unwrap().status()
}

#[tokio::test]
async fn a_form_without_its_token_is_refused_before_its_fields_are_made() {
    let mut app = App::builder()
        .mount::<PlainPage>("/plain")
        .duplicate_tabs(DuplicateTabs::Fork)
        .build();
    let page = Request::get("/plain").header(HOST, "app.test");
    let page = app.call(page.body(Full::<Bytes>::default()).unwrap()).await.unwrap();
    let cookie = page.headers()[SET_COOKIE].to_str().unwrap().split(';').next().unwrap();
    let wrong = post(&mut app, "/plain?e=increment.click", Some(cookie), "bails-token=wrong").await;
    assert_eq!(wrong, StatusCode::FORBIDDEN);

    // Just under the default limit of 1 MiB: half a million fields.
    let fields = "a&".repeat(500_000);
    let many = Bytes::from(format!("{fields}bails-token=wrong&bails-fork=1"));
    let before = peak();
    for (url, cookie, refused) in [
        ("/plain?e=increment.click", Some(cookie), StatusCode::FORBIDDEN),
        ("/plain?e=increment.click", None, StatusCode::GONE),
        ("/plain", Some(cookie), StatusCode::FORBIDDEN),
    ] {
        let status = post(&mut app, url, cookie, many.clone()).await;
        assert_eq!(status, refused, "{url}");
        let grown = peak() - before;
        assert!(grown < 8 * 1024, "{url} took {grown} KiB");
    }
}
