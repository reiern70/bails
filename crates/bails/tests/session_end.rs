//! The page the browsers showing a session's pages go to once it ended on its own (#577): pushed by the sweep to the
//! pages with a connection, on every server, and told by `SESSION_PATH` to the pages that ask, without renewing it;
//! and the session guard (#793), which warns before the end, renews the session at the page's keep-alive, and which a
//! page switches off.

use std::sync::Arc;
use std::time::Duration;

use bails::push::{MemoryPushBus, TopicOf};
use bails::session::SESSION_DATA_COOKIE;
use bails::session::{EXPIRY_META, SESSION_PATH, WARNING_META};
use bails::state::SESSION_COOKIE;
use bails::{
    App, AppBuilder, Body, Component, ComponentExt, Container, Link, Markup, MemorySessionStore, Mode, Page,
    PageContext, RenderContext, Result, SealedSessionStore, SealingKey, SessionEndGuard, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::{CACHE_CONTROL, CONTENT_TYPE, COOKIE, HOST, ORIGIN};
use http::{Method, Request};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower_service::Service;

const NEWS: TopicOf<()> = TopicOf::new("news");

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[template("templates/session_end.html")]
struct DeskView;

struct DeskPage;

impl Page for DeskPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(DeskView {
            news: Container::empty().subscribe_to(NEWS),
            login: Link::new(|_: &mut (), cx| {
                cx.session::<Visit>().expect("the session").user = Some("ada".into());
            }),
            logout: Link::new(|_: &mut (), cx| cx.end_session()),
        })
    }
}

/// Switches the session guard off for its page, as a login page does.
struct Off;

impl Component<()> for Off {
    fn render(&self, markup: &Markup, _state: &(), cx: &mut RenderContext<'_>) -> Result<()> {
        cx.session_guard_off();
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }
}

#[template("templates/session_guard_off.html")]
struct LoginView;

struct LoginPage;

impl Page for LoginPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LoginView { off: Off })
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<DeskPage>("/desk")
        .mode(Mode::Development)
        .secret([7; 32])
        .session::<Visit>()
        .session_idle_timeout(Duration::from_secs(1))
        .session_end_page("/logged-out")
}

/// Sleeps on the test's thread, so the session's time passes.
fn wait(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}

/// A logged-in visitor of `app`'s desk page.
async fn logged_in(app: &App) -> Tester {
    let mut tester = Tester::new(app.clone());
    tester.start::<DeskPage>(()).await;
    tester.click("login").await;
    tester
}

/// The session's cookie `tester` sends, as a `Cookie` header.
fn cookie(tester: &Tester) -> String {
    let name = tester.app().session_cookie_name();
    format!("{name}={}", tester.cookie(name).expect("a session"))
}

/// What `app` answers at `SESSION_PATH` to `method` with `cookie` from `origin`.
async fn check(app: &App, method: Method, cookie: Option<&str>, origin: &str) -> (StatusCode, Option<Value>) {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("{}{SESSION_PATH}", app.base_path().unwrap_or_default()))
        .header(HOST, "bails.test")
        .header(ORIGIN, origin);
    if let Some(cookie) = cookie {
        request = request.header(COOKIE, cookie);
    }
    let response = app.clone().call(request.body(Body::empty()).unwrap()).await.unwrap();
    let status = response.status();
    let json = response
        .headers()
        .get(CONTENT_TYPE)
        .is_some_and(|kind| kind == "application/json");
    if json {
        assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
    }
    assert!(
        response.headers().get("set-cookie").is_none(),
        "the check writes no session"
    );
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, json.then(|| serde_json::from_slice(&body).unwrap()))
}

async fn told(app: &App, cookie: Option<&str>) -> Value {
    let (status, body) = check(app, Method::GET, cookie, "http://bails.test").await;
    assert_eq!(status, StatusCode::OK);
    body.expect("JSON")
}

#[tokio::test]
async fn the_sweep_pushes_the_page_to_the_sessions_pages_on_every_server_and_to_no_other() {
    let bus = Arc::new(MemoryPushBus::new());
    let store = Arc::new(MemorySessionStore::new());
    let first = builder().push_bus(bus.clone()).session_store(store.clone()).build();
    let second = builder().push_bus(bus).session_store(store).build();
    let mut ada = logged_in(&first).await;
    ada.connect().await;
    let mut bea = logged_in(&first).await;
    wait(600);
    bea.click("login").await;
    bea.connect().await;

    wait(600);
    assert_eq!(second.sweep_sessions().await.unwrap(), 1, "the other server sweeps");
    ada.receive().await;
    assert_eq!(ada.url(), "/logged-out");
    assert!(ada.pushed().unwrap().session_end, "the push tells the session ended");
    bea.assert_no_push();
}

