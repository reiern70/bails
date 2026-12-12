//! An application in development mode answers only loopback, private and link-local peers (#272), which it reads from
//! the remote address of Rocket's request.

use std::net::SocketAddr;

use bails::Mode;
use bails::ajax::client_url;
use http::StatusCode;
use rocket::local::asynchronous::Client;

use crate::browser::{Browser, mounted, serve};
use crate::pages::{app, app_in};

/// The status and the text of `app`'s answer to a `GET` of `url` from `peer`.
async fn get_from(peer: &str, app: bails::App, url: &str) -> (u16, String) {
    let peer: SocketAddr = peer.parse().unwrap();
    let client = Client::untracked(mounted(app)).await.unwrap();
    let response = client
        .get(url)
        .header(rocket::http::Header::new("Host", "app.test"))
        .remote(peer)
        .dispatch()
        .await;
    let status = response.status().code;
    (status, response.into_string().await.unwrap_or_default())
}

#[tokio::test]
async fn a_public_peer_is_refused_and_a_near_one_served() {
    for url in ["/counter", client_url(), "/_bails/socket", "/nowhere"] {
        let (status, text) = get_from("203.0.113.9:50000", app(""), url).await;
        assert_eq!(status, 403, "{url}");
        assert!(text.contains("development mode"), "{text}");
    }

    for near in ["127.0.0.1:50000", "192.168.0.152:50000", "[::1]:50000"] {
        let (status, _) = get_from(near, app(""), "/counter").await;
        assert_eq!(status, 200, "{near}");
    }
}

#[tokio::test]
async fn production_answers_a_public_peer() {
    let (status, _) = get_from("203.0.113.9:50000", app_in("", Mode::Production), "/counter").await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn a_server_passes_the_peer_on() {
    let (address, server) = serve(mounted(app(""))).await;
    let mut browser = Browser::new(address).await;
    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK, "a loopback peer: {}", page.text());
    server.stop().await;
}
