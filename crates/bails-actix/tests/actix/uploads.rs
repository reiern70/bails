//! Uploads on a real socket (#178): a request the application refuses before it reads its body is refused, and one it
//! takes is read. actix-web sends `100 Continue` itself before the application sees the request, so a client that waits
//! for it sends the body of a request that is then refused unread (#746).

use std::net::SocketAddr;
use std::time::Duration;

use bails::{Answer, App, Callers, Resource, ResourceBody, ResourceContext, Result};
use http::Method;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::browser::serve;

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

fn serve_uploads() -> SocketAddr {
    let app = App::builder()
        .mount_resource::<Hook>("/hook")
        .mount_resource::<Upload>("/upload")
        .build();
    let (address, _server) = serve!(move || actix_web::App::new().default_service(bails_actix::service(app.clone())));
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

/// The final answer in `answered`, past a `100 Continue` that actix-web sends before the application sees the
/// request (#746).
fn final_answer(answered: &str) -> &str {
    answered
        .strip_prefix("HTTP/1.1 100 Continue\r\n\r\n")
        .unwrap_or(answered)
}

#[actix_web::test]
async fn a_body_the_application_refuses_unread_is_refused() {
    let address = serve_uploads();

    let too_large = expect_continue(address, "/hook", 1_000_000).await;
    assert!(final_answer(&too_large).starts_with("HTTP/1.1 413 "), "{too_large}");

    let no_token = expect_continue(address, "/upload", 10).await;
    assert!(final_answer(&no_token).starts_with("HTTP/1.1 403 "), "{no_token}");

    // A body the resource takes is asked for, and read.
    let taken = expect_continue(address, "/hook", 10).await;
    assert!(
        taken.starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 "),
        "{taken}"
    );
    assert!(taken.ends_with("10 bytes"), "{taken}");
}
