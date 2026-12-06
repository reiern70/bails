//! Serves the shop's products on Axum, in a database of SQLite in memory, with the catalogue to start with.
//!
//! ```sh
//! cargo run --example crud
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

use std::net::SocketAddr;

use bails::Mode;
use bails_axum::RouterExt;
use crud::product::{database, products};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    // The application puts the records, which hold the database's pool, into every request's extensions.
    let router = favicon::routes().bails(crud::app(Mode::Development, products(database().await)));

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    // With the peer's address, which the development mode checks (#272).
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
