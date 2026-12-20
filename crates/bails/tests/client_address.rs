//! The address of the client behind a trusted proxy (#1130), as a resource, the access rule and a request listener read
//! it.

use std::sync::{Arc, Mutex};

use bails::access::{Access, AccessContext, AccessRule};
use bails::app::{ClientAddress, PeerAddress};
use bails::https::Https;
use bails::lifecycle::{RequestBegun, RequestListener};
use bails::{Answer, App, AppBuilder, Body, BoxFuture, Mode, Resource, ResourceContext, Result};
use http::Request;
use http_body_util::BodyExt;
use tower_service::Service;

struct Whence;

impl Resource for Whence {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let client = cx.extension::<ClientAddress>();
        Ok(Answer::text(
            client.map_or_else(|| "nowhere".to_owned(), |client| client.0.to_string()),
        ))
    }
}

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<Option<ClientAddress>>>>);

impl RequestListener for Heard {
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        self.0
            .lock()
            .unwrap()
            .push(request.extension::<ClientAddress>().copied());
        Box::pin(std::future::ready(Ok(())))
    }
}

impl AccessRule for Heard {
    type Need = ();

    fn resource(&self, cx: &AccessContext<'_>) -> Access {
        self.0.lock().unwrap().push(cx.extension::<ClientAddress>().copied());
        Access::Allow
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mode(Mode::Production)
        .mount_resource::<Whence>("/whence")
}

async fn whence(app: &App, peer: Option<&str>) -> String {
    let mut request = Request::builder()
        .uri("/whence")
        .header("x-forwarded-for", "6.6.6.6, 203.0.113.9")
        // What an adapter or a layer put there is not taken for it.
        .extension(ClientAddress("6.6.6.6".parse().unwrap()));
    if let Some(peer) = peer {
        request = request.extension(PeerAddress(peer.parse().unwrap()));
    }
    let answer = app.clone().call(request.body(Body::empty()).unwrap()).await.unwrap();
    let body = answer.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(body.to_vec()).unwrap()
}

#[tokio::test]
async fn the_contexts_and_the_listeners_read_the_client_the_proxy_names() {
    let heard = Heard::default();
    let https = Https::host("shop.example").behind_proxy(["127.0.0.1".parse().unwrap()]);
    let app = builder()
        .https(https)
        .request_listener(heard.clone())
        .access_rule(heard.clone())
        .build();
    assert_eq!(whence(&app, Some("127.0.0.1:4000")).await, "203.0.113.9");
    let client = Some(ClientAddress("203.0.113.9".parse().unwrap()));
    assert_eq!(*heard.0.lock().unwrap(), [client, client]);
    assert_eq!(whence(&app, Some("198.51.100.7:4000")).await, "198.51.100.7");
    assert_eq!(whence(&app, None).await, "nowhere");
}

#[tokio::test]
async fn without_a_trusted_proxy_it_is_the_peer() {
    let app = builder().build();
    assert_eq!(whence(&app, Some("127.0.0.1:4000")).await, "127.0.0.1");
}
