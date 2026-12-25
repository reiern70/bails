//! Downloads an event orders without leaving the page (#179): the one-time URL its Ajax answer gives, the resource's
//! answer there, and how the component that ordered it hears how it went.
//!
//! What a user does, clicking an export and getting its file, is driven with the tester, which fetches the URL as the
//! client does. What the protocol says, the session, the site, the method and the spending of the URL, the cookie of
//! the modes that need one and the texts of the failures, goes through requests built by hand.

use bails::ajax::{AJAX_HEADER, AjaxResponse, DownloadMode};
use bails::{
    Answer, App, ComponentExt, Container, DataPage, Download, Error, ErrorKind, Handle, Label, Link, Loaded, Mode,
    PageContext, Resource, ResourceContext, Result, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{ACCEPT, ALLOW, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const OUTCOME: Handle = Handle::new();

// The page.

#[template("templates/exports.html")]
struct ExportsView;

#[derive(Default, Serialize, Deserialize)]
struct Exports {
    /// Whether the table lost its rows, so its export fails.
    broken: bool,
    /// What the export's component heard of how it went.
    outcome: String,
    /// How many times the user exported.
    exports: u32,
}

/// The orders, as the database has them.
type View = Loaded<Exports, Vec<&'static str>>;

/// A link that orders the table's export in `mode`, and tells how it went.
fn export(mode: DownloadMode) -> impl bails::Component<View> {
    Link::new(move |page: &mut View, cx| {
        page.exports += 1;
        cx.download(Download::resource("table", "csv").mode(mode))
            .expect("the table has a resource");
    })
    .on_downloaded(|page: &mut View, cx| {
        page.outcome = "done".into();
        cx.add(&OUTCOME);
    })
    .on_download_failed(|page: &mut View, cx, failure| {
        page.outcome = format!("failed {} {}", failure.status(), failure.text());
        cx.add(&OUTCOME);
    })
}

/// The sales of a year, as a spreadsheet to download.
struct SalesReport;

#[derive(Serialize, Deserialize)]
struct Year {
    year: u16,
}

impl Resource for SalesReport {
    type Params = Year;

    async fn respond(params: Year, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(
            Answer::bytes("text/csv; charset=utf-8", format!("month,sales\n1,{}\n", params.year))
                .download(&format!("sales-{}.csv", params.year)),
        )
    }
}

struct ExportsPage;

impl DataPage for ExportsPage {
    type Params = ();
    type State = Exports;
    type Data = Vec<&'static str>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Exports> {
        Ok(Exports {
            outcome: "Nothing yet".into(),
            ..Exports::default()
        })
    }

    async fn load(state: &Exports, _cx: &PageContext<'_>) -> Result<Vec<&'static str>> {
        Ok(if state.broken { Vec::new() } else { vec!["1,10", "2,20"] })
    }

    fn build(_page: &View) -> Box<dyn bails::Component<View>> {
        Box::new(ExportsView {
            table: Container::empty()
                .with_resource("csv", |params, page: &mut View, _cx| {
                    if page.data().is_empty() {
                        return Err(Error::new(ErrorKind::NotFound, "no rows to export"));
                    }
                    let name = params.get("name").unwrap_or("orders.csv");
                    Ok(Answer::bytes("text/csv; charset=utf-8", page.data().join("\n")).download(name))
                })
                .with_resource("text", |_params, page: &mut View, _cx| {
                    Ok(Answer::text(page.data().join("\n")))
                }),
            blob: export(DownloadMode::Blob),
            frame: export(DownloadMode::Frame),
            window: export(DownloadMode::NewWindow),
            same: export(DownloadMode::SameWindow),
            sales: Link::new(|_page: &mut View, cx| {
                cx.download(Download::mounted::<SalesReport>(Year { year: 2026 }))
                    .expect("the report is mounted");
            }),
            named: Link::new(|_page: &mut View, cx| {
                let download = Download::resource("table", "csv").param("name", "../../.ssh/\"authorized_keys\"\r\n");
                cx.download(download).expect("the table has a resource");
            }),
            silent: Link::new(|_page: &mut View, cx| {
                cx.download(Download::resource("table", "csv").mode(DownloadMode::Frame))
                    .expect("the table has a resource");
            }),
            shown: Link::new(|_page: &mut View, cx| {
                cx.download(Download::resource("table", "text").mode(DownloadMode::NewWindow))
                    .expect("the table has a resource");
            }),
            away: Link::new(|_page: &mut View, cx| {
                cx.download(Download::resource("table", "csv"))
                    .expect("the table has a resource");
                cx.redirect::<ExportsPage>(()).expect("the page is mounted");
            }),
            r#break: Link::new(|page: &mut View, cx| {
                page.broken = true;
                cx.keep_page();
            }),
            outcome: Label::new(|page: &View| page.outcome.clone()).handle(OUTCOME),
        })
    }
}