#[tokio::test]
async fn a_logout_pushes_no_page() {
    let app = builder().build();
    let mut tester = logged_in(&app).await;
    let mut other = Tester::new(app.clone());
    other.set_cookie(SESSION_COOKIE, tester.cookie(SESSION_COOKIE).unwrap());
    other.start::<DeskPage>(()).await.connect().await;
    let page = other.url().to_owned();
    tester.click("logout").await;

    other.receive().await;
    let pushed = other.pushed().unwrap();
    assert!(pushed.end, "the connection ends, as at any logout");
    assert_eq!(pushed.answer.redirect, None);
    assert_eq!(other.url(), page);
}

#[tokio::test]
async fn the_check_tells_the_time_left_without_renewing_the_session_then_where_to_go() {
    let app = builder().session_idle_timeout(Duration::from_secs(2)).build();
    let tester = logged_in(&app).await;
    let cookie = cookie(&tester);

    assert_eq!(told(&app, Some(&cookie)).await, json!({ "left": 2 }));
    wait(1_200);
    assert_eq!(told(&app, Some(&cookie)).await, json!({ "left": 1 }));
    wait(1_200);
    assert_eq!(
        told(&app, Some(&cookie)).await,
        json!({ "redirect": "/logged-out" }),
        "the checks did not renew it"
    );
}

#[tokio::test]
async fn a_visitor_who_keeps_nothing_is_told_the_idle_timeout() {
    let app = builder().build();
    let mut tester = Tester::new(app.clone());
    tester.start::<DeskPage>(()).await;

    assert_eq!(told(&app, None).await, json!({ "left": 1 }));
    wait(1_200);
    assert_eq!(told(&app, Some(&cookie(&tester))).await, json!({ "left": 1 }));
}

#[tokio::test]
async fn a_session_sealed_in_the_browser_is_told_where_to_go_once_its_time_ran_out() {
    let app = builder()
        .session_store(SealedSessionStore::signed(vec![SealingKey::generate(1)]))
        .build();
    let tester = logged_in(&app).await;
    let data = tester.cookie(SESSION_DATA_COOKIE).expect("the sealed session");
    let cookies = format!("{}; {SESSION_DATA_COOKIE}={data}", cookie(&tester));

    assert_eq!(told(&app, Some(&cookies)).await, json!({ "left": 1 }));
    wait(1_200);
    assert_eq!(told(&app, Some(&cookies)).await, json!({ "redirect": "/logged-out" }));
}

#[tokio::test]
async fn the_pages_carry_the_idle_timeout_and_the_check_answers_only_its_own_site() {
    let app = builder().session_idle_timeout(Duration::from_secs(90)).build();
    let mut tester = Tester::new(app.clone());
    tester.start::<DeskPage>(()).await;
    assert!(
        tester
            .html()
            .contains(&format!("<meta name=\"{EXPIRY_META}\" content=\"90\">"))
    );

    let (status, _) = check(&app, Method::GET, None, "https://evil.example").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = check(&app, Method::PUT, None, "http://bails.test").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert!(
        !tester.html().contains(WARNING_META),
        "the end page alone does not warn"
    );

    let without = App::builder().mount::<DeskPage>("/desk").build();
    let mut tester = Tester::new(without.clone());
    tester.start::<DeskPage>(()).await;
    assert!(!tester.html().contains(EXPIRY_META));
    let (status, _) = check(&without, Method::GET, None, "http://bails.test").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn under_a_base_path_the_check_and_the_page_are_below_it() {
    let app = builder().base_path("/shop").build();
    let mut tester = logged_in(&app).await;
    tester.connect().await;
    let cookie = cookie(&tester);

    wait(1_200);
    assert_eq!(
        told(&app, Some(&cookie)).await,
        json!({ "redirect": "/shop/logged-out" })
    );
    assert_eq!(app.sweep_sessions().await.unwrap(), 1);
    tester.receive().await;
    assert_eq!(tester.url(), "/shop/logged-out");
}

#[test]
#[should_panic(expected = "cannot be the page of a session that ended")]
fn another_hosts_page_is_refused() {
    let _ = App::builder().session_end_page("//evil.example/");
}

#[test]
#[should_panic(expected = "cannot be the page of a session that ended")]
fn another_sites_url_is_refused() {
    let _ = App::builder().session_end_page("https://other.example/");
}

#[test]
#[should_panic(expected = "cannot be the page of a session that ended")]
fn a_relative_path_is_refused() {
    let _ = App::builder().session_end_page("logged-out");
}

/// What `app` answers the keep-alive of the session `cookie` names from `origin`.
async fn keep(app: &App, cookie: &str, origin: &str) -> (StatusCode, Option<Value>) {
    let request = Request::builder()
        .method(Method::POST)
        .uri(SESSION_PATH)
        .header(HOST, "bails.test")
        .header(ORIGIN, origin)
        .header(COOKIE, cookie);
    let response = app.clone().call(request.body(Body::empty()).unwrap()).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).ok())
}

