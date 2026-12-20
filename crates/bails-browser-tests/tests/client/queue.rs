//! The request queue: one request at a time, in order, each with the state the answer before it brought; the
//! newest input of a field in place of the one that waits.

use bails_browser_tests::by_id;

use crate::board::{BoardTest, moment};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_click_updates_just_the_components_it_adds() {
    let test = BoardTest::open().await;
    let first = test.address().await;
    let state = test.state().await;
    test.tab.run("window.marker = 'kept'").await;

    test.tab.click("#bails-increment").await;

    test.wait_for_text("bails-count", "1").await;
    let ajax = test.server.wait_for_answers(1).await;
    let click = &ajax[0];
    assert_eq!(click.event().as_deref(), Some("increment.click"));
    assert_eq!(click.headers["bails-ajax"], "1");
    assert!(
        click.headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("application/x-www-form-urlencoded"),
        "{click:?}"
    );
    assert_eq!(click.field("bails-state"), Some(state.as_str()));
    assert!(click.field("bails-token").is_some_and(|token| !token.is_empty()));
    assert_eq!(click.field("bails-focus"), Some("bails-increment"));
    assert_eq!(
        click.fields.len(),
        3,
        "a click sends the tokens and the focus alone: {click:?}"
    );

    assert_eq!(
        test.tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    assert_eq!(Some(test.state().await.as_str()), click.answered("state"));
    assert_eq!(Some(test.address().await.as_str()), click.answered("url"));
    assert_ne!(test.address().await, first);
    assert_eq!(
        test.tab.eval::<usize>("history.length").await,
        1,
        "the new version takes the place of the old one in the history"
    );
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn requests_go_one_at_a_time_in_order_each_with_the_state_the_one_before_brought() {
    let test = BoardTest::open().await.without_veil().await;
    let state = test.state().await;
    test.server.hold();

    for _ in 0..3 {
        test.tab.click("#bails-increment").await;
    }
    test.tab
        .wait_for("document.documentElement.classList.contains('bails-busy')")
        .await;

    // One request is on its way; the others wait in the browser.
    test.server.wait_for_ajax(1).await;
    moment().await;
    assert_eq!(test.server.ajax().len(), 1);

    for count in 1..=3 {
        test.server.release(1);
        test.wait_for_text("bails-count", &count.to_string()).await;
        // The next request goes once this answer is applied, not before.
        if count < 3 {
            test.server.wait_for_ajax(count + 1).await;
            moment().await;
            assert_eq!(test.server.ajax().len(), count + 1);
        }
    }

    let ajax = test.server.wait_for_answers(3).await;
    assert_eq!(ajax.len(), 3);
    assert_eq!(ajax[0].field("bails-state"), Some(state.as_str()));
    for pair in ajax.windows(2) {
        assert_eq!(pair[1].field("bails-state"), pair[0].answered("state"));
    }
    assert_eq!(Some(test.address().await.as_str()), ajax[2].answered("url"));
    test.tab
        .wait_for("!document.documentElement.classList.contains('bails-busy')")
        .await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn typing_while_a_request_is_on_its_way_sends_the_last_value_alone() {
    let test = BoardTest::open().await.without_veil().await;
    test.server.hold();

    test.tab.click("#bails-increment").await;
    test.server.wait_for_ajax(1).await;
    test.tab.type_into(&by_id("bails-search:query"), "abc").await;
    moment().await;
    assert_eq!(test.server.ajax().len(), 1);

    test.server.open();

    test.wait_for_text("bails-search:found", "Looking for \"abc\".").await;
    let ajax = test.server.wait_for_answers(2).await;
    let events: Vec<_> = ajax.iter().map(|exchange| exchange.event().unwrap()).collect();
    assert_eq!(events, ["increment.click", "search:query.input"]);
    assert_eq!(ajax[1].field("q"), Some("abc"));
    assert_eq!(ajax[1].field("bails-focus"), Some("bails-search:query"));
    assert_eq!(ajax[1].fields.len(), 4, "an input sends its field alone: {:?}", ajax[1]);
    assert_eq!(test.text("bails-count").await, "1");
    moment().await;
    assert_eq!(test.server.ajax().len(), 2);
    test.close().await;
}
