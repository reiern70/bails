//! The veil, which covers the page after a moment while a request waits and takes the clicks, and what an error
//! leaves: no veil, no requests waiting, and a message; after an error whose handler's version was saved, the next click
//! loads that version (#176).

use crate::board::{BoardTest, moment};

const BUSY: &str = "document.documentElement.classList.contains('bails-busy')";
const VEILED: &str = "document.querySelector('.bails-veil') !== null";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_veil_covers_the_page_after_a_moment_and_takes_the_clicks() {
    let test = BoardTest::open().await;
    // Longer than the default, so the test sees the page before the veil even on a slow machine.
    test.tab.run("Bails.configure({ veilDelay: 1000 })").await;
    test.server.hold();

    test.tab.click("#bails-increment").await;

    assert!(test.tab.eval::<bool>(BUSY).await, "the page is busy at once");
    assert!(!test.tab.eval::<bool>(VEILED).await, "the veil waits a moment");
    test.tab.wait_for(VEILED).await;
    let veil = "(() => { const box = document.getElementById('bails-increment').getBoundingClientRect(); \
                return document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2).className; })()";
    assert_eq!(
        test.tab.eval::<String>(veil).await,
        "bails-veil",
        "the veil is on top of the link"
    );
    test.tab.click("#bails-increment").await;
    test.tab.click("#bails-reset").await;

    test.server.release(1);
    test.wait_for_text("bails-count", "1").await;
    test.tab.wait_for(&format!("!({VEILED}) && !({BUSY})")).await;
    moment().await;
    assert_eq!(test.server.ajax().len(), 1, "the clicks on the veil sent nothing");
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_error_drops_the_waiting_requests_and_shows_a_message() {
    let test = BoardTest::open().await.without_veil().await;
    test.tab
        .run("window.failures = []; document.addEventListener('bails:error', (event) => window.failures.push(event.detail.status))")
        .await;
    test.server.hold();

    test.tab.click("#bails-broken").await;
    test.server.wait_for_ajax(1).await;
    test.tab.click("#bails-increment").await;
    test.server.open();

    test.tab
        .wait_for("document.querySelector('.bails-error[role=alert]') !== null")
        .await;
    assert_eq!(test.tab.eval::<Vec<u16>>("window.failures").await, [500]);
    assert_eq!(
        test.tab.text(".bails-error").await,
        "The page could not be updated. Please try again."
    );
    assert!(!test.tab.eval::<bool>(&format!("{BUSY} || {VEILED}")).await);
    moment().await;
    assert_eq!(test.server.ajax().len(), 1, "the click that waited was dropped");
    assert_eq!(test.text("bails-count").await, "0");

    test.tab.click(".bails-error").await;
    test.tab
        .wait_for("document.querySelector('.bails-error') === null")
        .await;
    // The broken link's handler ran, and its version was saved before its answer failed (#176): the page's next click
    // goes to that version, which the browser loads whole, and the click after it runs.
    test.tab.run("window.before = true").await;
    test.tab.click("#bails-increment").await;
    test.tab
        .wait_for("window.Bails !== undefined && window.before === undefined && document.readyState === 'complete'")
        .await;
    assert_eq!(test.text("bails-count").await, "0");
    test.tab.click("#bails-increment").await;
    test.wait_for_text("bails-count", "1").await;
    test.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_request_without_an_answer_in_time_is_an_error_whose_message_a_listener_may_replace() {
    let test = BoardTest::open().await.without_veil().await;
    test.tab
        .run(
            "window.failures = [];
             document.addEventListener('bails:error', (event) => { window.failures.push(event.detail.status); event.preventDefault(); });
             Bails.configure({ timeout: 200 })",
        )
        .await;
    test.server.hold();

    test.tab.click("#bails-increment").await;

    test.tab.wait_for("window.failures.length === 1").await;
    assert_eq!(
        test.tab.eval::<Vec<u16>>("window.failures").await,
        [0],
        "no answer is status 0"
    );
    assert!(
        !test.tab.has(".bails-error").await,
        "the listener took the message's place"
    );
    assert!(!test.tab.eval::<bool>(BUSY).await);
    test.server.open();
    test.close().await;
}