#[tokio::test]
async fn the_keep_alive_renews_the_session_its_cookie_names() {
    let app = builder().session_idle_timeout(Duration::from_secs(2)).build();
    let tester = logged_in(&app).await;
    let cookie = cookie(&tester);

    wait(1_200);
    assert_eq!(told(&app, Some(&cookie)).await, json!({ "left": 1 }));
    assert_eq!(
        keep(&app, &cookie, "http://bails.test").await,
        (StatusCode::OK, Some(json!({ "left": 2 })))
    );
    wait(1_200);
    assert_eq!(told(&app, Some(&cookie)).await, json!({ "left": 1 }), "renewed");
    assert_eq!(
        keep(&app, &cookie, "https://evil.example").await.0,
        StatusCode::FORBIDDEN
    );
    wait(1_200);
    assert_eq!(
        keep(&app, &cookie, "http://bails.test").await,
        (StatusCode::OK, Some(json!({ "redirect": "/logged-out" }))),
        "a session that ended is not brought back"
    );
}

/// The warning the page's meta carries, as JSON.
fn warning(html: &str) -> Option<Value> {
    let start = html.find(&format!("<meta name=\"{WARNING_META}\" content=\""))?;
    let content = &html[start..];
    let content = &content[content.find("content=\"")? + 9..];
    let content = &content[..content.find('"')?];
    Some(
        serde_json::from_str(
            &content
                .replace("&quot;", "\"")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&"),
        )
        .unwrap(),
    )
}

#[tokio::test]
async fn a_guarded_page_carries_the_warning_in_its_language_and_a_page_switches_it_off() {
    let guarded = || {
        App::builder()
            .mount::<DeskPage>("/desk")
            .mount::<LoginPage>("/login")
            .mode(Mode::Development)
            .secret([7; 32])
            .session::<Visit>()
            .session_idle_timeout(Duration::from_secs(300))
    };
    let app = guarded()
        .session_guard(SessionEndGuard::new("/login?ended").warning(Duration::from_secs(60)))
        .build();
    let mut tester = Tester::new(app.clone());
    tester.start::<DeskPage>(()).await;
    assert_eq!(
        warning(tester.html()),
        Some(json!({
            "seconds": 60,
            "title": "Your session is about to end",
            "message": "You will be signed out when the time runs out. Keep your session to go on working.",
            "keep": "Keep my session",
        }))
    );
    assert!(
        tester
            .html()
            .contains(&format!("<meta name=\"{EXPIRY_META}\" content=\"300\">"))
    );

    tester.start::<LoginPage>(()).await;
    assert!(!tester.html().contains(EXPIRY_META), "{}", tester.html());
    assert!(!tester.html().contains(WARNING_META));

    let texts = Texts::builder()
        .add("en", "bails-session-warning-keep = Stay <signed in>\n")
        .build()
        .unwrap();
    let app = guarded()
        .texts(texts)
        .session_guard(SessionEndGuard::new("/logged-out").warning(Duration::from_secs(600)))
        .build();
    let mut tester = Tester::new(app);
    tester.start::<DeskPage>(()).await;
    let told = warning(tester.html()).unwrap();
    assert_eq!(told["keep"], "Stay <signed in>");
    assert_eq!(
        told["seconds"], 150,
        "a warning longer than the timeout shows at half of it"
    );
    assert!(!tester.html().contains("<signed in>"), "written escaped");
}

#[tokio::test]
async fn the_warning_speaks_the_language_of_the_page() {
    for (language, keep) in [
        ("en", "Keep my session"),
        ("de-AT", "Sitzung behalten"),
        ("es", "Mantener mi sesión"),
        ("fr", "Garder ma session"),
        ("ja", "Keep my session"),
    ] {
        let texts = Texts::builder()
            .add(language, "desk = Desk\n")
            .default_language(language)
            .build()
            .unwrap();
        let app = App::builder()
            .mount::<DeskPage>("/desk")
            .mode(Mode::Development)
            .secret([7; 32])
            .session::<Visit>()
            .texts(texts)
            .session_guard(SessionEndGuard::new("/logged-out"))
            .build();
        let mut tester = Tester::new(app);
        tester.start::<DeskPage>(()).await;
        assert_eq!(warning(tester.html()).unwrap()["keep"], keep, "{language}");
    }
}
