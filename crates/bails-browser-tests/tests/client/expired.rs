//! Expired state: an event for a state the server no longer has is answered with `reload`, and the browser loads the
//! page's address again, dropping the events that waited. An address that names a version says the page expired, and
//! links to a fresh one; the page's own address makes a fresh one.

use bails_browser_tests::Exchange;

use crate::board::{BoardTest, moment};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_event_for_a_version_that_is_gone_loads_it_again_which_says_it_expired() {
    let test = BoardTest::open().await.without_veil().await;
    test.tab.click("#bails-increment").await;
    test.wait_for_text("bails-count", "1").await;
    let address = test.address().await;
    assert!(address.starts_with("/board?s="), "{address}");
    test.server.hold();
    test.tab.click("#bails-increment").await;
    test.server.wait_for_ajax(2).await;
    test.tab.click("#bails-increment").await;

    test.store.forget();
    test.server.open();

    test.tab.wait_for("document.title === 'Page expired'").await;
    let ajax = test.server.wait_for_answers(2).await;
    assert_eq!(ajax[1].answer, Some(serde_json::json!({ "v": 1, "reload": true })));
    let exchanges = test.server.exchanges();
    let last_event = exchanges.iter().rposition(Exchange::is_ajax).unwrap();
    let reload = exchanges[last_event..]
        .iter()
        .find(|exchange| exchange.method == "GET" && exchange.uri == address)
        .expect("the page is loaded again");
    assert_eq!(reload.status.map(|status| status.as_u16()), Some(410));
    moment().await;
    assert_eq!(test.server.ajax().len(), 2, "the click that waited was dropped");

    test.tab.click("a").await;
    test.tab
        .wait_for("document.title === 'Board' && window.Bails !== undefined")
        .await;
    assert_eq!(test.text("bails-count").await, "0");
    test.tab.click("#bails-increment").await;
    test.wait_for_text("bails-count", "1").await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_event_for_a_fresh_page_that_is_gone_starts_it_again() {
    let test = BoardTest::open().await;
    assert_eq!(test.address().await, "/board");
    test.tab.run("window.marker = 'gone'").await;

    test.store.forget();
    test.tab.click("#bails-increment").await;

    test.tab
        .wait_for("window.marker === undefined && document.readyState === 'complete' && window.Bails !== undefined")
        .await;
    assert_eq!(test.text("bails-count").await, "0");
    assert_eq!(test.address().await, "/board");
    test.tab.click("#bails-increment").await;
    test.wait_for_text("bails-count", "1").await;
    test.close().await;
}
