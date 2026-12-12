//! An application in development mode answers only loopback, private and link-local peers (#272), which the server
//! passes on from the connection it accepted.

use std::net::SocketAddr;

use bails::Mode;
use bails::ajax::client_url;
use bytes::Bytes;
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Empty};
use plain_hyper::Served;

use crate::browser::{Browser, serve};
use crate::pages::app_in;

/// The status and the text of the answer of `served` to a `GET` of `url` from `peer`.
async fn get(served: &Served, peer: &str, url: &str) -> (StatusCode, String) {
    let peer: SocketAddr = peer.parse().unwrap();
    let request = Request::get(url)
        .header("host", "app.test")
        .body(Empty::<Bytes>::new())
        .unwrap();
    let (parts, body) = served.answer(peer, request).await.into_parts();
    let body = body.collect().await.unwrap().to_bytes();
    (parts.status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn a_public_peer_is_refused_and_a_near_one_served() {
    let served = Served::new(app_in(Mode::Development));
    for url in ["/counter", client_url(), "/_bails/socket", "/nowhere"] {
        let (status, text) = get(&served, "203.0.113.9:50000", url).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{url}");
        assert!(text.contains("development mode"), "{text}");
    }
    for near in ["127.0.0.1:50000", "192.168.0.152:50000", "[::1]:50000"] {
        assert_eq!(get(&served, near, "/counter").await.0, StatusCode::OK, "{near}");
    }
}

#[tokio::test]
async fn production_answers_a_public_peer() {
    let served = Served::new(app_in(Mode::Production));
    assert_eq!(get(&served, "203.0.113.9:50000", "/counter").await.0, StatusCode::OK);
}

#[tokio::test]
async fn the_server_passes_the_peer_on() {
    let (address, server) = serve(app_in(Mode::Development)).await;
    let page = Browser::open(address).await.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK, "a loopback peer: {}", page.text());
    server.abort();
}
