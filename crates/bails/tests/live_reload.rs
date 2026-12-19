//! Pages that reload by themselves in development (#255): with `AppBuilder::live_reload`, every page of an application
//! in `Mode::Development` subscribes to the application's own topic, and its connection looks at the files development
//! reads again; when one changes, the application pushes a reload to its pages. Never in production, nor unless asked.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use bails::app::{ErrorPage, PeerAddress};
use bails::push::{MARK_META, PUSH_ATTRIBUTE, PUSH_PATH, TOKEN_PARAM, Timer};
use bails::socket::SOCKET_PATH;
use bails::{App, AppBuilder, Component, Error, ErrorKind, Label, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use bytes::Bytes;
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/live_reload.html")]
struct LiveView;

#[derive(Serialize, Deserialize)]
struct Visit;

struct LivePage;

impl Page for LivePage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit)
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(LiveView {
            name: Label::new(|_: &Visit| "Ana"),
        })
    }
}

/// A directory of texts in English, removed at the end of the test.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bails-live-reload-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = Self(dir);
        dir.write("en.ftl", "greeting = Hello\n");
        dir
    }

    /// Writes `source` to `file`, with a time of its own, so that the change is seen even when its size is the same
    /// and the clock did not move.
    fn write(&self, file: &str, source: &str) {
        static LATER: AtomicU64 = AtomicU64::new(1);
        let path = self.0.join(file);
        std::fs::write(&path, source).unwrap();
        let at = SystemTime::now() + Duration::from_secs(LATER.fetch_add(1, Ordering::Relaxed));
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn app(dir: &Dir, mode: Mode, live: bool) -> App {
    builder(dir, mode, live).build()
}

fn builder(dir: &Dir, mode: Mode, live: bool) -> AppBuilder {
    let texts = Texts::builder().dir(&dir.0).build().unwrap();
    App::builder()
        .mount::<LivePage>("/")
        .texts(texts)
        .mode(mode)
        .poll_interval(Duration::ZERO)
        .live_reload(live)
        .extension(Timer::new(|duration| Box::pin(tokio::time::sleep(duration))))
}

async fn started(dir: &Dir, mode: Mode, live: bool) -> Tester {
    let mut tester = Tester::new(app(dir, mode, live));
    tester.start::<LivePage>(()).await;
    tester
}

/// The value of the page's `<html data-bails-push>`, if it has one.
fn html_tokens(tester: &Tester) -> Option<String> {
    let html = tester.html();
    let tag = &html[html.find("<html").unwrap()..];
    let tag = &tag[..tag.find('>').unwrap()];
    let name = format!("{PUSH_ATTRIBUTE}=\"");
    let start = tag.find(&name)? + name.len();
    Some(tag[start..][..tag[start..].find('"').unwrap()].to_owned())
}

#[tokio::test]
async fn a_page_of_a_development_application_reloads_when_a_file_changes() {
    let dir = Dir::new();
    let mut tester = started(&dir, Mode::Development, true).await;
    let tokens = html_tokens(&tester).expect("the page subscribes to the application's topic");
    assert!(tokens.starts_with("bails-development:"), "{tokens}");
    assert!(tester.html().contains("<p>Hello, "), "{}", tester.html());

    tester.connect().await;
    dir.write("en.ftl", "greeting = Good morning\n");
    tester.receive().await;
    // The tester followed the reload, as the client does: the page shows the new text.
    assert!(tester.html().contains("<p>Good morning, "), "{}", tester.html());
    // A token of the application's topic, signed for the new page.
    let topic = |tokens: &str| tokens.split('~').next().unwrap().to_owned();
    let again = html_tokens(&tester).expect("the new page subscribes too");
    assert_eq!(topic(&again), topic(&tokens));
    assert_ne!(again, tokens);
}

#[tokio::test]
async fn production_writes_no_token_of_a_development_topic() {
    let dir = Dir::new();
    let tester = started(&dir, Mode::Production, true).await;
    assert_eq!(html_tokens(&tester), None, "{}", tester.html());
    assert!(!tester.html().contains("bails-development:"), "{}", tester.html());
}

#[tokio::test]
async fn development_without_live_reload_writes_no_token_of_its_topic() {
    let dir = Dir::new();
    let tester = started(&dir, Mode::Development, false).await;
    assert_eq!(html_tokens(&tester), None, "{}", tester.html());
    assert!(!tester.html().contains("bails-development:"), "{}", tester.html());
}

/// The status and body of `app`'s answer to a `GET` of `url` from `peer`.
async fn from_peer(app: &App, url: &str, peer: &str) -> (StatusCode, String) {
    let request = Request::get(url)
        .extension(PeerAddress(peer.parse().unwrap()))
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = app.clone().call(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (parts.status, body)
}

#[tokio::test]
async fn a_far_peer_cannot_open_the_connection_that_brings_the_reload() {
    let dir = Dir::new();
    let app = app(&dir, Mode::Development, true);
    let mut tester = Tester::new(app.clone());
    tester.start::<LivePage>(()).await;
    let token = html_tokens(&tester).expect("the page subscribes to the application's topic");
    // The connection is a request as any other, which development answers only from the machines near it (#272).
    for path in [PUSH_PATH, SOCKET_PATH] {
        let url = format!("{path}?{TOKEN_PARAM}={token}");
        for far in ["203.0.113.9:50000", "[2001:db8::7]:50000"] {
            let (status, body) = from_peer(&app, &url, far).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{url} from {far}");
            assert!(
                body.starts_with("Forbidden: this application runs in development mode"),
                "{body}"
            );
        }
    }
    // From a near machine, the page's own connection opens.
    tester.connect().await;
    assert!(tester.is_connected());
}

/// A page that fails while its test says so.
struct MendedPage;

static BROKEN: AtomicBool = AtomicBool::new(false);

impl Page for MendedPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        if BROKEN.load(Ordering::Relaxed) {
            return Err(Error::new(ErrorKind::Internal, "broken"));
        }
        Ok(Visit)
    }

    fn build(visit: &Visit) -> Box<dyn Component<Visit>> {
        LivePage::build(visit)
    }
}

