//! Mounted resources (#26): files, downloads and JSON at URLs of their own, in the same table as the pages.
//!
//! What a user does, downloading a file or reading JSON, is driven with the tester. What the protocol says, the
//! conditional requests, methods, origins and tokens, goes through requests built by hand.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::{
    Answer, App, Args, Callers, Component, ComponentPath, Error, ErrorKind, Label, Link, Markup, Mode, Page,
    PageContext, RenderContext, Resource, ResourceContext, Result, Texts, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{
    ACCEPT, ALLOW, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, ETAG, HOST, IF_MODIFIED_SINCE,
    IF_NONE_MATCH, LAST_MODIFIED, LOCATION, ORIGIN, SET_COOKIE,
};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_service::Service;

// The resources.

#[derive(Serialize, Deserialize)]
struct Year {
    year: u16,
    name: Option<String>,
}

impl Year {
    fn of(year: u16) -> Self {
        Self { year, name: None }
    }
}

/// The sales of a year, as a spreadsheet to download.
struct SalesReport;

impl Resource for SalesReport {
    type Params = Year;

    async fn respond(params: Year, _cx: &ResourceContext<'_>) -> Result<Answer> {
        if params.year < 2000 {
            return Err(Error::new(ErrorKind::NotFound, format!("no sales in {}", params.year)));
        }
        let name = params.name.unwrap_or_else(|| format!("sales-{}.csv", params.year));
        Ok(Answer::bytes("text/csv; charset=utf-8", format!("month,sales\n1,{}\n", params.year)).download(&name))
    }
}

/// When the logo last changed.
fn logo_changed() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

/// An image that browsers keep, and ask about again.
struct Logo;

impl Resource for Logo {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::bytes("image/png", Bytes::from_static(b"logo"))
            .etag("logo-3")
            .last_modified(logo_changed())
            .cache_control("public, max-age=3600"))
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct CustomerId {
    id: u64,
    full: Option<bool>,
}

#[derive(Serialize)]
struct CustomerJson {
    id: u64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    orders: Option<Vec<u32>>,
}

/// A customer as JSON.
struct Customer;

impl Resource for Customer {
    type Params = CustomerId;

    async fn respond(params: CustomerId, _cx: &ResourceContext<'_>) -> Result<Answer> {
        match params.id {
            0 => Err(Error::new(ErrorKind::NotFound, "there is no customer 0")),
            500 => Err(Error::internal(
                "the database is down",
                std::io::Error::other("connection refused"),
            )),
            id => Answer::json(&CustomerJson {
                id,
                name: format!("Customer {id}"),
                orders: params.full.unwrap_or(false).then(|| vec![7, 9]),
            }),
        }
    }
}

/// Notes the application's own pages send by `POST`, and delete by `DELETE`.
struct Notes;

impl Resource for Notes {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::GET, Method::POST, Method::DELETE];

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        assert!(cx.session_id().is_some(), "a page's request brings its session");
        match cx.method().as_str() {
            "POST" => Ok(Answer::text(format!("noted: {}", String::from_utf8_lossy(cx.body())))),
            "DELETE" => Ok(Answer::redirect(&cx.url_of::<DownloadsPage>(&())?)),
            _ => Ok(Answer::text("no notes")),
        }
    }
}

/// A payment provider's webhook, which checks the request's own credentials.
struct PaymentHook;

impl Resource for PaymentHook {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const CALLERS: Callers = Callers::Anyone;

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        if cx
            .headers()
            .get("x-signature")
            .is_none_or(|signature| signature != "good")
        {
            return Err(Error::new(ErrorKind::Forbidden, "the signature is wrong"));
        }
        Answer::json(&json!({ "received": cx.body().len(), "session": cx.session_id().is_some() }))
    }
}

/// Says whether the request brought a session.
struct Whoami;

impl Resource for Whoami {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text(match cx.session_id() {
            Some(_) => "a session",
            None => "no session",
        }))
    }
}

/// A greeting in the request's language, from the application's texts.
struct Greeting;

impl Resource for Greeting {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        assert!(cx.path().is_root(), "a mounted resource is no component's");
        let text = cx.text_with("greeting", &Args::new().with("name", "Ana"))?;
        Ok(Answer::text(format!("{text} ({})", cx.language())))
    }
}

