//! The application behind Salvo's hoops: a hoop sees its answers, and compression compresses them.

use std::io::Read;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use flate2::read::GzDecoder;
use http::HeaderName;
use http::header::{ACCEPT_ENCODING, CONTENT_ENCODING};
use http::{Request, StatusCode};

use salvo_compression::Compression;
use salvo_core::{Depot, FlowCtrl, Handler, Request as SalvoRequest, Response, Router, async_trait};

use crate::browser::{Browser, serve_router};

/// A hoop that notes the status of each answer.
struct Seen(Arc<Mutex<Vec<Option<u16>>>>);

#[async_trait]
impl Handler for Seen {
    async fn handle(
        &self,
        request: &mut SalvoRequest,
        depot: &mut Depot,
        response: &mut Response,
        ctrl: &mut FlowCtrl,
    ) {
        ctrl.call_next(request, depot, response).await;
        self.0
            .lock()
            .unwrap()
            .push(response.status_code.map(|status| status.as_u16()));
    }
}
use crate::pages::{app, compressing_app};

#[tokio::test]
async fn middleware_sees_the_application_s_answers() {
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let hoop = Seen(Arc::clone(&statuses));
    let (address, server) = serve_router(Router::new().hoop(hoop).push(bails_salvo::router(app("")))).await;
    let mut browser = Browser::open(address).await;

    browser.get("/counter").await;
    browser.get("/nowhere").await;

    assert_eq!(*statuses.lock().unwrap(), [Some(200), Some(404)]);
    server.abort();
}

#[tokio::test]
async fn pages_are_compressed_for_the_browsers_that_take_it() {
    let routes = Router::new()
        .hoop(Compression::new().enable_gzip(Default::default()))
        .push(bails_salvo::router(app("")));
    let (address, server) = serve_router(routes).await;
    let mut browser = Browser::open(address).await;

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
    server.abort();
}

#[tokio::test]
async fn an_ajax_answer_bails_compressed_is_not_compressed_again() {
    let routes = Router::new()
        .hoop(Compression::new().enable_gzip(Default::default()))
        .push(bails_salvo::router(compressing_app()));
    let (address, server) = serve_router(routes).await;
    let mut browser = Browser::open(address).await;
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
    server.abort();
}
