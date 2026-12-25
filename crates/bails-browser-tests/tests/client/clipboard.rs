//! The copy buttons rendered on the server (#229) in a browser: a click copies a button's text and a double click a
//! cell's, read as they are clicked; where `navigator.clipboard` cannot write, a hidden `<textarea>` copies it and the
//! focus comes back; the page's status is there before the first copy; without scripts the buttons are hidden. The
//! page a copy leaves is the `copied` state of the contract of `@antilia/rendered` (#400).

use antilia_widgets::{Clipboard, ClipboardOptions, CopyOn, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{App, Component, ComponentExt, Handle, Link, Mode, Page, PageContext, Result, Texts, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

use crate::markup_contract;

const COPY: Handle = Handle::new();

#[template("clipboard_page.html")]
struct CopyView;

#[derive(Serialize, Deserialize)]
struct Codes {
    order: String,
    cell: String,
}

struct CopyPage;

impl Page for CopyPage {
    type Params = ();
    type State = Codes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Codes> {
        Ok(Codes {
            order: "A-1".into(),
            cell: "B-2 \"<&>'".into(),
        })
    }

    fn build(_codes: &Codes) -> Box<dyn Component<Codes>> {
        Box::new(CopyView {
            copy: Clipboard::copying(|codes: &Codes| codes.order.clone()).handle(COPY),
            cell: Clipboard::new(|codes: &Codes| ClipboardOptions::new(codes.cell.clone()).on(CopyOn::DoubleClick)),
            other: Clipboard::new(|_: &Codes| ClipboardOptions::new("C-3").copied("Copiado")),
            renumber: Link::new(|codes: &mut Codes, cx| {
                codes.order = "A-2".into();
                cx.add(&COPY);
            }),
            share: Link::new(|codes: &mut Codes, cx| Clipboard::copy(cx, format!("{} shared", codes.cell))),
        })
    }
}

async fn serve() -> Server {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<CopyPage>("/copy")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// The page, its clipboard standing in for the system's, which a headless browser may refuse to write.
async fn page() -> (Server, Browser, Tab) {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/copy")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.run(
        "Object.defineProperty(navigator.clipboard, 'writeText', \
         { configurable: true, value: async (text) => void (window.copied ??= []).push(text) })",
    )
    .await;
    (server, browser, tab)
}

/// What the page's clipboard got, in order.
const COPIED: &str = "window.copied ?? []";

/// Waits until the clipboard got `count` texts.
async fn copied(tab: &Tab, count: usize) -> Vec<String> {
    tab.wait_for(&format!("({COPIED}).length === {count}")).await;
    tab.eval(COPIED).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_click_copies_a_button_and_a_double_click_a_cell_and_the_status_tells_it() {
    let (_server, browser, tab) = page().await;

    // The status is in the page before the first copy, so that a screen reader hears that one too.
    assert_eq!(
        tab.eval::<String>(
            "(() => { const s = document.getElementById('antilia-clipboard-status'); \
             return s ? `${s.parentElement.tagName} ${s.getAttribute('role')} ${s.className} [${s.textContent}]` : 'none'; })()"
        )
        .await,
        "BODY status antilia-clipboard-status []"
    );

    tab.click(&by_path("copy")).await;
    assert_eq!(copied(&tab, 1).await, ["A-1"]);
    tab.wait_for("byPath('copy').querySelector(':scope > .antilia-clipboard-copied') !== null")
        .await;
    assert!(
        tab.eval::<bool>("byPath('copy').classList.contains('antilia-clipboard-host')")
            .await
    );
    assert_eq!(
        tab.eval::<String>("document.getElementById('antilia-clipboard-status').textContent")
            .await,
        "Copied"
    );
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    assert_eq!(
        markup_contract::check(
            &markup_contract::contract("clipboard"),
            "copied",
            "copied.html",
            &html,
            "#bails-copy"
        ),
        Vec::<String>::new(),
        "{html}"
    );

    // A click on the cell copies nothing; a double click copies it, and leaves nothing selected.
    tab.click(&by_path("cell")).await;
    tab.double_click(&by_path("cell")).await;
    assert_eq!(copied(&tab, 2).await, ["A-1", "B-2 \"<&>'"]);
    assert_eq!(tab.eval::<String>("String(window.getSelection())").await, "");

    // Each says its own words.
    tab.click(&by_path("other")).await;
    assert_eq!(copied(&tab, 3).await, ["A-1", "B-2 \"<&>'", "C-3"]);
    tab.wait_for("document.getElementById('antilia-clipboard-status').textContent === 'Copiado'")
        .await;

    // The mark goes after a while, with the classes it brought; the template stays.
    tab.wait_for(
        "document.querySelectorAll('.antilia-clipboard-host').length === 0 && \
         document.querySelectorAll('body .antilia-clipboard-copied').length === 0",
    )
    .await;
    assert_eq!(
        tab.eval::<usize>("byPath('copy').querySelectorAll(':scope > template').length")
            .await,
        1
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_text_is_read_as_the_button_is_clicked_so_an_update_copies_the_new_one() {
    let (_server, browser, tab) = page().await;

    tab.click(&by_path("renumber")).await;
    tab.wait_for("byPath('copy').getAttribute('data-antilia-copy') === 'A-2'")
        .await;
    tab.click(&by_path("copy")).await;
    assert_eq!(copied(&tab, 1).await, ["A-2"]);
    tab.wait_for("byPath('copy').querySelector(':scope > .antilia-clipboard-copied') !== null")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_answer_copies_a_text_the_server_makes_without_a_check_mark() {
    let (_server, browser, tab) = page().await;

    tab.click(&by_path("share")).await;
    assert_eq!(copied(&tab, 1).await, ["B-2 \"<&>' shared"]);
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('body .antilia-clipboard-copied').length")
            .await,
        0
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn where_the_clipboard_cannot_write_a_hidden_textarea_copies_and_the_focus_comes_back() {
    let (_server, browser, tab) = page().await;
    // No navigator.clipboard.writeText, as on a page not served securely; the command copies what is selected.
    tab.run(
        "Object.defineProperty(navigator.clipboard, 'writeText', { configurable: true, value: undefined }); \
         document.execCommand = (command) => { \
           const buffer = document.activeElement; \
           (window.copied ??= []).push(`${command} ${buffer.tagName} ${buffer.className} ${buffer.readOnly} \
             ${buffer.value.slice(buffer.selectionStart, buffer.selectionEnd)}`); \
           return true; \
         }",
    )
    .await;

    tab.click(&by_path("copy")).await;
    assert_eq!(
        copied(&tab, 1).await,
        ["copy TEXTAREA antilia-clipboard-buffer true A-1"]
    );
    tab.wait_for("byPath('copy').querySelector(':scope > .antilia-clipboard-copied') !== null")
        .await;
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('textarea').length").await,
        0
    );
    assert!(tab.eval::<bool>("document.activeElement === byPath('copy')").await);

    // A browser that refuses to write is taken the same way.
    tab.run(
        "Object.defineProperty(navigator.clipboard, 'writeText', \
         { configurable: true, value: async () => { throw new DOMException('refused', 'NotAllowedError'); } })",
    )
    .await;
    tab.click(&by_path("other")).await;
    assert_eq!(
        copied(&tab, 2).await,
        [
            "copy TEXTAREA antilia-clipboard-buffer true A-1",
            "copy TEXTAREA antilia-clipboard-buffer true C-3"
        ]
    );
    assert!(tab.eval::<bool>("document.activeElement === byPath('other')").await);

    // Where nothing copies, no mark shows.
    tab.run("document.execCommand = () => false").await;
    tab.wait_for("document.querySelectorAll('.antilia-clipboard-host').length === 0")
        .await;
    tab.click(&by_path("copy")).await;
    tab.run("window.waited = false; setTimeout(() => { window.waited = true; }, 300)")
        .await;
    tab.wait_for("window.waited").await;
    assert!(
        tab.eval::<bool>("byPath('copy').querySelector(':scope > .antilia-clipboard-copied') === null")
            .await
    );
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('textarea').length").await,
        0
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_buttons_are_hidden_and_a_cell_copied_by_a_double_click_shown() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/copy")).await;

    for (path, display) in [("copy", "none"), ("cell", "table-cell"), ("other", "none")] {
        assert_eq!(
            tab.eval::<String>(&format!(
                "getComputedStyle(document.querySelector({:?})).display",
                by_path(path)
            ))
            .await,
            display,
            "{path}"
        );
    }
    browser.close().await;
}
