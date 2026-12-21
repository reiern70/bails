//! The development aids (#184) in a browser: the debug bar shows the page's sizes and version, then those of each
//! event's answer; the log tells each Ajax call in the console, as it goes and as its answer comes, with no token
//! whole; and both keep to the default Content Security Policy (#183), whose violations fail any browser test.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};

/// Notes what the page's scripts tell the console from now on, in `window.logged`, each call's arguments as JSON.
const LISTEN_TO_THE_CONSOLE: &str = "window.logged = []; \
    for (const name of ['groupCollapsed', 'log', 'info', 'warn']) { \
        const own = console[name].bind(console); \
        console[name] = (...args) => { window.logged.push(JSON.stringify(args)); own(...args); }; \
    }";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bar_shows_the_page_s_sizes_and_the_log_tells_each_call_without_a_token_whole() {
    let app = counter::builder(Mode::Development)
        .client_log(true)
        .debug_bar(true)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("document.querySelector('.bails-debug-bar span') !== null")
        .await;
    let shown = tab.text(".bails-debug-bar span").await;
    assert!(
        shown.starts_with("state ") && shown.contains(" · session 0 B · ") && shown.ends_with(" · version 0"),
        "{shown}"
    );
    // The bar's look is its style sheet's: fixed at the bottom of the window.
    assert_eq!(
        tab.eval::<String>("getComputedStyle(document.querySelector('.bails-debug-bar')).position")
            .await,
        "fixed"
    );
    tab.run(LISTEN_TO_THE_CONSOLE).await;

    tab.click(&by_path("ajax:increment")).await;

    tab.wait_for("document.querySelector('.bails-debug-bar span').textContent.endsWith(' · version 1')")
        .await;
    let logged: Vec<String> = tab.eval("window.logged").await;
    let text = logged.join("\n");
    assert!(
        text.contains("Bails ▸ click of ajax:increment → /?e=ajax:increment.click"),
        "{text}"
    );
    assert!(text.contains("Bails ◂ 200 click of ajax:increment: 1 update"), "{text}");
    // The state token the answer brought, which the page now holds, and the session's request token, are not logged
    // whole.
    for meta in ["bails-state", "bails-token"] {
        let token: String = tab
            .eval(&format!("document.querySelector('meta[name=\"{meta}\"]').content"))
            .await;
        assert!(token.len() > 8, "{meta}: {token}");
        assert!(!text.contains(&token[..5]), "{meta} {token}: {text}");
    }

    tab.click(".bails-debug-bar button[title^=Hide]").await;

    tab.wait_for("document.querySelector('.bails-debug-bar') === null")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_panel_marks_a_row_s_element_and_finds_the_row_of_one_picked() {
    let app = counter::builder(Mode::Development).debug_bar(true).build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("document.querySelector('.bails-debug-bar button[aria-expanded]') !== null")
        .await;

    tab.click(".bails-debug-bar button[aria-expanded]").await;

    let row = ".bails-debug-panel tr[data-path='ajax:increment']";
    tab.wait_for(&format!("document.querySelector(\"{row}\") !== null"))
        .await;
    tab.hover(&format!("{row} td")).await;
    tab.wait_for(
        "document.querySelector('.bails-debug-mark')?.getAttribute('bails:path') === 'ajax:increment' && \
         getComputedStyle(document.querySelector('.bails-debug-mark')).outlineStyle === 'solid'",
    )
    .await;

    // The click that picks an element is not the page's: the counter stays as it is.
    tab.click(".bails-debug-panel button[title^=Pick]").await;
    tab.click_through(&by_path("ajax:increment")).await;
    tab.wait_for("document.activeElement?.closest('tr')?.dataset.path === 'ajax:increment'")
        .await;
    assert!(
        tab.text(".bails-debug-bar span").await.ends_with(" · version 0"),
        "the page heard the click"
    );

    // An event's answer puts what it rendered in the tree; the open panel would cover the button.
    tab.click(".bails-debug-bar button[aria-expanded]").await;
    tab.click(&by_path("ajax:increment")).await;
    tab.wait_for("document.querySelector('.bails-debug-bar span').textContent.endsWith(' · version 1')")
        .await;
    tab.click(".bails-debug-bar button[aria-expanded]").await;
    let latest: usize = tab
        .eval("document.querySelectorAll('.bails-debug-latest').length")
        .await;
    let all: usize = tab
        .eval("document.querySelectorAll('.bails-debug-panel tbody tr').length")
        .await;
    assert!(latest > 0 && latest < all, "{latest} of {all}");
    browser.close().await;
}
