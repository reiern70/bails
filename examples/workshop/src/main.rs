//! Serves the workshop on Axum.
//!
//! ```sh
//! cargo run --example workshop
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

use bails::Mode;
use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let router = favicon::routes().bails(workshop::app(Mode::Development));

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router).await
}
