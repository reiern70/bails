//! Uploads on a real socket (#178): a request the application refuses before it reads its body is refused, and one it
//! takes is read. actix-web's `HttpServer` sends `100 Continue` itself before the application sees the request, so a
//! client that waits for it sends the body of a request that is then refused unread; a server built with actix-http and
//! `bails_actix::continue_on_read` sends it only once the application reads the body, so that client never sends it
//! (#746).

use std::net::SocketAddr;
use std::time::Duration;

use actix_http::HttpService;
use actix_service::map_config;
use actix_web::dev::{AppConfig, Extensions, Server};
use bails::{Answer, App, Callers, Resource, ResourceBody, ResourceContext, Result};
use http::{Method, Request};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::browser::{Browser, serve};

/// Takes 16 bytes at most, from anyone, as they come.
struct Hook;

impl Resource for Hook {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const CALLERS: Callers = Callers::Anyone;
    const BODY: ResourceBody = ResourceBody::streamed().limit(16);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let mut body = cx.body_stream()?;
        while body.chunk().await?.is_some() {}
        Ok(Answer::text(format!("{} bytes", body.read())))
    }
}

/// Takes uploads from the application's pages alone.
struct Upload;

impl Resource for Upload {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed().limit(1024);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let mut body = cx.body_stream()?;
        while body.chunk().await?.is_some() {}
        Ok(Answer::text("kept"))
    }
}

fn uploads() -> App {
    App::builder()
        .mount_resource::<Hook>("/hook")
        .mount_resource::<Upload>("/upload")
        .build()
}

/// Serves the uploads with actix-web's `HttpServer`.
fn serve_uploads() -> SocketAddr {
    let app = uploads();
    let (address, _server) = serve!(move || actix_web::App::new().default_service(bails_actix::service(app.clone())));
    address
}

/// Serves the uploads, beside a route of actix-web's that counts the bytes of its body, with a server built by hand,
/// which sends `100 Continue` only once the body is read, with one worker.
fn serve_continued_uploads() -> SocketAddr {
    let app = uploads();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = Server::build()
        .workers(1)
        .listen("bails", listener, move || {
            let site = actix_web::App::new()
                .route(
                    "/count",
                    actix_web::web::post()
                        .to(|body: actix_web::web::Bytes| async move { format!("{} bytes", body.len()) }),
                )
                .default_service(bails_actix::service(app.clone()));
            let (expect, service) = bails_actix::continue_on_read(map_config(site, |_| AppConfig::default()));
            HttpService::build()
                .on_connect_ext(|io: &TcpStream, data: &mut Extensions| bails_actix::on_connect(io, data))
                .expect(expect)
                .finish(service)
                .tcp()
        })
        .unwrap()
        .run();
    actix_web::rt::spawn(server);
    address
}

/// Sends the head of a `POST` to `path` that says its body has `length` bytes and waits for `100 Continue`, then, should
/// the server ask for it, the body: all the server answered.
async fn expect_continue(address: SocketAddr, path: &str, length: usize) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nContent-Type: \
         application/octet-stream\r\nContent-Length: {length}\r\nExpect: 100-continue\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    let mut answered = Vec::new();
    let mut sent = false;
    let mut buffer = [0u8; 4096];
    loop {
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buffer))
            .await
            .expect("the server answers");
        let read = read.unwrap();
        if read == 0 {
            break;
        }
        answered.extend_from_slice(&buffer[..read]);
        let text = String::from_utf8_lossy(&answered).into_owned();
        if !sent && text.starts_with("HTTP/1.1 100 Continue\r\n\r\n") {
            let _ = stream.write_all(&vec![b'x'; length]).await;
            sent = true;
        }
        // The final answer's head, and its body when it says how long it is.
        let last = text.rsplit("HTTP/1.1 ").next().unwrap_or_default();
        if !last.starts_with("100") && last.contains("\r\n\r\n") {
            let (head, body) = last.split_once("\r\n\r\n").unwrap();
            let length = head
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length: ")
                        .map(str::to_owned)
                })
                .and_then(|length| length.trim().parse::<usize>().ok());
            if length.is_none_or(|length| body.len() >= length) {
                break;
            }
        }
    }
    String::from_utf8_lossy(&answered).into_owned()
}

