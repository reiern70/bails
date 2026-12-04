//! A smoke test: the application served by Axum on a real socket, and a browser that talks HTTP/1.1 to it.

use axum::Router;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use bails_axum::RouterExt;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};

use crate::browser::Browser;
use crate::pages::app;

#[tokio::test]
async fn a_page_is_served_and_clicked_on_a_real_socket() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, Router::new().bails(app(""))).await });

    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    tokio::spawn(driver);
    let mut browser = Browser::over(connection, address.to_string());

    let page = browser.get("/counter").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    assert!(page.text().contains(">0</span>"), "{}", page.text());

    let answer = browser.click(&page, "/counter", "increment").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">1</span>"), "{}", page.text());

    server.abort();
}
