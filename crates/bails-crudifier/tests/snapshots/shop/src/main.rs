//! Serves the admin application at `BAILS_ADDR`, `127.0.0.1:3000` by default, on the database `DATABASE_URL`, to the
//! users of `BAILS_ADMIN_USERS` with the roles of `admin.toml`; it creates the audit log and the table of the saved views unless they are
//! there, and warns of the tables changed since `schema.json`, which get no pages. `BAILS_MODE=production` shows no
//! details of an error and answers requests from anywhere, behind a proxy that serves HTTPS; `BAILS_HOST` is then the host the browsers use
//! and `BAILS_PROXIES` the proxy's address, so that wrong passwords count for who sent them and not for the proxy.

use std::net::{IpAddr, SocketAddr};

use bails::https::Https;
use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let url = std::env::var("DATABASE_URL")
        .map_err(|_| std::io::Error::other("set DATABASE_URL to the database, as postgres://user:password@host/name"))?;
    let pool = shop_admin::connect(&url).map_err(std::io::Error::other)?;
    let rights = shop_admin::access::Rights::from_env(include_str!("../admin.toml")).map_err(std::io::Error::other)?;
    shop_admin::audit::create(&pool).await.map_err(std::io::Error::other)?;
    shop_admin::views::create(&pool).await.map_err(std::io::Error::other)?;
    let drift = shop_admin::drift(&pool).await.map_err(std::io::Error::other)?;
    for change in &drift {
        eprintln!("warning: {change}");
    }
    let router = shop_admin::mcp::from_env(&pool, &rights, &drift).map_err(std::io::Error::other)?;
    let mode = match std::env::var("BAILS_MODE").as_deref() {
        Ok("production") => bails::Mode::Production,
        Err(_) | Ok("" | "development") => bails::Mode::Development,
        Ok(_) => return Err(std::io::Error::other("BAILS_MODE is development or production")),
    };
    let mut builder = shop_admin::builder(&pool, rights, &drift, mode);
    if let Some(https) = https()? {
        builder = builder.https(https);
    }
    let router = router.bails(builder.build());

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}

/// The host of `BAILS_HOST`, and the proxies of `BAILS_PROXIES` that may say who a request came from; none when the
/// first is not set.
fn https() -> std::io::Result<Option<Https>> {
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    let Some(host) = set("BAILS_HOST") else {
        return match set("BAILS_PROXIES") {
            Some(_) => Err(std::io::Error::other("BAILS_PROXIES needs BAILS_HOST")),
            None => Ok(None),
        };
    };
    let proxies: Vec<IpAddr> = set("BAILS_PROXIES")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|proxy| !proxy.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| std::io::Error::other("BAILS_PROXIES is the IP addresses of the proxies, separated by commas"))?;
    Ok(Some(Https::host(host.trim()).behind_proxy(proxies)))
}
