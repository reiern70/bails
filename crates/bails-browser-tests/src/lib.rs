//! The browser tests of the JavaScript client (#16): what `client/` does in a real Chrome or Chromium, against Bails
//! pages served by Axum, the examples' among them, and against a server that answers with the protocol's fixtures
//! (`docs/ajax/`).
//!
//! The tests are in `tests/client/`. They need a browser, so the plain `cargo test --workspace` leaves them out: they
//! are `#[ignore]`d, and run with
//!
//! ```sh
//! cargo test -p bails-browser-tests -- --ignored
//! ```
//!
//! They look for the browser as `chromiumoxide` does: the path in the `CHROME` environment variable, else `chrome`,
//! `google-chrome-stable`, `chromium` and the like on the `PATH`. Without one they fail, and say so. Each test starts
//! a headless browser of its own, with a profile of its own, and serves its application on a free port of
//! `127.0.0.1`; at most four browsers run at once.
//!
//! Chrome drops the requests on their way when an address of the machine comes or goes, those to `127.0.0.1` too, so a
//! container that starts or stops meanwhile can fail any test (#1492): its output then says that the network changed.
//!
//! This library is what the tests share: a [`Browser`] and its [`Tab`]s, which click, type and wait as a user does,
//! and a [`Server`], which serves an Axum router, logs each request with its answer ([`Exchange`]), and holds the Ajax
//! requests until the test lets them go, so a test sees what the page does while it waits.
//!
//! Since #140 a component's element carries its `id` only when it needs one, so a test finds the others of a page in
//! development by the path the element is written with: [`by_path`] gives the selector, and the `byPath(path)` function
//! every tab has finds the element from a script.

mod browser;
mod server;

use std::future::Future;
use std::time::Duration;

pub use browser::{Browser, Tab, by_id, by_path};

/// The bytes of the file `name` the browser saved into `folder` (#179), once it has saved it whole: its partial file
/// is gone.
///
/// # Panics
///
/// When it is not saved within [`PATIENCE`].
pub async fn saved(folder: &std::path::Path, name: &str) -> Vec<u8> {
    let path = folder.join(name);
    eventually(
        &format!("the file {name}"),
        || async {
            let partial = std::fs::read_dir(folder).ok()?.flatten().any(|entry| {
                let file = entry.file_name();
                file.to_string_lossy().ends_with(".crdownload")
            });
            if partial {
                return None;
            }
            std::fs::read(&path).ok()
        },
        || {
            let files: Vec<String> = std::fs::read_dir(folder)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            format!("the folder holds {files:?}")
        },
    )
    .await
}

/// The names of the files in `folder`, sorted.
pub fn files(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}
pub use server::{Exchange, Server};

/// How long a test waits for something to happen before it fails.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// How often a test looks again while it waits.
const POLL: Duration = Duration::from_millis(10);

/// Waits until `check` gives a value, looking again every few milliseconds, and gives it.
///
/// # Panics
///
/// When it gives none within [`PATIENCE`]; the message names `what` was awaited, and what `last` says of the last look.
pub async fn eventually<T, F, Fut>(what: &str, mut check: F, last: impl Fn() -> String) -> T
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Option<T>>,
{
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        if let Some(value) = check().await {
            return value;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("waited {PATIENCE:?} for {what}; {}", last());
        }
        tokio::time::sleep(POLL).await;
    }
}
