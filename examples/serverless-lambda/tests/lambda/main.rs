//! A Bails application behind `lambda_http` (#683), called as Lambda calls it: each request answered whole by
//! whichever instance of the function gets it, the peer read from API Gateway's context (#272), and a page's live
//! connections refused, as they would outlive the invocation.

use bails::push::PUSH_PATH;
use bails::socket::SOCKET_PATH;
use bails::{App, Component, Label, Link, Mode, Page, PageContext, Result, template};
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{Request, Response, StatusCode, request};
use lambda_http::aws_lambda_events::apigw::{
    ApiGatewayV2httpRequestContext, ApiGatewayV2httpRequestContextHttpDescription,
};
use lambda_http::request::RequestContext;
use lambda_http::{Body, RequestExt};
use serde::{Deserialize, Serialize};
use serverless_lambda::{Served, stateless};

#[template("counter.html")]
struct CounterView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

struct CounterPage;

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

const SECRET: [u8; 32] = [7; 32];

/// A fresh instance of the function, as a cold start makes, with the counter at `/counter`.
fn instance(secret: [u8; 32], mode: Mode) -> Served {
    Served::new(stateless(App::builder().mount::<CounterPage>("/counter").mode(mode), secret).build())
}

/// A browser that keeps its session's cookie, behind API Gateway at `source_ip`.
struct Browser {
    source_ip: &'static str,
    cookie: Option<String>,
}

impl Browser {
    fn new(source_ip: &'static str) -> Self {
        Self {
            source_ip,
            cookie: None,
        }
    }

    async fn send(&mut self, served: &Served, request: request::Builder, body: Body) -> Response<Body> {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let mut http = ApiGatewayV2httpRequestContextHttpDescription::default();
        http.source_ip = Some(self.source_ip.to_owned());
        let mut context = ApiGatewayV2httpRequestContext::default();
        context.http = http;
        let request = request
            .body(body)
            .unwrap()
            .with_request_context(RequestContext::ApiGatewayV2(context));
        let response = served.answer(request).await;
        if let Some(cookie) = response.headers().get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        response
    }

    async fn get(&mut self, served: &Served, url: &str) -> Response<Body> {
        self.send(served, Request::get(url), Body::Empty).await
    }

    /// Clicks the link `link` of `page`, served at `url`, posting its event with the page's tokens.
    async fn click(&mut self, served: &Served, page: &Response<Body>, url: &str, link: &str) -> Response<Body> {
        let form = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &meta(page, "bails-state"))
            .append_pair("bails-token", &meta(page, "bails-token"))
            .finish();
        let request = Request::post(format!("{url}?e={link}.click"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test");
        self.send(served, request, Body::Text(form)).await
    }
}

fn text(response: &Response<Body>) -> &str {
    match response.body() {
        Body::Text(text) => text,
        Body::Empty => "",
        Body::Binary(_) => panic!("a binary body"),
        _ => panic!("an unknown body"),
    }
}

/// The content of the `<meta name="…">` element of `page`.
fn meta(page: &Response<Body>, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let text = text(page);
    let from = text.find(&start).unwrap_or_else(|| panic!("no meta {name} in {text}")) + start.len();
    text[from..].split('"').next().unwrap().replace("&amp;", "&")
}

#[tokio::test]
async fn another_instance_answers_the_click_of_a_page_one_served() {
    let mut browser = Browser::new("203.0.113.9");
    let page = browser.get(&instance(SECRET, Mode::Production), "/counter").await;
    assert_eq!(page.status(), StatusCode::OK, "{}", text(&page));
    assert!(text(&page).contains("Clicked <span>0</span> times."), "{}", text(&page));

    let answer = browser
        .click(&instance(SECRET, Mode::Production), &page, "/counter", "increment")
        .await;
    assert_eq!(answer.status(), StatusCode::SEE_OTHER, "{}", text(&answer));
    let location = answer.headers()[LOCATION].to_str().unwrap().to_owned();
    let page = browser.get(&instance(SECRET, Mode::Production), &location).await;
    assert!(text(&page).contains("Clicked <span>1</span> times."), "{}", text(&page));
}

#[tokio::test]
async fn an_instance_with_another_secret_reads_nothing_a_page_carries() {
    let mut browser = Browser::new("203.0.113.9");
    let page = browser.get(&instance(SECRET, Mode::Production), "/counter").await;
    let answer = browser
        .click(&instance([8; 32], Mode::Production), &page, "/counter", "increment")
        .await;
    assert_ne!(answer.status(), StatusCode::SEE_OTHER, "{}", text(&answer));
}

#[tokio::test]
async fn a_page_s_live_connections_are_refused() {
    let served = instance(SECRET, Mode::Production);
    for url in [PUSH_PATH, SOCKET_PATH] {
        let answer = Browser::new("203.0.113.9").get(&served, url).await;
        assert_eq!(answer.status(), StatusCode::NOT_IMPLEMENTED, "{url}");
    }
}

#[tokio::test]
async fn development_mode_reads_the_peer_from_api_gateway() {
    let served = instance(SECRET, Mode::Development);
    let far = Browser::new("203.0.113.9").get(&served, "/counter").await;
    assert_eq!(far.status(), StatusCode::FORBIDDEN, "{}", text(&far));
    let near = Browser::new("192.168.0.152").get(&served, "/counter").await;
    assert_eq!(near.status(), StatusCode::OK, "{}", text(&near));
}
