//! Serves the counter on Axum.
//!
//! ```sh
//! cargo run --example counter
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`. The
//! page shows the debug bar at its bottom, and the browser's console logs each Ajax call.

use std::net::SocketAddr;

use bails::Mode;
use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    // In development, the client logs its Ajax calls in the browser's console, and the page shows the debug bar
    // (#184); production would leave both out.
    let app = counter::builder(Mode::Development)
        .client_log(true)
        .debug_bar(true)
        .build();
    let router = favicon::routes().bails(app);

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    // With the peer's address, which the development mode checks (#272).
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
