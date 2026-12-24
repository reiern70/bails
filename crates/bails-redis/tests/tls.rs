//! TLS to Redis (#1671): with the feature `tls`, a `rediss://` URL connects to a server whose certificate is trusted, and
//! to no other; without it, it is an error.

use bails_redis::RedisStore;

#[cfg(not(feature = "tls"))]
#[tokio::test]
async fn without_the_feature_a_url_with_tls_is_an_error() {
    assert!(RedisStore::connect("rediss://127.0.0.1:1").await.is_err());
}

#[cfg(feature = "tls")]
mod with_tls {
    use std::process::Command;
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio_rustls::TlsAcceptor;
    use tokio_rustls::rustls::ServerConfig;
    use tokio_rustls::rustls::crypto::ring;
    use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

    use super::RedisStore;

    /// A server that speaks TLS and answers every command with `OK`: its URL, and its certificate in PEM.
    async fn secure_server() -> (String, String) {
        let certified = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).expect("a certificate");
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der()));
        // Ring's provider, without the post-quantum exchanges rustls now wants by default: the test's TLS guards nothing.
        #[allow(deprecated)]
        let provider = Arc::new(ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("the versions of TLS")
            .with_no_client_auth()
            .with_single_cert(vec![certified.cert.der().clone()], key)
            .expect("the certificate and its key");
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("an address");
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let Ok(mut stream) = acceptor.accept(stream).await else {
                    continue;
                };
                tokio::spawn(async move {
                    let mut read = [0; 4096];
                    while let Ok(count @ 1..) = stream.read(&mut read).await {
                        // Each command is an array, which starts with `*`.
                        let commands = read[..count].iter().filter(|byte| **byte == b'*').count();
                        if stream.write_all("+OK\r\n".repeat(commands).as_bytes()).await.is_err() {
                            break;
                        }
                        let _ = stream.flush().await;
                    }
                });
            }
        });
        (format!("rediss://{address}"), certified.cert.pem())
    }

    /// The certificates trusted are the process's: the test runs itself in one whose own are in a file.
    #[tokio::test]
    async fn it_connects_to_a_server_of_a_certificate_trusted_alone() {
        const NAME: &str = "with_tls::it_connects_to_a_server_of_a_certificate_trusted_alone";
        const INNER: &str = "BAILS_TEST_REDIS_CERTIFICATE";
        let Some(file) = std::env::var_os(INNER) else {
            let file = std::env::temp_dir().join(format!("bails-redis-{}.pem", std::process::id()));
            let run = Command::new(std::env::current_exe().expect("the tests"))
                .args(["--exact", NAME])
                .env(INNER, &file)
                .env("SSL_CERT_FILE", &file)
                .env_remove("SSL_CERT_DIR")
                .output()
                .expect("the tests run");
            let _ = std::fs::remove_file(&file);
            let said = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && said.contains("1 passed"), "{said}");
            return;
        };
        let (url, certificate) = secure_server().await;
        std::fs::write(file, certificate).expect("the certificate writes");
        RedisStore::connect(url).await.expect("a server trusted");

        let (url, _) = secure_server().await;
        assert!(RedisStore::connect(url).await.is_err(), "a certificate not trusted");
    }
}
