//! A browser that keeps its session and clicks a page's links the way the page's own markup does, over a router in
//! memory or over a socket.

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, Request, StatusCode, request};
use http_body_util::BodyExt;
use hyper::client::conn::http1::SendRequest;
use tower::ServiceExt;

/// Where a browser's requests go.
enum Transport {
    /// To a router, in memory.
    Router(Router),
    /// To a server, over a connection.
    Socket(SendRequest<Body>),
}

pub struct Browser {
    transport: Transport,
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
    /// A browser of `router`, in memory.
    pub fn new(router: Router) -> Self {
        Self {
            transport: Transport::Router(router),
            host: "app.test".into(),
            cookie: None,
        }
    }

    /// A browser of the server at `host`, over a connection to it.
    pub fn over(connection: SendRequest<Body>, host: String) -> Self {
        Self {
            transport: Transport::Socket(connection),
            host,
            cookie: None,
        }
    }

    pub async fn send(&mut self, request: request::Builder, body: Body) -> Answer {
        let mut request = request.header(HOST, &self.host);
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let request = request.body(body).unwrap();
        let (parts, body) = match &mut self.transport {
            Transport::Router(router) => {
                let (parts, body) = router.clone().oneshot(request).await.unwrap().into_parts();
                (parts, body.collect().await.unwrap().to_bytes())
            }
            Transport::Socket(connection) => {
                connection.ready().await.expect("the connection is open");
                let response = connection.send_request(request).await.expect("the server answers");
                let (parts, body) = response.into_parts();
                (parts, body.collect().await.unwrap().to_bytes())
            }
        };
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
        self.send(Request::get(url), Body::empty()).await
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
        self.send(request, Body::from(body)).await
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
