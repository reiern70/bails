//! Serves the tasks on Axum, with a few to start with.
//!
//! ```sh
//! cargo run --example tasks
//! ```
//!
//! Then open <http://127.0.0.1:3000/> in two browsers, or in two tabs, one of them as someone else:
//! <http://127.0.0.1:3000/?name=Bea>. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

use bails::Mode;
use bails_axum::RouterExt;
use tasks::Board;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let board = Board::new();
    board.add("Water the plants", "Ana");
    board.add("Book the train", "Bea");
    let router = favicon::routes().bails(tasks::app(Mode::Development, board));

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router).await
}