#[tokio::test]
async fn an_error_page_reloads_once_a_file_changes() {
    let dir = Dir::new();
    let mut tester = Tester::new(
        builder(&dir, Mode::Development, true)
            .mount::<MendedPage>("/mended")
            .build(),
    );
    tester.start::<MendedPage>(()).await;
    let page = html_tokens(&tester).unwrap();

    tester.connect().await;
    BROKEN.store(true, Ordering::Relaxed);
    dir.write("en.ftl", "greeting = Good morning\n");
    tester.receive().await;
    assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let error = html_tokens(&tester).expect("the error page subscribes");
    assert_eq!(error.split('~').next(), page.split('~').next());
    assert!(!error.contains(' '), "one token: {error}");
    assert!(tester.html().contains("<script src=\"/_bails/"), "{}", tester.html());

    tester.connect().await;
    BROKEN.store(false, Ordering::Relaxed);
    dir.write("en.ftl", "greeting = Good evening\n");
    tester.receive().await;
    assert_eq!(tester.status(), StatusCode::OK);
    assert!(tester.html().contains("<p>Good evening, "), "{}", tester.html());
}

/// The status, the session's cookie and the body of `app`'s answer to `method` of `url` with `cookie`.
async fn asked(app: &App, method: &str, url: &str, cookie: &str) -> (StatusCode, String, String) {
    let request = Request::builder()
        .method(method)
        .uri(url)
        .header("cookie", cookie)
        .header("accept", "text/html")
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = app.clone().call(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let set: Vec<&str> = parts
        .headers
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap().split(';').next().unwrap())
        .collect();
    let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (parts.status, set.join("; "), body)
}

#[tokio::test]
async fn an_error_page_subscribes_only_for_a_page_asked_for_with_a_session_kept() {
    let dir = Dir::new();
    let live = app(&dir, Mode::Development, true);
    let (_, cookie, _) = asked(&live, "GET", "/", "").await;
    assert!(!cookie.is_empty());

    let (status, _, body) = asked(&live, "GET", "/none", &cookie).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.contains(PUSH_ATTRIBUTE) && body.contains(MARK_META), "{body}");

    for (method, url, cookie) in [
        ("GET", "/none", ""),
        ("POST", "/none", cookie.as_str()),
        ("GET", "/?e=name.click~key", cookie.as_str()),
        ("GET", "/?r=name", cookie.as_str()),
    ] {
        let (status, _, body) = asked(&live, method, url, cookie).await;
        assert!(!status.is_success(), "{method} {url}: {status}");
        assert!(!body.contains(PUSH_ATTRIBUTE), "{method} {url}: {body}");
        assert!(!body.contains("<script"), "{method} {url}: {body}");
    }
    for (mode, on) in [(Mode::Production, true), (Mode::Development, false)] {
        let still = app(&dir, mode, on);
        let (_, cookie, _) = asked(&still, "GET", "/", "").await;
        let (status, _, body) = asked(&still, "GET", "/none", &cookie).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(!body.contains(PUSH_ATTRIBUTE) && !body.contains("<script"), "{body}");
    }
}

#[tokio::test]
async fn an_applications_own_error_page_subscribes_when_it_has_an_html() {
    let dir = Dir::new();
    for (own, subscribes) in [
        ("<!DOCTYPE html><html class=\"own\"><body>Own</body></html>", true),
        ("<p>Own</p>", false),
    ] {
        let app = builder(&dir, Mode::Development, true)
            .error_pages(move |_: &ErrorPage<'_>| own.to_owned())
            .build();
        let (_, cookie, _) = asked(&app, "GET", "/", "").await;
        let (_, _, body) = asked(&app, "GET", "/none", &cookie).await;
        assert_eq!(body.contains(PUSH_ATTRIBUTE), subscribes, "{body}");
        assert_eq!(body == own, !subscribes, "{body}");
    }
}
