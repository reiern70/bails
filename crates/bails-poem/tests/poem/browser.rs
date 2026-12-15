//! A browser that keeps its session and clicks a page's links the way the page's own markup does, over a socket to a
//! Poem server.

use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{HeaderMap, HeaderName, Request, StatusCode, request};
use http_body_util::{BodyExt, Full};
use hyper::client::conn::http1::SendRequest;
use hyper_util::rt::TokioIo;
use poem::listener::{Acceptor, Listener, TcpListener};
use poem::{IntoEndpoint, Server};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// A server on a port of its own: stopped with [`Served::stop`].
pub struct Served {
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<std::io::Result<()>>,
}

impl Served {
    /// Stops the server, and waits until it stopped.
    pub async fn stop(mut self) {
        let _ = self.stop.take().unwrap().send(());
        self.task.await.unwrap().unwrap();
    }
}

/// Serves `endpoint` on a port of its own: its address and the server.
pub async fn serve(endpoint: impl IntoEndpoint<Endpoint: 'static> + Send + 'static) -> (SocketAddr, Served) {
    let acceptor = TcpListener::bind("127.0.0.1:0").into_acceptor().await.unwrap();
    serve_on(bails_poem::watch(acceptor), endpoint)
}

/// Serves `endpoint` with the connections `acceptor` takes: its address and the server.
pub fn serve_on(
    acceptor: impl Acceptor + 'static,
    endpoint: impl IntoEndpoint<Endpoint: 'static> + Send + 'static,
) -> (SocketAddr, Served) {
    let address = *acceptor.local_addr()[0].as_socket_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let server = Server::new_with_acceptor(acceptor).run_with_graceful_shutdown(
        endpoint,
        async move {
            let _ = stopped.await;
        },
        Some(Duration::from_millis(100)),
    );
    let task = tokio::spawn(server);
    (address, Served { stop: Some(stop), task })
}

/// A new HTTP/1.1 connection to `address`, its driver on a task of its own.
pub async fn connect(address: SocketAddr) -> SendRequest<Full<Bytes>> {
    let stream = TcpStream::connect(address).await.unwrap();
    let (connection, driver) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .unwrap();
    tokio::spawn(driver);
    connection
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
    /// A browser of the server at `address`, over a new connection to it.
    pub async fn new(address: SocketAddr) -> Self {
        Self::over(connect(address).await, address.to_string())
    }

    /// A browser of the server at `host`, over `connection`.
    pub fn over(connection: SendRequest<Full<Bytes>>, host: String) -> Self {
        Self {
            connection,
            host,
            cookie: None,
        }
    }

    pub async fn send(&mut self, request: request::Builder, body: impl Into<Bytes>) -> Answer {
        let mut request = request.header(HOST, &self.host);
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let request = request.body(Full::new(body.into())).unwrap();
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
        self.send(request, body).await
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
