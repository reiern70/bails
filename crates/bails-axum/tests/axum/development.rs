//! An application in development mode answers only loopback, private and link-local peers (#272), which it reads from
//! Axum's `ConnectInfo`.

use std::net::SocketAddr;

use axum::extract::ConnectInfo;
use axum::http::StatusCode;
use axum::{Extension, Router};
use bails::Mode;
use bails::ajax::client_url;
use bails_axum::RouterExt;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};

use crate::browser::Browser;
use crate::pages::{app, app_in};

/// A router that answers with `app` as if every request came from `peer`.
fn from(peer: &str, app: bails::App) -> Router {
    let peer: SocketAddr = peer.parse().unwrap();
    Router::new().bails(app).layer(Extension(ConnectInfo(peer)))
}

#[tokio::test]
async fn a_public_peer_is_refused_and_a_near_one_served() {
    let mut public = Browser::new(from("203.0.113.9:50000", app("")));
    for url in ["/counter", client_url(), "/_bails/socket", "/nowhere"] {
        let answer = public.get(url).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{url}");
        assert!(answer.text().contains("development mode"), "{}", answer.text());
    }

    for near in ["127.0.0.1:50000", "192.168.0.152:50000", "[::1]:50000"] {
        let mut browser = Browser::new(from(near, app("")));
        let page = browser.get("/counter").await;
        assert_eq!(page.status, StatusCode::OK, "{near}");
    }
}

#[tokio::test]
async fn production_answers_a_public_peer() {
    let mut browser = Browser::new(from("203.0.113.9:50000", app_in("", Mode::Production)));
    assert_eq!(browser.get("/counter").await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_server_with_connect_info_passes_the_peer_on() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new().bails(app(""));
    let server =
        tokio::spawn(
            async move { axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await },
        );

    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    tokio::spawn(driver);
    let mut browser = Browser::over(connection, address.to_string());
    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK, "a loopback peer: {}", page.text());

    server.abort();
}
