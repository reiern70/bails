//! Events on tasks of their own (#176): an event whose browser stops waiting for it runs to its end once the
//! application detached it, so the second click finds what it made, as many at once as the application allows; past
//! that, it is cancelled with its connection, as any request. On its task, a handler that panics is answered as the
//! application answers a panic, and its request is the current one (#187).

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bails::{
    App, BoxFuture, Component, Label, Link, MemoryStore, Mode, Page, PageContext, RenderKey, Result, SessionId, Spend,
    StateKey, StateStore, StateToken, StoredState, template,
};
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN};
use http::{Request, StatusCode};
use http_body_util::Full;
use hyper::client::conn::http1::SendRequest;
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;
use tokio::task::JoinHandle;

use crate::browser::{Answer, Browser, serve};
use crate::pages::{Counter, CounterPage};

/// A store in memory whose next save, once armed, takes a while: an event that takes long.
#[derive(Clone, Default)]
struct SlowSave {
    store: Arc<MemoryStore>,
    armed: Arc<AtomicBool>,
}

impl StateStore for SlowSave {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            if self.armed.swap(false, Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            self.store.save(key, state, ttl).await
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.store.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.store.spend(render, ttl)
    }
}

/// A browser of the server at `address`, over a new connection, with its driver.
async fn connect(address: SocketAddr) -> (SendRequest<Full<Bytes>>, JoinHandle<()>) {
    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    let driver = tokio::spawn(async move {
        let _ = driver.await;
    });
    (connection, driver)
}

/// Serves the counter with `detached` events at most detached at once, clicks it on a connection that drops while the
/// click's version is being saved, then clicks it again from the same page: the page the second click goes to.
async fn click_dropped_then_again(detached: usize) -> String {
    let store = SlowSave::default();
    let app = counter(store.clone(), detached);
    let (address, server) = serve!(move || actix_web::App::new().default_service(bails_actix::service(app.clone())));
    let mut browser = Browser::new(address).await;
    let page = browser.get("/counter").await;
    let (first, driver) = connect(address).await;
    let request = click(&page, &browser, &format!("http://{address}"));
    drop_while_saving(&store, first, driver, request).await;
    let shown = click_again(&mut browser, &page).await;
    server.stop(false).await;
    shown
}

fn counter(store: SlowSave, detached: usize) -> App {
    App::builder()
        .mount::<CounterPage>("/counter")
        .store(store)
        .stale_wait(Duration::from_secs(1))
        .detached_events(detached)
        .build()
}

/// A click on the counter of `page`, from `origin`, with the browser's session.
fn click(page: &Answer, browser: &Browser, origin: &str) -> Request<Full<Bytes>> {
    let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
    let form = form_urlencoded::Serializer::new(String::new())
        .extend_pairs([("bails-state", &state), ("bails-token", &token)])
        .finish();
    let host = origin.split("://").nth(1).unwrap();
    Request::post("/counter?e=increment.click")
        .header(HOST, host)
        .header(ORIGIN, origin)
        .header(COOKIE, browser.cookie().unwrap())
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Full::new(Bytes::from(form)))
        .unwrap()
}

/// Sends `request` on `first`, which the browser closes while the event is being saved, as when the user clicks again
/// and the browser drops the first request.
async fn drop_while_saving(
    store: &SlowSave,
    mut first: SendRequest<Full<Bytes>>,
    driver: JoinHandle<()>,
    request: Request<Full<Bytes>>,
) {
    store.armed.store(true, Ordering::SeqCst);
    first.ready().await.unwrap();
    let sent = tokio::time::timeout(Duration::from_millis(100), first.send_request(request)).await;
    assert!(sent.is_err(), "the first is still being saved");
    drop(first);
    driver.abort();
}

/// The page a second click on the counter of `page` goes to.
async fn click_again(browser: &mut Browser, page: &Answer) -> String {
    let again = browser.click(page, "/counter", "increment").await;
    assert_eq!(again.status, StatusCode::SEE_OTHER, "{}", again.text());
    let page = browser.get(again.location()).await;
    page.text().to_owned()
}

#[actix_web::test]
async fn an_event_runs_to_its_end_when_the_browser_stops_waiting_for_it() {
    // The second click finds what the first made, rather than a copy after the wait.
    let shown = click_dropped_then_again(1).await;
    assert!(shown.contains(">1</span>"), "{shown}");
}

#[actix_web::test]
async fn past_the_detached_events_allowed_an_event_stops_with_its_connection() {
    // With no place free, the first click ran attached, and was cancelled with its connection before it saved its
    // version: the second waits for it in vain, and goes to a copy of the page as it was.
    let shown = click_dropped_then_again(0).await;
    assert!(shown.contains(">0</span>"), "{shown}");
}

