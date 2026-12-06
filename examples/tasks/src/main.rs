//! Serves the tasks on Axum, with a few to start with.
//!
//! ```sh
//! cargo run --example tasks
//! ```
//!
//! Then open <http://127.0.0.1:3000/> in two browsers, or in two tabs, one of them as someone else:
//! <http://127.0.0.1:3000/?name=Bea>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.
//!
//! The pages get their pushes over server-sent events, and send their events by Ajax. Over WebSockets (#14), one socket
//! each for both:
//!
//! ```sh
//! BAILS_WEBSOCKETS=1 cargo run --example tasks
//! ```

use std::net::SocketAddr;

use bails::Mode;
use bails_axum::RouterExt;
use tasks::{Board, FIRST_TASKS};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let board = Board::new();
    for (text, by) in FIRST_TASKS {
        board.add(text, by);
    }
    let websockets = std::env::var("BAILS_WEBSOCKETS").is_ok_and(|value| value == "1");
    let router = favicon::routes().bails(tasks::app(Mode::Development, board, websockets));

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    // With the peer's address, which the development mode checks (#272).
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
