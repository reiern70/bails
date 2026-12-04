//! The application as a `tower` service (#6): pages mounted at URLs with typed parameters, events by `POST` with
//! post/redirect/get, the guards against cross-site requests, expired pages and error pages; driven with in-memory
//! requests, as a browser would send them.

use bails::{
    App, Component, ComponentExt, DefaultErrorPages, Error, ErrorKind, ErrorPage, ErrorPages, Label, Link, Mode, Page,
    PageContext, Result, template,
};
use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

// The pages.

#[template("templates/counter.html")]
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

#[template("templates/customer.html")]
struct CustomerView;

#[derive(Debug, Serialize, Deserialize)]
struct CustomerParams {
    id: u64,
    tab: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Customer {
    id: u64,
    tab: String,
}

/// A database the application puts into the requests' extensions.
#[derive(Clone)]
struct Names(&'static [&'static str]);

struct CustomerPage;

impl Page for CustomerPage {
    type Params = CustomerParams;
    type State = Customer;

    async fn init(params: CustomerParams, cx: &PageContext<'_>) -> Result<Customer> {
        if params.id == 0 {
            return Err(Error::new(ErrorKind::NotFound, "there is no customer 0"));
        }
        if params.id == 500 {
            return Err(Error::internal(
                "the database is down",
                std::io::Error::other("connection refused"),
            ));
        }
        assert!(cx.headers().contains_key(HOST));
        Ok(Customer {
            id: params.id,
            tab: params.tab.unwrap_or_else(|| "summary".into()),
        })
    }