fn app(mode: Mode) -> App {
    App::builder()
        .mount::<ExportsPage>("/exports")
        .mount_resource::<SalesReport>("/reports/{year}")
        .mode(mode)
        .build()
}

async fn tester() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<ExportsPage>(()).await;
    tester
}

// What a user does.

#[tokio::test]
async fn an_export_is_downloaded_without_leaving_the_page_in_every_mode() {
    for (link, mode) in [
        ("blob", DownloadMode::Blob),
        ("frame", DownloadMode::Frame),
        ("window", DownloadMode::NewWindow),
        ("same", DownloadMode::SameWindow),
    ] {
        let mut tester = tester().await;
        let page = tester.url().to_owned();
        tester.click(link).await;

        let file = tester
            .downloaded()
            .unwrap_or_else(|| panic!("{link}: nothing downloaded"))
            .clone();
        assert_eq!(file.status(), StatusCode::OK, "{link}: {}", file.text());
        assert_eq!(file.file_name().as_deref(), Some("orders.csv"), "{link}");
        assert_eq!(file.text(), "1,10\n2,20", "{link}");
        assert!(file.url().starts_with("/_bails/download?t="), "{link}: {}", file.url());
        assert_eq!(
            file.url().contains("&k="),
            mode != DownloadMode::Blob,
            "{link}: {}",
            file.url()
        );
        assert!(
            tester.cookie(&format!("bails-download-{}", key(file.url()))).is_none(),
            "{link}: the client removes the cookie once it read it"
        );

        // The component that ordered it heard it, and updated the page, which stays.
        tester.assert_text("outcome", "done").assert_updated("outcome");
        assert!(tester.url().starts_with(page.split('?').next().unwrap()), "{link}");

        // The URL is spent: a blob hears it in the status, a frame or a window from the cookie.
        let again = tester.fetch_url(file.url()).await;
        if mode == DownloadMode::Blob {
            assert_eq!(again.status(), StatusCode::GONE, "{link}");
        } else {
            assert_eq!(again.status(), StatusCode::NO_CONTENT, "{link}");
            let cookie = format!("bails-download-{}", key(file.url()));
            assert_eq!(
                tester.cookie(&cookie),
                Some("410:Gone%3A%20the%20download%27s%20URL%20was%20used%20before")
            );
        }
    }
}

#[tokio::test]
async fn a_failed_export_is_never_the_file_and_its_component_hears_why() {
    for link in ["blob", "frame", "window", "same"] {
        let mut tester = tester().await;
        tester.click("break").await;
        tester.click(link).await;

        let failed = tester.downloaded().expect("the download was tried");
        assert_eq!(failed.status(), StatusCode::NOT_FOUND, "{link}");
        assert_eq!(
            failed.text(),
            "Not Found: no rows to export",
            "{link}: development tells the error"
        );
        assert!(failed.headers().get(CONTENT_DISPOSITION).is_none(), "{link}");
        tester.assert_text("outcome", "failed 404 Not Found: no rows to export");
    }
}

#[tokio::test]
async fn a_mounted_resource_is_downloaded_too() {
    let mut tester = tester().await;
    tester.click("sales").await;

    let file = tester.downloaded().expect("downloaded");
    assert_eq!(file.file_name().as_deref(), Some("sales-2026.csv"));
    assert_eq!(file.text(), "month,sales\n1,2026\n");
    tester.assert_text("outcome", "Nothing yet");
}

#[tokio::test]
async fn the_name_a_user_gives_a_file_is_made_safe_to_save() {
    let mut tester = tester().await;
    tester.click("named").await;

    let file = tester.downloaded().expect("downloaded");
    assert_eq!(
        file.header(CONTENT_DISPOSITION),
        Some("attachment; filename=\"_.._.ssh_authorized_keys\"")
    );
}

#[tokio::test]
async fn a_component_without_handlers_still_gets_its_file() {
    let mut tester = tester().await;
    tester.click("silent").await;
    assert_eq!(tester.downloaded().expect("downloaded").text(), "1,10\n2,20");
    tester.assert_text("outcome", "Nothing yet");
}

