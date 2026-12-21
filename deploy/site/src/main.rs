//! Serves Bails' examples, each at a host of its own, and the showcase that links them (#175, #505).
//!
//! ```sh
//! cargo run -p bails-site
//! ```
//!
//! Then open <http://localhost:3000/>, whose links lead to <http://people.localhost:3000/> and the others. `BAILS_ADDR`
//! changes the address, such as `BAILS_ADDR=0.0.0.0:3000` in the container; `BAILS_SITE_*` change what the site keeps
//! (see [`Settings::from_env`]), and `BAILS_SITE_DOMAIN` the site's own host, `localhost:3000` by default, from which the
//! links between the showcase and the examples and the domain of the cookie of the theme and the look are written.
//! `BAILS_SITE_FILES` is the folder of the files of the album and the claims, whose folders `album` and `claims` it
//! empties at start; without it, a new folder in the system's temporary one, deleted when the site stops, as on Ctrl-C
//! or `SIGTERM`.
//!
//! `bails-site visits` prints how many people visited, from the files in `BAILS_SITE_FILES`, and serves nothing.

use std::future::IntoFuture;
use std::net::SocketAddr;
use std::process::ExitCode;

use bails_site::{Settings, site_and_pages, visits};

#[tokio::main]
async fn main() -> ExitCode {
    // What Bails logs, such as a panic it answered: its errors and warnings, never a request.
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .with_target(false)
        .init();
    let settings = match Settings::from_env() {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("bails-site: {error}");
            return ExitCode::FAILURE;
        }
    };
    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("visits") => return print_visits(&settings),
        Some(_) => {
            eprintln!("usage: bails-site [visits]");
            return ExitCode::FAILURE;
        }
    }
    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = match tokio::net::TcpListener::bind(&address).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("bails-site: cannot listen on {address}: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Ok(local) = listener.local_addr() {
        println!("Listening on http://{local}");
    }
    let (router, pages, visits) = match site_and_pages(settings).await {
        Ok(site) => site,
        Err(error) => {
            eprintln!("bails-site: the folder of the files cannot be made ready: {error}");
            return ExitCode::FAILURE;
        }
    };
    let served = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).into_future();
    tokio::pin!(served);
    let code = tokio::select! {
        served = &mut served => match served {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("bails-site: {error}");
                ExitCode::FAILURE
            }
        },
        () = stopped() => ExitCode::SUCCESS,
    };
    // The pages waiting for the disk are written (#568); then the site lets go of its requests, and its folders, as the
    // temporary one, are deleted.
    pages.close().await;
    if let Err(error) = visits.save() {
        eprintln!("bails-site: the visits were not saved: {error}");
    }
    code
}

/// Prints the visits the site running on the same files saved, within the last minute.
fn print_visits(settings: &Settings) -> ExitCode {
    let Some(folder) = &settings.files else {
        eprintln!("bails-site: BAILS_SITE_FILES must name the folder of the site's files");
        return ExitCode::FAILURE;
    };
    match visits::read(folder) {
        Ok(days) => {
            print!("{}", visits::report(&days));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("bails-site: the visits cannot be read: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Waits for an interrupt, as Ctrl-C, or for `SIGTERM`, as `docker stop` sends.
async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminated) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminated.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
