//! What a page that takes events without a session makes again from its URL besides its events (#1652): the resources of
//! its components, the content of its lazy panels, and the downloads its handlers order.

use std::future::ready;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use bails::access::{Access, AccessContext};
use bails::lazy::{LAZY_ATTRIBUTE, LAZY_READY_RESOURCE, LAZY_RESOURCE};
use bails::lifecycle::{PageInfo, PageListener};
use bails::{
    AjaxResponse, Answer, App, AppBuilder, BoxFuture, Component, ComponentExt, Container, Download, Handle, Label,
    LazyPanel, Link, Markup, Mode, Page, PageContext, Params, RenderContext, Resource, ResourceContext, Result,
    SealedStore, SealingKey, StatelessEvents, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{COOKIE, HOST, SET_COOKIE};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();
const HEARD: Handle = Handle::new();

#[template("templates/stateless_resources.html")]
struct SheetView;

#[derive(Default, Serialize, Deserialize)]
struct Asked {
    #[serde(default)]
    count: u32,
}

#[derive(Default, Serialize, Deserialize)]
struct Counted {
    count: u32,
    heard: u32,
}

#[derive(Default, Serialize, Deserialize)]
struct Visitor {
    name: String,
}

#[derive(Clone, Default)]
struct Seen {
    saved: Arc<AtomicUsize>,
    closed: Arc<AtomicBool>,
}

impl PageListener for Seen {
    fn saved(&self, _page: &PageInfo<'_>) {
        self.saved.fetch_add(1, SeqCst);
    }
}

struct Report;

impl Resource for Report {
    type Params = ();

    async fn respond(_: (), _: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::bytes("text/plain", "the report").download("report.txt"))
    }
}

/// Writes the URL of its resource `csv`, which gives the count and the year it was asked for.
struct Rows;

impl Component<Counted> for Rows {
    fn render(&self, markup: &Markup, _: &Counted, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("csv");
        cx.set_attribute("data-csv", &url);
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn on_resource<'a>(
        &'a self,
        _: &'a str,
        params: &'a Params,
        counted: &'a mut Counted,
        _: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        let rows = format!("{} of {}", counted.count, params.get("year").unwrap_or("none"));
        Box::pin(ready(Ok(Answer::bytes("text/csv", rows).download("rows.csv"))))
    }
}

/// A page whose URL gives its count, or gives nothing when what its events leave is lost.
struct Sheet<const KEPT: bool>;

impl<const KEPT: bool> Page for Sheet<KEPT> {
    type Params = Asked;
    type State = Counted;

    async fn init(asked: Asked, _: &PageContext<'_>) -> Result<Counted> {
        Ok(Counted {
            count: asked.count,
            heard: 0,
        })
    }

    fn params(counted: &Counted) -> Option<Asked> {
        KEPT.then_some(Asked { count: counted.count })
    }

    fn access(_: Option<&Asked>, cx: &AccessContext<'_>) -> Access {
        match cx.extension::<Seen>().is_some_and(|seen| seen.closed.load(SeqCst)) {
            true => Access::Deny,
            false => Access::Allow,
        }
    }

    fn stateless_events() -> StatelessEvents {
        match KEPT {
            true => StatelessEvents::KeptInUrl,
            false => StatelessEvents::Lost,
        }
    }

