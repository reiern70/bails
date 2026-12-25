//! A Bails application behind `lambda_http` (#683), called as Lambda calls it: each request answered whole by
//! whichever instance of the function gets it, the peer read from API Gateway's context (#272), and a page's live
//! connections refused, as they would outlive the invocation; streamed (#753), a page's server-sent events open until
//! just before the invocation's deadline, bringing what any instance pushes through the bus they share.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::push::{MemoryPushBus, PUSH_ATTRIBUTE, PUSH_PATH, Push, TOKEN_PARAM, TopicOf};
use bails::socket::SOCKET_PATH;
use bails::{App, Component, ComponentExt, Container, Label, Link, Mode, Page, PageContext, Result, template};
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{Request, Response, StatusCode, request};
use http_body_util::BodyExt;
use lambda_http::aws_lambda_events::apigw::{
    ApiGatewayV2httpRequestContext, ApiGatewayV2httpRequestContextHttpDescription,
};
use lambda_http::request::RequestContext;
use lambda_http::{Body, Context, RequestExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use serverless_lambda::{DEADLINE_MARGIN, Served, Streamed, stateless};

const TALK: TopicOf<()> = TopicOf::new("talk");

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

#[template("talk.html")]
struct TalkView;

/// A page subscribed to the topic `talk`, whose link pushes to it.
struct TalkPage;

impl Page for TalkPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(TalkView {
            talk: Container::new(talk_view::Talk {
                count: Label::new(|counter: &Counter| counter.count),
            })
            .subscribe_to(TALK)
            .with_markup_id(),
            say: Link::new(|counter: &mut Counter, cx| {
                counter.count += 1;
                cx.push(TALK, Push::new().message(json!("said")));
            }),
        })
    }
}

const SECRET: [u8; 32] = [7; 32];

/// A fresh instance of the function, as a cold start makes, with the counter at `/counter`.
fn instance(secret: [u8; 32], mode: Mode) -> Served {
    Served::new(stateless(App::builder().mount::<CounterPage>("/counter").mode(mode), secret).build())
}

/// A fresh instance of the function with the talk at `/talk`, its pushes carried by `bus` to every instance.
fn talking(bus: &Arc<MemoryPushBus>) -> Served {
    let builder = App::builder()
        .mount::<TalkPage>("/talk")
        .mode(Mode::Production)
        .push_heartbeat(Duration::from_secs(60))
        .push_bus(Arc::clone(bus));
    Served::new(stateless(builder, SECRET).build())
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
        let response = served.answer(self.request(request, body)).await;
        if let Some(cookie) = response.headers().get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        response
    }

    /// Opens `url` on `served` streaming, in an invocation whose deadline is `left` away.
    async fn stream(&self, served: &Served, url: &str, left: Duration) -> Response<Streamed> {
        let deadline = SystemTime::now().duration_since(UNIX_EPOCH).unwrap() + left;
        let mut context = Context::default();
        context.deadline = u64::try_from(deadline.as_millis()).unwrap();
        let request = self
            .request(Request::get(url), Body::Empty)
            .with_lambda_context(context);
        served.stream(request).await
    }

    fn request(&self, request: request::Builder, body: Body) -> lambda_http::Request {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let mut http = ApiGatewayV2httpRequestContextHttpDescription::default();
        http.source_ip = Some(self.source_ip.to_owned());
        let mut context = ApiGatewayV2httpRequestContext::default();
        context.http = http;
        request
            .body(body)
            .unwrap()
            .with_request_context(RequestContext::ApiGatewayV2(context))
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

/// The URL of the server-sent events of `page`, with its subscription's token.
fn events(page: &Response<Body>) -> String {
    let start = format!("{PUSH_ATTRIBUTE}=\"");
    let text = text(page);
    let from = text.find(&start).unwrap_or_else(|| panic!("no subscription in {text}")) + start.len();
    format!("{PUSH_PATH}?{TOKEN_PARAM}={}", text[from..].split('"').next().unwrap())
}

/// The next frame of `body` as text, `None` once it ended, at most `wait` away.
async fn next(body: &mut Streamed, wait: Duration) -> Option<String> {
    let frame = tokio::time::timeout(wait, body.frame())
        .await
        .expect("a frame in time")?;
    let data: Bytes = frame.unwrap().into_data().unwrap();
    Some(String::from_utf8(data.to_vec()).unwrap())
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
async fn a_push_one_instance_makes_reaches_the_events_another_streams() {
    let bus = Arc::new(MemoryPushBus::new());
    let mut browser = Browser::new("203.0.113.9");
    let page = browser.get(&talking(&bus), "/talk").await;
    let listening = talking(&bus);
    let response = browser
        .stream(&listening, &events(&page), Duration::from_secs(900))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], "text/event-stream");
    let mut body = response.into_body();

    let answer = browser.click(&talking(&bus), &page, "/talk", "say").await;
    assert_eq!(answer.status(), StatusCode::SEE_OTHER, "{}", text(&answer));
    loop {
        let event = next(&mut body, Duration::from_secs(1))
            .await
            .expect("the push before the end");
        if event.contains(r#""messages":["said"]"#) {
            break;
        }
    }
}

#[tokio::test]
async fn streamed_events_end_before_the_invocation_s_deadline() {
    let bus = Arc::new(MemoryPushBus::new());
    let mut browser = Browser::new("203.0.113.9");
    let page = browser.get(&talking(&bus), "/talk").await;
    let response = browser
        .stream(
            &talking(&bus),
            &events(&page),
            DEADLINE_MARGIN + Duration::from_millis(300),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    while next(&mut body, Duration::from_secs(2)).await.is_some() {}
}

#[tokio::test]
async fn a_streamed_page_s_socket_is_refused() {
    let served = instance(SECRET, Mode::Production);
    let answer = Browser::new("203.0.113.9")
        .stream(&served, SOCKET_PATH, Duration::from_secs(900))
        .await;
    assert_eq!(answer.status(), StatusCode::NOT_IMPLEMENTED);
}

#[tokio::test]
async fn development_mode_reads_the_peer_from_api_gateway() {
    let served = instance(SECRET, Mode::Development);
    let far = Browser::new("203.0.113.9").get(&served, "/counter").await;
    assert_eq!(far.status(), StatusCode::FORBIDDEN, "{}", text(&far));
    let near = Browser::new("192.168.0.152").get(&served, "/counter").await;
    assert_eq!(near.status(), StatusCode::OK, "{}", text(&near));
}
