//! The protocol's fixtures (`docs/ajax/*.json`), as the answers of a server that is not Bails, to a page under a strict
//! Content Security Policy: the client applies each as `docs/ajax-protocol.md` says, and sends what it says.

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use bails::App;
use bails::ajax::client_url;
use bails_browser_tests::{Browser, Server, Tab, by_id};

use crate::board::moment;

/// The page, which loads the client, then its own script.
fn page() -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Fixtures</title>
<meta name="bails-state" content="7f3a.3">
<meta name="bails-token" content="the-token">
<script src="{client}"></script>
<script src="/page.js"></script>
</head>
<body>
<p>Count: <span id="bails-count">4</span></p>
<form id="bails-form" action="/nowhere" data-bails-on-submit="/events/none">
<input id="bails-form:name" name="name" value="">
<select name="size" data-bails-on-change="/events/none"><option>S</option><option>M</option><option>L</option></select>
<input type="checkbox" name="gift" value="yes" checked>
<button name="save" value="yes">Save</button>
</form>
<p><a href="/nowhere" id="update" data-bails-on-click="/events/update">Update</a>
<a href="/nowhere" id="redirect" data-bails-on-click="/events/redirect">Redirect</a>
<a href="/nowhere" id="reload" data-bails-on-click="/events/reload">Reload</a>
<a href="/nowhere" id="unknown" data-bails-on-click="/events/unknown">Unknown version</a>
<a href="/nowhere" id="html" data-bails-on-click="/events/html">Not JSON</a></p>
<p><button type="button" id="bails-export" data-bails-on-click="/events/download">Export</button></p>
</body>
</html>
"#,
        client = client_url()
    )
}

/// The page's own script: it records the calls, the errors and what the Content Security Policy refused.
const SCRIPT: &str = "window.calls = [];
window.failures = [];
window.violations = [];
document.addEventListener('securitypolicyviolation', (event) => window.violations.push(event.violatedDirective));
document.addEventListener('bails:error', (event) => window.failures.push(event.detail.status));
Bails.register('scrollToTop', (...args) => window.calls.push(['scrollToTop', ...args]));
Bails.register('highlight', (...args) => window.calls.push(['highlight', ...args]));
";

/// The answer to the event `name`: a fixture of the protocol, or one the protocol says the client must refuse.
async fn answer(Path(name): Path<String>) -> Response {
    let json = match name.as_str() {
        "update" => include_str!("../../../../docs/ajax/update.json"),
        "redirect" => include_str!("../../../../docs/ajax/redirect.json"),
        "reload" => include_str!("../../../../docs/ajax/reload.json"),
        "download" => include_str!("../../../../docs/ajax/download.json"),
        "unknown" => r#"{ "v": 2, "updates": [{ "id": "bails-count", "html": "<span id=\"bails-count\">9</span>" }] }"#,
        "none" => r#"{ "v": 1 }"#,
        "html" => return Html("<p>Not JSON</p>").into_response(),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(CONTENT_TYPE, "application/json")], json).into_response()
}