    fn build(_: &Counted) -> Box<dyn Component<Counted>> {
        let rows = Handle::new();
        let csv = move || {
            Download::resource(&rows, "csv")
                .param("count", "99")
                .param("year", "26")
        };
        Box::new(SheetView {
            count: Label::new(|counted: &Counted| counted.count).handle(COUNT),
            heard: Label::new(|counted: &Counted| counted.heard).handle(HEARD),
            bump: Link::new(|counted: &mut Counted, cx| {
                counted.count += 1;
                cx.add(&COUNT);
            }),
            rows: Rows.handle(rows),
            report: LazyPanel::new(Container::new(sheet_view::Report {
                more: Link::new(|counted: &mut Counted, _| counted.count += 10),
                total: Label::new(|counted: &Counted| format!("total {}", counted.count)),
            })),
            mounted: Link::new(|_: &mut Counted, cx| {
                cx.download(Download::mounted::<Report>(())).expect("it is mounted");
            })
            .on_downloaded(|counted: &mut Counted, cx| {
                counted.heard += 1;
                cx.add(&HEARD);
            }),
            export: Link::new(move |_: &mut Counted, cx| cx.download(csv()).expect("the rows' resource")),
            grow: Link::new(move |counted: &mut Counted, cx| {
                counted.count += 1;
                cx.download(csv()).expect("the rows' resource");
            }),
            enter: Link::new(move |_: &mut Counted, cx| {
                cx.session::<Visitor>().expect("it is registered").name = "ann".to_owned();
                cx.download(csv()).expect("the rows' resource");
            }),
        })
    }
}

fn builder(seen: &Seen) -> AppBuilder {
    App::builder()
        .mount::<Sheet<true>>("/kept")
        .mount::<Sheet<false>>("/lost")
        .mount_resource::<Report>("/report")
        .session::<Visitor>()
        .extension(seen.clone())
        .page_listener(seen.clone())
        .secret([7; 32])
        .mode(Mode::Development)
}

async fn opened(url: &str, script: bool) -> (Tester, Seen) {
    let seen = Seen::default();
    let mut tester = Tester::new(builder(&seen).build());
    tester.set_javascript(script);
    tester.get(url).await;
    tester.assert_status(StatusCode::OK);
    (tester, seen)
}

fn assert_sessionless(tester: &mut Tester, seen: &Seen) {
    assert_eq!(seen.saved.load(SeqCst), 0);
    assert_eq!(tester.take_set_cookies(), Vec::<String>::new());
}

fn downloaded(tester: &Tester) -> String {
    let file = tester.downloaded().expect("a download");
    assert_eq!(file.status(), StatusCode::OK, "{}", file.text());
    file.text().to_owned()
}

// Downloads.

#[tokio::test]
async fn a_handler_orders_a_mounted_resource_and_hears_that_it_came() {
    for (url, script) in [("/kept", false), ("/kept", true), ("/lost", false), ("/lost", true)] {
        let (mut tester, seen) = opened(url, script).await;
        tester.click("mounted").await;

        assert_eq!(downloaded(&tester), "the report");
        tester.assert_text("heard", if script { "1" } else { "0" });
        assert_sessionless(&mut tester, &seen);
    }
}

#[tokio::test]
async fn a_handler_orders_a_components_resource_made_from_the_state_it_leaves() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/kept?count=3", script).await;
        tester.click("grow").await;
        assert_eq!(downloaded(&tester), "4 of 26");
        assert_sessionless(&mut tester, &seen);

        // The parameters of the resource are none of the page's.
        let (mut tester, seen) = opened("/lost?count=3", script).await;
        tester.click("export").await;
        assert_eq!(downloaded(&tester), "3 of 26");
        assert_sessionless(&mut tester, &seen);
    }
}

#[tokio::test]
async fn a_components_resource_is_not_ordered_from_a_state_that_is_lost() {
    for script in [false, true] {
        let (mut tester, _) = opened("/lost?count=3", script).await;
        tester.click("grow").await;
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains("says that what its events leave is lost");
        assert!(tester.downloaded().is_none());
    }
}

#[tokio::test]
async fn a_handler_that_starts_a_session_orders_a_download_of_it() {
    for script in [false, true] {
        let (mut tester, seen) = opened("/kept?count=3", script).await;
        tester.click("enter").await;
        assert_eq!(downloaded(&tester), "3 of 26");
        assert!(tester.session_id().is_some());
        assert_eq!(seen.saved.load(SeqCst), 0);
    }
}

#[tokio::test]
async fn a_download_of_a_page_with_sealed_urls_comes_too() {
    for script in [false, true] {
        let seen = Seen::default();
        let mut tester = Tester::new(builder(&seen).seal_urls(true).build());
        tester.set_javascript(script);
        tester.start::<Sheet<true>>(Asked { count: 5 }).await;
        tester.click("grow").await;
        assert_eq!(downloaded(&tester), "6 of 26");
        assert_sessionless(&mut tester, &seen);
    }
}

