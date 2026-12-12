//! An application in development mode answers only loopback, private and link-local peers (#272), which it reads from
//! the peer of Poem's request.

use std::io;
use std::net::SocketAddr;

use bails::Mode;
use bails::ajax::client_url;
use bails_poem::RouteExt;
use http::StatusCode;
use poem::Route;
use poem::http::uri::Scheme;
use poem::listener::{Acceptor, Listener, TcpAcceptor, TcpListener};
use poem::web::{LocalAddr, RemoteAddr};
use tokio::net::TcpStream;

use crate::browser::{Browser, serve, serve_on};
use crate::pages::{app, app_in};

/// Takes connections as a TCP listener does, but says they come from `peer`.
struct Pretending {
    tcp: TcpAcceptor,
    peer: SocketAddr,
}

impl Acceptor for Pretending {
    type Io = TcpStream;

    fn local_addr(&self) -> Vec<LocalAddr> {
        self.tcp.local_addr()
    }

    async fn accept(&mut self) -> io::Result<(TcpStream, LocalAddr, RemoteAddr, Scheme)> {
        let (stream, local, _, scheme) = self.tcp.accept().await?;
        Ok((stream, local, RemoteAddr(self.peer.into()), scheme))
    }
}

/// The status and the text of `app`'s answer to a `GET` of `url` from `peer`.
async fn get_from(peer: &str, app: bails::App, url: &str) -> (u16, String) {
    let tcp = TcpListener::bind("127.0.0.1:0").into_acceptor().await.unwrap();
    let peer = peer.parse().unwrap();
    let (address, server) = serve_on(Pretending { tcp, peer }, Route::new().bails(app));
    let answer = Browser::new(address).await.get(url).await;
    server.stop().await;
    (answer.status.as_u16(), answer.text().to_owned())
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
    let bails = app("");
    let (address, server) = serve(Route::new().bails(bails)).await;
    let mut browser = Browser::new(address).await;
    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK, "a loopback peer: {}", page.text());
    server.stop().await;
}
