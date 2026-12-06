//! Serves the lifecycle on Axum, printing the journal's log, and stops the application on Ctrl-C.
//!
//! ```sh
//! cargo run --example lifecycle
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

use std::net::SocketAddr;

use bails::Mode;
use bails_axum::RouterExt;
use lifecycle::Journal;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = lifecycle::builder(Mode::Development, Journal::printing()).build();
    let router = favicon::routes().bails(app.clone());

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    // With the peer's address, which the development mode checks (#272), until Ctrl-C.
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    // No more requests: the application stops, which its application listener hears.
    app.stop().await;
    Ok(())
}
