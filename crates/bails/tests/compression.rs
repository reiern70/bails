//! The compression of Ajax answers (#768): off by default; as the application, a page or a handler says; as the
//! browser takes it; never below the threshold; and with the same security headers.

use std::io::Read;

use bails::ajax::AJAX_HEADER;
use bails::{
    AjaxResponse, App, Component, ComponentExt, Compression, EventContext, Label, Link, Mode, Page, PageContext,
    Result, template,
};
use bails_test::StatusCode;
use bytes::Bytes;
use http::Request;
use http::header::{
    ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_TYPE, COOKIE, HOST, HeaderMap, ORIGIN, SET_COOKIE, VARY,
};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/compression.html")]
struct CompressionView;

#[derive(Serialize, Deserialize)]
struct Rows {
    rows: u32,
}

fn grow(rows: &mut Rows, cx: &mut EventContext<'_>, by: u32) {
    rows.rows += by;
    // Without a handle: the size of the answers is measured, and a handle writes an attribute in development.
    cx.add_beside("rows");
}

fn view() -> Box<dyn Component<Rows>> {
    Box::new(CompressionView {
        rows: Label::new(|rows: &Rows| {
            (0..rows.rows)
                .map(|row| format!("<tr><td>row {row}</td></tr>"))
                .collect::<String>()
        })
        .with_markup_id(),
        grow: Link::new(|rows: &mut Rows, cx| grow(rows, cx, 200)),
        plain: Link::new(|rows: &mut Rows, cx| {
            cx.compression(Compression::off());
            grow(rows, cx, 200);
        }),
        squeezed: Link::new(|rows: &mut Rows, cx| {
            cx.compression(Compression::on().brotli(false));
            grow(rows, cx, 200);
        }),
        tiny: Link::new(|rows: &mut Rows, cx| {
            rows.rows = 1;
            cx.add_beside("rows");
        }),
    })
}

struct Table;

impl Page for Table {
    type Params = ();
    type State = Rows;

    async fn init(_: (), _cx: &PageContext<'_>) -> Result<Rows> {
        Ok(Rows { rows: 0 })
    }

    fn build(_: &Rows) -> Box<dyn Component<Rows>> {
        view()
    }
}

struct Other;

impl Page for Other {
    type Params = ();
    type State = Rows;

    async fn init(_: (), _cx: &PageContext<'_>) -> Result<Rows> {
        Ok(Rows { rows: 0 })
    }

    fn build(_: &Rows) -> Box<dyn Component<Rows>> {
        view()
    }
}

fn app(compression: Option<Compression>, other: Option<Compression>) -> App {
    let mut builder = App::builder()
        .mount::<Table>("/table")
        .mount::<Other>("/other")
        .mode(Mode::Development);
    if let Some(compression) = compression {
        builder = builder.compression(compression);
    }
    if let Some(compression) = other {
        builder = builder.compression_of::<Other>(compression);
    }
    builder.build()
}

/// An answer: its status, headers and body as sent.
struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Answered {
    /// The Ajax answer, read back as its `Content-Encoding` says.
    fn answer(&self) -> AjaxResponse {
        let mut json = Vec::new();
        match self.headers.get(CONTENT_ENCODING).map(|value| value.to_str().unwrap()) {
            None => json.clone_from(&self.body),
            Some("gzip") => {
                _ = flate2::read::GzDecoder::new(&self.body[..])
                    .read_to_end(&mut json)
                    .unwrap()
            }
            Some("br") => {
                _ = brotli::Decompressor::new(&self.body[..], 4096)
                    .read_to_end(&mut json)
                    .unwrap()
            }
            Some(other) => panic!("compressed with {other}"),
        }
        serde_json::from_slice(&json).unwrap()
    }

    fn encoding(&self) -> Option<&str> {
        self.headers.get(CONTENT_ENCODING).map(|value| value.to_str().unwrap())
    }
}

/// A browser on one page, which keeps its session cookie and the page's tokens.
struct Browser {
    app: App,
    path: &'static str,
    cookie: Option<String>,
    html: String,
}

impl Browser {
    async fn open(app: App, path: &'static str) -> Self {
        let mut browser = Self {
            app,
            path,
            cookie: None,
            html: String::new(),
        };
        let page = browser.send(Request::get(path), String::new()).await;
        browser.html = String::from_utf8(page.body).unwrap();
        browser
    }