#[cfg(feature = "rustls-0_23")]
#[actix_web::test]
async fn past_the_detached_events_allowed_an_event_over_tls_stops_with_its_connection() {
    // The first click comes over a TLS listener of the same server (#827), the page and the second over its plain one.
    let store = SlowSave::default();
    let app = counter(store.clone(), 0);
    let plain = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let secure = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (address, tls_address) = (plain.local_addr().unwrap(), secure.local_addr().unwrap());
    let (server_config, client_config) = tls::configs();
    let server =
        actix_web::HttpServer::new(move || actix_web::App::new().default_service(bails_actix::service(app.clone())))
            .workers(1)
            .on_connect(bails_actix::on_connect)
            .listen(plain)
            .unwrap()
            .listen_rustls_0_23(secure, server_config)
            .unwrap()
            .run();
    let handle = server.handle();
    actix_web::rt::spawn(server);

    let mut browser = Browser::new(address).await;
    let page = browser.get("/counter").await;
    let request = click(&page, &browser, &format!("https://{tls_address}"));
    store.armed.store(true, Ordering::SeqCst);
    tls::close_while_saving(tls_address, client_config, request).await;
    let shown = click_again(&mut browser, &page).await;
    handle.stop(false).await;
    assert!(shown.contains(">0</span>"), "{shown}");
}

#[cfg(feature = "rustls-0_23")]
mod tls {
    use std::net::SocketAddr;
    use std::sync::Arc;

    use bytes::Bytes;
    use http_body_util::Full;
    use std::time::Duration;

    use http::Request;
    use http_body_util::BodyExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio_rustls::TlsConnector;
    use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
    use tokio_rustls::rustls::{ClientConfig, RootCertStore, ServerConfig};

    /// A server's TLS with a certificate for `127.0.0.1` of its own, made now, and a client's that trusts it.
    pub fn configs() -> (ServerConfig, ClientConfig) {
        let certified = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).unwrap();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der()));
        // Ring's provider, without the post-quantum exchanges rustls now wants by default: the test's TLS guards nothing.
        #[allow(deprecated)]
        let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
        let server = ServerConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certified.cert.der().clone()], key)
            .unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(certified.cert.der().clone()).unwrap();
        let client = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        (server, client)
    }

    /// Sends `request` over a new TLS connection to `address`, which the browser closes, telling the server so, while the
    /// event is being saved.
    pub async fn close_while_saving(address: SocketAddr, config: ClientConfig, request: Request<Full<Bytes>>) {
        let stream = TcpStream::connect(address).await.unwrap();
        let name = ServerName::IpAddress(address.ip().into());
        let mut stream = TlsConnector::from(Arc::new(config))
            .connect(name, stream)
            .await
            .unwrap();
        let (parts, body) = request.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        let mut head = format!("{} {} HTTP/1.1\r\n", parts.method, parts.uri);
        for (name, value) in &parts.headers {
            head.push_str(&format!("{name}: {}\r\n", value.to_str().unwrap()));
        }
        head.push_str(&format!("content-length: {}\r\n\r\n", body.len()));
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(&body).await.unwrap();
        stream.flush().await.unwrap();
        let mut byte = [0; 1];
        let read = tokio::time::timeout(Duration::from_millis(100), stream.read(&mut byte)).await;
        assert!(read.is_err(), "the first is still being saved");
        stream.shutdown().await.unwrap();
    }
}

#[template("counter.html")]
struct ClickView;

/// A counter whose click panics.
struct ClickPage;

impl Page for ClickPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(ClickView {
            count: Label::new(|_: &Counter| 0),
            increment: Link::new(|_: &mut Counter, cx| {
                if cx.extension::<Panics>().is_some() {
                    panic!("the handler failed");
                }
            }),
        })
    }
}

/// Makes the click panic.
#[derive(Clone)]
struct Panics;

#[actix_web::test]
async fn an_event_that_panics_on_its_task_is_answered_as_a_panic() {
    let app = App::builder()
        .mount::<ClickPage>("/click")
        .extension(Panics)
        .mode(Mode::Production)
        .build();
    let (address, server) = serve!(move || actix_web::App::new().default_service(bails_actix::service(app.clone())));
    let mut browser = Browser::new(address).await;
    let page = browser.get("/click").await;

    let answer = browser.click(&page, "/click", "increment").await;

    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", answer.text());
    assert!(answer.text().contains("Something went wrong"), "{}", answer.text());
    server.stop(false).await;
}

/// What the click saw of the current request (#187).
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Seen {
    route: String,
}

/// A page whose click notes the route of the current request, on the event's own task.
struct WherePage;

impl Page for WherePage {
    type Params = ();
    type State = Seen;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Seen> {
        Ok(Seen::default())
    }

    fn build(_state: &Seen) -> Box<dyn Component<Seen>> {
        Box::new(ClickView {
            count: Label::new(|seen: &Seen| seen.route.clone()),
            increment: Link::new(|seen: &mut Seen, _cx| {
                seen.route = bails::current::request()
                    .and_then(|request| request.route().map(str::to_owned))
                    .unwrap_or_else(|| "none".to_owned());
            }),
        })
    }
}

#[actix_web::test]
async fn an_event_on_its_own_task_has_its_request_as_the_current_one() {
    let app = App::builder().mount::<WherePage>("/where").build();
    let (address, server) = serve!(move || actix_web::App::new().default_service(bails_actix::service(app.clone())));
    let mut browser = Browser::new(address).await;
    let page = browser.get("/where").await;

    let answer = browser.click(&page, "/where", "increment").await;

    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    let page = browser.get(answer.location()).await;
    assert!(page.text().contains(">/where</span>"), "{}", page.text());
    server.stop(false).await;
}
