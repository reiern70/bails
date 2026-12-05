//! The widgets of Advanced Widgets (#61) in a browser, on the coupons example: the copy buttons start when the page
//! loads, a button an Ajax answer adds starts, one it takes out stops, and the page's look gives its colors.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Tab, by_id};

/// What the page's clipboard got, in order: the test stands in for the system's clipboard, which a headless browser
/// may refuse to write.
const COPIED: &str = "window.copied ?? []";

/// The JavaScript expression of the value of the look's primary color on the page's `<body>`.
const PRIMARY: &str = "getComputedStyle(document.body).getPropertyValue('--antilia-theme-primary').trim()";

/// Clicks the button with the markup id `id` and waits until the clipboard got `text`, after `before` copies.
async fn copy(tab: &Tab, id: &str, before: usize, text: &str) {
    tab.click(&by_id(id)).await;
    tab.wait_for(&format!(
        "({COPIED}).length === {} && ({COPIED}).at(-1) === '{text}'",
        before + 1
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_copy_buttons_start_with_the_page_and_with_ajax_answers_and_stop_when_taken_out() {
    let server = bails_browser_tests::Server::start(Router::new().bails(coupons::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.run(
        "Object.defineProperty(navigator.clipboard, 'writeText', \
         { value: async (text) => void (window.copied ??= []).push(text) })",
    )
    .await;

    // The page loaded the widget's module and the style sheets once, and the buttons it had copy.
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('script[data-bails-head]').length")
            .await,
        1
    );
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('link[data-bails-head]').length")
            .await,
        3
    );
    copy(&tab, "bails-page:copy", 0, "A-1001").await;
    copy(&tab, "bails-page:codes:rows:1:copy", 1, "SAVE-1").await;
    // Each shows its check mark.
    tab.wait_for("document.getElementById('bails-page:copy').querySelector('.antilia-clipboard-copied') !== null")
        .await;

    // A code an Ajax answer brings copies too.
    tab.run("window.marker = 'kept'; window.first = document.getElementById('bails-page:codes:rows:1:copy')")
        .await;
    tab.click(&by_id("bails-page:add")).await;
    tab.wait_for("document.getElementById('bails-page:codes:rows:2:copy') !== null")
        .await;
    copy(&tab, "bails-page:codes:rows:2:copy", 2, "SAVE-2").await;

    // A code an Ajax answer takes out stops: its button, put back into the page, copies nothing.
    tab.click(&by_id("bails-page:codes:rows:1:remove")).await;
    tab.wait_for("document.getElementById('bails-page:codes:rows:1:copy') === null")
        .await;
    tab.run("document.body.append(window.first); window.first.click(); window.first.remove()")
        .await;
    copy(&tab, "bails-page:codes:rows:2:copy", 3, "SAVE-2").await;
    assert_eq!(
        tab.eval::<Vec<String>>(COPIED).await,
        ["A-1001", "SAVE-1", "SAVE-2", "SAVE-2"]
    );
    assert_eq!(
        tab.eval::<String>("window.marker").await,
        "kept",
        "the page was not loaded again"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_takes_the_look_chosen_and_its_buttons_go_on_copying() {
    let server = bails_browser_tests::Server::start(Router::new().bails(coupons::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.run(
        "Object.defineProperty(navigator.clipboard, 'writeText', \
         { value: async (text) => void (window.copied ??= []).push(text) }); \
         window.button = document.getElementById('bails-page:copy')",
    )
    .await;

    // The browser's look, light in a headless browser, then the dark one.
    assert_eq!(tab.eval::<String>(PRIMARY).await, "#c2410c");
    tab.click(&by_id("bails-page:dark")).await;
    tab.wait_for(&format!(
        "document.body.classList.contains('antilia-theme-dark') && {PRIMARY} === '#34557a'"
    ))
    .await;

    // The whole <body> was updated; the button is the same element, and still copies.
    assert!(
        tab.eval::<bool>("window.button === document.getElementById('bails-page:copy')")
            .await
    );
    copy(&tab, "bails-page:copy", 0, "A-1001").await;
    browser.close().await;
}