#[tokio::test]
async fn a_file_the_resource_answers_to_be_shown_shows_in_the_new_window() {
    let mut tester = tester().await;
    tester.click("shown").await;
    let file = tester.downloaded().expect("downloaded");
    assert_eq!((file.status(), file.text()), (StatusCode::OK, "1,10\n2,20"));
    assert!(
        file.headers().get(CONTENT_DISPOSITION).is_none(),
        "as the resource answered it"
    );
    assert_eq!(file.header(CACHE_CONTROL), Some("no-store"), "the URL serves once");

    // Without the client it is saved, as the browser would show it in place of the page.
    tester.set_javascript(false);
    tester.click("shown").await;
    let file = tester.downloaded().expect("downloaded");
    assert_eq!(file.header(CONTENT_DISPOSITION), Some("attachment"));
    assert_eq!(file.text(), "1,10\n2,20");
}

#[tokio::test]
async fn a_redirect_drops_the_download() {
    let mut tester = tester().await;
    tester.click("away").await;
    assert!(tester.downloaded().is_none());
    tester.assert_page::<ExportsPage>();
}

#[tokio::test]
async fn without_javascript_the_events_answer_is_the_file_and_the_page_stays() {
    let mut tester = tester().await;
    tester.set_javascript(false);
    let (url, html) = (tester.url().to_owned(), tester.html().to_owned());
    tester.click("frame").await;

    let file = tester.downloaded().expect("the answer is the file");
    assert_eq!(
        file.header(CONTENT_DISPOSITION),
        Some("attachment; filename=\"orders.csv\"")
    );
    assert_eq!(file.text(), "1,10\n2,20");
    assert_eq!(
        (tester.url(), tester.html()),
        (url.as_str(), html.as_str()),
        "the browser stays on the page"
    );

    // The page stays with its render spent (#176): its next event goes to the version the download's made, without
    // running, and runs from there.
    tester.click("break").await;
    assert_ne!(tester.url(), url, "the version the download's event made");
    // A failure is the error page, never a file.
    tester.click("break").await;
    tester.click("blob").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    assert!(tester.downloaded().is_none());
    assert!(tester.headers().get(CONTENT_DISPOSITION).is_none());
}

