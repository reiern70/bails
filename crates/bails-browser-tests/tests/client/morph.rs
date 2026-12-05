//! Morphing: an update that replaces the element the user types into keeps the element, its focus, its caret and
//! what the user typed, and so does a field the user changed after the request went; a field the user left alone
//! takes the server's value. The answer's focus and calls come after the updates.

use bails_browser_tests::by_id;

use crate::board::{BoardTest, moment};

const QUERY: &str = "document.getElementById('bails-search:query')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_update_keeps_the_focus_the_caret_and_what_the_user_typed() {
    let test = BoardTest::open().await.without_veil().await;
    test.server.hold();

    // The first key goes to the server at once, and its answer brings the whole box back, with the field as it was
    // then; the user typed on, and moved the caret back by one.
    test.tab.type_into(&by_id("bails-search:query"), "ab").await;
    test.tab.press("ArrowLeft").await;
    test.tab.run(&format!("window.query = {QUERY}")).await;
    let ajax = test.server.wait_for_ajax(1).await;
    assert_eq!(ajax[0].field("q"), Some("a"));

    test.server.release(1);
    test.wait_for_text("bails-search:found", "Looking for \"a\".").await;

    assert!(
        test.tab.eval::<bool>(&format!("window.query === {QUERY}")).await,
        "the field is the same element"
    );
    assert_eq!(test.tab.value(&by_id("bails-search:query")).await, "ab");
    assert_eq!(
        test.tab.eval::<String>("document.activeElement.id").await,
        "bails-search:query"
    );
    assert_eq!(
        test.tab
            .eval::<[u32; 2]>(&format!("[{QUERY}.selectionStart, {QUERY}.selectionEnd]"))
            .await,
        [1, 1]
    );

    test.server.release(1);
    test.wait_for_text("bails-search:found", "Looking for \"ab\".").await;
    assert_eq!(test.tab.value(&by_id("bails-search:query")).await, "ab");
    assert_eq!(
        test.tab.eval::<String>("document.activeElement.id").await,
        "bails-search:query"
    );
    assert_eq!(
        test.tab
            .eval::<[u32; 2]>(&format!("[{QUERY}.selectionStart, {QUERY}.selectionEnd]"))
            .await,
        [1, 1]
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_field_the_user_changed_after_the_request_went_keeps_its_value() {
    let test = BoardTest::open().await.without_veil().await;
    test.server.hold();

    test.tab.type_into(&by_id("bails-search:query"), "a").await;
    test.server.wait_for_ajax(1).await;
    // A field without events of its own, in the box the answer brings back empty.
    test.tab.type_into("input[name=note]", "hi").await;

    test.server.open();
    test.wait_for_text("bails-search:found", "Looking for \"a\".").await;

    assert_eq!(test.tab.value("input[name=note]").await, "hi");
    assert_eq!(test.tab.eval::<String>("document.activeElement.name").await, "note");
    assert_eq!(test.tab.value(&by_id("bails-search:query")).await, "a");
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_field_the_user_left_alone_takes_the_servers_value_then_the_focus_and_the_calls() {
    let test = BoardTest::open().await;
    test.tab
        .run(
            "window.calls = [];
             Bails.register('highlight', (...args) => window.calls.push(['highlight', document.activeElement.id, ...args]));
             Bails.register('scrollToTop', (...args) => window.calls.push(['scrollToTop', ...args]))",
        )
        .await;
    test.tab.click("#bails-increment").await;
    test.tab.type_into(&by_id("bails-search:query"), "abc").await;
    test.wait_for_text("bails-search:found", "Looking for \"abc\".").await;
    // Away from the field: the next answer finds it neither focused nor changed since its request went.
    test.tab.click("p").await;
    assert_eq!(
        test.tab.eval::<String>("document.activeElement.localName").await,
        "body"
    );

    test.tab.double_click("#bails-reset").await;

    test.wait_for_text("bails-search:found", "Looking for \"\".").await;
    assert_eq!(test.text("bails-count").await, "0");
    assert_eq!(test.tab.value(&by_id("bails-search:query")).await, "");
    assert_eq!(
        test.tab.eval::<String>("document.activeElement.id").await,
        "bails-search:query"
    );
    assert_eq!(
        test.tab.eval::<serde_json::Value>("window.calls").await,
        serde_json::json!([["highlight", "bails-search:query", "bails-count", 300], ["scrollToTop"]]),
        "the calls come in order, once the updates and the focus are applied"
    );
    moment().await;
    let events: Vec<_> = test
        .server
        .ajax()
        .iter()
        .map(|exchange| exchange.event().unwrap())
        .collect();
    assert_eq!(events.last().map(String::as_str), Some("reset.dblclick"));
    test.close().await;
}
