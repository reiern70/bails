//! Whether a pool may talk to its database in the clear without anyone having chosen so (#1671).

use sqlx::Pool;

use crate::dialect::Dialect;

/// Logs a warning when `pool` may go on in the clear to another machine because no mode of TLS was chosen.
pub(crate) fn warn_if_undecided<D: Dialect>(pool: &Pool<D::Database>) {
    if let Some(host) = D::undecided_tls(pool) {
        tracing::warn!(
            %host,
            "the connection to the database may not be encrypted: its URL requires no TLS. Require it with \
             sslmode=verify-full (PostgreSQL) or ssl-mode=VERIFY_IDENTITY (MySQL, MariaDB) and the feature `tls` of \
             bails-sqlx, or accept it with sslmode=disable or ssl-mode=DISABLED"
        );
    }
}

#[cfg(feature = "postgres")]
pub(crate) fn postgres(options: &sqlx::postgres::PgConnectOptions) -> Option<String> {
    use sqlx::postgres::PgSslMode;

    let undecided = matches!(options.get_ssl_mode(), PgSslMode::Allow | PgSslMode::Prefer);
    // A host that starts with `/` is the directory of a socket, which goes before `hostaddr`.
    let socket = options.get_socket().is_some() || options.get_host().starts_with('/');
    if !undecided || socket {
        return None;
    }
    let address = host_address(options);
    remote(address.as_deref().unwrap_or(options.get_host()))
}

/// The `hostaddr` of `options`, which the connection goes to in place of its host. `sqlx` 0.9 tells it in the URL alone,
/// written here without the host and the user, which it panics on when they make none (#1686).
#[cfg(feature = "postgres")]
fn host_address(options: &sqlx::postgres::PgConnectOptions) -> Option<String> {
    use sqlx::ConnectOptions;

    let url = options.clone().host("localhost").username("user").to_url_lossy();
    let mut pairs = url.query_pairs();
    pairs.find_map(|(name, value)| (name == "hostaddr").then(|| value.into_owned()))
}

#[cfg(feature = "mysql")]
pub(crate) fn mysql(options: &sqlx::mysql::MySqlConnectOptions) -> Option<String> {
    use sqlx::mysql::MySqlSslMode;

    let undecided = matches!(options.get_ssl_mode(), MySqlSslMode::Preferred);
    (undecided && options.get_socket().is_none())
        .then(|| options.get_host())
        .and_then(remote)
}

/// `host`, unless it is this machine: a loopback address, `localhost`, or the directory of a Unix socket.
#[cfg(any(feature = "postgres", feature = "mysql"))]
fn remote(host: &str) -> Option<String> {
    let address = host.trim_matches(['[', ']']);
    let here = address.eq_ignore_ascii_case("localhost")
        || address.starts_with('/')
        || address.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
    (!here).then(|| host.to_owned())
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "postgres")]
    #[test]
    fn postgres_is_undecided_until_the_url_chooses_a_mode() {
        let host = |url: &str| super::postgres(&url.parse().unwrap());
        // The mode is named, since `PGSSLMODE` gives the one a URL does not.
        for mode in ["prefer", "allow"] {
            let url = format!("postgres://u:p@db.example/shop?sslmode={mode}");
            assert_eq!(host(&url).as_deref(), Some("db.example"), "{mode}");
        }
        for mode in ["disable", "require", "verify-ca", "verify-full"] {
            let url = format!("postgres://u:p@db.example/shop?sslmode={mode}");
            assert_eq!(host(&url), None, "{mode}");
        }
        for here in ["localhost", "127.0.0.1", "[::1]", "%2Frun%2Fpostgresql"] {
            let url = format!("postgres://u:p@{here}/shop?sslmode=prefer");
            assert_eq!(host(&url), None, "{here}");
        }
    }

    /// The connection goes to `hostaddr`, whatever the host is called.
    #[cfg(feature = "postgres")]
    #[test]
    fn postgres_is_undecided_by_the_address_it_connects_to() {
        let host = |url: &str| super::postgres(&url.parse().unwrap());
        for (url, expected) in [
            (
                "postgres://u:p@localhost/shop?hostaddr=10.0.0.7&sslmode=prefer",
                Some("10.0.0.7"),
            ),
            (
                "postgres://u:p@localhost/shop?hostaddr=2001:db8::7&sslmode=prefer",
                Some("2001:db8::7"),
            ),
            (
                "postgres://u%2Fv%40w:p@db.example/shop?hostaddr=10.0.0.7&sslmode=prefer",
                Some("10.0.0.7"),
            ),
            ("postgres://u:p@db.example/shop?hostaddr=127.0.0.1&sslmode=prefer", None),
            (
                "postgres://u:p@localhost/shop?hostaddr=10.0.0.7&sslmode=verify-full",
                None,
            ),
            (
                "postgres://u:p@%2Frun%2Fpostgresql/shop?hostaddr=10.0.0.7&sslmode=prefer",
                None,
            ),
        ] {
            assert_eq!(host(url).as_deref(), expected, "{url}");
        }
    }

    #[cfg(feature = "mysql")]
    #[test]
    fn mysql_is_undecided_until_the_url_chooses_a_mode() {
        let host = |url: &str| super::mysql(&url.parse().unwrap());
        assert_eq!(host("mysql://u:p@10.0.0.7/shop").as_deref(), Some("10.0.0.7"));
        for mode in ["DISABLED", "REQUIRED", "VERIFY_CA", "VERIFY_IDENTITY"] {
            let url = format!("mysql://u:p@10.0.0.7/shop?ssl-mode={mode}");
            assert_eq!(host(&url), None, "{mode}");
        }
        for url in [
            "mysql://u:p@localhost/shop",
            "mysql://u:p@127.0.0.1/shop",
            "mysql://u:p@db.example/shop?socket=/run/mysqld.sock",
        ] {
            assert_eq!(host(url), None, "{url}");
        }
    }

    /// A server that offers no TLS: what a connection with `mode` sends after the request for TLS, and its error.
    #[cfg(all(feature = "postgres", feature = "tls"))]
    async fn refused(mode: &str) -> (usize, sqlx::Error) {
        use sqlx::Connection;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 8];
            stream.read_exact(&mut request).await.unwrap();
            assert_eq!(request, [0, 0, 0, 8, 4, 210, 22, 47], "the request for TLS");
            stream.write_all(b"N").await.unwrap();
            stream.read(&mut [0; 512]).await.unwrap_or(0)
        });
        let url = format!("postgres://u:p@127.0.0.1:{port}/shop?sslmode={mode}");
        let error = sqlx::PgConnection::connect(&url).await.unwrap_err();
        (server.await.unwrap(), error)
    }

    #[cfg(all(feature = "postgres", feature = "tls"))]
    #[tokio::test]
    async fn a_required_tls_never_falls_back_to_the_clear() {
        for mode in ["require", "verify-full"] {
            let (sent, error) = refused(mode).await;
            assert_eq!(sent, 0, "{mode}");
            assert!(matches!(error, sqlx::Error::Tls(_)), "{mode}: {error}");
        }
        let (sent, _) = refused("prefer").await;
        assert!(sent > 0, "the default goes on in the clear, as the documentation says");
    }
}
