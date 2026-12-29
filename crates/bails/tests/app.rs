//! The application as a `tower` service (#6): pages mounted at URLs with typed parameters, events by `POST` with
//! post/redirect/get, the guards against cross-site requests, expired pages and error pages, and the JavaScript client
//! it serves (#18).
//!
//! What a user does is driven with the tester (#8). What the protocol says, the tokens, cookies, origins, methods and
//! Ajax answers, and the requests no page would send, go through a `Browser` that builds its requests by hand.

use bails::ajax::client_url;
use bails::app::PeerAddress;
use bails::asset::Asset;
use bails::push::PUSH_PATH;
use bails::socket::SOCKET_PATH;
use bails::{
    App, Component, ComponentExt, DefaultErrorPages, Error, ErrorKind, ErrorPage, ErrorPages, Label, Link, Mode, Page,
    PageContext, Result, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{
    ALLOW, CACHE_CONTROL, CONTENT_TYPE, COOKIE, ETAG, HOST, IF_NONE_MATCH, LOCATION, ORIGIN, SET_COOKIE,
};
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

// A browser, in memory, that builds its requests by hand.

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

    /// The `href` of the link that sends `event`, `increment.click`, without the client (#131).
    fn link(&self, event: &str) -> String {
        let key = format!("e={event}~");
        self.body
            .split("href=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().replace("&amp;", "&"))
            .find(|href| href.contains(&key))
            .unwrap_or_else(|| panic!("no link sends {event} in {}", self.body))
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
            .contains("<span class=\"count\" bails:id=\"count\" bails:path=\"count\">0</span>"),
        "{}",
        page.body
    );
    assert!(
        page.body.contains(&format!(
            "href=\"/counter?s={}&amp;e=increment.click~",
            page.meta("bails-state")
        )) && page.body.contains("data-bails-on-click bails:path=\"increment\""),
        "{}",
        page.body
    );
    assert!(!page.meta("bails-state").is_empty());
    assert!(!page.meta("bails-token").is_empty());

    let again = browser.get("/counter").await;
    assert!(again.headers.get(SET_COOKIE).is_none(), "the session is kept");
    assert_ne!(
        again.meta("bails-token"),
        page.meta("bails-token"),
        "each answer masks the session's request token with a pad of its own (#210)"
    );
    assert_ne!(
        again.meta("bails-state"),
        page.meta("bails-state"),
        "a fresh visit is a new instance"
    );
}

#[tokio::test]
async fn a_click_changes_the_state_and_shows_its_new_version() {
    let mut tester = Tester::new(app());
    tester.start::<CounterPage>(()).await;

    tester.click("increment").await;

    tester
        .assert_page::<CounterPage>()
        .assert_text("count", "1")
        .assert_event_url("increment", "click", "/counter?e=increment.click");
    let once = tester.url().to_owned();
    assert!(once.starts_with("/counter?s="), "the URL names the new version: {once}");
    // The page's events bring the version with the render's id (#176), which the address bar does not show.
    tester.assert_contains(&format!(
        "<meta name=\"bails-state\" content=\"{}~",
        &once["/counter?s=".len()..]
    ));

    tester.click("increment").await.assert_text("count", "2");
    let twice = tester.url().to_owned();

    // The back button shows the version it left, and a reload the same one.
    tester.get(&once).await.assert_text("count", "1");
    tester.get(&twice).await.assert_text("count", "2");
    tester.reload().await.assert_text("count", "2");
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
    let mut tester = Tester::new(app());

    tester
        .get("/customers/42?tab=orders&utm_source=mail")
        .await
        .assert_page::<CustomerPage>()
        .assert_text("name", "Customer 42")
        .assert_text("tab", "orders")
        .assert_event_url("next", "click", "/customers/42?tab=orders&utm_source=mail&e=next.click")
        .assert_attribute("next", "data-bails-on-click", "")
        .assert_contains("href=\"/customers/42?tab=orders&amp;utm_source=mail&amp;s=");
    tester.get("/customers/7").await.assert_text("tab", "summary");

    tester.get("/customers/x").await.assert_status(StatusCode::BAD_REQUEST);
    // init finds no customer.
    tester.get("/customers/0").await.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_literal_path_wins_over_a_parameter() {
    let mut tester = Tester::new(app());
    tester
        .get("/customers/new")
        .await
        .assert_page::<NewCustomerPage>()
        .assert_text("count", "new customer, 0 clicks");

    // init and the handlers see the extensions.
    let mut tester = Tester::new(app()).with_extension(Names(&["Ana", "Luis"]));
    tester
        .start::<NewCustomerPage>(())
        .await
        .assert_text("count", "new customer, 200 clicks");
    tester
        .click("increment")
        .await
        .assert_text("count", "new customer, 201 clicks");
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
    let mut tester = Tester::new(app());
    tester.start::<CustomerPage>(CustomerParams { id: 42, tab: None }).await;

    tester.click("next").await;

    tester.assert_page::<CustomerPage>().assert_text("name", "Customer 43");
    assert_eq!(tester.url(), "/customers/43?tab=orders");
    let params = tester.params::<CustomerPage>();
    assert_eq!((params.id, params.tab.as_deref()), (43, Some("orders")));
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
    assert_eq!(answer.headers[CONTENT_TYPE], "text/plain; charset=utf-8");
    assert_eq!(
        answer.body, "Not Found: no component at `nothing`",
        "the details, in development"
    );

    let mut browser = Browser::new(builder().build());
    let page = browser.get("/customers/42").await;
    let tokens = [
        ("bails-state", page.meta("bails-state")),
        ("bails-token", page.meta("bails-token")),
    ];
    let form: Vec<(&str, &str)> = tokens.iter().map(|(name, value)| (*name, value.as_str())).collect();
    let answer = browser.post_with("/customers/42?e=nothing.click", &form, &ajax).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(answer.body, "Not Found", "no details in production");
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
async fn without_the_client_a_link_sends_its_event_by_get_with_its_key() {
    let mut browser = Browser::new(app());
    let page = browser.get("/counter").await;
    let state = page.meta("bails-state");
    let link = page.link("increment.click");
    assert!(
        link.starts_with(&format!("/counter?s={state}&e=increment.click~")),
        "{link}"
    );
    assert!(
        !link.contains(&page.meta("bails-token")),
        "the request token stays out of URLs"
    );

    let answer = browser
        .send(
            Request::get(&link).header("sec-fetch-site", "same-origin"),
            String::new(),
        )
        .await;

    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.headers[CACHE_CONTROL], "no-store");
    let next = browser.get(answer.location()).await;
    assert!(next.body.contains(">1</span>"), "{}", next.body);
    assert_eq!(
        next.headers[CACHE_CONTROL], "no-store",
        "a page with its keys is never kept"
    );
    let link = next.link("increment.click");
    assert!(
        link.starts_with(&format!("/counter?s={}&e=", next.meta("bails-state"))),
        "{link}"
    );

    // Without `Sec-Fetch-Site`, as from an older browser, and from the address bar.
    let answer = browser.get(&link).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert!(browser.get(answer.location()).await.body.contains(">2</span>"));
    let answer = browser
        .send(
            Request::get(next.link("increment.click")).header("sec-fetch-site", "none"),
            String::new(),
        )
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn a_links_key_is_its_sessions_pages_and_events_alone() {
    let mut browser = Browser::new(app());
    let page = browser.get("/customers/7?tab=orders").await;
    let state = page.meta("bails-state");
    let next = page.link("next.click");
    let key = next.rsplit('~').next().unwrap().to_owned();
    let other_page = browser.get("/customers/7?tab=orders").await;
    let mut stranger = Browser::new(browser.app.clone());
    let strangers = stranger.get("/customers/7?tab=orders").await.link("next.click");
    let strangers_key = strangers.rsplit('~').next().unwrap();

    for (url, why) in [
        (
            format!("/customers/7?tab=orders&s={state}&e=next.click~forged"),
            "a forged key",
        ),
        (format!("/customers/7?tab=orders&s={state}&e=next.click~"), "no key"),
        (
            format!("/customers/7?tab=orders&s={state}&e=secret.click~{key}"),
            "another event's key",
        ),
        (
            format!(
                "/customers/7?tab=orders&s={}&e=next.click~{key}",
                other_page.meta("bails-state")
            ),
            "another page's key",
        ),
        (
            format!("/customers/7?tab=orders&s={state}&e=next.click~{strangers_key}"),
            "another session's key",
        ),
    ] {
        let answer = browser.get(&url).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{why}");
    }
    assert_eq!(
        browser.get(&strangers).await.status,
        StatusCode::GONE,
        "another session's state"
    );
    // Without a state, as a link whose long one the client was to add (#999), it runs nothing.
    let answer = browser
        .get(&format!("/customers/7?tab=orders&e=next.click~{key}"))
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "no state");
    assert_eq!(answer.location(), "/customers/7?tab=orders&bails-links=1");
    let answer = Browser::new(browser.app.clone()).get(&next).await;
    assert_eq!(answer.status, StatusCode::GONE, "no session");
    assert!(answer.headers.get(SET_COOKIE).is_none(), "and gets none from an error");

    // The client posts to the event's URL, with the request token: a key there is of no use, and no harm.
    let token = page.meta("bails-token");
    let answer = browser
        .post(
            &format!("/customers/7?tab=orders&e=next.click~{key}"),
            &[("bails-state", &state), ("bails-token", &token)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    let answer = browser
        .post(
            &format!("/customers/7?tab=orders&e=next.click~{key}"),
            &[("bails-state", &state)],
        )
        .await;
    assert_eq!(
        answer.status,
        StatusCode::FORBIDDEN,
        "the key does not stand for the request token in a post"
    );
}

#[tokio::test]
async fn a_link_from_another_site_or_a_prefetch_sends_no_event() {
    let mut browser = Browser::new(app());
    let page = browser.get("/counter").await;
    let link = page.link("increment.click");

    for headers in [
        vec![("sec-fetch-site", "cross-site")],
        vec![("sec-fetch-site", "same-site")],
        vec![(ORIGIN.as_str(), "https://evil.test")],
        vec![("sec-purpose", "prefetch")],
        vec![("sec-purpose", "prefetch;prerender")],
        vec![("purpose", "prefetch")],
        vec![("x-moz", "prefetch")],
    ] {
        let mut request = Request::get(&link);
        for (name, value) in &headers {
            request = request.header(*name, *value);
        }
        let answer = browser.send(request, String::new()).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{headers:?}");
    }
    let answer = browser.send(Request::head(&link), String::new()).await;
    assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED, "a HEAD sends no event");
    assert_eq!(answer.headers[ALLOW], "GET, POST");

    let page = browser.get(&format!("/counter?s={}", page.meta("bails-state"))).await;
    assert!(page.body.contains(">0</span>"), "nothing was sent: {}", page.body);
}

#[tokio::test]
async fn a_link_followed_twice_sends_its_event_to_its_version_each_time() {
    let mut browser = Browser::new(app());
    let page = browser.get("/counter").await;
    let link = page.link("increment.click");

    let first = browser.get(&link).await;
    let second = browser.get(&link).await;
    // As twice the post of the same version, by the client or a form: each time from the version the link was on.
    let posted = browser.fire(&page, "/counter", "increment.click").await;

    for answer in [&first, &second, &posted] {
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        let shown = browser.get(answer.location()).await;
        assert!(shown.body.contains(">1</span>"), "{}", shown.body);
    }
}

// What each answer draws anew (#210): the request token's pad and the links' keys' nonce, so a compressed page that
// reflects what an attacker chose tells nothing of them (BREACH).

/// `text` with its character at `at` changed for another of URL-safe base64.
fn changed_at(text: &str, at: usize) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    chars[at] = if chars[at] == 'A' { 'B' } else { 'A' };
    chars.into_iter().collect()
}

#[tokio::test]
async fn two_answers_of_a_page_write_their_own_request_token_and_link_keys_and_each_is_good() {
    let mut browser = Browser::new(app());
    let page = browser.get("/counter").await;
    let version = page.meta("bails-state").split('~').next().unwrap().to_owned();
    // The same version of the same page instance, shown again: the answer an attacker would have to repeat.
    let again = browser.get(&format!("/counter?s={version}")).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.meta("bails-state").split('~').next(), Some(version.as_str()));

    let (token, other_token) = (page.meta("bails-token"), again.meta("bails-token"));
    assert_eq!((token.len(), other_token.len()), (43, 43));
    assert_ne!(token, other_token, "a pad of its own in each answer");
    let key = |answer: &Answer| answer.link("increment.click").rsplit('~').next().unwrap().to_owned();
    let (link_key, other_key) = (key(&page), key(&again));
    assert_eq!((link_key.len(), other_key.len()), (19, 19));
    assert_ne!(link_key[..8], other_key[..8], "a nonce of its own in each answer");
    assert_ne!(link_key[8..], other_key[8..], "and so another key");

    // Each answer's link runs its event, without the client.
    for answer in [&page, &again] {
        let followed = browser.get(&answer.link("increment.click")).await;
        assert_eq!(followed.status, StatusCode::SEE_OTHER);
    }

    // Each answer's request token is the session's: an event of a third answer is taken with either.
    for token in [&token, &other_token] {
        let shown = browser.get(&format!("/counter?s={version}")).await;
        let state = shown.meta("bails-state");
        let answer = browser
            .post(
                "/counter?e=increment.click",
                &[("bails-state", &state), ("bails-token", token)],
            )
            .await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{token}");
    }

    // A token or a key whose mask, nonce or MAC was changed is refused.
    let shown = browser.get(&format!("/counter?s={version}")).await;
    let state = shown.meta("bails-state");
    for (bad, why) in [
        (changed_at(&token, 3), "a changed pad"),
        (changed_at(&token, 30), "a changed masked tag"),
        (token[..42].to_owned(), "a cut token"),
        (format!("{token}A"), "a token too long"),
        (
            format!("{}{}", &token[..21], &other_token[21..]),
            "two answers' tokens mixed",
        ),
    ] {
        let answer = browser
            .post(
                "/counter?e=increment.click",
                &[("bails-state", &state), ("bails-token", &bad)],
            )
            .await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{why}");
    }
    let link = shown.link("increment.click");
    let (start, key) = link.rsplit_once('~').unwrap();
    for (bad, why) in [
        (changed_at(key, 2), "a changed nonce"),
        (changed_at(key, 12), "a changed MAC"),
        (format!("{}{}", &other_key[..8], &key[8..]), "another answer's nonce"),
        (key[8..].to_owned(), "a key without its nonce, as before #210"),
        (key[..18].to_owned(), "a cut key"),
    ] {
        let answer = browser.get(&format!("{start}~{bad}")).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{why}");
    }
    assert_eq!(
        browser.get(&link).await.status,
        StatusCode::SEE_OTHER,
        "the key as written"
    );
}

#[tokio::test]
async fn a_hidden_component_is_shown_when_the_state_says_so() {
    let mut tester = Tester::new(app());
    tester
        .start::<CustomerPage>(CustomerParams { id: 42, tab: None })
        .await
        .assert_invisible("secret");

    tester
        .start::<CustomerPage>(CustomerParams { id: 1, tab: None })
        .await
        .assert_visible("secret");
    tester.click("secret").await.assert_text("tab", "secret");
}

#[tokio::test]
async fn events_the_page_does_not_offer_are_refused() {
    let mut browser = Browser::new(app());
    let page = browser.get("/customers/42").await;

    let hidden = browser.fire(&page, "/customers/42", "secret.click").await;
    assert_eq!(hidden.status, StatusCode::SEE_OTHER, "a hidden component (#1851)");
    let shown = browser.get(hidden.location()).await;
    assert!(
        !shown.body.contains("secret"),
        "its handler did not run: {}",
        shown.body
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
}

#[tokio::test]
async fn a_page_whose_state_is_gone_has_expired() {
    let mut tester = Tester::new(app());
    tester.get("/customers/7?tab=orders").await;

    tester
        .get("/customers/7?tab=orders&s=123.4")
        .await
        .assert_status(StatusCode::GONE)
        .assert_contains("<h1>Page expired</h1>")
        .assert_contains("<a href=\"/customers/7?tab=orders\">Start the page again</a>");
}

#[tokio::test]
async fn an_event_for_a_state_that_is_gone_has_expired() {
    let mut browser = Browser::new(app());
    let page = browser.get("/customers/7?tab=orders").await;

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
    let mut tester = Tester::new(app());
    tester.start::<CounterPage>(()).await.click("increment").await;
    let token = tester.url()["/counter?s=".len()..].to_owned();

    tester
        .get(&format!("/customers/new?s={token}"))
        .await
        .assert_status(StatusCode::GONE);
}

#[tokio::test]
async fn errors_show_their_details_only_in_development() {
    let mut development = Tester::new(app());
    development
        .get("/customers/500")
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("the database is down: connection refused");

    let mut production = Tester::new(builder().build());
    production
        .get("/customers/500")
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("<h1>Something went wrong</h1>")
        .assert_not_contains("database");
    // Production strips the bails: attributes.
    production.start::<CounterPage>(()).await.assert_not_contains("bails:");
}

#[tokio::test]
async fn the_error_pages_can_be_replaced() {
    let pages = |page: &ErrorPage<'_>| match page.kind() {
        ErrorKind::NotFound => "<h1>Nothing here</h1>".to_owned(),
        _ => DefaultErrorPages.render(page),
    };
    let mut tester = Tester::new(builder().error_pages(pages).build());

    tester.get("/nowhere").await.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(tester.html(), "<h1>Nothing here</h1>");

    tester.get("/counter?s=1.1").await.assert_contains("Page expired");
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
    let mut tester = Tester::new(builder().state_limit(4).build());

    tester
        .get("/customers/42?tab=a-long-tab-name")
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn a_page_loads_the_client_after_its_tokens() {
    let page = Browser::new(app()).get("/counter").await;

    let tokens = page.body.find("<meta name=\"bails-token\"").unwrap();
    // The client's script carries the answer's nonce (#183).
    let script = format!("<script src=\"{}\" nonce=\"", client_url());
    assert!(page.body[tokens..].contains(&script), "{}", page.body);
    assert!(page.body.find(&script) < page.body.find("<p>"), "{}", page.body);
}

#[tokio::test]
async fn the_client_is_served_at_its_url_to_be_kept_for_long() {
    let mut browser = Browser::new(app());

    let client = browser.get(client_url()).await;

    assert_eq!(client.status, StatusCode::OK);
    assert_eq!(client.headers[CONTENT_TYPE], "text/javascript; charset=utf-8");
    assert_eq!(client.headers[CACHE_CONTROL], "public, max-age=31536000, immutable");
    assert_eq!(client.headers["x-content-type-options"], "nosniff");
    assert!(client.headers.get(SET_COOKIE).is_none(), "the client makes no session");
    assert!(client.body.contains("window.Bails"), "{}", &client.body[..200]);
    let hash = client_url()
        .strip_prefix("/_bails/client-")
        .and_then(|rest| rest.strip_suffix(".js"))
        .unwrap();
    assert_eq!(client.headers[ETAG], format!("\"{hash}\""));

    let head = browser.send(Request::head(client_url()), String::new()).await;
    assert_eq!(head.status, StatusCode::OK);
    assert_eq!(head.headers[CACHE_CONTROL], "public, max-age=31536000, immutable");
}

#[tokio::test]
async fn a_browser_with_the_client_already_is_told_so() {
    let mut browser = Browser::new(app());
    let etag = browser.get(client_url()).await.headers[ETAG].clone();

    let again = browser
        .send(Request::get(client_url()).header(IF_NONE_MATCH, etag), String::new())
        .await;

    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    assert!(again.body.is_empty());
}

#[tokio::test]
async fn bails_own_path_holds_nothing_else() {
    let mut browser = Browser::new(app());

    for url in [
        "/_bails/client-0000000000000000.js",
        "/_bails/",
        "/_bails",
        "/_bails/other.css",
    ] {
        let answer = browser.get(url).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{url}");
        assert_eq!(answer.headers[CACHE_CONTROL], "no-store", "{url}");
    }
    let post = browser.post(client_url(), &[]).await;
    assert_eq!(post.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(post.headers[ALLOW], "GET, HEAD");
}

/// The style sheet of a crate built on Bails, served with a hash of its content in its URL.
static STYLE: Asset = Asset::new("widgets/look.css", "text/css; charset=utf-8", b".widget { color: red }");

/// A chunk a bundler named with a hash of its content, served under its own name.
static CHUNK: Asset = Asset::hashed(
    "widgets/chunk-5XQ2KZ7P.js",
    "text/javascript; charset=utf-8",
    b"export const x = 1;",
);

#[tokio::test]
async fn the_assets_of_other_crates_are_served_under_bails_own_path_to_be_kept_for_long() {
    let app = App::builder()
        .mount::<CounterPage>("/counter")
        .asset(&STYLE)
        .assets([&CHUNK, &STYLE])
        .build();
    let mut browser = Browser::new(app);

    let style = browser.get(STYLE.url()).await;
    assert!(STYLE.url().starts_with("/_bails/widgets/look-"), "{}", STYLE.url());
    assert_eq!(style.status, StatusCode::OK);
    assert_eq!(style.headers[CONTENT_TYPE], "text/css; charset=utf-8");
    assert_eq!(style.headers[CACHE_CONTROL], "public, max-age=31536000, immutable");
    assert!(style.headers.get(SET_COOKIE).is_none(), "an asset makes no session");
    assert_eq!(style.body, ".widget { color: red }");

    let again = browser
        .send(
            Request::get(STYLE.url()).header(IF_NONE_MATCH, style.headers[ETAG].clone()),
            String::new(),
        )
        .await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);

    let chunk = browser.get("/_bails/widgets/chunk-5XQ2KZ7P.js").await;
    assert_eq!(chunk.status, StatusCode::OK);
    assert_eq!(chunk.headers[CACHE_CONTROL], "public, max-age=31536000, immutable");
    assert_eq!(chunk.body, "export const x = 1;");

    for url in ["/_bails/widgets/look.css", "/_bails/widgets/look-0000000000000000.css"] {
        assert_eq!(browser.get(url).await.status, StatusCode::NOT_FOUND, "{url}");
    }
    assert_eq!(browser.get(client_url()).await.status, StatusCode::OK);
}

#[test]
#[should_panic(expected = "have the same URL")]
fn two_assets_with_one_url_are_refused() {
    static CLIENT: Asset = Asset::hashed("client.js", "text/javascript", b"");
    static OTHER: Asset = Asset::hashed("client.js", "text/javascript", b"other");
    App::builder().asset(&CLIENT).asset(&OTHER);
}

#[test]
#[should_panic(expected = "the asset `widgets/../client.js` cannot be served")]
fn an_asset_outside_bails_own_path_is_refused() {
    static OUTSIDE: Asset = Asset::new("widgets/../client.js", "text/javascript", b"");
    App::builder().asset(&OUTSIDE);
}

#[test]
#[should_panic(expected = "the paths under `/_bails/` are Bails' own")]
fn no_page_is_mounted_under_bails_own_path() {
    App::builder().mount::<CounterPage>("/_bails/counter");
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

// Development mode answers only the machines near it (#272).

/// The status and body of `app`'s answer to a `GET` of `url` from `peer`, when given.
async fn from_peer(app: &App, url: &str, peer: Option<&str>) -> (StatusCode, String) {
    let mut request = Request::get(url);
    if let Some(peer) = peer {
        request = request.extension(PeerAddress(peer.parse().unwrap()));
    }
    let response = app
        .clone()
        .call(request.body(Full::new(Bytes::new())).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (parts.status, body)
}

#[tokio::test]
async fn development_answers_only_loopback_private_and_link_local_peers() {
    let app = app();
    let client = client_url();
    for url in ["/counter", client, PUSH_PATH, SOCKET_PATH, "/nowhere"] {
        for public in ["203.0.113.9:50000", "[2001:db8::7]:50000", "[::ffff:8.8.8.8]:50000"] {
            let (status, body) = from_peer(&app, url, Some(public)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{url} from {public}");
            assert!(
                body.starts_with("Forbidden: this application runs in development mode"),
                "{body}"
            );
        }
    }
    for near in [
        "127.0.0.1:50000",
        "[::1]:50000",
        "192.168.0.152:50000",
        "10.1.2.3:50000",
        "[fe80::1]:50000",
    ] {
        let (status, body) = from_peer(&app, "/counter", Some(near)).await;
        assert_eq!(status, StatusCode::OK, "from {near}: {body}");
        assert_eq!(from_peer(&app, client, Some(near)).await.0, StatusCode::OK, "{near}");
    }
    // Without the peer's address the application cannot tell, and answers.
    assert_eq!(from_peer(&app, "/counter", None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn development_from_anywhere_and_production_answer_public_peers() {
    for app in [
        builder()
            .mode(Mode::Development)
            .development_from_anywhere(true)
            .build(),
        builder().mode(Mode::Production).build(),
        builder()
            .mode(Mode::Production)
            .development_from_anywhere(false)
            .build(),
    ] {
        let (status, body) = from_peer(&app, "/counter", Some("203.0.113.9:50000")).await;
        assert_eq!(status, StatusCode::OK, "{:?}: {body}", app.mode());
        assert_eq!(
            from_peer(&app, client_url(), Some("203.0.113.9:50000")).await.0,
            StatusCode::OK
        );
    }
}