// Requests by hand.

struct Browser {
    app: App,
    cookie: Option<String>,
}

const OWN: &[(&str, &str)] = &[("Sec-Fetch-Site", "same-origin")];
const AJAX: &[(&str, &str)] = &[("Sec-Fetch-Site", "same-origin"), ("Bails-Ajax", "1")];

/// What a request sends when it does not say that a page of the application sent it.
const FOREIGN: &[&[(&str, &str)]] = &[
    &[],
    &[("Sec-Fetch-Site", "none")],
    &[("Sec-Fetch-Site", "same-site")],
    &[("Sec-Fetch-Site", "cross-site")],
    &[("Origin", "http://evil.test")],
    &[("Referer", "http://evil.test/")],
];

impl Browser {
    fn new(app: AppBuilder) -> Self {
        Self {
            app: app.build(),
            cookie: None,
        }
    }

    async fn send(&mut self, method: &str, url: &str, headers: &[(&str, &str)], body: String) -> (StatusCode, String) {
        let mut request = Request::builder().method(method).uri(url).header(HOST, "app.test");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        if method == "POST" {
            request = request.header("Content-Type", "application/x-www-form-urlencoded");
        }
        let response = self
            .app
            .clone()
            .call(request.body(Full::new(Bytes::from(body))).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        let body = body.collect().await.unwrap().to_bytes().to_vec();
        (parts.status, String::from_utf8(body).unwrap())
    }

    async fn get(&mut self, url: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
        self.send("GET", url, headers, String::new()).await
    }

    /// The URL in `attribute` of the page at `url`.
    async fn url_in(&mut self, url: &str, attribute: &str) -> String {
        let (status, page) = self.get(url, &[]).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        attribute_of(&page, attribute)
    }

    /// The one-time URL of the download the event `event` of the page at `url` orders.
    async fn order(&mut self, url: &str, event: &str) -> String {
        let (_, page) = self.get(url, &[]).await;
        let state = page.split_once("name=\"bails-state\" content=\"").unwrap().1;
        let state = state.split('"').next().unwrap();
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", state)
            .finish();
        let (status, answer) = self.send("POST", &format!("/kept?e={event}"), AJAX, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let answer: AjaxResponse = serde_json::from_str(&answer).unwrap();
        answer.download.expect("a download").url
    }
}

fn attribute_of(html: &str, attribute: &str) -> String {
    let (_, rest) = html.split_once(&format!("{attribute}=\"")).expect("the attribute");
    rest.split('"').next().unwrap().replace("&amp;", "&")
}

#[tokio::test]
async fn a_downloads_url_serves_once_a_page_of_the_application() {
    for is_sealed in [false, true] {
        let seen = Seen::default();
        let app = builder(&seen);
        let mut browser = Browser::new(match is_sealed {
            true => app.store(SealedStore::signed(vec![SealingKey::generate(1)])),
            false => app,
        });
        let url = browser.order("/kept?count=2", "export.click").await;
        for headers in FOREIGN {
            assert_eq!(browser.get(&url, headers).await.0, StatusCode::FORBIDDEN, "{headers:?}");
        }

        assert_eq!(browser.get(&url, OWN).await, (StatusCode::OK, "2 of 26".to_owned()));
        assert_eq!(browser.get(&url, OWN).await.0, StatusCode::GONE);
        assert_eq!(browser.cookie, None);
        assert_eq!(seen.saved.load(SeqCst), 0);
    }
}

#[tokio::test]
async fn a_downloads_url_is_of_the_session_it_was_ordered_in_or_of_none() {
    let seen = Seen::default();
    let mut browser = Browser::new(builder(&seen));
    let of_none = browser.order("/kept", "mounted.click").await;
    let of_session = browser.order("/kept", "enter.click").await;
    let cookie = browser.cookie.take();
    assert!(cookie.is_some());

    assert_eq!(browser.get(&of_session, OWN).await.0, StatusCode::FORBIDDEN);
    browser.cookie = cookie;
    assert_eq!(browser.get(&of_none, OWN).await.0, StatusCode::FORBIDDEN);
    assert_eq!(browser.get(&of_session, OWN).await.0, StatusCode::OK);
    assert_eq!(browser.get(&of_session, OWN).await.0, StatusCode::GONE);
}

// Resources and lazy panels.

#[tokio::test]
async fn a_components_resource_is_read_from_the_page_made_again() {
    let seen = Seen::default();
    let mut browser = Browser::new(builder(&seen));
    for page in ["/kept?count=7", "/lost?count=7"] {
        let url = browser.url_in(page, "data-csv").await;
        for headers in FOREIGN {
            assert_eq!(browser.get(&url, headers).await.0, StatusCode::FORBIDDEN, "{headers:?}");
        }
        for _ in 0..2 {
            let (status, rows) = browser.get(&format!("{url}&more=1"), OWN).await;
            assert_eq!(status, StatusCode::OK, "{rows}");
            assert!(rows.starts_with("7 of "), "{rows}");
        }
        let (status, _) = browser.send("POST", &url, OWN, String::new()).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

        let changed = url.replacen("stateless.", "stateless.A", 1);
        assert_eq!(browser.get(&changed, OWN).await.0, StatusCode::GONE);
        seen.closed.store(true, SeqCst);
        assert_eq!(browser.get(&url, OWN).await.0, StatusCode::FORBIDDEN);
        seen.closed.store(false, SeqCst);
    }
    assert_eq!(browser.cookie, None);
    assert_eq!(seen.saved.load(SeqCst), 0);
}

#[tokio::test]
async fn a_lazy_panels_content_comes_with_events_that_run() {
    let seen = Seen::default();
    let mut browser = Browser::new(builder(&seen));
    for page in ["/kept?count=7", "/lost?count=7"] {
        let url = browser.url_in(page, LAZY_ATTRIBUTE).await;
        for headers in FOREIGN {
            let headers = [headers, &[("Bails-Ajax", "1")][..]].concat();
            assert_eq!(
                browser.get(&url, &headers).await.0,
                StatusCode::FORBIDDEN,
                "{headers:?}"
            );
        }
        assert_eq!(browser.get(&url, OWN).await.0, StatusCode::BAD_REQUEST);

        let (status, answer) = browser.get(&url, AJAX).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let answer: AjaxResponse = serde_json::from_str(&answer).unwrap();
        let content = &answer.updates[0].html;
        assert!(content.contains("total 7"), "{content}");
        let more = content
            .split("href=\"")
            .map(|rest| rest.split('"').next().unwrap().replace("&amp;", "&"))
            .find(|href| href.contains("more.click"))
            .expect("the link");
        let (status, _) = browser.get(&more, OWN).await;
        let expected = if page.starts_with("/kept") {
            StatusCode::SEE_OTHER
        } else {
            StatusCode::OK
        };
        assert_eq!(status, expected);

        let ready = url.replace(LAZY_RESOURCE, LAZY_READY_RESOURCE);
        let (status, answer) = browser.get(&ready, AJAX).await;
        assert_eq!((status, answer.as_str()), (StatusCode::OK, r#"{"ready":["report"]}"#));
    }
    assert_eq!(browser.cookie, None);
    assert_eq!(seen.saved.load(SeqCst), 0);
}

#[tokio::test]
async fn the_urls_of_a_resource_and_of_a_content_expire_with_the_events() {
    let seen = Seen::default();
    let mut browser = Browser::new(builder(&seen).stateless_events_ttl(Duration::ZERO));
    let rows = browser.url_in("/kept", "data-csv").await;
    let content = browser.url_in("/kept", LAZY_ATTRIBUTE).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;

    assert_eq!(browser.get(&rows, OWN).await.0, StatusCode::GONE);
    assert_eq!(browser.get(&content, AJAX).await.0, StatusCode::GONE);
}
