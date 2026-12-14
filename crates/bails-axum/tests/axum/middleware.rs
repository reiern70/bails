//! The application behind tower middleware: tracing, compression, timeouts and body limits.

use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::header::{ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH};
use axum::http::{HeaderName, Request, StatusCode};
use axum::response::Response;
use bails_axum::RouterExt;
use flate2::read::GzDecoder;
use tower_http::compression::CompressionLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;

use crate::browser::Browser;
use crate::pages::{app, compressing_app};

#[tokio::test]
async fn tracing_sees_the_application_s_answers() {
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&statuses);
    let trace = TraceLayer::new_for_http().on_response(move |response: &Response, _: Duration, _: &Span| {
        seen.lock().unwrap().push(response.status());
    });
    let mut browser = Browser::new(Router::new().bails(app("")).layer(trace));

    browser.get("/counter").await;
    browser.get("/nowhere").await;

    assert_eq!(*statuses.lock().unwrap(), [StatusCode::OK, StatusCode::NOT_FOUND]);
}

#[tokio::test]
async fn pages_are_compressed_for_the_browsers_that_take_it() {
    let mut browser = Browser::new(Router::new().bails(app("")).layer(CompressionLayer::new()));

    let plain = browser.get("/counter").await;
    assert!(!plain.headers.contains_key(CONTENT_ENCODING));
    assert!(plain.text().contains(">0</span>"), "{}", plain.text());

    let page = browser
        .send(Request::get("/counter").header(ACCEPT_ENCODING, "gzip"), Body::empty())
        .await;
    assert_eq!(page.headers[CONTENT_ENCODING], "gzip");
    let mut html = String::new();
    GzDecoder::new(&page.body[..]).read_to_string(&mut html).unwrap();
    assert!(html.contains(">0</span>"), "{html}");
}

#[tokio::test]
async fn an_ajax_answer_bails_compressed_is_not_compressed_again() {
    let mut browser = Browser::new(Router::new().bails(compressing_app()).layer(CompressionLayer::new()));
    let page = browser.get("/counter").await;
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));

    let answer = browser
        .post(
            "/counter?e=increment.click",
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
    assert!(json.starts_with("{\"v\":1"), "{json}");
}

#[tokio::test(start_paused = true)]
async fn a_page_that_takes_too_long_times_out() {
    let timeout = TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(1));
    let mut browser = Browser::new(Router::new().bails(app("")).layer(timeout));

    assert_eq!(browser.get("/counter").await.status, StatusCode::OK);
    let start = tokio::time::Instant::now();
    assert_eq!(browser.get("/slow").await.status, StatusCode::REQUEST_TIMEOUT);
    assert_eq!(
        start.elapsed(),
        Duration::from_secs(1),
        "the slow page was not waited for"
    );
}

#[tokio::test]
async fn a_body_over_the_limit_is_refused_however_it_is_sent() {
    let limit = RequestBodyLimitLayer::new(1024);
    let mut browser = Browser::new(Router::new().bails(app("")).layer(limit));
    let page = browser.get("/counter").await;
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
    let padding = "x".repeat(2048);
    let form = [
        ("bails-state", state.as_str()),
        ("bails-token", token.as_str()),
        ("padding", padding.as_str()),
    ];
    let url = "/counter?e=increment.click";

    let streamed = browser.post(url, &form, &[]).await;
    assert_eq!(streamed.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", streamed.text());

    let length = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form)
        .finish()
        .len()
        .to_string();
    let announced = browser.post(url, &form, &[(CONTENT_LENGTH, &length)]).await;
    assert_eq!(announced.status, StatusCode::PAYLOAD_TOO_LARGE);

    let small = browser.click(&page, "/counter", "increment").await;
    assert_eq!(small.status, StatusCode::SEE_OTHER, "{}", small.text());
}
