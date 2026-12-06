//! The widgets of Advanced Widgets (#61) in a browser, on the coupons example: the copy buttons start when the page
//! loads, a button an Ajax answer adds starts, one it takes out stops, the page's theme gives its colors, and a
//! button's check mark takes its label's place (#100).

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Tab, by_id};
use serde::Deserialize;

/// What the page's clipboard got, in order: the test stands in for the system's clipboard, which a headless browser
/// may refuse to write.
const COPIED: &str = "window.copied ?? []";

/// The JavaScript expression of the value of the theme's primary color on the page's `<body>`.
const PRIMARY: &str = "getComputedStyle(document.body).getPropertyValue('--antilia-theme-primary').trim()";

/// How the order's copy button shows, read by [`SHOWN`].
#[derive(Debug, Deserialize)]
struct Shown {
    /// The button's width.
    width: f64,
    /// Its label, its text.
    label: String,
    /// Whether the label can be seen: its color is not transparent.
    seen: bool,
    /// Whether the check mark shows, in a color that can be seen.
    marked: bool,
    /// Whether the mark's box is inside the button's.
    inside: bool,
    /// Whether the mark is drawn over the label while the label can be seen.
    covered: bool,
}

/// The JavaScript expression of how the order's copy button shows, a [`Shown`].
const SHOWN: &str = "(() => {
    const button = document.getElementById('bails-page:copy');
    const text = [...button.childNodes].find((node) => node.nodeType === Node.TEXT_NODE && node.textContent.trim());
    const range = document.createRange();
    range.selectNodeContents(text);
    const label = range.getBoundingClientRect();
    const box = button.getBoundingClientRect();
    const mark = button.querySelector(':scope > .antilia-clipboard-copied');
    const at = mark?.getBoundingClientRect();
    const visible = (color) => color !== 'transparent' && !/^rgba\\(.*,\\s*0\\)$/.test(color);
    const seen = visible(getComputedStyle(button).color);
    return {
        width: box.width,
        label: text.textContent.trim(),
        seen,
        marked: mark !== null && visible(getComputedStyle(mark).color),
        inside: !at || (at.left >= box.left && at.right <= box.right && at.top >= box.top && at.bottom <= box.bottom),
        covered: seen && !!at && at.left < label.right && at.right > label.left && at.top < label.bottom
            && at.bottom > label.top,
    };
})()";

/// Clicks the order's copy button, labelled, and checks that its check mark takes the label's place while it shows,
/// without covering it or moving the row, and that the label comes back.
async fn copy_shows_the_mark_in_place_of_the_label(tab: &Tab) {
    let before: Shown = tab.eval(SHOWN).await;
    assert!(before.seen && !before.marked, "{before:?}");
    assert_eq!(before.label, "Copy");

    tab.run("document.getElementById('antilia-clipboard-status')?.replaceChildren()")
        .await;
    tab.click(&by_id("bails-page:copy")).await;
    tab.wait_for("document.getElementById('bails-page:copy').querySelector('.antilia-clipboard-copied') !== null")
        .await;
    let during: Shown = tab.eval(SHOWN).await;
    assert!(during.marked && during.inside, "{during:?}");
    assert!(!during.covered, "the check mark covers the label: {during:?}");
    assert!(!during.seen, "the label is not replaced: {during:?}");
    assert_eq!(during.width, before.width, "the button changed its width");
    assert_eq!(during.label, "Copy", "the label stays the button's name");
    assert_eq!(
        tab.eval::<String>("document.getElementById('antilia-clipboard-status').textContent")
            .await,
        "Copied"
    );

    tab.wait_for("document.getElementById('bails-page:copy').querySelector('.antilia-clipboard-copied') === null")
        .await;
    let after: Shown = tab.eval(SHOWN).await;
    assert!(after.seen && !after.marked, "{after:?}");
    assert_eq!(after.width, before.width);
}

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

    // The page loaded the widget's module and the style sheets once, the themes', the looks', the button's, the
    // bar's on top of the examples (#222) and the page's own, and the buttons it had copy.
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('script[data-bails-head]').length")
            .await,
        1
    );
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('link[data-bails-head]').length")
            .await,
        5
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

    // The browser's theme, light in a headless browser, then the dark one.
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_labelled_copy_button_shows_its_check_mark_in_place_of_its_label_in_every_look() {
    let server = bails_browser_tests::Server::start(Router::new().bails(coupons::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.run(
        "Object.defineProperty(navigator.clipboard, 'writeText', \
         { value: async (text) => void (window.copied ??= []).push(text) })",
    )
    .await;

    copy_shows_the_mark_in_place_of_the_label(&tab).await;
    tab.click(&by_id("bails-page:dark")).await;
    tab.wait_for("document.body.classList.contains('antilia-theme-dark')")
        .await;
    copy_shows_the_mark_in_place_of_the_label(&tab).await;
    assert_eq!(tab.eval::<Vec<String>>(COPIED).await, ["A-1001", "A-1001"]);
    browser.close().await;
}
