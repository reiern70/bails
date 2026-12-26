//! Behind a trusted proxy: Rocket drops the headers whose value is not UTF-8, so a browser could have the proxy's own
//! header dropped with a byte before what the proxy appends, and its own `Forwarded` read in its place.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use bails::App;
use bails::access::{Access, AccessContext, AccessRule};
use bails::app::ClientAddress;
use bails::https::Https;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::browser::{mounted, serve};
use crate::pages::CounterPage;

/// Notes the client of each page.
#[derive(Clone, Default)]
struct Clients(Arc<Mutex<Vec<Option<IpAddr>>>>);

impl AccessRule for Clients {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        let client = cx.extension::<ClientAddress>().map(|client| client.0);
        self.0.lock().unwrap().push(client);
        Access::Allow
    }
}

/// Gets the page as the proxy at `127.0.0.1` passes the request on, with `headers`.
async fn get(address: SocketAddr, headers: &[u8]) {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let mut request = b"GET /counter HTTP/1.1\r\nHost: app.example\r\nConnection: close\r\n".to_vec();
    request.extend_from_slice(headers);
    request.extend_from_slice(b"\r\n");
    stream.write_all(&request).await.unwrap();
    stream.read_to_end(&mut Vec::new()).await.unwrap();
}

#[tokio::test]
async fn a_browser_chooses_no_address_of_its_own_with_a_header_rocket_drops() {
    let clients = Clients::default();
    let app = App::builder()
        .mount::<CounterPage>("/counter")
        .https(Https::host("app.example").behind_proxy([IpAddr::V4(Ipv4Addr::LOCALHOST)]))
        .access_rule(clients.clone())
        .build();
    let (address, server) = serve(mounted(app)).await;

    // Each with the browser's real address, 203.0.113.9, which the proxy appends.
    get(address, b"X-Forwarded-For: 203.0.113.9\r\n").await;
    get(address, b"X-Forwarded-For: \xff, 203.0.113.9\r\n").await;
    get(
        address,
        b"X-Forwarded-For: \xff, 203.0.113.9\r\nForwarded: for=10.1.2.3\r\n",
    )
    .await;
    server.stop().await;

    let real = Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)));
    assert_eq!(*clients.0.lock().unwrap(), [real, None, None]);
}
