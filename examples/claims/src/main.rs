//! Serves the claims on Axum.
//!
//! ```sh
//! cargo run --example claims
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`. The
//! files kept go into `bails-claims` in the system's temporary folder; while a request is handled, those larger than
//! 64 KB wait in a private folder of Bails' own next to it.

use std::net::SocketAddr;

use bails::Mode;
use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let folder = std::env::temp_dir().join("bails-claims");
    let router = favicon::routes().bails(claims::app(Mode::Development, &folder)?);

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    println!("Keeping the files in {}", folder.display());
    // With the peer's address, which the development mode checks (#272).
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
