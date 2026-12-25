//! Serves the library on Axum.
//!
//! ```sh
//! cargo run --example moved
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

use std::net::SocketAddr;

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use moved::{Books, Guestbook, Members};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = moved::app(
        Books::default(),
        Guestbook::default(),
        Members::default(),
        Mode::Development,
    );
    let router = Router::new().bails(app);

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    // With the peer's address, which the development mode checks (#272).
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