#[actix_web::test]
async fn a_body_the_application_refuses_unread_is_refused() {
    let address = serve_uploads();

    // `HttpServer` sends `100 Continue` before the application sees the request.
    let too_large = expect_continue(address, "/hook", 1_000_000).await;
    assert!(
        too_large.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 413 "),
        "{too_large}"
    );

    let no_token = expect_continue(address, "/upload", 10).await;
    assert!(
        no_token.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 403 "),
        "{no_token}"
    );

    // A body the resource takes is asked for, and read.
    let taken = expect_continue(address, "/hook", 10).await;
    assert!(
        taken.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 "),
        "{taken}"
    );
    assert!(taken.ends_with("10 bytes"), "{taken}");
}

#[actix_web::test]
async fn a_server_built_with_continue_on_read_never_asks_for_a_body_it_refuses() {
    let address = serve_continued_uploads();

    let too_large = expect_continue(address, "/hook", 1_000_000).await;
    assert!(too_large.starts_with("HTTP/1.1 413 "), "{too_large}");
    assert!(!too_large.contains("100 Continue"), "{too_large}");

    let no_token = expect_continue(address, "/upload", 10).await;
    assert!(no_token.starts_with("HTTP/1.1 403 "), "{no_token}");
    assert!(!no_token.contains("100 Continue"), "{no_token}");

    // A body the resource takes is asked for, and read.
    let taken = expect_continue(address, "/hook", 10).await;
    assert!(
        taken.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 "),
        "{taken}"
    );
    assert!(taken.ends_with("10 bytes"), "{taken}");

    // So is one that a route of actix-web's takes.
    let counted = expect_continue(address, "/count", 10).await;
    assert!(
        counted.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 "),
        "{counted}"
    );
    assert!(counted.ends_with("10 bytes"), "{counted}");

    // A request that does not wait for `100 Continue` is answered as any other.
    let mut browser = Browser::new(address).await;
    let sent = browser.send(Request::post("/hook"), vec![b'x'; 10]).await;
    assert_eq!(sent.text(), "10 bytes");
}

/// Everything the server answers on one connection to a chunked `POST` to `/hook` whose body is `chunks`, with a `GET`
/// right behind it, until it closes the connection or stays quiet for two seconds.
async fn chunked_then_get(address: SocketAddr, chunks: &str) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let sent = format!(
        "POST /hook HTTP/1.1\r\nHost: {address}\r\nTransfer-Encoding: chunked\r\n\r\n{chunks}GET /behind HTTP/1.1\r\n\
         Host: {address}\r\n\r\n"
    );
    stream.write_all(sent.as_bytes()).await.unwrap();
    let mut answered = Vec::new();
    let mut buffer = [0u8; 4096];
    while let Ok(Ok(read)) = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buffer)).await {
        if read == 0 {
            break;
        }
        answered.extend_from_slice(&buffer[..read]);
    }
    String::from_utf8_lossy(&answered).into_owned()
}

/// The end of a chunked body is where a proxy in front of the server sees it, or the body is refused with all behind
/// it: no request is smuggled past the proxy (#1676).
#[actix_web::test]
async fn a_malformed_chunked_body_is_refused_with_the_request_behind_it() {
    let address = serve_uploads();

    let whole = chunked_then_get(address, "3\r\nabc\r\n0\r\n\r\n").await;
    assert_eq!(whole.matches("HTTP/1.1 ").count(), 2, "{whole}");
    assert!(whole.starts_with("HTTP/1.1 200 "), "{whole}");

    for chunks in [
        // A quoted extension that never ends.
        "3\r\nabc\r\n0;x=\"\r\n\r\n",
        // A bare line feed in the trailers.
        "3\r\nabc\r\n0\r\nX\n",
    ] {
        let answered = chunked_then_get(address, chunks).await;
        // Refused with 400 or by closing the connection, as actix-http finds the error before or after the answer began.
        assert!(answered.matches("HTTP/1.1 ").count() <= 1, "{chunks:?}: {answered}");
        assert!(
            answered.is_empty() || answered.starts_with("HTTP/1.1 400 "),
            "{chunks:?}: {answered}"
        );
    }
}
