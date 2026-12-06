//! The Content Security Policy Bails sends by default (#183), in a browser: what a page breaks of it fails the test, so
//! every other browser test shows that its pages, the client and the widgets keep to it. Over HTTPS, the browser sends
//! the reports of its violations to Bails' endpoint through the Reporting API (#202).

use std::sync::Mutex;

use bails::Mode;
use bails::headers::{Csp, SecurityHeaders};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Server, Tab, eventually};

/// Opens the counter, under Bails' policy, in a new browser.
async fn open() -> (Server, Browser, Tab) {
    let server = Server::start(axum::Router::new().bails(counter::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

/// Adds an element with an inline style and an inline handler, as markup an Ajax update brought, and clicks it.
async fn break_the_policy(tab: &Tab) {
    tab.run(
        "document.body.insertAdjacentHTML('beforeend', \
         '<p id=\"inline\" style=\"color: red\" onclick=\"window.clicked = true\">Inline</p>'); \
         document.getElementById('inline').click();",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_inline_style_and_handler_are_refused_and_reported() {
    let (_server, browser, tab) = open().await;

    break_the_policy(&tab).await;

    let found = Mutex::new(Vec::new());
    eventually(
        "the two violations",
        || async {
            let mut found = found.lock().unwrap();
            found.extend(browser.take_violations());
            (found.len() >= 2).then(|| found.clone())
        },
        || format!("they were {:?}", found.lock().unwrap()),
    )
    .await;
    let found = found.into_inner().unwrap();
    assert!(
        found
            .iter()
            .any(|violation| violation.starts_with("enforce style-src-attr: inline")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|violation| violation.starts_with("enforce script-src-attr: inline")),
        "{found:?}"
    );
    assert!(
        tab.eval::<bool>("window.clicked === undefined").await,
        "the handler did not run"
    );
    assert_eq!(
        tab.eval::<String>("getComputedStyle(document.getElementById('inline')).color")
            .await,
        tab.eval::<String>("getComputedStyle(document.body).color").await,
        "the style was not applied"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
#[should_panic(expected = "the Content Security Policy refused what a page asked for (#183)")]
async fn a_violation_the_test_does_not_take_fails_it() {
    let (_server, browser, tab) = open().await;

    break_the_policy(&tab).await;
    // The handler's violation is reported once the click ran it; a round trip later, it has arrived.
    tab.wait_for("document.getElementById('inline') !== null").await;
    tab.eval::<bool>("true").await;
    browser.close().await;
}

/// The reports of the violations the browser posted to Bails' endpoint so far, each a body of `server`'s log.
fn posted_reports(server: &Server) -> Vec<Exchange> {
    server
        .exchanges()
        .into_iter()
        .filter(|exchange| exchange.uri == "/_bails/csp-report")
        .collect()
}

/// The `csp-violation`s of the Reporting API's batches in `posts`, each the `body` of one.
fn violations_in(posts: &[Exchange]) -> Vec<serde_json::Value> {
    posts
        .iter()
        .filter_map(|post| serde_json::from_slice::<Vec<serde_json::Value>>(&post.body).ok())
        .flatten()
        .filter(|report| report["type"] == "csp-violation")
        .map(|report| report["body"].clone())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn over_https_the_reports_come_to_bails_through_the_reporting_api() {
    let headers = SecurityHeaders::default().csp(Csp::strict().log_reports());
    let app = counter::builder(Mode::Development).security_headers(headers).build();
    let server = Server::start_https(axum::Router::new().bails(app)).await;
    // Chrome sends the reports it holds a minute after the first; a tenth of a second with this switch.
    let browser = Browser::launch_with(&["--short-reporting-delay"]).await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    let page = server
        .exchanges()
        .into_iter()
        .find(|exchange| exchange.uri == "/")
        .expect("the page's request");
    assert_eq!(
        page.answered_headers["reporting-endpoints"],
        "bails-csp=\"/_bails/csp-report\""
    );
    let policy = page.answered_headers["content-security-policy"].to_str().unwrap();
    assert!(
        policy.ends_with("; report-uri /_bails/csp-report; report-to bails-csp"),
        "{policy}"
    );

    break_the_policy(&tab).await;
    let found = Mutex::new(Vec::new());
    eventually(
        "the two violations in the page",
        || async {
            let mut found = found.lock().unwrap();
            found.extend(browser.take_violations());
            (found.len() >= 2).then_some(())
        },
        || format!("they were {:?}", found.lock().unwrap()),
    )
    .await;

    let posts = eventually(
        "the two reports at Bails' endpoint",
        || async {
            let posts = posted_reports(&server);
            let answered = posts.iter().all(|post| post.status.is_some());
            (answered && violations_in(&posts).len() >= 2).then_some(posts)
        },
        || format!("the posts were {:?}", posted_reports(&server)),
    )
    .await;
    for post in &posts {
        assert_eq!(post.method, "POST");
        assert_eq!(
            post.headers["content-type"], "application/reports+json",
            "not report-uri's"
        );
        assert_eq!(post.status.unwrap(), 204, "{post:?}");
        assert_eq!(post.headers["origin"].to_str().unwrap(), server.url(""));
        eprintln!(
            "a batch of {} bytes, {} reports",
            post.body.len(),
            violations_in(std::slice::from_ref(post)).len()
        );
    }
    let violations = violations_in(&posts);
    let directives: Vec<&str> = violations
        .iter()
        .map(|violation| violation["effectiveDirective"].as_str().unwrap())
        .collect();
    assert!(directives.contains(&"style-src-attr"), "{violations:?}");
    assert!(directives.contains(&"script-src-attr"), "{violations:?}");
    for violation in &violations {
        assert_eq!(violation["documentURL"], server.url("/"));
        assert_eq!(violation["disposition"], "enforce");
        assert_eq!(violation["blockedURL"], "inline");
    }
    browser.close().await;
}
