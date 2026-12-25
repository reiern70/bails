//! WebSockets (#14): a page's socket served by Axum on a real connection, its handshake checked by the application,
//! its pushes and the answers to its events passed on, and the frames the protocol has none of refused.

use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use bails::push::{PUSH_ATTRIBUTE, Push, TOKEN_PARAM, TopicOf};
use bails::socket::SOCKET_PATH;
use bails::{App, Mode};
use bails_axum::RouterExt;
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Response;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::browser::{Answer, Browser};
use crate::pages::TalkPage;

const TALK: TopicOf<()> = TopicOf::new("talk");

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn app(websockets: bool) -> App {
    let builder = App::builder()
        .mount::<TalkPage>("/talk")
        .mode(Mode::Development)
        .body_limit(1024)
        .push_heartbeat(Duration::from_millis(300));
    if websockets { builder.websockets() } else { builder }.build()
}

async fn serve(app: App) -> (SocketAddr, JoinHandle<std::io::Result<()>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, Router::new().bails(app)).await });
    (address, server)
}

/// The talk page, opened by a browser of its own.
async fn open_page(address: SocketAddr) -> (Browser, Answer) {
    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    tokio::spawn(driver);
    let mut browser = Browser::over(connection, address.to_string());
    let page = browser.get("/talk").await;
    (browser, page)
}

/// Opens the socket of `page`, with `origin` when given.
async fn open(address: SocketAddr, browser: &Browser, page: &Answer, origin: Option<&str>) -> Result<Socket, Error> {
    handshake(address, browser, page, origin)
        .await
        .map(|(socket, _)| socket)
}

/// Opens the socket of `page`, with `origin` when given: the socket and the answer to its handshake.
async fn handshake(
    address: SocketAddr,
    browser: &Browser,
    page: &Answer,
    origin: Option<&str>,
) -> Result<(Socket, Response), Error> {
    let text = page.text();
    let start = format!("{PUSH_ATTRIBUTE}=\"");
    let from = text.find(&start).unwrap_or_else(|| panic!("no subscription in {text}")) + start.len();
    let token = text[from..].split('"').next().unwrap();
    let mut request = format!("ws://{address}{SOCKET_PATH}?{TOKEN_PARAM}={token}")
        .into_client_request()
        .unwrap();
    let headers = request.headers_mut();
    headers.insert("cookie", browser.cookie().expect("a session").parse().unwrap());
    if let Some(origin) = origin {
        headers.insert("origin", origin.parse().unwrap());
    }
    tokio_tungstenite::connect_async(request).await
}

/// The next message, at most a second away.
async fn next(socket: &mut Socket) -> Option<Message> {
    tokio::time::timeout(Duration::from_secs(1), futures_util::StreamExt::next(socket))
        .await
        .expect("a message in time")
        .map(|message| message.expect("no error"))
}

/// The next text frame, as JSON, past the pings.
async fn frame(socket: &mut Socket) -> Value {
    loop {
        match next(socket).await {
            Some(Message::Text(text)) => return serde_json::from_str(&text).unwrap(),
            Some(Message::Ping(_)) => {}
            other => panic!("not a text frame: {other:?}"),
        }
    }
}

#[tokio::test]
async fn behind_a_proxy_that_removes_the_base_path_the_socket_opens_without_it() {
    let app = App::builder()
        .base_path("/shop")
        .base_path_stripped(true)
        .mount::<TalkPage>("/talk")
        .mode(Mode::Development)
        .websockets()
        .build();
    let (address, server) = serve(app).await;
    let (browser, page) = open_page(address).await;
    assert!(page.text().contains("/shop/_bails/socket"), "{}", page.text());
    let origin = format!("http://{address}");
    assert!(open(address, &browser, &page, Some(&origin)).await.is_ok());
    server.abort();
}