#[tokio::test]
async fn how_a_download_failed_is_checked_as_any_input() {
    let mut tester = tester().await;
    let long = "é".repeat(800);
    tester
        .fire_with(
            "blob",
            "download-failed",
            &[("status", "0"), ("text", &format!("\u{7}{long}"))],
        )
        .await;
    let outcome = tester.element("outcome").expect("shown").text().to_owned();
    assert!(outcome.starts_with("failed 0 éé"), "{outcome}");
    assert_eq!(
        outcome.len(),
        "failed 0 ".len() + 1024,
        "cut at the limit, on a character"
    );

    for status in ["", "1000", "-1", "abc", "4o4"] {
        let mut tester = self::tester().await;
        tester.fire_with("blob", "download-failed", &[("status", status)]).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

// What the protocol says.

/// The key of a download's URL, `k`.
fn key(url: &str) -> String {
    url.split("&k=").nth(1).map(str::to_owned).unwrap_or_default()
}

struct Browser {
    app: App,
    cookies: Vec<String>,
}

struct Answered {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answered {
    fn meta(&self, name: &str) -> String {
        self.after(&format!("<meta name=\"{name}\" content=\""))
    }

    fn after(&self, start: &str) -> String {
        let from = self
            .body
            .find(start)
            .unwrap_or_else(|| panic!("no {start} in {}", self.body))
            + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }

    /// The `Set-Cookie` header that sets `name`.
    fn set_cookie(&self, name: &str) -> Option<String> {
        self.headers
            .get_all(SET_COOKIE)
            .iter()
            .map(|value| value.to_str().unwrap().to_owned())
            .find(|value| value.starts_with(&format!("{name}=")))
    }
}

impl Browser {
    fn new(mode: Mode) -> Self {
        Self {
            app: app(mode),
            cookies: Vec::new(),
        }
    }

    async fn send(&mut self, request: http::request::Builder, body: &str) -> Answered {
        let mut request = request.header(HOST, "app.test");
        if !self.cookies.is_empty() {
            request = request.header(COOKIE, self.cookies.join("; "));
        }
        let response = self
            .app
            .call(request.body(Full::new(Bytes::from(body.to_owned()))).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        for cookie in parts.headers.get_all(SET_COOKIE) {
            let pair = cookie.to_str().unwrap().split(';').next().unwrap().to_owned();
            let name = pair.split('=').next().unwrap().to_owned();
            self.cookies.retain(|kept| !kept.starts_with(&format!("{name}=")));
            self.cookies.push(pair);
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

    /// Opens the page and clicks `link` by Ajax: the download its answer orders.
    async fn order(&mut self, link: &str) -> bails::ajax::DownloadOrder {
        let page = self.get("/exports").await;
        let (state, token) = (page.meta("bails-state"), page.meta("bails-token"));
        let url = format!("/exports?s={state}&e={link}.click");
        let answer = self
            .send(
                Request::post(&url)
                    .header(ORIGIN, "http://app.test")
                    .header(AJAX_HEADER, "1")
                    .header(CONTENT_TYPE, "application/x-www-form-urlencoded"),
                &format!("bails-state={state}&bails-token={token}"),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        let answer: AjaxResponse = serde_json::from_str(&answer.body).unwrap();
        answer.download.expect("the answer orders a download")
    }

    /// Breaks the page's table, so its export fails, and clicks `link`.
    async fn order_broken(&mut self, link: &str) -> bails::ajax::DownloadOrder {
        let page = self.get("/exports").await;
        let token = page.meta("bails-token");
        let mut state = page.meta("bails-state");
        for event in ["break", link] {
            let answer = self
                .send(
                    Request::post(format!("/exports?s={state}&e={event}.click"))
                        .header(ORIGIN, "http://app.test")
                        .header(AJAX_HEADER, "1")
                        .header(CONTENT_TYPE, "application/x-www-form-urlencoded"),
                    &format!("bails-state={state}&bails-token={token}"),
                )
                .await;
            let answer: AjaxResponse = serde_json::from_str(&answer.body).unwrap();
            if let Some(download) = answer.download {
                return download;
            }
            state = answer.state.expect("the page stays");
        }
        panic!("no download ordered");
    }
}

#[tokio::test]
async fn the_url_is_the_sessions_alone_and_is_spent_on_use() {
    let mut browser = Browser::new(Mode::Production);
    let order = browser.order("blob").await;
    assert!(order.url.starts_with("/_bails/download?t="), "{}", order.url);
    assert_eq!((order.mode, order.key.as_deref()), (DownloadMode::Blob, None));
    assert_eq!(order.id.as_deref(), Some("bails-blob"));

    // Another session, or none.
    let mut other = Browser::new(Mode::Production);
    other.app = browser.app.clone();
    assert_eq!(other.get(&order.url).await.status, StatusCode::FORBIDDEN, "no session");
    other.get("/exports").await;
    assert_eq!(
        other.get(&order.url).await.status,
        StatusCode::FORBIDDEN,
        "another session"
    );

    // A ticket changed.
    let at = order.url.len() - 3;
    let flipped = if &order.url[at..=at] == "A" { "B" } else { "A" };
    let changed = format!("{}{flipped}{}", &order.url[..at], &order.url[at + 1..]);
    assert_eq!(browser.get(&changed).await.status, StatusCode::FORBIDDEN, "changed");
    // A key where the blob has none.
    let keyed = browser.get(&format!("{}&k=0123456789abcdef", order.url)).await;
    assert_eq!(
        keyed.status,
        StatusCode::NO_CONTENT,
        "the key names a cookie: {}",
        keyed.body
    );
    assert!(
        keyed
            .set_cookie("bails-download-0123456789abcdef")
            .unwrap()
            .contains("=403:Forbidden;")
    );

    // None of these spent it; the session's own request does.
    let file = browser.get(&order.url).await;
    assert_eq!(file.status, StatusCode::OK, "{}", file.body);
    assert_eq!(file.headers[CONTENT_DISPOSITION], "attachment; filename=\"orders.csv\"");
    assert_eq!(file.headers[CACHE_CONTROL], "no-store");
    assert_eq!(file.body, "1,10\n2,20");
    let again = browser.get(&order.url).await;
    assert_eq!(again.status, StatusCode::GONE);
    assert_eq!(again.body, "Gone", "production tells the generic text");
    assert!(again.headers.get(CONTENT_DISPOSITION).is_none());
}

#[tokio::test]
async fn the_url_takes_a_get_from_the_pages_own_site_and_no_prefetch() {
    let mut browser = Browser::new(Mode::Production);
    let order = browser.order("frame").await;
    let cookie = format!("bails-download-{}", order.key.as_deref().unwrap());

    for (method, headers, status) in [
        (Method::HEAD, vec![], StatusCode::METHOD_NOT_ALLOWED),
        (Method::POST, vec![], StatusCode::METHOD_NOT_ALLOWED),
        (
            Method::GET,
            vec![("sec-fetch-site", "cross-site")],
            StatusCode::FORBIDDEN,
        ),
        (
            Method::GET,
            vec![(ORIGIN.as_str(), "https://evil.test")],
            StatusCode::FORBIDDEN,
        ),
        (Method::GET, vec![("sec-purpose", "prefetch")], StatusCode::FORBIDDEN),
    ] {
        let mut request = Request::builder()
            .method(method.clone())
            .uri(&order.url)
            .header(ACCEPT, "*/*");
        for (name, value) in &headers {
            request = request.header(*name, *value);
        }
        let refused = browser.send(request, "").await;
        assert_eq!(refused.status, status, "{method} {headers:?}");
        assert!(
            refused.set_cookie(&cookie).is_none(),
            "{method} {headers:?}: no cookie for another site"
        );
        if status == StatusCode::METHOD_NOT_ALLOWED {
            assert_eq!(refused.headers[ALLOW], "GET");
        }
    }

    // Not spent by them.
    let file = browser.get(&order.url).await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(
        file.set_cookie(&cookie).unwrap(),
        format!("{cookie}=200; Path=/; Max-Age=60; SameSite=Strict")
    );
}

#[tokio::test]
async fn a_frame_or_a_windows_failure_is_no_content_and_a_cookie() {
    for link in ["frame", "window", "same"] {
        let mut browser = Browser::new(Mode::Production);
        let order = browser.order_broken(link).await;
        let key = order.key.clone().expect("a cookie's key");
        assert_eq!(key.len(), 16);
        assert!(
            key.bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );

        let failed = browser.get(&order.url).await;
        assert_eq!(failed.status, StatusCode::NO_CONTENT, "{link}");
        assert_eq!(failed.body, "");
        assert!(failed.headers.get(CONTENT_DISPOSITION).is_none());
        assert_eq!(
            failed.set_cookie(&format!("bails-download-{key}")).unwrap(),
            format!("bails-download-{key}=404:Not%20Found; Path=/; Max-Age=60; SameSite=Strict"),
            "{link}: production tells the generic text"
        );

        // Spent: the cookie tells that too.
        let again = browser.get(&order.url).await;
        assert!(
            again
                .set_cookie(&format!("bails-download-{key}"))
                .unwrap()
                .contains("=410:Gone;")
        );
    }
}

#[tokio::test]
async fn the_cookie_is_secure_over_https_alone() {
    let mut browser = Browser::new(Mode::Production);
    let order = browser.order("frame").await;
    let cookie = format!("bails-download-{}", order.key.as_deref().unwrap());
    let file = browser
        .send(Request::get(&order.url).header("x-forwarded-proto", "https"), "")
        .await;
    assert_eq!(
        file.set_cookie(&cookie).unwrap(),
        format!("{cookie}=200; Path=/; Max-Age=60; SameSite=Strict; Secure")
    );

    let order = browser.order("frame").await;
    let cookie = format!("bails-download-{}", order.key.as_deref().unwrap());
    let file = browser.send(Request::get(&order.url), "").await;
    assert!(!file.set_cookie(&cookie).unwrap().contains("Secure"), "over plain HTTP");
}

#[tokio::test]
async fn development_tells_the_error_and_production_its_generic_text() {
    let mut browser = Browser::new(Mode::Development);
    let order = browser.order_broken("blob").await;
    let failed = browser.get(&order.url).await;
    assert_eq!(failed.status, StatusCode::NOT_FOUND);
    assert_eq!(failed.body, "Not Found: no rows to export");
    assert_eq!(failed.headers[CONTENT_TYPE], "text/plain; charset=utf-8");

    let mut browser = Browser::new(Mode::Production);
    let order = browser.order_broken("blob").await;
    let failed = browser.get(&order.url).await;
    assert_eq!(
        (failed.status, failed.body.as_str()),
        (StatusCode::NOT_FOUND, "Not Found")
    );
}
