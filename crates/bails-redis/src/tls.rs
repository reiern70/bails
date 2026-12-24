//! The clients of Redis, ready for TLS when a URL asks for it (#1671).

use redis::cluster::ClusterClient;
use redis::{Client, ConnectionInfo, IntoConnectionInfo, RedisResult};

pub(crate) fn client(url: impl IntoConnectionInfo) -> RedisResult<Client> {
    Client::open(prepared(url)?)
}

pub(crate) fn cluster<T: IntoConnectionInfo>(nodes: impl IntoIterator<Item = T>) -> RedisResult<ClusterClient> {
    ClusterClient::new(nodes.into_iter().map(prepared).collect::<RedisResult<Vec<_>>>()?)
}

/// Where `url` leads. `redis` leaves the choice of cryptography to `rustls`, which panics when the application's crates
/// bring two providers and it installed neither: `ring` is installed then.
fn prepared(url: impl IntoConnectionInfo) -> RedisResult<ConnectionInfo> {
    let info = url.into_connection_info()?;
    #[cfg(feature = "tls")]
    if matches!(info.addr(), redis::ConnectionAddr::TcpTls { .. })
        && rustls::crypto::CryptoProvider::get_default().is_none()
    {
        // Deprecated for having no post-quantum exchange, which an application gets by installing a provider that has it.
        // An error means another thread installed one meanwhile.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    #[cfg(not(feature = "tls"))]
    #[test]
    fn without_the_feature_a_url_with_tls_is_refused() {
        assert!(super::client("rediss://127.0.0.1:6380").is_err());
        assert!(super::cluster(["rediss://127.0.0.1:6380"]).is_err());
    }

    #[cfg(feature = "tls")]
    #[tokio::test]
    async fn a_url_with_tls_starts_with_a_handshake() {
        use tokio::io::AsyncReadExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = super::client(format!("rediss://{}", listener.local_addr().unwrap())).unwrap();
        let server = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            stream.read_u8().await.unwrap()
        };
        let (connected, first) = tokio::join!(client.get_multiplexed_async_connection(), server);
        assert_eq!(first, 0x16, "a TLS handshake");
        assert!(connected.is_err());
    }
}
