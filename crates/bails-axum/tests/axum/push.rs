//! Server push (#13) on a real socket: a page's connection stays open, brings what is pushed as it is pushed, and beats
//! on Tokio's timer while nothing is.

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::header::{CONTENT_TYPE, COOKIE, HOST};
use axum::http::{Request, StatusCode};
use bails::push::{PUSH_ATTRIBUTE, PUSH_PATH, Push, TOKEN_PARAM, TopicOf};
use bails::{App, Mode};
use bails_axum::RouterExt;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};

use crate::browser::Browser;
use crate::pages::NewsPage;

const NEWS: TopicOf<()> = TopicOf::new("news");

async fn connect(address: std::net::SocketAddr) -> hyper::client::conn::http1::SendRequest<Body> {
    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    tokio::spawn(driver);
    connection
}

/// The next frame of `body`, as text, at most a second away.
async fn next(body: &mut Incoming) -> String {
    let frame = tokio::time::timeout(Duration::from_secs(1), body.frame())
        .await
        .expect("a frame in time")
        .expect("the connection is open")
        .unwrap();
    String::from_utf8(frame.into_data().unwrap().to_vec()).unwrap()
}

#[tokio::test]
async fn a_page_s_connection_brings_what_is_pushed_and_beats_while_nothing_is() {
    let app = App::builder()
        .mount::<NewsPage>("/news")
        .mode(Mode::Development)
        .push_heartbeat(Duration::from_millis(200))
        .build();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn({
        let app = app.clone();
        async move { axum::serve(listener, Router::new().bails(app)).await }
    });
    let mut browser = Browser::over(connect(address).await, address.to_string());
    let page = browser.get("/news").await;
    let text = page.text();
    let start = format!("{PUSH_ATTRIBUTE}=\"");
    let from = text.find(&start).unwrap_or_else(|| panic!("no subscription in {text}")) + start.len();
    let token = text[from..].split('"').next().unwrap();

    // The page's connection takes a connection of its own, as in a browser.
    let mut events = connect(address).await;
    let request = Request::get(format!("{PUSH_PATH}?{TOKEN_PARAM}={token}"))
        .header(HOST, address.to_string())
        .header(COOKIE, browser.cookie().expect("the page's session"))
        .body(Body::empty())
        .unwrap();
    let response = events.send_request(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], "text/event-stream");
    let mut body = response.into_body();
    assert_eq!(next(&mut body).await, ":\n\n");

    app.pusher().send(NEWS, Push::new().message(json!("hi")));
    let event = next(&mut body).await;
    assert!(event.starts_with("id: ") && event.ends_with("\n\n"), "{event}");
    assert!(event.contains(r#""messages":["hi"]"#), "{event}");

    assert_eq!(next(&mut body).await, ":\n\n", "a heartbeat");
    assert_eq!(next(&mut body).await, ":\n\n", "and another");

    server.abort();
}