// The pages.

#[template("templates/downloads.html")]
struct DownloadsView;

#[derive(Default, Serialize, Deserialize)]
struct Shared {
    url: Option<String>,
}

/// A link to the sales report of 2026, written by the component.
struct ReportLink;

impl<S> Component<S> for ReportLink {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.url_of_resource::<SalesReport>(&Year::of(2026))?;
        cx.set_attribute("href", &url);
        cx.render_element(markup, &(), state)
    }
}

struct DownloadsPage;

impl Page for DownloadsPage {
    type Params = ();
    type State = Shared;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shared> {
        Ok(Shared::default())
    }

    fn build(_state: &Shared) -> Box<dyn Component<Shared>> {
        Box::new(DownloadsView {
            report: ReportLink,
            shared: Label::new(|shared: &Shared| shared.url.clone().unwrap_or_else(|| "nothing".into())),
            share: Link::new(|shared: &mut Shared, cx| {
                let url = cx
                    .url_of_resource::<SalesReport>(&Year {
                        year: 2025,
                        name: Some("Ventas 2025.csv".into()),
                    })
                    .expect("the report is mounted");
                shared.url = Some(url);
            }),
        })
    }
}

/// A page at a literal path that a resource's `{…}` path would match too.
struct LatestReportPage;

impl Page for LatestReportPage {
    type Params = ();
    type State = Shared;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shared> {
        Ok(Shared::default())
    }

    fn build(state: &Shared) -> Box<dyn Component<Shared>> {
        DownloadsPage::build(state)
    }
}

fn app(mode: Mode) -> App {
    App::builder()
        .mount::<DownloadsPage>("/downloads")
        .mount::<LatestReportPage>("/reports/latest")
        .mount_resource::<SalesReport>("/reports/{year}")
        .mount_resource::<Logo>("/logo.png")
        .mount_resource::<Customer>("/api/customers/{id}")
        .mount_resource::<Notes>("/notes")
        .mount_resource::<PaymentHook>("/hooks/payments")
        .mount_resource::<Whoami>("/whoami")
        .mode(mode)
        .build()
}

// A browser whose requests are built by hand.

struct Browser {
    app: App,
    cookie: Option<String>,
}

struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answered {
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
    fn new() -> Self {
        Self {
            app: app(Mode::Production),
            cookie: None,
        }
    }

    async fn send(&mut self, request: http::request::Builder, body: &str) -> Answered {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = self
            .app
            .call(request.body(Full::new(Bytes::from(body.to_owned()))).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        Answered {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap(),
        }
    }

    async fn get(&mut self, url: &str) -> Answered {
        self.send(Request::get(url), "").await
    }

    /// The session's request token, from a page of the application, which makes the session.
    async fn request_token(&mut self) -> String {
        self.get("/downloads").await.meta("bails-token")
    }
}

// What a user does.

#[tokio::test]
async fn a_download_has_its_type_and_file_name() {
    let mut tester = Tester::new(app(Mode::Development));

    let report = tester.fetch::<SalesReport>(Year::of(2026)).await;

    assert_eq!(report.status(), StatusCode::OK);
    assert_eq!(report.content_type(), Some("text/csv; charset=utf-8"));
    assert_eq!(report.file_name().as_deref(), Some("sales-2026.csv"));
    assert_eq!(report.text(), "month,sales\n1,2026\n");
    assert_eq!(report.header(CACHE_CONTROL), Some("no-store"));
    assert_eq!(report.header("x-content-type-options"), Some("nosniff"));

    let named = tester
        .fetch::<SalesReport>(Year {
            year: 2026,
            name: Some("Ventas año 2026.csv".into()),
        })
        .await;
    assert_eq!(named.file_name().as_deref(), Some("Ventas año 2026.csv"));
    assert_eq!(
        named.header(CONTENT_DISPOSITION),
        Some("attachment; filename=\"Ventas a_o 2026.csv\"; filename*=UTF-8''Ventas%20a%C3%B1o%202026.csv")
    );
}

#[tokio::test]
async fn json_comes_from_typed_parameters() {
    let mut tester = Tester::new(app(Mode::Development));

    let customer = tester.fetch::<Customer>(CustomerId { id: 42, full: None }).await;
    assert_eq!(customer.status(), StatusCode::OK);
    assert_eq!(customer.content_type(), Some("application/json"));
    assert_eq!(
        customer.json::<serde_json::Value>(),
        json!({ "id": 42, "name": "Customer 42" })
    );

    let full = tester
        .fetch::<Customer>(CustomerId {
            id: 7,
            full: Some(true),
        })
        .await;
    assert_eq!(full.url(), "/api/customers/7?full=true");
    assert_eq!(
        full.json::<serde_json::Value>(),
        json!({ "id": 7, "name": "Customer 7", "orders": [7, 9] })
    );

    let wrong = tester.fetch_url("/api/customers/x").await;
    assert_eq!(wrong.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_resource_makes_no_session_but_reads_the_one_it_brings() {
    let mut tester = Tester::new(app(Mode::Development));

    let before = tester.fetch::<Whoami>(()).await;
    assert_eq!(before.text(), "no session");
    assert!(before.header(SET_COOKIE).is_none(), "a resource makes no session");
    assert!(tester.cookie("bails-session").is_none());

    tester.start::<DownloadsPage>(()).await;
    let after = tester.fetch::<Whoami>(()).await;
    assert_eq!(after.text(), "a session");
}

#[tokio::test]
async fn pages_and_handlers_write_the_urls_of_resources() {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<DownloadsPage>(()).await;

    tester.assert_attribute("report", "href", "/reports/2026");
    let href = tester.element("report").unwrap().attribute("href").unwrap().to_owned();
    let report = tester.fetch_url(href).await;
    assert_eq!(report.file_name().as_deref(), Some("sales-2026.csv"));
    tester.assert_page::<DownloadsPage>();

    tester.click("share").await;
    tester.assert_text("shared", "/reports/2025?name=Ventas+2025.csv");
}

#[tokio::test]
async fn a_resource_answers_in_the_requests_language() {
    let texts = Texts::builder()
        .add("en", "greeting = Hello, { $name }!")
        .add("es", "greeting = ¡Hola, { $name }!")
        .default_language("en")
        .build()
        .unwrap();
    let app = App::builder()
        .mount_resource::<Greeting>("/greeting")
        .texts(texts)
        .build();
    let mut tester = Tester::new(app);

    assert_eq!(tester.fetch::<Greeting>(()).await.text(), "Hello, Ana! (en)");
    tester.set_header(http::header::ACCEPT_LANGUAGE, "es-PA, es;q=0.9");
    assert_eq!(tester.fetch::<Greeting>(()).await.text(), "¡Hola, Ana! (es)");
}

#[tokio::test]
async fn a_literal_path_wins_over_a_parameter_across_pages_and_resources() {
    let mut tester = Tester::new(app(Mode::Development));

    tester.get("/reports/latest").await;
    tester.assert_page::<LatestReportPage>();

    let report = tester.fetch_url("/reports/2024").await;
    assert_eq!(report.file_name().as_deref(), Some("sales-2024.csv"));
}

// What the protocol says.

#[tokio::test]
async fn a_conditional_get_is_answered_with_304() {
    let mut browser = Browser::new();

    let logo = browser.get("/logo.png").await;
    assert_eq!(logo.status, StatusCode::OK);
    assert_eq!(logo.headers[CONTENT_TYPE], "image/png");
    assert_eq!(logo.headers[ETAG], "\"logo-3\"");
    assert_eq!(logo.headers[LAST_MODIFIED], "Tue, 14 Nov 2023 22:13:20 GMT");
    assert_eq!(logo.headers[CACHE_CONTROL], "public, max-age=3600");
    assert!(logo.headers.get(SET_COOKIE).is_none());

    let same = browser
        .send(Request::get("/logo.png").header(IF_NONE_MATCH, "\"logo-3\""), "")
        .await;
    assert_eq!(same.status, StatusCode::NOT_MODIFIED);
    assert!(same.body.is_empty());
    assert_eq!(same.headers[ETAG], "\"logo-3\"");
    assert_eq!(same.headers[CACHE_CONTROL], "public, max-age=3600");

    let since = browser
        .send(
            Request::get("/logo.png").header(IF_MODIFIED_SINCE, "Tue, 14 Nov 2023 22:13:20 GMT"),
            "",
        )
        .await;
    assert_eq!(since.status, StatusCode::NOT_MODIFIED);

    let older = browser
        .send(Request::get("/logo.png").header(IF_NONE_MATCH, "\"logo-2\""), "")
        .await;
    assert_eq!(older.status, StatusCode::OK);
    assert_eq!(older.body, "logo");

    let earlier = browser
        .send(
            Request::get("/logo.png").header(IF_MODIFIED_SINCE, "Tue, 14 Nov 2023 22:13:19 GMT"),
            "",
        )
        .await;
    assert_eq!(earlier.status, StatusCode::OK);
}

#[tokio::test]
async fn errors_are_answered_as_the_request_accepts() {
    let mut browser = Browser::new();

    let plain = browser
        .send(Request::get("/api/customers/0").header(ACCEPT, "*/*"), "")
        .await;
    assert_eq!(plain.status, StatusCode::NOT_FOUND);
    assert_eq!(plain.headers[CONTENT_TYPE], "text/plain; charset=utf-8");
    assert_eq!(plain.body, "Not Found");
    assert!(plain.headers.get(SET_COOKIE).is_none());

    let page = browser
        .send(
            Request::get("/api/customers/0").header(ACCEPT, "text/html,application/xhtml+xml,*/*;q=0.8"),
            "",
        )
        .await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert_eq!(page.headers[CONTENT_TYPE], "text/html; charset=utf-8");
    assert!(page.body.contains("<h1>Page not found</h1>"), "{}", page.body);
    assert!(!page.body.contains("Start the page again"), "{}", page.body);

    let down = browser.get("/api/customers/500").await;
    assert_eq!(down.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(down.body, "Internal Server Error");

    let bad = browser.get("/reports/9999999").await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn other_methods_are_refused_with_the_allowed_ones() {
    let mut browser = Browser::new();

    let put = browser.send(Request::put("/logo.png"), "").await;
    assert_eq!(put.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(put.headers[ALLOW], "GET, HEAD");

    let get = browser.get("/hooks/payments").await;
    assert_eq!(get.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(get.headers[ALLOW], "POST");

    let patch = browser.send(Request::patch("/notes"), "").await;
    assert_eq!(patch.headers[ALLOW], "GET, HEAD, POST, DELETE");

    let head = browser.send(Request::head("/reports/2026"), "").await;
    assert_eq!(head.status, StatusCode::OK);
    assert_eq!(head.headers[CONTENT_TYPE], "text/csv; charset=utf-8");
}

#[tokio::test]
async fn a_post_from_the_pages_needs_their_site_and_the_request_token() {
    let mut browser = Browser::new();
    let token = browser.request_token().await;
    let post = |headers: &[(&str, &str)]| {
        let mut request = Request::post("/notes");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request
    };
    let site = (ORIGIN.as_str(), "http://app.test");

    let noted = browser.send(post(&[site, ("bails-token", &token)]), "buy milk").await;
    assert_eq!(noted.status, StatusCode::OK);
    assert_eq!(noted.body, "noted: buy milk");

    let form = format!("bails-token={token}&note=eggs");
    let from_a_form = browser
        .send(
            post(&[site, (CONTENT_TYPE.as_str(), "application/x-www-form-urlencoded")]),
            &form,
        )
        .await;
    assert_eq!(from_a_form.status, StatusCode::OK);
    assert_eq!(from_a_form.body, format!("noted: {form}"));

    for (headers, why) in [
        (vec![site], "no token"),
        (vec![site, ("bails-token", "forged")], "a wrong token"),
        (
            vec![(ORIGIN.as_str(), "https://evil.example"), ("bails-token", &token)],
            "another site",
        ),
    ] {
        let refused = browser.send(post(&headers), "buy milk").await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{why}");
    }

    let mut stranger = Browser::new();
    let refused = stranger.send(post(&[site, ("bails-token", &token)]), "").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "no session");
    assert!(refused.headers.get(SET_COOKIE).is_none());

    let deleted = browser
        .send(
            Request::delete("/notes")
                .header(site.0, site.1)
                .header("bails-token", &token),
            "",
        )
        .await;
    assert_eq!(deleted.status, StatusCode::SEE_OTHER);
    assert_eq!(deleted.headers[LOCATION], "/downloads");
}

#[tokio::test]
async fn a_post_from_anyone_is_left_to_the_resource() {
    let mut hook = Browser::new();
    let post = |signature: &str| {
        Request::post("/hooks/payments")
            .header(ORIGIN, "https://payments.example")
            .header("x-signature", signature)
    };

    let received = hook.send(post("good"), "{\"paid\":12}").await;
    assert_eq!(received.status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&received.body).unwrap(),
        json!({ "received": 11, "session": false })
    );
    assert!(received.headers.get(SET_COOKIE).is_none());

    let forged = hook.send(post("bad"), "{\"paid\":12}").await;
    assert_eq!(forged.status, StatusCode::FORBIDDEN);
}

#[test]
fn a_resources_url_comes_from_its_parameters() {
    let app = app(Mode::Production);

    assert_eq!(
        app.url_of_resource::<Customer>(&CustomerId {
            id: 3,
            full: Some(true)
        })
        .unwrap(),
        "/api/customers/3?full=true"
    );
    assert_eq!(app.url_of_resource::<Logo>(&()).unwrap(), "/logo.png");

    let unmounted = App::builder().build();
    assert_eq!(
        unmounted.url_of_resource::<Logo>(&()).unwrap_err().kind(),
        ErrorKind::Internal
    );
    let both = App::builder().mount_resource::<SalesReportPage>("/sales").build();
    assert_eq!(both.url_of_resource::<SalesReportPage>(&()).unwrap(), "/sales");
    assert_eq!(
        both.url_of::<SalesReportPage>(&()).unwrap_err().kind(),
        ErrorKind::Internal,
        "a resource has no page's URL"
    );

    let urls = NoEvents;
    let cx = RenderContext::new(ComponentPath::root(), Mode::Production, &urls);
    assert_eq!(
        cx.url_of_resource::<Logo>(&()).unwrap_err().kind(),
        ErrorKind::Internal,
        "outside an application"
    );
}

/// A type that is a resource and a page, to ask for the URL of the one it is not mounted as.
struct SalesReportPage;

impl Page for SalesReportPage {
    type Params = ();
    type State = Shared;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shared> {
        Ok(Shared::default())
    }

    fn build(state: &Shared) -> Box<dyn Component<Shared>> {
        DownloadsPage::build(state)
    }
}

impl Resource for SalesReportPage {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::no_content())
    }
}

struct NoEvents;

impl bails::EventUrls for NoEvents {
    fn event_url(&self, _path: &ComponentPath, _event: &str) -> String {
        String::new()
    }
}

// Mistakes of the code, found at startup.

#[test]
#[should_panic(expected = "cannot mount at `/reports/{y}`: a page is mounted at `/reports/{year}` already")]
fn a_page_and_a_resource_cannot_share_a_path() {
    App::builder()
        .mount::<DownloadsPage>("/reports/{year}")
        .mount_resource::<SalesReport>("/reports/{y}");
}

#[test]
#[should_panic(expected = "a resource is mounted at `/logo.png` already")]
fn two_resources_cannot_share_a_path() {
    App::builder()
        .mount_resource::<Logo>("/logo.png")
        .mount_resource::<Whoami>("/logo.png");
}

#[test]
#[should_panic(expected = "a resource is mounted at `/logo.png` already")]
fn a_page_cannot_take_a_resources_path() {
    App::builder()
        .mount_resource::<Logo>("/logo.png")
        .mount::<DownloadsPage>("/logo.png");
}

#[test]
#[should_panic(expected = "is mounted already")]
fn a_resource_is_mounted_once() {
    App::builder()
        .mount_resource::<Logo>("/logo.png")
        .mount_resource::<Logo>("/logo.svg");
}

#[test]
#[should_panic(expected = "the paths under `/_bails/` are Bails' own")]
fn no_resource_is_mounted_under_bails_own_path() {
    App::builder().mount_resource::<Logo>("/_bails/logo.png");
}
