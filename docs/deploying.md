# Deploying a first application

How to put an application on one server: its settings, the program, HTTPS with a proxy in front of it, and what a restart
keeps. It takes the tutorial's application, on Axum; [Hosting on several servers](hosting.md) goes on from here.

CI compiles the Rust of this page (`examples/guide`).

## What production asks for

In development an application needs none of this. In production it needs:

- `Mode::Production`, which is the default: take out the `Mode::Development` of the tutorial, whose error pages show the
  details of what failed.
- **HTTPS.** The browser takes the session's cookie over HTTPS alone, so over plain HTTP nobody stays signed in.
- **A secret of its own**, 32 random bytes, which signs the cookies and the pages' links. Without one the application
  draws another at each start, and every session ends with a restart.
- **Stores on disk** for the pages' states and the sessions, or a restart loses both.
- **Its logs.** Bails writes what goes wrong with [`tracing`](https://docs.rs/tracing), which needs a subscriber to show it.

## The program

It adds the SQLite store, a log and the signals of the system to what the tutorial uses:

```sh
cargo add bails-sqlx --features sqlite
cargo add tracing-subscriber
cargo add tokio --features signal
```

The settings come from the environment, so neither the secret nor the server's paths are in the code. A missing one stops
the program as it starts, not at the first request:

```rust
use std::env;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use bails::headers::{Hsts, SecurityHeaders};
use bails::https::Https;
use bails::{App, AppBuilder, Mode};
use bails_axum::RouterExt;
use bails_sqlx::SqliteStore;

struct Settings {
    /// The host the browsers ask for, `contacts.example.com`.
    host: String,
    secret: [u8; 32],
    /// Where the states and the sessions are kept, `sqlite:/var/lib/contacts/states.db?mode=rwc`.
    states: String,
}

impl Settings {
    fn from_env() -> Result<Self, String> {
        let read = |name: &str| env::var(name).map_err(|error| format!("{name}: {error}"));
        Ok(Self {
            host: read("APP_HOST")?,
            secret: secret(&read("APP_SECRET")?).ok_or("APP_SECRET: not 64 hexadecimal digits")?,
            states: read("APP_STATES")?,
        })
    }
}

/// The bytes that 64 hexadecimal digits write.
fn secret(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let mut secret = [0; 32];
    for (index, byte) in secret.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * index..2 * index + 2], 16).ok()?;
    }
    Some(secret)
}
```

`in_production` takes the application's builder, with its pages mounted, and adds what the server needs. Tests and
development use the builder without it:

```rust
async fn in_production(app: AppBuilder, settings: &Settings) -> bails::Result<App> {
    let store = SqliteStore::connect(&settings.states).await?;
    store.create_table().await?;
    // Deletes what expired, once a minute.
    store.spawn_cleanup(Duration::from_secs(60));

    // The proxy, on the same machine, says in its headers which requests came over HTTPS.
    let https = Https::host(&settings.host)
        .everywhere()
        .behind_proxy([IpAddr::V4(Ipv4Addr::LOCALHOST)]);

    Ok(app
        .mode(Mode::Production)
        .secret(settings.secret)
        .session_store(store.sessions())
        .store(store)
        .https(https)
        .public_origin(&format!("https://{}", settings.host))
        .security_headers(SecurityHeaders::default().hsts(Hsts::max_age(Duration::from_secs(24 * 60 * 60))))
        .build())
}

/// Waits for Ctrl-C, or for the `SIGTERM` with which systemd and Docker stop a program.
async fn stopped() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminated = signal(SignalKind::terminate()).expect("the signal is heard");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminated.recv() => {}
    }
}
```

`App::builder()` below stands for your own, with its pages, texts and extensions:

```rust,no_run
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().init();
    let settings = Settings::from_env()?;
    let app = in_production(App::builder(), &settings).await?;
    let router = Router::new().route("/health", get(|| async { "ok" })).bails(app.clone());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(stopped())
        .await?;
    app.stop().await;
    Ok(())
}
```

- `into_make_service_with_connect_info` gives Bails the address of each request's peer. Without it Bails cannot tell the
  proxy from anyone else, believes no request came over HTTPS, and sends each to `https://` again, without end.
- The program listens on `127.0.0.1`, so only the proxy reaches it.
- `Strict-Transport-Security` tells browsers to use HTTPS alone, here for a day. Make it a year once all works: a browser
  that was told does not go back.

## The server

Build with `cargo build --release`. The binary holds the templates, the scripts and the style sheets of Bails; copy it, and
the folder of the texts if the application reads one with `TextsBuilder::dir`.

[Caddy](https://caddyserver.com) gets the certificate by itself, and passes the requests on:

```caddyfile
contacts.example.com {
	@compressed not path /_bails/push
	encode @compressed zstd gzip
	reverse_proxy 127.0.0.1:3000 {
		header_up -Forwarded
	}
}
```

Caddy writes `X-Forwarded-Proto` itself. `Forwarded`, which it would pass on as the browser sent it, is taken out. The
pushes of the server go uncompressed, so that none waits for the next.
[Compressing the answers](hosting.md#compressing-the-answers) says what is safe to compress.

A systemd unit runs the program under a user of its own, starts it again when it fails, and gives it the folder
`/var/lib/contacts`:

```ini
# /etc/systemd/system/contacts.service
[Unit]
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/contacts
EnvironmentFile=/etc/contacts.env
DynamicUser=yes
StateDirectory=contacts
Restart=on-failure
TimeoutStopSec=10

[Install]
WantedBy=multi-user.target
```

`TimeoutStopSec` matters when pages keep a connection open for the server's pushes: the program waits for them as it
stops, and ends after ten seconds at most.

The settings are in a file only `root` reads. Draw the secret with `openssl rand -hex 32`, and keep it: another one
signs everybody out.

```sh
# /etc/contacts.env, with mode 600
APP_HOST=contacts.example.com
APP_SECRET=<the 64 digits>
APP_STATES=sqlite:/var/lib/contacts/states.db?mode=rwc
```

In a container the proxy is another machine: listen on `0.0.0.0`, and give `behind_proxy` the proxy's address, not
`127.0.0.1`. [`deploy/`](../deploy/) has the image and the Compose file of the examples' site.

## Limit the requests of an address

A site anyone can reach needs a limit on the requests of one address, in the proxy or in front of it: Bails has none.
Opening a page needs no account and no cookie, and each time the server renders it and keeps its state.

Bails sees to it that visitors who only open pages do not push out the others. `MemoryStore`, the default, keeps 10,000
pages, and when it is full lets go of those no event used first; `MemorySessionStore` keeps 100,000 sessions, and lets go
first of those that hold none of the application's data. That makes a flood dearer, and does not stop one: somebody who
clicks on the pages they open takes the others' places, and a store on disk or in a database grows until its states'
time is over.

Caddy needs a [module](https://github.com/mholt/caddy-ratelimit) for it. nginx has it built in:

```nginx
# in http { }: 10 requests a second for each address, and 40 more at once, as when a page loads
limit_req_zone $binary_remote_addr zone=visitors:10m rate=10r/s;

# in the location that passes the requests on
limit_req zone=visitors burst=40 nodelay;
limit_req_status 429;
```

Behind a content delivery network the address nginx sees is the network's: limit there instead. The
[limit of sign-ins](signing-in.md) is another one, by name and address, in the application.

## What a restart keeps

With the secret and the store above, a deploy of a new version signs nobody out, and the pages people have open go on
working. The exception is a page whose state changed its fields, or the session's struct: what was stored no longer
reads, so that page starts again, or that session starts empty.

A page's state is kept for 30 minutes after it was made (`AppBuilder::state_ttl`); a page older than that starts
again at the next click. The file of the states needs no backup. The application's own database does.

## Check it

- `curl -I http://contacts.example.com/` answers a redirect to `https://`.
- `curl -I https://contacts.example.com/` answers `200`, with `strict-transport-security` and
  `content-security-policy`.
- Sign in, restart the program, and reload: you are still signed in.
- Open a page that does not exist: the error page names no file and no type of the code.