    fn build(_state: &Customer) -> Box<dyn Component<Customer>> {
        Box::new(CustomerView {
            name: Label::new(|customer: &Customer| format!("Customer {}", customer.id)),
            tab: Label::new(|customer: &Customer| customer.tab.clone()),
            next: Link::new(|customer: &mut Customer, cx| {
                cx.redirect::<CustomerPage>(CustomerParams {
                    id: customer.id + 1,
                    tab: Some("orders".into()),
                })
                .expect("the customer page is mounted");
            }),
            secret: Link::new(|customer: &mut Customer, _| customer.tab = "secret".into())
                .visible_when(|customer: &Customer| customer.id == 1),
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Draft {
    clicks: u32,
}

/// A page at a literal path that a `{…}` path would match too.
struct NewCustomerPage;

impl Page for NewCustomerPage {
    type Params = ();
    type State = Draft;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Draft> {
        let names = cx.extension::<Names>().map_or(0, |names| names.0.len());
        Ok(Draft {
            clicks: u32::try_from(names).unwrap() * 100,
        })
    }

    fn build(_state: &Draft) -> Box<dyn Component<Draft>> {
        Box::new(CounterView {
            count: Label::new(|draft: &Draft| format!("new customer, {} clicks", draft.clicks)),
            increment: Link::new(|draft: &mut Draft, _| draft.clicks += 1),
        })
    }
}

fn builder() -> bails::AppBuilder {
    App::builder()
        .mount::<CounterPage>("/counter")
        .mount::<CustomerPage>("/customers/{id}")
        .mount::<NewCustomerPage>("/customers/new")
}

fn app() -> App {
    builder().mode(Mode::Development).build()
}

// A browser, in memory.

struct Browser {
    app: App,
    cookie: Option<String>,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answer {
    fn location(&self) -> &str {
        self.headers[LOCATION].to_str().unwrap()
    }

    /// The content of the `<meta name="…">` element.
    fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = self
            .body
            .find(&start)
            .unwrap_or_else(|| panic!("no meta {name} in {}", self.body))
            + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }
}

impl Browser {
    fn new(app: App) -> Self {
        Self { app, cookie: None }
    }

    async fn send(&mut self, request: http::request::Builder, body: String) -> Answer {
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
        let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }

    async fn get(&mut self, url: &str) -> Answer {
        self.send(Request::get(url), String::new()).await
    }

    /// Posts `form` to `url` from the page's own site.
    async fn post(&mut self, url: &str, form: &[(&str, &str)]) -> Answer {
        self.post_with(url, form, &[(ORIGIN.as_str(), "http://app.test")]).await
    }

    async fn post_with(&mut self, url: &str, form: &[(&str, &str)], headers: &[(&str, &str)]) -> Answer {
        let mut request = Request::post(url).header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        self.send(request, body).await
    }

    /// Sends `event` to `component` of `page`, the way the page's own links and forms do: to its event URL, with
    /// its tokens.
    async fn fire(&mut self, page: &Answer, url: &str, component_event: &str) -> Answer {
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        let separator = if url.contains('?') { '&' } else { '?' };
        let url = format!("{url}{separator}e={component_event}");
        self.post(&url, &[("bails-state", &state), ("bails-token", &token)])
            .await
    }
}

// The tests.

#[tokio::test]
async fn a_fresh_visit_renders_the_page_with_its_tokens_and_a_session() {
    let mut browser = Browser::new(app());

    let page = browser.get("/counter").await;

    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    assert_eq!(page.headers[CACHE_CONTROL], "no-store");
    let cookie = page.headers[SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("bails-session="), "{cookie}");
    assert!(cookie.ends_with("; Path=/; Secure; HttpOnly; SameSite=Lax"), "{cookie}");
    assert!(
        page.body
            .contains("<span class=\"count\" bails:id=\"count\" id=\"bails-count\" bails:path=\"count\">0</span>"),
        "{}",
        page.body
    );
    assert!(
        page.body.contains("href=\"/counter?e=increment.click\"")
            && page.body.contains("data-bails-on-click=\"/counter?e=increment.click\""),
        "{}",
        page.body
    );
    assert!(!page.meta("bails-state").is_empty());
    assert!(!page.meta("bails-token").is_empty());

    let again = browser.get("/counter").await;
    assert!(again.headers.get(SET_COOKIE).is_none(), "the session is kept");
    assert_eq!(
        again.meta("bails-token"),
        page.meta("bails-token"),
        "one request token per session"
    );
    assert_ne!(
        again.meta("bails-state"),
        page.meta("bails-state"),
        "a fresh visit is a new instance"
    );
}

#[tokio::test]
async fn a_click_changes_the_state_and_redirects_to_its_new_version() {
    let mut browser = Browser::new(app());
    let first = browser.get("/counter").await;

    let answer = browser.fire(&first, "/counter", "increment.click").await;

    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert!(answer.location().starts_with("/counter?s="), "{}", answer.location());
    let once = browser.get(answer.location()).await;
    assert!(once.body.contains(">1</span>"), "{}", once.body);
    assert!(
        once.body.contains("href=\"/counter?e=increment.click\""),
        "event URLs carry no state"
    );
    assert_eq!(once.meta("bails-state"), answer.location()["/counter?s=".len()..]);

    let twice_url = browser
        .fire(&once, "/counter", "increment.click")
        .await
        .location()
        .to_owned();
    let twice = browser.get(&twice_url).await;
    assert!(twice.body.contains(">2</span>"), "{}", twice.body);

    let back = browser.get(answer.location()).await;
    assert!(
        back.body.contains(">1</span>"),
        "the back button shows the version it left: {}",
        back.body
    );
    let reload = browser.get(&twice_url).await;
    assert!(
        reload.body.contains(">2</span>"),
        "a reload shows the same version: {}",
        reload.body
    );
}

#[tokio::test]
async fn the_state_token_can_come_in_the_url() {
    let mut browser = Browser::new(app());
    let page = browser.get("/counter").await;
    let url = format!("/counter?s={}&e=increment.click", page.meta("bails-state"));

    let answer = browser.post(&url, &[("bails-token", &page.meta("bails-token"))]).await;

    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert!(browser.get(answer.location()).await.body.contains(">1</span>"));
}

#[tokio::test]
async fn pages_take_typed_parameters_from_the_path_and_the_query() {
    let mut browser = Browser::new(app());

    let page = browser.get("/customers/42?tab=orders&utm_source=mail").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains(">Customer 42</h1>"), "{}", page.body);
    assert!(page.body.contains(">orders</p>"), "{}", page.body);
    assert!(
        page.body
            .contains("href=\"/customers/42?tab=orders&amp;utm_source=mail&amp;e=next.click\""),
        "{}",
        page.body
    );

    let page = browser.get("/customers/7").await;
    assert!(page.body.contains(">summary</p>"), "{}", page.body);

    assert_eq!(browser.get("/customers/x").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        browser.get("/customers/0").await.status,
        StatusCode::NOT_FOUND,
        "init finds no customer"
    );
}

#[tokio::test]
async fn a_literal_path_wins_over_a_parameter() {
    let names = Names(&["Ana", "Luis"]);
    let mut browser = Browser::new(app());

    let page = browser.get("/customers/new").await;
    assert!(page.body.contains(">new customer, 0 clicks</span>"), "{}", page.body);

    let mut request = Request::get("/customers/new")
        .header(HOST, "app.test")
        .body(Full::new(Bytes::new()))
        .unwrap();
    request.extensions_mut().insert(names);
    let response = browser.app.call(request).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(
        String::from_utf8_lossy(&body).contains(">new customer, 200 clicks</span>"),
        "init sees the extensions"
    );
}

#[test]
fn a_pages_url_and_its_parameters_go_both_ways() {
    let app = app();
    let params = CustomerParams {
        id: 42,
        tab: Some("orders".into()),
    };

    let url = app.url_of::<CustomerPage>(&params).unwrap();
    assert_eq!(url, "/customers/42?tab=orders");
    assert_eq!(app.url_of::<NewCustomerPage>(&()).unwrap(), "/customers/new");

    let params = app
        .params_of::<CustomerPage>("/customers/42?s=7f3a.4&tab=orders&id=7")
        .unwrap();
    assert_eq!((params.id, params.tab.as_deref()), (42, Some("orders")));
    assert!(app.params_of::<NewCustomerPage>("/customers/new?s=1.0").is_ok());

    assert_eq!(
        app.params_of::<CustomerPage>("/customers/new").unwrap_err().kind(),
        ErrorKind::NotFound,
        "the literal path is another page's"
    );
    assert_eq!(
        app.params_of::<CounterPage>("/nowhere").unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        app.params_of::<CustomerPage>("/customers/x").unwrap_err().kind(),
        ErrorKind::BadRequest
    );

    struct Unmounted;
    impl Page for Unmounted {
        type Params = ();
        type State = Draft;

        async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Draft> {
            Ok(Draft::default())
        }

        fn build(_state: &Draft) -> Box<dyn Component<Draft>> {
            unreachable!("never mounted")
        }
    }
    assert_eq!(app.url_of::<Unmounted>(&()).unwrap_err().kind(), ErrorKind::Internal);
    assert_eq!(
        app.params_of::<Unmounted>("/counter").unwrap_err().kind(),
        ErrorKind::NotFound
    );
}

#[tokio::test]
async fn a_handler_sends_the_browser_to_another_page() {
    let mut browser = Browser::new(app());
    let page = browser.get("/customers/42").await;

    let answer = browser.fire(&page, "/customers/42", "next.click").await;

    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.location(), "/customers/43?tab=orders");
    assert!(browser.get(answer.location()).await.body.contains(">Customer 43</h1>"));
}

#[tokio::test]
async fn an_ajax_event_is_answered_with_json() {
    let mut browser = Browser::new(app());
    let page = browser.get("/customers/42").await;
    let tokens = [
        ("bails-state", page.meta("bails-state")),
        ("bails-token", page.meta("bails-token")),
    ];
    let form: Vec<(&str, &str)> = tokens.iter().map(|(name, value)| (*name, value.as_str())).collect();
    let ajax = [(ORIGIN.as_str(), "http://app.test"), ("bails-ajax", "1")];

    let answer = browser.post_with("/customers/42?e=next.click", &form, &ajax).await;

    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.headers[CONTENT_TYPE], "application/json");
    assert_eq!(answer.body, r#"{"v":1,"redirect":"/customers/43?tab=orders"}"#);

    let expired = [("bails-state", "1.1"), ("bails-token", form[1].1)];
    let answer = browser.post_with("/customers/42?e=next.click", &expired, &ajax).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body, r#"{"v":1,"reload":true}"#);

    let answer = browser.post_with("/customers/42?e=nothing.click", &form, &ajax).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(answer.body, "Not Found");
}

#[tokio::test]
async fn events_come_by_post_and_pages_by_get() {
    let mut browser = Browser::new(app());
    browser.get("/counter").await;

    let answer = browser.get("/counter?e=increment.click").await;
    assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(answer.headers[ALLOW], "POST");

    let answer = browser.post("/counter", &[]).await;
    assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(answer.headers[ALLOW], "GET, HEAD");

    let answer = browser
        .send(Request::builder().method(Method::DELETE).uri("/counter"), String::new())
        .await;
    assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        browser.send(Request::head("/counter"), String::new()).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn an_event_needs_the_sessions_request_token() {
    let mut browser = Browser::new(app());
    let page = browser.get("/counter").await;
    let state = page.meta("bails-state");
    let other_session = Browser::new(app()).get("/counter").await.meta("bails-token");

    for form in [
        vec![("bails-state", state.as_str())],
        vec![("bails-state", state.as_str()), ("bails-token", "forged")],
        vec![("bails-state", state.as_str()), ("bails-token", other_session.as_str())],
    ] {
        let answer = browser.post("/counter?e=increment.click", &form).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{form:?}");
    }
}

#[tokio::test]
async fn an_event_from_another_site_is_refused() {
    let mut browser = Browser::new(app());
    let page = browser.get("/counter").await;
    let form = [
        ("bails-state", page.meta("bails-state")),
        ("bails-token", page.meta("bails-token")),
    ];
    let form: Vec<(&str, &str)> = form.iter().map(|(name, value)| (*name, value.as_str())).collect();

    for headers in [
        [(ORIGIN.as_str(), "https://evil.test")],
        [("sec-fetch-site", "cross-site")],
    ] {
        let answer = browser.post_with("/counter?e=increment.click", &form, &headers).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{headers:?}");
    }
    let answer = browser
        .post_with(
            "/counter?e=increment.click",
            &form,
            &[("sec-fetch-site", "same-origin")],
        )
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);

    let mut proxied = Browser::new(builder().allow_origin("https://shop.test").build());
    let page = proxied.get("/counter").await;
    let form = [
        ("bails-state", page.meta("bails-state")),
        ("bails-token", page.meta("bails-token")),
    ];
    let form: Vec<(&str, &str)> = form.iter().map(|(name, value)| (*name, value.as_str())).collect();
    let answer = proxied
        .post_with(
            "/counter?e=increment.click",
            &form,
            &[(ORIGIN.as_str(), "https://shop.test")],
        )
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "an allowed origin");
}

#[tokio::test]
async fn hidden_and_unknown_components_get_no_events() {
    let mut browser = Browser::new(app());
    let page = browser.get("/customers/42").await;

    assert_eq!(
        browser.fire(&page, "/customers/42", "secret.click").await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        browser.fire(&page, "/customers/42", "nothing.click").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        browser.fire(&page, "/customers/42", "next.submit").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        browser.fire(&page, "/customers/42", "next").await.status,
        StatusCode::BAD_REQUEST
    );

    let one = browser.get("/customers/1").await;
    assert!(one.body.contains("bails:id=\"secret\""), "visible for customer 1");
    let answer = browser.fire(&one, "/customers/1", "secret.click").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert!(browser.get(answer.location()).await.body.contains(">secret</p>"));
}

#[tokio::test]
async fn a_page_whose_state_is_gone_has_expired() {
    let mut browser = Browser::new(app());
    let page = browser.get("/customers/7?tab=orders").await;

    let answer = browser.get("/customers/7?tab=orders&s=123.4").await;
    assert_eq!(answer.status, StatusCode::GONE);
    assert!(answer.body.contains("<h1>Page expired</h1>"), "{}", answer.body);
    assert!(
        answer
            .body
            .contains("<a href=\"/customers/7?tab=orders\">Start the page again</a>"),
        "{}",
        answer.body
    );

    let form = [("bails-state", "123.4"), ("bails-token", &page.meta("bails-token"))];
    let answer = browser.post("/customers/7?tab=orders&e=next.click", &form).await;
    assert_eq!(answer.status, StatusCode::GONE);

    let mut stranger = Browser::new(browser.app.clone());
    let answer = stranger
        .get(&format!("/customers/7?s={}", page.meta("bails-state")))
        .await;
    assert_eq!(answer.status, StatusCode::GONE, "another browser has no session");
    assert!(answer.headers.get(SET_COOKIE).is_none(), "and gets none from an error");
}

#[tokio::test]
async fn a_state_token_cannot_bring_one_pages_state_to_another() {
    let mut browser = Browser::new(app());
    let counter = browser.get("/counter").await;

    let answer = browser
        .get(&format!("/customers/new?s={}", counter.meta("bails-state")))
        .await;

    assert_eq!(answer.status, StatusCode::GONE);
}

#[tokio::test]
async fn errors_show_their_details_only_in_development() {
    let mut development = Browser::new(app());
    let answer = development.get("/customers/500").await;
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        answer.body.contains("the database is down: connection refused"),
        "{}",
        answer.body
    );

