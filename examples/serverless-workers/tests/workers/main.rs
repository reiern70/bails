//! A Bails application as the Workers adapter serves it (#752), called as Cloudflare calls it: each request answered
//! whole by whichever isolate gets it, the peer read from `CF-Connecting-IP`, and a page's live connections refused.

use bails::push::{PUSH_PATH, Timer};
use bails::socket::SOCKET_PATH;
use bails::{App, Body, Mode};
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{Request, Response, StatusCode, request};
use http_body_util::{BodyExt, Full};
use serverless_workers::{CounterPage, Served, stateless};

const SECRET: [u8; 32] = [7; 32];

/// A fresh isolate, as a cold start makes, with the counter at `/counter`.
fn isolate(secret: [u8; 32], mode: Mode) -> Served {
    let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
    Served::new(
        stateless(App::builder().mount::<CounterPage>("/counter").mode(mode), secret).build(),
        timer,
    )
}

/// A browser that keeps its session's cookie, connecting from `ip`.
struct Browser {
    ip: &'static str,
    cookie: Option<String>,
}

impl Browser {
    fn new(ip: &'static str) -> Self {
        Self { ip, cookie: None }
    }

    async fn send(
        &mut self,
        served: &Served,
        request: request::Builder,
        body: String,
    ) -> (StatusCode, Response<String>) {
        let mut request = request.header(HOST, "app.test").header("cf-connecting-ip", self.ip);
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = served.answer(request.body(Full::new(Bytes::from(body))).unwrap()).await;
        if let Some(cookie) = response.headers().get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        let (parts, body): (_, Body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        (
            parts.status,
            Response::from_parts(parts, String::from_utf8(body.to_vec()).unwrap()),
        )
    }

    async fn get(&mut self, served: &Served, url: &str) -> Response<String> {
        self.send(served, Request::get(url), String::new()).await.1
    }

    /// Clicks the link `link` of `page`, served at `url`, posting its event with the page's tokens.
    async fn click(&mut self, served: &Served, page: &Response<String>, url: &str, link: &str) -> Response<String> {
        let form = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &meta(page, "bails-state"))
            .append_pair("bails-token", &meta(page, "bails-token"))
            .finish();
        let request = Request::post(format!("{url}?e={link}.click"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test");
        self.send(served, request, form).await.1
    }
}

/// The content of the `<meta name="…">` element of `page`.
fn meta(page: &Response<String>, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let text = page.body();
    let from = text.find(&start).unwrap_or_else(|| panic!("no meta {name} in {text}")) + start.len();
    text[from..].split('"').next().unwrap().replace("&amp;", "&")
}

#[tokio::test]
async fn another_isolate_answers_the_click_of_a_page_one_served() {
    let mut browser = Browser::new("203.0.113.9");
    let page = browser.get(&isolate(SECRET, Mode::Production), "/counter").await;
    assert_eq!(page.status(), StatusCode::OK, "{}", page.body());
    assert!(page.body().contains("Clicked <span>0</span> times."), "{}", page.body());

    let answer = browser
        .click(&isolate(SECRET, Mode::Production), &page, "/counter", "increment")
        .await;
    assert_eq!(answer.status(), StatusCode::SEE_OTHER, "{}", answer.body());
    let location = answer.headers()[LOCATION].to_str().unwrap().to_owned();
    let page = browser.get(&isolate(SECRET, Mode::Production), &location).await;
    assert!(page.body().contains("Clicked <span>1</span> times."), "{}", page.body());
}

#[tokio::test]
async fn an_isolate_with_another_secret_reads_nothing_a_page_carries() {
    let mut browser = Browser::new("203.0.113.9");
    let page = browser.get(&isolate(SECRET, Mode::Production), "/counter").await;
    let answer = browser
        .click(&isolate([8; 32], Mode::Production), &page, "/counter", "increment")
        .await;
    assert_ne!(answer.status(), StatusCode::SEE_OTHER, "{}", answer.body());
}

#[tokio::test]
async fn a_page_s_live_connections_are_refused() {
    let served = isolate(SECRET, Mode::Production);
    for url in [PUSH_PATH, SOCKET_PATH] {
        let answer = Browser::new("203.0.113.9").get(&served, url).await;
        assert_eq!(answer.status(), StatusCode::NOT_IMPLEMENTED, "{url}");
    }
}

#[tokio::test]
async fn development_mode_reads_the_peer_from_cloudflare() {
    let served = isolate(SECRET, Mode::Development);
    let far = Browser::new("203.0.113.9").get(&served, "/counter").await;
    assert_eq!(far.status(), StatusCode::FORBIDDEN, "{}", far.body());
    let near = Browser::new("192.168.0.152").get(&served, "/counter").await;
    assert_eq!(near.status(), StatusCode::OK, "{}", near.body());
}
