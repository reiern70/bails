//! An application in development mode answers only loopback, private and link-local peers (#272), which it reads from
//! the peer of actix-web's request.

use std::net::SocketAddr;

use actix_web::test::{TestRequest, call_service, init_service, read_body};
use bails::Mode;
use bails::ajax::client_url;
use http::StatusCode;

use crate::browser::{Browser, serve};
use crate::pages::{app, app_in};

/// The status and the text of `app`'s answer to a `GET` of `url` from `peer`.
async fn get_from(peer: &str, app: bails::App, url: &str) -> (u16, String) {
    let peer: SocketAddr = peer.parse().unwrap();
    let service = init_service(actix_web::App::new().default_service(bails_actix::service(app))).await;
    let request = TestRequest::get()
        .uri(url)
        .insert_header(("host", "app.test"))
        .peer_addr(peer)
        .to_request();
    let response = call_service(&service, request).await;
    let status = response.status().as_u16();
    let body = read_body(response).await;
    (status, String::from_utf8_lossy(&body).into_owned())
}

#[actix_web::test]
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

#[actix_web::test]
async fn production_answers_a_public_peer() {
    let (status, _) = get_from("203.0.113.9:50000", app_in("", Mode::Production), "/counter").await;
    assert_eq!(status, 200);
}

#[actix_web::test]
async fn a_server_passes_the_peer_on() {
    let bails = app("");
    let (address, server) = serve!(move || actix_web::App::new().default_service(bails_actix::service(bails.clone())));
    let mut browser = Browser::new(address).await;
    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK, "a loopback peer: {}", page.text());
    server.stop(false).await;
}
