//! A browser that keeps its session and clicks a page's links the way the page's own markup does, over a connection
//! to a Salvo server.

use std::net::SocketAddr;

use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{HeaderMap, HeaderName, Request, StatusCode, request};
use http_body_util::{BodyExt, Full};
use hyper::client::conn::http1::SendRequest;
use hyper_util::rt::TokioIo;
use salvo_core::conn::tcp::TcpAcceptor;
use salvo_core::conn::{Acceptor, TcpListener};
use salvo_core::{Listener, Router, Server};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;

/// Serves `app` as the router of every path on a port of its own until the task is aborted.
pub async fn serve(app: bails::App) -> (SocketAddr, JoinHandle<()>) {
    serve_router(bails_salvo::router(app)).await
}

/// Serves `router` on a port of its own until the task is aborted.
pub async fn serve_router(router: Router) -> (SocketAddr, JoinHandle<()>) {
    let (address, server) = server().await;
    (address, tokio::spawn(server.serve(router)))
}

/// A server on a port of its own, and its address.
pub async fn server() -> (SocketAddr, Server<TcpAcceptor>) {
    let acceptor = TcpListener::new("127.0.0.1:0").bind().await;
    let address = acceptor.holdings()[0].local_addr.clone().into_std().unwrap();
    (address, Server::new(acceptor))
}

/// A new connection to the server at `address`, with its driver.
pub async fn connect(address: SocketAddr) -> (SendRequest<Full<Bytes>>, JoinHandle<()>) {
    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    let driver = tokio::spawn(async move {
        let _ = driver.await;
    });
    (connection, driver)
}

pub struct Browser {
    connection: SendRequest<Full<Bytes>>,
    host: String,
    cookie: Option<String>,
}

/// A response, read to its end.
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Answer {
    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.body).expect("the body is UTF-8")
    }

    pub fn location(&self) -> &str {
        self.headers[LOCATION].to_str().unwrap()
    }

    /// The content of the `<meta name="…">` element.
    pub fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let text = self.text();
        let from = text.find(&start).unwrap_or_else(|| panic!("no meta {name} in {text}")) + start.len();
        text[from..].split('"').next().unwrap().replace("&amp;", "&")
    }
}

impl Browser {
    /// A browser of the server at `address`, over a connection of its own.
    pub async fn open(address: SocketAddr) -> Self {
        let (connection, _driver) = connect(address).await;
        Self {
            connection,
            host: address.to_string(),
            cookie: None,
        }
    }

    pub async fn send(&mut self, request: request::Builder, body: Bytes) -> Answer {
        let mut request = request.header(HOST, &self.host);
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let request = request.body(Full::new(body)).unwrap();
        self.connection.ready().await.expect("the connection is open");
        let response = self.connection.send_request(request).await.expect("the server answers");
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        Answer {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }

    /// The `Cookie` header the browser sends: its session's.
    pub fn cookie(&self) -> Option<&str> {
        self.cookie.as_deref()
    }

    pub async fn get(&mut self, url: &str) -> Answer {
        self.send(Request::get(url), Bytes::new()).await
    }

    /// Posts `form` to `url` from the page's own site, with `headers` too.
    pub async fn post(&mut self, url: &str, form: &[(&str, &str)], headers: &[(HeaderName, &str)]) -> Answer {
        let mut request = Request::post(url)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, format!("http://{}", self.host));
        for (name, value) in headers {
            request = request.header(name, *value);
        }
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        self.send(request, Bytes::from(body)).await
    }

    /// Clicks the link `link` of `page`, which is served at `url`: posts its event with the page's tokens.
    pub async fn click(&mut self, page: &Answer, url: &str, link: &str) -> Answer {
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        self.post(
            &format!("{url}?e={link}.click"),
            &[("bails-state", &state), ("bails-token", &token)],
            &[],
        )
        .await
    }
}
