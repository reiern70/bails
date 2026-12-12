//! An application in development mode answers only loopback, private and link-local peers (#272), which the adapter
//! passes on from Salvo's request.

use std::net::SocketAddr;

use bails::Mode;
use bails::ajax::client_url;
use http::StatusCode;
use salvo_core::{Depot, FlowCtrl, Request, Response, Router, handler};

use crate::browser::{Browser, serve, serve_router};
use crate::pages::app_in;

/// Gives the request the peer its `x-peer` header names, as a proxy's hoop would.
#[handler]
async fn named_peer(request: &mut Request, depot: &mut Depot, response: &mut Response, ctrl: &mut FlowCtrl) {
    let named = request
        .header::<String>("x-peer")
        .and_then(|peer| peer.parse::<SocketAddr>().ok());
    if let Some(peer) = named {
        *request.remote_addr_mut() = peer.into();
    }
    ctrl.call_next(request, depot, response).await;
}

/// The status and the text of the answer of `app`, behind the peer's hoop, to a `GET` of `url` from `peer`.
async fn get(mode: Mode, peer: &str, url: &str) -> (StatusCode, String) {
    let (address, server) = serve_router(
        Router::new()
            .hoop(named_peer)
            .push(bails_salvo::router(app_in("", mode))),
    )
    .await;
    let answer = Browser::open(address)
        .await
        .send(http::Request::get(url).header("x-peer", peer), bytes::Bytes::new())
        .await;
    server.abort();
    (answer.status, answer.text().to_owned())
}

#[tokio::test]
async fn a_public_peer_is_refused_and_a_near_one_served() {
    for url in ["/counter", client_url(), "/_bails/socket", "/nowhere"] {
        let (status, text) = get(Mode::Development, "203.0.113.9:50000", url).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{url}");
        assert!(text.contains("development mode"), "{text}");
    }
    for near in ["127.0.0.1:50000", "192.168.0.152:50000", "[::1]:50000"] {
        assert_eq!(
            get(Mode::Development, near, "/counter").await.0,
            StatusCode::OK,
            "{near}"
        );
    }
}

#[tokio::test]
async fn production_answers_a_public_peer() {
    assert_eq!(
        get(Mode::Production, "203.0.113.9:50000", "/counter").await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn the_server_passes_the_peer_on() {
    let (address, server) = serve(app_in("", Mode::Development)).await;
    let page = Browser::open(address).await.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK, "a loopback peer: {}", page.text());
    server.abort();
}