fn router() -> Router {
    // An application without pages: it serves the client.
    let client = App::builder().build();
    Router::new()
        .route(
            "/counter",
            get(|| async { ([(CONTENT_SECURITY_POLICY, "default-src 'self'")], Html(page())) }),
        )
        .route(
            "/page.js",
            get(|| async { ([(CONTENT_TYPE, "text/javascript")], SCRIPT) }),
        )
        .route(
            "/customers/42",
            get(|| async { Html("<!DOCTYPE html><title>Customer 42</title><p>Customer 42</p>") }),
        )
        .route("/events/{name}", post(answer))
        .route(
            "/orders",
            post(|| async { ([(CONTENT_TYPE, "application/json")], r#"{ "v": 1 }"#) }),
        )
        .route_service("/_bails/{*rest}", client)
}

async fn open() -> (Server, Browser, Tab) {
    let server = Server::start(router()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/counter")).await;
    tab.wait_for("window.calls !== undefined").await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_update_fixture_is_applied_under_a_strict_content_security_policy() {
    let (server, browser, tab) = open().await;

    tab.click("#update").await;

    tab.wait_for("document.getElementById('bails-count').textContent === '5'")
        .await;
    let name = by_id("bails-form:name");
    assert_eq!(tab.value(&name).await, "Ana");
    assert_eq!(
        tab.eval::<String>(&format!(
            "document.querySelector('{name}').getAttribute('aria-invalid')"
        ))
        .await,
        "true"
    );
    assert_eq!(tab.eval::<String>("document.activeElement.id").await, "bails-form:name");
    assert_eq!(
        tab.eval::<serde_json::Value>("window.calls").await,
        serde_json::json!([["scrollToTop"], ["highlight", "bails-count", 300]])
    );
    assert_eq!(
        tab.eval::<String>("document.querySelector('meta[name=\"bails-state\"]').content")
            .await,
        "7f3a.4"
    );
    assert_eq!(
        tab.eval::<String>("location.pathname + location.search").await,
        "/counter?s=7f3a.4"
    );
    assert_eq!(tab.eval::<usize>("history.length").await, 1);
    assert_eq!(tab.eval::<Vec<String>>("window.violations").await, Vec::<String>::new());

    let click = &server.ajax()[0];
    assert_eq!(click.uri, "/events/update");
    assert_eq!(click.headers["bails-ajax"], "1");
    assert_eq!(
        click.fields,
        [
            ("bails-state".into(), "7f3a.3".into()),
            ("bails-token".into(), "the-token".into()),
            ("bails-focus".into(), "update".into())
        ]
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_submit_sends_the_forms_fields_and_its_button_and_a_change_its_field() {
    let (server, browser, tab) = open().await;

    tab.type_into(&by_id("bails-form:name"), "Bea").await;
    tab.click("button").await;
    server.wait_for_answers(1).await;
    // From the keyboard: a closed drop-down takes the next choice, and tells it at once.
    tab.run("document.querySelector('select').focus()").await;
    tab.press("ArrowDown").await;

    let ajax = server.wait_for_answers(2).await;
    let fields = |index: usize| -> Vec<(&str, &str)> {
        ajax[index]
            .fields
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect()
    };
    assert_eq!(
        fields(0),
        [
            ("bails-state", "7f3a.3"),
            ("bails-token", "the-token"),
            ("name", "Bea"),
            ("size", "S"),
            ("gift", "yes"),
            ("save", "yes")
        ]
    );
    assert_eq!(
        fields(1),
        [("bails-state", "7f3a.3"), ("bails-token", "the-token"), ("size", "M")]
    );
    assert_eq!(
        tab.eval::<String>("location.pathname").await,
        "/counter",
        "the form was not sent by the browser"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_redirect_fixture_goes_to_its_url() {
    let (_server, browser, tab) = open().await;

    tab.click("#redirect").await;

    tab.wait_for("location.pathname === '/customers/42' && document.title === 'Customer 42'")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_reload_fixture_and_an_unknown_version_load_the_page_again() {
    let (server, browser, tab) = open().await;
    let loads = || {
        server
            .exchanges()
            .iter()
            .filter(|exchange| exchange.uri == "/counter")
            .count()
    };

    for link in ["#reload", "#unknown"] {
        let before = loads();
        tab.run("window.marker = 'kept'").await;
        tab.click(link).await;
        tab.wait_for("window.marker === undefined && window.calls !== undefined")
            .await;
        assert_eq!(loads(), before + 1, "{link} loads the page again");
        assert_eq!(tab.text("#bails-count").await, "4", "{link} applies nothing");
    }
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_answer_that_is_not_json_is_an_error() {
    let (_server, browser, tab) = open().await;
    tab.run("Bails.configure({ errorText: 'Try again.' })").await;

    tab.click("#html").await;

    tab.wait_for("document.querySelector('.bails-error') !== null").await;
    assert_eq!(tab.eval::<Vec<u16>>("window.failures").await, [200]);
    assert_eq!(tab.text(".bails-error").await, "Try again.");
    moment().await;
    assert_eq!(tab.eval::<String>("location.pathname").await, "/counter");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_download_fixture_loads_its_url_in_a_frame_and_tells_how_it_went() {
    let (server, browser, tab) = open().await;

    tab.click("#bails-export").await;

    // The update first, then the frame, whose URL this server, which made no ticket for the page's session, refuses: it
    // tells so with the cookie of the URL's key, and the component hears it.
    tab.wait_for("document.getElementById('bails-export').textContent === 'Exporting…'")
        .await;
    let failed = server.wait_for_ajax(2).await;
    let told = &failed[1];
    assert_eq!(told.uri, "/orders?e=export.download-failed");
    assert_eq!(told.field("status"), Some("403"));
    assert_eq!(told.field("text"), Some("Forbidden"));
    assert_eq!(told.field("bails-state"), Some("7f3a.5"), "the answer's version");

    let fetched: Vec<_> = server
        .exchanges()
        .into_iter()
        .filter(|exchange| exchange.uri.starts_with("/_bails/download?"))
        .collect();
    assert_eq!(fetched.len(), 1);
    assert!(fetched[0].uri.ends_with("&k=3f1a9c0d5e7b2468"));
    assert!(!tab.has("iframe").await, "the frame went");
    assert!(!tab.eval::<bool>("document.cookie.includes('bails-download-')").await);
    assert_eq!(tab.eval::<usize>("history.length").await, 1);
    assert_eq!(tab.eval::<Vec<String>>("window.violations").await, Vec::<String>::new());
    browser.close().await;
}
