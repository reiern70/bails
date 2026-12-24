//! Forms whose bodies stop coming (#1670): Rocket reads the start of a URL-encoded form before the application gets
//! it, and the application's idle timeout covers that read too, and nothing but the wait for a body.

use std::net::SocketAddr;
use std::time::Duration;

use bails::{App, DuplicateTabs};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};

use crate::browser::{Server, mounted, serve};
use crate::pages::CounterPage;

/// The applications' idle timeout.
const IDLE: Duration = Duration::from_millis(200);

/// Answers later than the idle timeout.
#[rocket::post("/slow", data = "<body>")]
async fn slow(body: String) -> String {
    sleep(IDLE * 4).await;
    body
}

fn app(idle: Duration) -> App {
    App::builder()
        .mount::<CounterPage>("/counter")
        .duplicate_tabs(DuplicateTabs::Fork)
        .body_idle_timeout(idle)
        .build()
}

async fn serve_idle(idle: Duration) -> (SocketAddr, Server) {
    serve(mounted(app(idle)).mount("/", rocket::routes![slow])).await
}

/// The head of a form of `length` bytes posted to `path`.
fn head(address: SocketAddr, path: &str, length: usize) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nContent-Type: \
         application/x-www-form-urlencoded\r\nContent-Length: {length}\r\n\r\n"
    )
}

/// What the server answers next, as far as it comes at once; empty once it closed the connection.
async fn answer(stream: &mut TcpStream) -> String {
    let mut buffer = vec![0; 64 * 1024];
    let read = timeout(Duration::from_secs(5), stream.read(&mut buffer))
        .await
        .expect("the server answers or closes the connection");
    String::from_utf8_lossy(&buffer[..read.unwrap_or(0)]).into_owned()
}

#[tokio::test]
async fn a_form_that_stops_at_its_start_is_answered_with_408() {
    let (address, server) = serve_idle(IDLE).await;
    for path in ["/counter?e=increment.click", "/counter"] {
        for start in ["", "bails-token=a"] {
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream
                .write_all((head(address, path, 100) + start).as_bytes())
                .await
                .unwrap();
            let answered = answer(&mut stream).await;
            assert!(answered.starts_with("HTTP/1.1 408 "), "{path} {start}: {answered}");
        }
    }
    server.stop().await;
}

#[tokio::test]
async fn a_form_that_stops_later_is_answered_with_408() {
    let (address, server) = serve_idle(IDLE).await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    let sent = head(address, "/counter?e=increment.click", 100) + &"a".repeat(50);
    stream.write_all(sent.as_bytes()).await.unwrap();
    let answered = answer(&mut stream).await;
    assert!(answered.starts_with("HTTP/1.1 408 "), "{answered}");
    server.stop().await;
}

#[tokio::test]
async fn a_form_that_comes_in_pieces_is_read() {
    let (address, server) = serve_idle(IDLE).await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(head(address, "/slow", 6).as_bytes()).await.unwrap();
    for piece in ["a=", "b&", "c="] {
        sleep(IDLE / 2).await;
        stream.write_all(piece.as_bytes()).await.unwrap();
    }
    let answered = answer(&mut stream).await;
    assert!(answered.starts_with("HTTP/1.1 200 "), "{answered}");
    server.stop().await;
}

#[tokio::test]
async fn a_slow_answer_and_an_idle_connection_are_not_cut() {
    let (address, server) = serve_idle(IDLE).await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    for _ in 0..2 {
        let sent = head(address, "/slow", 3) + "a=b";
        stream.write_all(sent.as_bytes()).await.unwrap();
        let answered = answer(&mut stream).await;
        assert!(answered.starts_with("HTTP/1.1 200 "), "{answered}");
        sleep(IDLE * 3).await;
    }
    server.stop().await;
}

#[tokio::test]
async fn without_an_idle_timeout_a_form_is_waited_for() {
    // Of several applications, the most patient one's counts.
    let hasty = App::builder().base_path("/hasty").body_idle_timeout(IDLE).build();
    let patient = App::builder()
        .mount::<CounterPage>("/counter")
        .base_path("/patient")
        .body_idle_timeout(Duration::ZERO)
        .build();
    let rocket = bails_rocket::mount(mounted(hasty), patient);
    let (address, server) = serve(rocket).await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(head(address, "/patient/counter", 100).as_bytes())
        .await
        .unwrap();
    let mut buffer = [0; 1];
    assert!(timeout(IDLE * 4, stream.read(&mut buffer)).await.is_err());
    server.stop().await;
}
