//! A Bails application served by Cloudflare Workers (#752), on `wasm32-unknown-unknown`: a counter whose clicks any
//! isolate answers, as its state travels sealed with the page and the session with the browser. Build it with
//! `worker-build --release` and give the worker a random `BAILS_SECRET` of 64 hexadecimal digits as a secret.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use bails::app::PeerAddress;
use bails::push::{PUSH_PATH, Timer};
use bails::socket::SOCKET_PATH;
use bails::state::{SealedStore, SealingKey};
use bails::{App, AppBuilder, Body, Component, Label, Link, Page, PageContext, Result, SealedSessionStore, template};
use http::{HeaderMap, Request, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tower_service::Service;

#[template("counter.html")]
struct CounterView;

/// The counter's state, which travels sealed with its page.
#[derive(Default, Serialize, Deserialize)]
pub struct Counter {
    count: u32,
}

/// The example's one page.
pub struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(CounterView {
            count: Label::new(|counter: &Counter| counter.count),
            increment: Link::new(|counter: &mut Counter, _| counter.count += 1),
        })
    }
}

/// Keeps `builder`'s page states and sessions in the browser, sealed under keys drawn from `secret`, and signs with
/// another: every isolate given the same secret reads what any other wrote, and none keeps anything.
pub fn stateless(builder: AppBuilder, secret: [u8; 32]) -> AppBuilder {
    let key = |purpose: &str| -> [u8; 32] {
        Sha256::new()
            .chain_update(purpose)
            .chain_update(secret)
            .finalize()
            .into()
    };
    builder
        .secret(key("bails signing"))
        .store(SealedStore::encrypted(vec![SealingKey::new(0, key("bails states"))]))
        .session_store(SealedSessionStore::encrypted(vec![SealingKey::new(
            0,
            key("bails sessions"),
        )]))
}

/// The 32 bytes of `hex`, when it has 64 hexadecimal digits.
pub fn secret(hex: &str) -> Option<[u8; 32]> {
    let mut secret = [0; 32];
    if hex.len() != 64 {
        return None;
    }
    for (byte, pair) in secret.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(secret)
}

/// A Bails application with what Workers does not give it: a timer and the peer of each request.
#[derive(Clone, Debug)]
pub struct Served {
    app: App,
    timer: Timer,
}

impl Served {
    /// Gives `app` the `timer`. Its sessions are not swept: nothing runs between requests.
    pub fn new(app: App, timer: Timer) -> Self {
        app.set_timer(timer.clone());
        Self { app, timer }
    }

    /// The application's answer to `request`. A page's live connection, by server-sent events or a WebSocket, would
    /// outlive the request: it is refused, and the page keeps to its events.
    pub async fn answer<B>(&self, mut request: Request<B>) -> Response<Body>
    where
        B: http_body::Body<Data = bytes::Bytes> + Send + 'static,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        if self.is_live(request.uri().path()) {
            let mut refused = Response::new(Body::empty());
            *refused.status_mut() = StatusCode::NOT_IMPLEMENTED;
            return refused;
        }
        let peer = connecting_ip(request.headers()).unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        request.extensions_mut().insert(self.timer.clone());
        request.extensions_mut().insert(PeerAddress(SocketAddr::new(peer, 0)));
        let mut app = self.app.clone();
        match app.call(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        }
    }

    /// Whether `path` is a page's server-sent events or socket, below the application's base path when it has one.
    fn is_live(&self, path: &str) -> bool {
        let path = match self.app.base_path() {
            Some(base) => match path.strip_prefix(base) {
                Some(rest) => rest,
                None => return false,
            },
            None => path,
        };
        path == PUSH_PATH || path == SOCKET_PATH
    }
}

/// The address Cloudflare saw the request come from, which it writes over whatever the client sent.
fn connecting_ip(headers: &HeaderMap) -> Option<IpAddr> {
    headers.get("cf-connecting-ip")?.to_str().ok()?.parse().ok()
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod workers {
    use std::cell::OnceCell;
    use std::time::Duration;

    use bails::push::Timer;
    use bails::{App, Body};
    use worker::send::SendFuture;
    use worker::{Context, Delay, Env, HttpRequest, event};

    use crate::{CounterPage, Served, secret, stateless};

    thread_local! {
        static SERVED: OnceCell<Served> = const { OnceCell::new() };
    }

    /// The application of this isolate, made by its first request and kept for the next ones.
    fn served(env: &Env) -> worker::Result<Served> {
        if let Some(served) = SERVED.with(|served| served.get().cloned()) {
            return Ok(served);
        }
        let hex = env.secret("BAILS_SECRET")?.to_string();
        let secret =
            secret(&hex).ok_or_else(|| worker::Error::RustError("BAILS_SECRET: 64 hexadecimal digits".into()))?;
        bails::set_clock(|| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "Date.now() is positive"
            )]
            Duration::from_millis(worker::js_sys::Date::now() as u64)
        });
        let timer = Timer::new(|duration| Box::pin(SendFuture::new(Delay::from(duration))));
        let served = Served::new(
            stateless(App::builder().mount::<CounterPage>("/"), secret).build(),
            timer,
        );
        Ok(SERVED.with(|kept| kept.get_or_init(|| served).clone()))
    }

    #[event(fetch)]
    async fn fetch(request: HttpRequest, env: Env, _context: Context) -> worker::Result<http::Response<Body>> {
        let served = served(&env)?;
        Ok(SendFuture::new(served.answer(request)).await)
    }
}
