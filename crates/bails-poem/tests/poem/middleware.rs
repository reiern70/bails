//! The application behind Poem's middleware: middleware sees its answers, and compression compresses them.

use std::io::Read;
use std::sync::{Arc, Mutex};

use bails_poem::RouteExt;
use bytes::Bytes;
use flate2::read::GzDecoder;
use http::header::{ACCEPT_ENCODING, CONTENT_ENCODING};
use http::{Request, StatusCode};

use poem::middleware::Compression;
use poem::{Endpoint, EndpointExt, Route};

use crate::browser::{Browser, serve};
use crate::pages::app;

#[tokio::test]
async fn middleware_sees_the_application_s_answers() {
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&statuses);
    let route = Route::new().bails(app("")).around(move |endpoint, request| {
        let seen = Arc::clone(&seen);
        async move {
            let response = endpoint.get_response(request).await;
            seen.lock().unwrap().push(response.status().as_u16());
            Ok(response)
        }
    });
    let (address, server) = serve(route).await;
    let mut browser = Browser::new(address).await;

    browser.get("/counter").await;
    browser.get("/nowhere").await;

    assert_eq!(*statuses.lock().unwrap(), [200, 404]);
    server.stop().await;
}

#[tokio::test]
async fn pages_are_compressed_for_the_browsers_that_take_it() {
    let (address, server) = serve(Route::new().bails(app("")).with(Compression::new())).await;
    let mut browser = Browser::new(address).await;

    let plain = browser.get("/counter").await;
    assert_eq!(plain.status, StatusCode::OK);
    assert!(!plain.headers.contains_key(CONTENT_ENCODING));
    assert!(plain.text().contains(">0</span>"), "{}", plain.text());

    let page = browser
        .send(Request::get("/counter").header(ACCEPT_ENCODING, "gzip"), Bytes::new())
        .await;
    assert_eq!(page.headers[CONTENT_ENCODING], "gzip");
    let mut html = String::new();
    GzDecoder::new(&page.body[..]).read_to_string(&mut html).unwrap();
    assert!(html.contains(">0</span>"), "{html}");
    server.stop().await;
}

#[cfg(feature = "compression")]
#[tokio::test]
async fn an_ajax_answer_bails_compressed_is_not_compressed_again() {
    use crate::pages::compressing_app;
    use http::HeaderName;

    let route = Route::new()
        .bails(compressing_app())
        .with(bails_poem::Compression::new());
    let (address, server) = serve(route).await;
    let mut browser = Browser::new(address).await;
    let page = browser
        .send(Request::get("/rows").header(ACCEPT_ENCODING, "gzip"), Bytes::new())
        .await;
    assert_eq!(page.headers[CONTENT_ENCODING], "gzip", "pages are still compressed");
    let mut html = String::new();
    GzDecoder::new(&page.body[..]).read_to_string(&mut html).unwrap();
    let meta = |name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = html.find(&start).unwrap() + start.len();
        html[from..from + html[from..].find('"').unwrap()].to_owned()
    };
    let (state, token) = (meta("bails-state"), meta("bails-token"));

    let answer = browser
        .post(
            "/rows?e=grow.click",
            &[("bails-state", &state), ("bails-token", &token)],
            &[(ACCEPT_ENCODING, "gzip"), (HeaderName::from_static("bails-ajax"), "1")],
        )
        .await;

    assert_eq!(
        answer.headers.get_all(CONTENT_ENCODING).iter().collect::<Vec<_>>(),
        ["gzip"]
    );
    let mut json = String::new();
    GzDecoder::new(&answer.body[..]).read_to_string(&mut json).unwrap();
    assert!(json.contains("row 199"), "{json}");
    server.stop().await;
}