    let mut production = Browser::new(builder().build());
    let answer = production.get("/customers/500").await;
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(answer.body.contains("<h1>Something went wrong</h1>"), "{}", answer.body);
    assert!(!answer.body.contains("database"), "{}", answer.body);
    let page = production.get("/counter").await;
    assert!(
        !page.body.contains("bails:"),
        "production strips bails: attributes: {}",
        page.body
    );
}

#[tokio::test]
async fn the_error_pages_can_be_replaced() {
    let pages = |page: &ErrorPage<'_>| match page.kind() {
        ErrorKind::NotFound => "<h1>Nothing here</h1>".to_owned(),
        _ => DefaultErrorPages.render(page),
    };
    let mut browser = Browser::new(builder().error_pages(pages).build());

    let answer = browser.get("/nowhere").await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(answer.body, "<h1>Nothing here</h1>");

    assert!(browser.get("/counter?s=1.1").await.body.contains("Page expired"));
}

#[tokio::test]
async fn a_body_larger_than_the_limit_is_refused() {
    let mut browser = Browser::new(builder().body_limit(64).build());
    let page = browser.get("/counter").await;
    let padding = "x".repeat(100);

    let answer = browser
        .post(
            "/counter?e=increment.click",
            &[("bails-token", &page.meta("bails-token")), ("padding", &padding)],
        )
        .await;

    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn a_state_larger_than_the_limit_is_an_error() {
    let mut browser = Browser::new(builder().state_limit(4).build());

    assert_eq!(
        browser.get("/customers/42?tab=a-long-tab-name").await.status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[test]
#[should_panic(expected = "a page is mounted at `/counter` already")]
fn two_pages_cannot_share_a_path() {
    App::builder()
        .mount::<CounterPage>("/counter")
        .mount::<NewCustomerPage>("/counter");
}

#[test]
#[should_panic(expected = "is mounted already")]
fn a_page_is_mounted_once() {
    App::builder()
        .mount::<CounterPage>("/counter")
        .mount::<CounterPage>("/count");
}

#[test]
#[should_panic(expected = "cannot mount at `counter`: a path starts with `/`")]
fn a_malformed_path_is_refused_at_startup() {
    App::builder().mount::<CounterPage>("counter");
}
