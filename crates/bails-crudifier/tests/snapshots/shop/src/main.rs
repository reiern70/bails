//! Serves the admin application at `BAILS_ADDR`, `127.0.0.1:3000` by default, on the database `DATABASE_URL`, to the
//! users of `BAILS_ADMIN_USERS` with the roles of `admin.toml`; it creates the audit log unless it is there, and warns
//! of the tables changed since `schema.json`, which get no pages. `BAILS_MODE=production` shows no details of an error
//! and answers requests from anywhere, behind a proxy that serves HTTPS.

use std::net::SocketAddr;

use bails_axum::RouterExt;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let url = std::env::var("DATABASE_URL")
        .map_err(|_| std::io::Error::other("set DATABASE_URL to the database, as postgres://user:password@host/name"))?;
    let pool = shop_admin::connect(&url).map_err(std::io::Error::other)?;
    let rights = shop_admin::access::Rights::from_env(include_str!("../admin.toml")).map_err(std::io::Error::other)?;
    shop_admin::audit::create(&pool).await.map_err(std::io::Error::other)?;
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
    let app = shop_admin::builder(&pool, rights, &drift, mode).build();
    let router = router.bails(app);

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}
