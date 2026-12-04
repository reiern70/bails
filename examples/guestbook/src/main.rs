//! Serves the guestbook on Axum, with a few entries to start with.
//!
//! ```sh
//! cargo run --example guestbook
//! ```
//!
//! Then open <http://127.0.0.1:3000/>. The browser's languages choose between English and Spanish, until the links at
//! the top choose one. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=127.0.0.1:3010`.

use axum::{Extension, Router};
use bails::Mode;
use bails_axum::RouterExt;
use guestbook::Guestbook;

/// The entries the guestbook starts with, oldest first.
const FIRST_ENTRIES: [(&str, &str); 7] = [
    ("Ana", "The first one here!"),
    ("Bruno", "Saludos desde Panamá."),
    ("Chen", "Nice and fast."),
    ("Dora", "¡Me encanta!"),
    ("Emil", "Hello from Berlin."),
    ("Fátima", "Muy útil, gracias."),
    ("Gus", "See you next time."),
];

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let book = Guestbook::new();
    for (name, message) in FIRST_ENTRIES {
        book.add(name, message);
    }
    // The layer puts the guestbook into every request's extensions, where the page finds it, as an application would
    // put its database pool there.
    let router = Router::new()
        .bails(guestbook::app(Mode::Development))
        .layer(Extension(book));

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router).await
}
