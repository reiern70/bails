//! The looks of Advanced Widgets (#99) on the examples' pages: a page whose `<body>` or `<html>` is under a look, as
//! the bar on top of the examples puts it (#222), takes the look's background and text, and its canvas the look's
//! scheme, light in a light browser and dark all over in a dark one; and the look a page chose paints it whatever the
//! browser prefers.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, eventually};
use chromiumoxide::cdp::browser_protocol::emulation::{MediaFeature, SetEmulatedMediaParams};

/// The JavaScript expression of what the test reads of the page: its `<body>`'s background, or its root's when the
/// body has none, which the browser then paints the canvas with; the `<body>`'s text color; and the color scheme the
/// browser draws the canvas and the scroll bars in: its root's, or, when the root takes both, `light dark`, the one the
/// browser prefers.
const COLORS: &str = "(() => { \
     const body = getComputedStyle(document.body), root = getComputedStyle(document.documentElement); \
     const background = body.backgroundColor === 'rgba(0, 0, 0, 0)' ? root.backgroundColor : body.backgroundColor; \
     const scheme = root.colorScheme === 'light dark' \
         ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : root.colorScheme; \
     return [background, body.color, scheme]; })()";

/// The light look's background around the content and text, `--antilia-theme-page` and `--antilia-theme-text`.
const LIGHT: [&str; 2] = ["rgb(244, 242, 242)", "rgb(43, 29, 18)"];

/// The dark look's.
const DARK: [&str; 2] = ["rgb(20, 24, 30)", "rgb(230, 234, 240)"];

/// Makes the browser prefer the color scheme `scheme`, `light` or `dark`, as its user's system does.
async fn prefer(tab: &Tab, scheme: &str) {
    let params = SetEmulatedMediaParams::builder()
        .feature(MediaFeature::new("prefers-color-scheme", scheme))
        .build();
    tab.page()
        .execute(params)
        .await
        .expect("the browser prefers the scheme");
}

/// Waits until the page of `example` has the colors `colors` and its root the scheme `scheme`.
async fn paints(tab: &Tab, example: &str, colors: [&str; 2], scheme: &str) {
    let expected = [colors[0], colors[1], scheme].map(String::from);
    let last = Mutex::new(Vec::new());
    eventually(
        &format!("the page of {example} in {expected:?}"),
        || async {
            let read = tab.eval::<Vec<String>>(COLORS).await;
            let done = read == expected;
            *last.lock().unwrap() = read;
            done.then_some(())
        },
        || format!("it was {:?}", last.lock().unwrap()),
    )
    .await;
}

/// A folder of its own for the album's files.
fn folder() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-browser-looks-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn every_example_with_widgets_is_light_in_a_light_browser_and_dark_all_over_in_a_dark_one() {
    let folder = folder();
    let examples = [
        ("people", people::app(Mode::Development)),
        ("contacts", contacts::app(Mode::Development)),
        ("booking", booking::app(Mode::Development)),
        ("account", account::app(Mode::Development)),
        (
            "album",
            album::app(Mode::Development, &folder).expect("the album's folders"),
        ),
        ("coupons", coupons::app(Mode::Development)),
        ("notes", notes::app(Mode::Development)),
    ];
    let browser = Browser::launch().await;
    for (example, app) in examples {
        let server = Server::start(Router::new().bails(app)).await;
        let tab = browser.open(&server.url("/")).await;

        // Each page is under the browser's look, with nothing of its own for its background and its text.
        prefer(&tab, "light").await;
        paints(&tab, example, LIGHT, "light").await;
        prefer(&tab, "dark").await;
        paints(&tab, example, DARK, "dark").await;
        prefer(&tab, "light").await;
        paints(&tab, example, LIGHT, "light").await;
    }
    browser.close().await;
    let _ = std::fs::remove_dir_all(&folder);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_look_a_page_chose_paints_it_whatever_the_browser_prefers() {
    let server = Server::start(Router::new().bails(coupons::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;

    // The dark look in a light browser, by Ajax.
    prefer(&tab, "light").await;
    tab.click(&by_id("bails-page:dark")).await;
    paints(&tab, "coupons", DARK, "dark").await;

    // The light look in a dark browser.
    prefer(&tab, "dark").await;
    tab.click(&by_id("bails-page:light")).await;
    paints(&tab, "coupons", LIGHT, "light").await;
    browser.close().await;
}
