//! Serves the workshop on Axum.
//!
//! ```sh
//! cargo run --example workshop
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`. It runs
//! in development, where the page loads its two style sheets on their own; `BAILS_MODE=production` runs it in
//! production, where it loads them as one bundle (#182).

use std::net::SocketAddr;

use bails::Mode;
use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let mode = match std::env::var("BAILS_MODE").as_deref() {
        Ok("production") => Mode::Production,
        _ => Mode::Development,
    };
    let router = favicon::routes().bails(workshop::app(mode));

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    // With the peer's address, which the development mode checks (#272).
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