#[tokio::test]
async fn the_answer_to_the_handshake_carries_the_security_headers() {
    let (address, server) = serve(app(true)).await;
    let (browser, page) = open_page(address).await;
    let origin = format!("http://{address}");

    let (_socket, answer) = handshake(address, &browser, &page, Some(&origin)).await.unwrap();

    assert_eq!(answer.status(), http::StatusCode::SWITCHING_PROTOCOLS);
    let headers = answer.headers();
    assert!(headers.contains_key("sec-websocket-accept"), "{headers:?}");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["referrer-policy"], "strict-origin-when-cross-origin");
    assert_eq!(headers.get_all("upgrade").iter().count(), 1, "{headers:?}");
    assert_eq!(headers.get_all("connection").iter().count(), 1, "{headers:?}");
    server.abort();
}

#[tokio::test]
async fn a_page_s_socket_brings_its_pushes_answers_its_events_and_beats() {
    let app = app(true);
    let (address, server) = serve(app.clone()).await;
    let (browser, page) = open_page(address).await;
    let origin = format!("http://{address}");
    let mut socket = open(address, &browser, &page, Some(&origin)).await.unwrap();

    assert_eq!(frame(&mut socket).await, json!({ "v": 1, "events": true }));

    app.pusher().send(TALK, Push::new().message(json!("hi")));
    assert_eq!(frame(&mut socket).await["push"]["messages"], json!(["hi"]));

    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("bails-state", &page.meta("bails-state"))
        .append_pair("bails-token", &page.meta("bails-token"))
        .finish();
    let event = json!({ "event": 1, "url": "/talk?e=say.click", "body": body });
    futures_util::SinkExt::send(&mut socket, Message::text(event.to_string()))
        .await
        .unwrap();
    let mut frames = [frame(&mut socket).await, frame(&mut socket).await];
    frames.sort_by_key(|frame| frame.get("push").is_some());
    let [answer, push] = frames;
    assert_eq!(answer["re"], 1);
    assert_eq!(answer["answer"]["updates"][0]["id"], "bails-talk");
    assert_eq!(push["push"]["messages"], json!(["said"]));

    match next(&mut socket).await {
        Some(Message::Ping(_)) => {}
        other => panic!("a heartbeat, not {other:?}"),
    }

    futures_util::SinkExt::send(&mut socket, Message::binary(vec![1, 2, 3]))
        .await
        .unwrap();
    loop {
        match next(&mut socket).await {
            Some(Message::Close(Some(close))) => {
                assert_eq!(close.code, CloseCode::Unsupported, "the protocol sends text");
                break;
            }
            Some(Message::Ping(_)) => {}
            other => panic!("a close, not {other:?}"),
        }
    }
    server.abort();
}

#[tokio::test]
async fn a_socket_is_refused_before_the_upgrade_or_closed_when_a_frame_is_too_large() {
    let (address, server) = serve(app(true)).await;
    let (browser, page) = open_page(address).await;

    match open(address, &browser, &page, None).await {
        Err(Error::Http(response)) => assert_eq!(response.status(), 403, "without an origin"),
        other => panic!("refused, not {:?}", other.map(|_| ())),
    }
    match open(address, &browser, &page, Some("http://elsewhere.test")).await {
        Err(Error::Http(response)) => assert_eq!(response.status(), 403, "from another site"),
        other => panic!("refused, not {:?}", other.map(|_| ())),
    }

    let mut socket = open(address, &browser, &page, Some(&format!("http://{address}")))
        .await
        .unwrap();
    frame(&mut socket).await;
    let _ = futures_util::SinkExt::send(&mut socket, Message::text("x".repeat(20_000))).await;
    let closed = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            match futures_util::StreamExt::next(&mut socket).await {
                Some(Ok(Message::Ping(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(other)) => panic!("closed, not {other:?}"),
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "a frame past the body limit closes the socket");
    server.abort();

    let (address, server) = serve(app(false)).await;
    let (browser, page) = open_page(address).await;
    match open(address, &browser, &page, Some(&format!("http://{address}"))).await {
        Err(Error::Http(response)) => assert_eq!(response.status(), 404, "the application takes no sockets"),
        other => panic!("refused, not {:?}", other.map(|_| ())),
    }
    server.abort();
}
