//! The resumable uploader of Advanced Widgets (#66) in a browser, on the album example: a photo goes to the server in
//! pieces over tus, pauses in the middle of a piece, and resumes where the server says it got, not from its start; a
//! file that is no image is refused with the field's text; and the form saves the photo, which the album keeps.

use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Server, Tab, by_id, eventually};
#[allow(deprecated)]
use chromiumoxide::cdp::browser_protocol::network::EmulateNetworkConditionsParams;
use chromiumoxide::cdp::browser_protocol::network::{
    EmulateNetworkConditionsByRuleParams, EnableParams, NetworkConditions,
};
use http::Method;

/// The first bytes of a PNG image.
const PNG: [u8; 16] = *b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

/// The selector of the album's upload field `field`.
fn field(field: &str) -> String {
    by_id(&format!("bails-page:form:{field}"))
}

/// Chooses a file named `name` of `size` bytes that start with `head` in the file input of the upload field `name`,
/// as the user does in the file dialog.
async fn choose(tab: &Tab, of: &str, name: &str, head: &[u8], size: usize) {
    tab.run(&format!(
        "(() => {{
            const input = document.querySelector('{} input[type=\"file\"]');
            const bytes = new Uint8Array({size});
            bytes.set({head:?});
            const files = new DataTransfer();
            files.items.add(new File([bytes], '{name}', {{ type: 'image/png' }}));
            input.files = files.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()",
        field(of).replace('\'', "\\'")
    ))
    .await;
}

/// Lets the browser send `bytes` a second at most, or as many as it can for `None`: by rule, or as a Chrome older than
/// those rules does.
pub(crate) async fn throttle(tab: &Tab, bytes: Option<f64>) {
    let page = tab.page();
    page.execute(EnableParams::default()).await.expect("the network domain");
    let upload = bytes.unwrap_or(-1.0);
    let every_request = NetworkConditions::new("", 0.0, -1.0, upload);
    if page
        .execute(EmulateNetworkConditionsByRuleParams::new(false, vec![every_request]))
        .await
        .is_err()
    {
        #[allow(deprecated)]
        let conditions = EmulateNetworkConditionsParams::new(false, 0.0, -1.0, upload);
        page.execute(conditions).await.expect("the network's conditions");
    }
}

/// The offset `headers` tell, in `Upload-Offset`.
fn offset(headers: &http::HeaderMap) -> Option<u64> {
    headers.get("upload-offset")?.to_str().ok()?.parse().ok()
}

/// The requests about uploads among `exchanges`: each one's method, the offset it sent, and the one its answer told.
fn uploads(exchanges: &[Exchange]) -> Vec<(Method, Option<u64>, Option<u64>)> {
    exchanges
        .iter()
        .filter(|exchange| exchange.uri.starts_with("/uploads"))
        .map(|exchange| {
            let (sent, told) = (offset(&exchange.headers), offset(&exchange.answered_headers));
            (exchange.method.clone(), sent, told)
        })
        .collect()
}

/// The JavaScript expression of the text of the album's upload field `of`.
fn text_of(of: &str) -> String {
    format!(
        "document.querySelector('{}').textContent",
        field(of).replace('\'', "\\'")
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_photo_goes_in_pieces_pauses_resumes_where_it_stopped_and_the_album_keeps_it() {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-browser-album-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    let app = album::app(Mode::Development, &folder).expect("the album's folders");
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("document.querySelectorAll('.antilia-resumable-upload').length === 2")
        .await;

    // A photo of six pieces, sent slowly enough to pause it in the middle of one, once the server holds the first: the
    // server keeps no piece the pause breaks off, so before then there is nothing to resume from.
    let size = 6 * album::PIECE as usize - 100;
    throttle(&tab, Some(400_000.0)).await;
    choose(&tab, "photos", "harbour.png", &PNG, size).await;
    eventually(
        "the server holding the first piece",
        || async {
            let held = uploads(&server.exchanges())
                .iter()
                .any(|(method, _, told)| method == Method::PATCH && told.is_some_and(|told| told >= album::PIECE));
            held.then_some(())
        },
        || format!("the uploads were {:?}", uploads(&server.exchanges())),
    )
    .await;
    let before = server.exchanges().len();
    tab.click(&format!("{} button[aria-label=\"Pause harbour.png\"]", field("photos")))
        .await;
    tab.wait_for(&format!("{}.includes('Paused at')", text_of("photos")))
        .await;
    // The pause asks how far the upload got too, to show it: what comes after its answer is the resume's.
    eventually(
        "the pause asking how far the upload got",
        || async {
            let asked = uploads(&server.exchanges()[before..])
                .iter()
                .any(|(method, _, told)| method == Method::HEAD && told.is_some());
            asked.then_some(())
        },
        || format!("the uploads were {:?}", uploads(&server.exchanges())),
    )
    .await;
    let paused = server.exchanges().len();

    // It resumes where the server says it got.
    throttle(&tab, None).await;
    tab.click(&format!(
        "{} button[aria-label=\"Resume harbour.png\"]",
        field("photos")
    ))
    .await;
    let kept = format!(
        "document.querySelectorAll('{} input[type=\"hidden\"][name=\"photos\"]')",
        field("photos").replace('\'', "\\'")
    );
    tab.wait_for(&format!("{kept}.length === 1")).await;
    let id: String = tab.eval(&format!("{kept}[0].value")).await;
    assert_eq!(id.len(), 32, "{id}");
    // On resuming, the uploader asks how far the upload got, and sends its next piece from there, past the start. A
    // piece the pause broke off may be logged as it fails, after the pause.
    let log = uploads(&server.exchanges()[paused..]);
    let asked = log
        .iter()
        .position(|(method, ..)| method == Method::HEAD)
        .unwrap_or_else(|| panic!("on resuming, the uploader asks how far the upload got: {log:?}"));
    let (_, _, Some(got)) = log[asked] else {
        panic!("the server tells how far the upload got: {log:?}")
    };
    assert!(got >= album::PIECE, "the server holds the first piece: {log:?}");
    assert_eq!(
        log.get(asked + 1).map(|(method, sent, _)| (method.clone(), *sent)),
        Some((Method::PATCH, Some(got))),
        "it goes on from the {got} bytes the server holds: {log:?}"
    );

    // A file named as an image, whose content is none, is refused with the field's text.
    choose(&tab, "photos", "holiday.png", b"Only words, named as an image.", 300).await;
    tab.wait_for(&format!(
        "{}.includes('The file is not of a type this field takes.')",
        text_of("photos")
    ))
    .await;

    // The form saves the photo finished, which the album keeps.
    tab.type_into(&by_id("bails-page:form:title"), "Summer").await;
    tab.click(&by_id("bails-page:form:save")).await;
    tab.wait_for("document.getElementById('bails-page:kept').textContent.includes('harbour.png')")
        .await;
    assert_eq!(
        tab.text(&by_id("bails-page:kept")).await.trim(),
        "Summer: harbour.png (image/png, 1.5 MB)"
    );
    let photo = std::fs::read(folder.join("album").join(&id)).expect("the album keeps the photo");
    assert_eq!(photo.len(), size);
    assert!(photo.starts_with(&PNG));

    browser.close().await;
    let _ = std::fs::remove_dir_all(&folder);
}
