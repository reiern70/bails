//! Serves the showcase at `BAILS_ADDR`, `127.0.0.1:3000` by default.

use std::net::SocketAddr;

use bails::Mode;
use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let router = favicon::widgets_routes().bails(showcase::app(Mode::Development));

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