    async fn send(&mut self, request: http::request::Builder, body: String) -> Answered {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = self
            .app
            .call(request.body(Full::new(Bytes::from(body))).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        Answered {
            status: parts.status,
            headers: parts.headers,
            body: body.collect().await.unwrap().to_bytes().to_vec(),
        }
    }

    /// Clicks `link` by Ajax, as a browser that takes `accept` sends it, and keeps the page's new state.
    async fn click(&mut self, link: &str, accept: Option<&str>) -> Answered {
        let meta = |name: &str| {
            let start = format!("<meta name=\"{name}\" content=\"");
            let from = self.html.find(&start).unwrap() + start.len();
            self.html[from..].split('"').next().unwrap().replace("&amp;", "&")
        };
        let (state, token) = (meta("bails-state"), meta("bails-token"));
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &state)
            .append_pair("bails-token", &token)
            .finish();
        let mut request = Request::post(format!("{}?e={link}.click", self.path))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test")
            .header(AJAX_HEADER, "1");
        if let Some(accept) = accept {
            request = request.header(ACCEPT_ENCODING, accept);
        }
        let answered = self.send(request, body).await;
        assert_eq!(answered.status, StatusCode::OK);
        let new = answered.answer().state.expect("the page's new state");
        let old = format!("<meta name=\"bails-state\" content=\"{}\"", state.replace('&', "&amp;"));
        self.html = self.html.replace(
            &old,
            &format!("<meta name=\"bails-state\" content=\"{}\"", new.replace('&', "&amp;")),
        );
        answered
    }
}

#[tokio::test]
async fn answers_are_not_compressed_unless_the_application_says() {
    let mut browser = Browser::open(app(None, None), "/table").await;

    let answered = browser.click("grow", Some("gzip, br")).await;

    assert_eq!(answered.encoding(), None);
    assert!(!answered.headers.contains_key(VARY));
    assert!(answered.answer().updates[0].html.contains("row 199"));
}

#[tokio::test]
async fn answers_are_compressed_as_the_browser_takes_them() {
    let mut browser = Browser::open(app(Some(Compression::on()), None), "/table").await;

    for (accept, encoding) in [
        ("gzip, deflate, br", Some("br")),
        ("gzip", Some("gzip")),
        ("identity", None),
    ] {
        let answered = browser.click("grow", Some(accept)).await;
        assert_eq!(answered.encoding(), encoding, "{accept}");
        assert_eq!(answered.headers[VARY], "accept-encoding");
        assert!(answered.answer().updates[0].html.contains("row 199"));
    }
    let answered = browser.click("grow", None).await;
    assert_eq!(answered.encoding(), None);
}

#[tokio::test]
async fn an_answer_below_the_threshold_stays_plain() {
    let mut browser = Browser::open(app(Some(Compression::on()), None), "/table").await;

    assert_eq!(browser.click("tiny", Some("br")).await.encoding(), None);
}

#[tokio::test]
async fn a_page_and_a_handler_say_otherwise_than_the_application() {
    let mut other = Browser::open(app(Some(Compression::on()), Some(Compression::off())), "/other").await;
    assert_eq!(other.click("grow", Some("br")).await.encoding(), None);

    let mut other = Browser::open(app(None, Some(Compression::on())), "/other").await;
    assert_eq!(other.click("grow", Some("br")).await.encoding(), Some("br"));
    assert_eq!(other.click("plain", Some("br")).await.encoding(), None);

    let mut table = Browser::open(app(None, Some(Compression::on())), "/table").await;
    assert_eq!(table.click("grow", Some("br")).await.encoding(), None);
    assert_eq!(table.click("squeezed", Some("gzip, br")).await.encoding(), Some("gzip"));
}

#[tokio::test]
async fn a_compressed_answer_keeps_the_security_headers() {
    let mut plain = Browser::open(app(None, None), "/table").await;
    let mut compressed = Browser::open(app(Some(Compression::on()), None), "/table").await;

    let plain = plain.click("grow", Some("br")).await.headers;
    let compressed = compressed.click("grow", Some("br")).await.headers;

    let names = |headers: &HeaderMap| {
        let mut names: Vec<String> = headers
            .keys()
            .filter(|name| ![CONTENT_ENCODING, VARY, SET_COOKIE].contains(name))
            .map(|name| name.to_string())
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(&plain), names(&compressed));
    for name in plain.keys().filter(|name| name.as_str() != "set-cookie") {
        assert_eq!(
            plain.get_all(name).iter().count(),
            compressed.get_all(name).iter().count(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn the_tester_reads_a_compressed_answer_as_a_browser_does() {
    let mut tester = bails_test::Tester::new(app(Some(Compression::on()), None));
    tester.start::<Table>(()).await;
    tester.click("grow").await;
    let plain = tester.sent_bytes();

    tester.set_header(ACCEPT_ENCODING, "gzip, br");
    tester.click("grow").await;

    assert!(tester.sent_bytes() * 10 < plain, "{} of {plain}", tester.sent_bytes());
    assert!(tester.ajax_answer().unwrap().updates[0].html.contains("row 399"));
}
