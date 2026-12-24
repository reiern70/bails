//! A URL that asks for TLS never connects in the clear (#1671): not without the feature `tls`, and not when the server
//! says it has none.
#![cfg(feature = "postgres")]

use bails_sqlx::PostgresStore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::test]
async fn a_url_that_asks_for_tls_sends_nothing_in_the_clear() {
    for mode in ["require", "verify-full"] {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("an address");
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("a connection");
            let mut heard = Vec::new();
            let mut read = [0; 1024];
            while let Ok(count @ 1..) = stream.read(&mut read).await {
                heard.extend_from_slice(&read[..count]);
                // «No TLS here», as anyone on the way could say.
                let _ = stream.write_all(b"N").await;
            }
            heard
        });

        let url = format!("postgres://ana:secret@{address}/shop?sslmode={mode}");
        assert!(PostgresStore::connect(&url).await.is_err(), "{mode}");

        // At most the request for TLS: its length, 8, and its code.
        let heard = server.await.expect("the server ends");
        let asked: &[u8] = &[0, 0, 0, 8, 4, 210, 22, 47];
        let expected = if cfg!(feature = "tls") { asked } else { &[] };
        assert_eq!(heard, expected, "{mode}");
    }
}
