//! The Content Security Policy Bails sends by default (#183), in a browser: what a page breaks of it fails the test, so
//! every other browser test shows that its pages, the client and the widgets keep to it.

use std::sync::Mutex;

use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, eventually};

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
