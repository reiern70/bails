//! The resumable uploader of Advanced Widgets (#66), written by the server and driven by its module (#229), in a
//! browser, on the album example: a photo goes to the server in pieces over tus, pauses in the middle of a piece, and
//! resumes where the server says it got, not from its start; a file that is no image is refused with the field's text;
//! and the form saves the photo, which the album keeps. The module sends no byte of a file the field refuses, deletes
//! an upload canceled or removed, offers an upload left unfinished again after a reload, to its own session only,
//! waits for the network and asks before going on, tries a piece the server failed again a few times only, takes the
//! files dropped on it, never follows an upload the server places on another site, and keeps its uploads going through
//! the Ajax updates of the page. Without scripts, the file input shows and the form sends its files whole. And the page
//! the module leaves is that of the states of the contract of `@antilia/rendered` (#400).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use antilia_widgets::upload::{DiskStore, FileType, Upload, UploadField, Uploads, UploadsExt, resume_uploads};
use antilia_widgets::{WidgetTextsExt, WidgetsExt};
use axum::Router;
use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use bails::{App, Component, EventContext, Form, Link, Mode, Page, PageContext, Texts, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Server, Tab, by_path, eventually};
use chromiumoxide::cdp::browser_protocol::dom::SetFileInputFilesParams;
#[allow(deprecated)]
use chromiumoxide::cdp::browser_protocol::network::EmulateNetworkConditionsParams;
use chromiumoxide::cdp::browser_protocol::network::{
    ClearBrowserCookiesParams, EmulateNetworkConditionsByRuleParams, EnableParams, NetworkConditions,
};
use http::header::{CONTENT_LENGTH, LOCATION};
use http::{HeaderValue, Method, StatusCode};
use serde::{Deserialize, Serialize};

use crate::markup_contract;

/// The first bytes of a PNG image.
const PNG: [u8; 16] = *b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

/// The tries of a piece the server fails: the first, and the module's tries again.
const TRIES: usize = 7;

/// What the server in front of the album does wrong, when a test asks it to.
#[derive(Default)]
struct Faults {
    /// How many pieces more it answers with `503 Service Unavailable`.
    refused: Mutex<usize>,
    /// Whether it tells the address of a new upload on another site.
    elsewhere: AtomicBool,
}

impl Faults {
    /// Answers the next `pieces` pieces with `503 Service Unavailable`.
    fn refuse(&self, pieces: usize) {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner) = pieces;
    }

    /// Whether to answer this piece with `503 Service Unavailable`, as one of those it was told to.
    fn refused(&self) -> bool {
        let mut left = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        let refused = *left > 0;
        *left = left.saturating_sub(1);
        refused
    }
}

/// `router`, with the `faults` a test asks for.
fn faulty(router: Router, faults: Arc<Faults>) -> Router {
    router.layer(from_fn(move |request: Request, next: Next| {
        let faults = Arc::clone(&faults);
        async move {
            let path = request.uri().path().to_owned();
            let piece = request.method() == Method::PATCH && path.starts_with("/uploads/");
            if piece && faults.refused() {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let start = request.method() == Method::POST && path == "/uploads";
            let mut response: Response = next.run(request).await;
            if start && faults.elsewhere.load(Ordering::SeqCst) {
                let id = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|location| location.to_str().ok())
                    .and_then(|location| location.rsplit('/').next())
                    .unwrap_or_default()
                    .to_owned();
                let elsewhere = HeaderValue::from_str(&format!("https://elsewhere.example/uploads/{id}")).unwrap();
                response.headers_mut().insert(LOCATION, elsewhere);
            }
            response
        }
    }))
}

/// The album in a browser: its folder, the faults of its server, the server and the tab it is open in.
struct Album {
    folder: PathBuf,
    faults: Arc<Faults>,
    server: Server,
    browser: Browser,
    tab: Tab,
}

impl Album {
    /// Opens the album, once its two upload fields are taken over.
    async fn open() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "bails-browser-album-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&folder);
        let app = album::app(Mode::Development, &folder).expect("the album's folders");
        let faults = Arc::new(Faults::default());
        let server = Server::start(faulty(Router::new().bails(app), Arc::clone(&faults))).await;
        let browser = Browser::launch().await;
        let tab = browser.open(&server.url("/")).await;
        taken_over(&tab).await;
        Self {
            folder,
            faults,
            server,
            browser,
            tab,
        }
    }

    /// The requests about uploads so far: each one's method, the offset it sent, and the one its answer told.
    fn uploads(&self) -> Vec<(Method, Option<u64>, Option<u64>)> {
        uploads(&self.server.exchanges())
    }

    /// Waits for the server to hold the first piece of an upload, after the first `after` requests.
    async fn first_piece(&self, after: usize) {
        eventually(
            "the server holding the first piece",
            || async {
                let held = uploads(&self.server.exchanges()[after..])
                    .iter()
                    .any(|(method, _, told)| method == Method::PATCH && told.is_some_and(|told| told >= album::PIECE));
                held.then_some(())
            },
            || format!("the uploads were {:?}", self.uploads()),
        )
        .await;
    }

    /// Waits for the answer to a request about uploads `method`, after the first `after` requests, and gives its
    /// status.
    async fn answered(&self, method: Method, after: usize) -> StatusCode {
        eventually(
            &format!("the server answering a {method}"),
            || async {
                self.server.exchanges()[after..]
                    .iter()
                    .find(|exchange| exchange.method == method && exchange.uri.starts_with("/uploads"))
                    .and_then(|exchange| exchange.status)
            },
            || format!("the uploads were {:?}", self.uploads()),
        )
        .await
    }

    async fn close(self) {
        self.browser.close().await;
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Waits for the module to take the album's two upload fields over.
async fn taken_over(tab: &Tab) {
    tab.wait_for(
        "[...document.querySelectorAll('.antilia-file-picker-native')].filter((input) => input.tabIndex === -1).length \
         === 2",
    )
    .await;
}

/// The selector of the album's upload field `field`.
fn field(field: &str) -> String {
    by_path(&format!("page:form:{field}"))
}

/// The selector of the elements `selector` finds in the album's upload field `of`.
fn within(of: &str, selector: &str) -> String {
    format!("{} {selector}", field(of))
}

/// The JavaScript expression of the first element `selector` finds in the album's upload field `of`.
fn element(of: &str, selector: &str) -> String {
    format!("document.querySelector({:?})", within(of, selector))
}

/// The JavaScript expression of the number of elements `selector` finds in the album's upload field `of`.
fn count(of: &str, selector: &str) -> String {
    format!("document.querySelectorAll({:?}).length", within(of, selector))
}

/// The JavaScript expression of a `DataTransfer` holding `files`, each a name, its size and the bytes it starts with,
/// all made at the same moment: choosing one again is choosing the same file.
fn files(files: &[(&str, &[u8], usize)]) -> String {
    let made: Vec<String> = files
        .iter()
        .map(|(name, head, size)| {
            let kind = if name.ends_with(".txt") {
                "text/plain"
            } else {
                "image/png"
            };
            format!(
                "(() => {{
                    const bytes = new Uint8Array({size});
                    bytes.set({head:?});
                    return new File([bytes], {name:?}, {{ type: {kind:?}, lastModified: 1767225600000 }});
                }})()"
            )
        })
        .collect();
    format!(
        "(() => {{ const files = new DataTransfer(); for (const file of [{}]) files.items.add(file); return files; }})()",
        made.join(", ")
    )
}

/// Whether the page would ask the user before they leave it.
async fn asks_before_leaving(tab: &Tab) -> bool {
    tab.eval("!window.dispatchEvent(new Event('beforeunload', { cancelable: true }))")
        .await
}

/// Chooses `chosen` in the file input of the album's upload field `of`, as the user does in the file dialog.
async fn choose(tab: &Tab, of: &str, chosen: &[(&str, &[u8], usize)]) {
    tab.run(&format!(
        "(() => {{
            const input = {};
            input.files = {}.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()",
        element(of, "input[type=\"file\"]"),
        files(chosen)
    ))
    .await;
}

/// Lets the browser send `bytes` a second at most, or as many as it can for `None`, or nothing while it is `offline`:
/// by rule, or as a Chrome older than those rules does.
async fn network(tab: &Tab, offline: bool, bytes: Option<f64>) {
    let page = tab.page();
    page.execute(EnableParams::default()).await.expect("the network domain");
    let upload = bytes.unwrap_or(-1.0);
    let every_request = NetworkConditions::new("", 0.0, -1.0, upload);
    // Only the older way takes the browser off the network as a whole, `navigator.onLine` too; it is asked first, so
    // the browser goes back on it as well.
    #[allow(deprecated)]
    let conditions = EmulateNetworkConditionsParams::new(offline, 0.0, -1.0, upload);
    let older = page.execute(conditions).await;
    if !offline {
        let by_rule = page
            .execute(EmulateNetworkConditionsByRuleParams::new(false, vec![every_request]))
            .await;
        assert!(older.is_ok() || by_rule.is_ok(), "the network's conditions");
    } else {
        older.expect("the network off");
    }
}

/// Lets the browser send `bytes` a second at most, or as many as it can for `None`.
pub(crate) async fn throttle(tab: &Tab, bytes: Option<f64>) {
    network(tab, false, bytes).await;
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

/// The methods and statuses of the requests about uploads among `exchanges`.
fn statuses(exchanges: &[Exchange]) -> Vec<(Method, Option<u16>)> {
    exchanges
        .iter()
        .filter(|exchange| exchange.uri.starts_with("/uploads"))
        .map(|exchange| (exchange.method.clone(), exchange.status.map(|status| status.as_u16())))
        .collect()
}

/// The JavaScript expression of the text of the album's upload field `of`.
fn text_of(of: &str) -> String {
    format!("byPath('page:form:{of}').textContent")
}

/// The JavaScript expression of the uploads the form of the album's upload field `of` sends.
fn kept(of: &str) -> String {
    format!(
        "document.querySelectorAll({:?})",
        within(of, &format!("input[type=\"hidden\"][name=\"{of}\"]"))
    )
}

/// The JavaScript expression of the uploads the album's upload field `of` remembers in the browser.
fn remembered(of: &str) -> String {
    format!(
        "Object.entries(localStorage).filter(([key]) => key.startsWith('antilia-upload:') && \
         key.endsWith('|page:form:{of}')).flatMap(([, value]) => JSON.parse(value))"
    )
}

/// The photo the album keeps in `folder` under `id`.
fn photo(folder: &Path, id: &str) -> Vec<u8> {
    std::fs::read(folder.join("album").join(id)).expect("the album keeps the photo")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_photo_goes_in_pieces_pauses_resumes_where_it_stopped_and_the_album_keeps_it() {
    let album = Album::open().await;
    let tab = &album.tab;

    // A photo of six pieces, sent slowly enough to pause it in the middle of one, once the server holds the first: the
    // server keeps no piece the pause breaks off, so before then there is nothing to resume from.
    let size = 6 * album::PIECE as usize - 100;
    throttle(tab, Some(400_000.0)).await;
    choose(tab, "photos", &[("harbour.png", &PNG, size)]).await;
    album.first_piece(0).await;
    let before = album.server.exchanges().len();
    tab.click(&within("photos", "button[aria-label=\"Pause harbour.png\"]"))
        .await;
    tab.wait_for(&format!("{}.includes('Paused at')", text_of("photos")))
        .await;
    // The pause asks how far the upload got too, to show it: what comes after its answer is the resume's.
    album.answered(Method::HEAD, before).await;
    let paused = album.server.exchanges().len();

    // It resumes where the server says it got.
    throttle(tab, None).await;
    tab.click(&within("photos", "button[aria-label=\"Resume harbour.png\"]"))
        .await;
    tab.wait_for(&format!("{}.length === 1", kept("photos"))).await;
    let id: String = tab.eval(&format!("{}[0].value", kept("photos"))).await;
    assert_eq!(id.len(), 32, "{id}");
    // On resuming, the uploader asks how far the upload got, and sends its next piece from there, past the start. A
    // piece the pause broke off may be logged as it fails, after the pause.
    let log = uploads(&album.server.exchanges()[paused..]);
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
    choose(
        tab,
        "photos",
        &[("holiday.png", b"Only words, named as an image.", 300)],
    )
    .await;
    tab.wait_for(&format!(
        "{}.includes('The file is not of a type this field takes.')",
        text_of("photos")
    ))
    .await;

    // The form saves the photo finished, which the album keeps.
    tab.type_into(&by_path("page:form:title"), "Summer").await;
    tab.click(&by_path("page:form:save")).await;
    tab.wait_for("byPath('page:kept').textContent.includes('harbour.png')")
        .await;
    assert_eq!(
        tab.text(&by_path("page:kept")).await.trim(),
        "Summer: harbour.png (image/png, 1.5 MB)"
    );
    let kept = photo(&album.folder, &id);
    assert_eq!(kept.len(), size);
    assert!(kept.starts_with(&PNG));
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn files_the_field_refuses_send_no_byte_and_names_show_as_they_are() {
    let album = Album::open().await;
    let tab = &album.tab;

    // A photo larger than the field takes fails before a byte goes; a file of a type it does not take is not listed.
    choose(tab, "photos", &[("huge.png", &PNG, album::PHOTO_SIZE as usize + 1)]).await;
    tab.wait_for(&format!(
        "{0}?.classList.contains('antilia-resumable-upload-item-failed') && {0}.textContent.includes('the most for a \
         file')",
        element("photos", "li.antilia-resumable-upload-item")
    ))
    .await;
    choose(tab, "notes", &[("photo.png", &PNG, 100)]).await;
    tab.wait_for(&format!(
        "{0}.textContent === 'Not accepted: photo.png' && !{0}.hidden",
        element("notes", ".antilia-file-picker-error")
    ))
    .await;
    assert_eq!(
        tab.eval::<usize>(&count("notes", "li.antilia-resumable-upload-item"))
            .await,
        0
    );
    assert_eq!(album.uploads(), [], "no byte of a file refused goes");

    // Of five photos, the field takes the four it holds; the fifth fails before a byte goes. The names, which look
    // like the texts' placeholders or like markup, show as they are.
    let names = [
        "{1} of {0}.png",
        "<img src=x onerror=alert(1)>.png",
        "c.png",
        "d.png",
        "e.png",
    ];
    let chosen: Vec<(&str, &[u8], usize)> = names.iter().map(|name| (*name, &PNG[..], 100)).collect();
    choose(tab, "photos", &chosen).await;
    tab.wait_for(&format!("{}.length === 4", kept("photos"))).await;
    let starts = album
        .uploads()
        .iter()
        .filter(|(method, ..)| method == Method::POST)
        .count();
    assert_eq!(starts, 4, "{:?}", album.uploads());
    let shown: Vec<String> = tab
        .eval(&format!(
            "[...document.querySelectorAll({:?})].map((name) => name.textContent)",
            within("photos", ".antilia-resumable-upload-name")
        ))
        .await;
    assert_eq!(shown[1..], names, "the names as text, after the photo too large");
    assert_eq!(
        tab.eval::<String>(&format!(
            "[...document.querySelectorAll({:?})].at(-1).textContent",
            within("photos", ".antilia-upload-status")
        ))
        .await,
        "4 files at most: take one out first."
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-label')",
            element("photos", "li[data-upload-id] .antilia-resumable-upload-stop")
        ))
        .await,
        "Remove {1} of {0}.png from the list"
    );
    assert_eq!(
        tab.eval::<usize>(&count("photos", "img")).await,
        0,
        "no markup comes of a name"
    );
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_upload_canceled_or_removed_is_deleted_on_the_server() {
    let album = Album::open().await;
    let tab = &album.tab;

    // An upload canceled while it goes is deleted, and stays listed as canceled.
    throttle(tab, Some(400_000.0)).await;
    choose(tab, "photos", &[("harbour.png", &PNG, 6 * album::PIECE as usize)]).await;
    album.first_piece(0).await;
    let before = album.server.exchanges().len();
    tab.click(&within("photos", "button[aria-label=\"Cancel harbour.png\"]"))
        .await;
    assert_eq!(album.answered(Method::DELETE, before).await, StatusCode::NO_CONTENT);
    tab.wait_for(&format!("{}.includes('Canceled')", text_of("photos")))
        .await;

    // One finished is deleted as it is removed, with the hidden input that sent it.
    throttle(tab, None).await;
    choose(tab, "photos", &[("beach.png", &PNG, 100)]).await;
    tab.wait_for(&format!("{}.length === 1", kept("photos"))).await;
    let before = album.server.exchanges().len();
    tab.click(&within(
        "photos",
        "button[aria-label=\"Remove beach.png from the list\"]",
    ))
    .await;
    assert_eq!(album.answered(Method::DELETE, before).await, StatusCode::NO_CONTENT);
    tab.wait_for(&format!(
        "{}.length === 0 && !{}.textContent.includes('beach.png')",
        kept("photos"),
        element("photos", ".antilia-resumable-upload-list")
    ))
    .await;

    // The canceled one goes from the list without another request.
    let before = album.server.exchanges().len();
    tab.click(&within(
        "photos",
        "button[aria-label=\"Remove harbour.png from the list\"]",
    ))
    .await;
    tab.wait_for(&format!(
        "{}.hidden",
        element("photos", ".antilia-resumable-upload-list")
    ))
    .await;
    assert_eq!(uploads(&album.server.exchanges()[before..]), []);
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_upload_left_unfinished_is_offered_again_after_a_reload_and_goes_on_where_it_stopped() {
    let album = Album::open().await;
    let tab = &album.tab;
    let size = 6 * album::PIECE as usize;
    throttle(tab, Some(400_000.0)).await;
    choose(tab, "photos", &[("harbour.png", &PNG, size)]).await;
    album.first_piece(0).await;
    assert!(asks_before_leaving(tab).await, "the page asks while a file is sent");

    // The browser keeps its address, the file's name, size, type and date, and when it expires: never the grant, nor
    // the request token.
    let entries: Vec<serde_json::Value> = tab.eval(&remembered("photos")).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let mut keys: Vec<&str> = entries[0].as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["expires", "modified", "name", "size", "type", "url"]);
    let url = entries[0]["url"].as_str().unwrap().to_owned();
    assert!(url.starts_with(&album.server.url("/uploads/")), "{url}");
    let stored: String = tab.eval("JSON.stringify(Object.entries(localStorage))").await;
    let grant: String = tab
        .eval(&format!("{}.value", element("photos", "input[name=\"photos.grant\"]")))
        .await;
    let token: String = tab
        .eval("document.querySelector('meta[name=\"bails-token\"]').content")
        .await;
    assert!(!stored.contains(&grant) && !stored.contains(&token), "{stored}");

    // After a reload, the field asks the server how far it got, and offers to continue it with its file. The reload
    // breaks off the piece going: only the sending is slow, so the page loads as fast as ever.
    let before = album.server.exchanges().len();
    tab.reload().await;
    let question = element("photos", ".antilia-resumable-upload-question");
    tab.wait_for(&format!(
        "{question} && !{question}.hidden && {question}.textContent.includes('Uploads you started earlier did not \
         end.')"
    ))
    .await;
    taken_over(tab).await;
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-label')",
            element("photos", ".antilia-resumable-upload-play")
        ))
        .await,
        "Continue harbour.png: choose it again"
    );
    let text = tab.eval::<String>(&text_of("photos")).await;
    assert!(text.contains("Stopped at"), "{text}");

    // The same file, chosen again, goes on where the server got, and the question goes.
    throttle(tab, None).await;
    choose(tab, "photos", &[("harbour.png", &PNG, size)]).await;
    tab.wait_for(&format!("{}.length === 1", kept("photos"))).await;
    assert!(tab.eval::<bool>(&format!("{question}.hidden")).await);
    assert!(!asks_before_leaving(tab).await, "nothing is sent any more");
    let log = uploads(&album.server.exchanges()[before..]);
    assert!(
        !log.iter().any(|(method, ..)| method == Method::POST),
        "no upload starts anew: {log:?}"
    );
    let first = log
        .iter()
        .find(|(method, ..)| method == Method::PATCH)
        .unwrap_or_else(|| panic!("it goes on: {log:?}"));
    assert!(first.1.is_some_and(|sent| sent >= album::PIECE), "{log:?}");
    let id: String = tab.eval(&format!("{}[0].value", kept("photos"))).await;
    assert_eq!(url.rsplit('/').next(), Some(id.as_str()));
    assert_eq!(
        tab.eval::<Vec<serde_json::Value>>(&remembered("photos")).await,
        Vec::<serde_json::Value>::new()
    );
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_upload_left_unfinished_can_be_discarded_and_another_session_never_sees_it() {
    let album = Album::open().await;
    let tab = &album.tab;
    let size = 6 * album::PIECE as usize;
    let question = element("photos", ".antilia-resumable-upload-question");

    // Discarded after a reload, it is deleted, and the browser forgets it.
    throttle(tab, Some(400_000.0)).await;
    choose(tab, "photos", &[("harbour.png", &PNG, size)]).await;
    album.first_piece(0).await;
    tab.reload().await;
    tab.wait_for(&format!("{question} && !{question}.hidden")).await;
    let before = album.server.exchanges().len();
    tab.click(&within("photos", ".antilia-resumable-upload-question-cancel"))
        .await;
    assert_eq!(album.answered(Method::DELETE, before).await, StatusCode::NO_CONTENT);
    tab.wait_for(&format!(
        "{question}.hidden && {}.hidden",
        element("photos", ".antilia-resumable-upload-list")
    ))
    .await;
    assert_eq!(tab.eval::<usize>(&format!("{}.length", remembered("photos"))).await, 0);

    // One the browser remembers from a session that ended, as after a logout on a shared browser: the server tells the
    // new session it has no such upload, so the field shows nothing of it, and forgets it.
    throttle(tab, Some(400_000.0)).await;
    let before = album.server.exchanges().len();
    choose(tab, "photos", &[("private.png", &PNG, size)]).await;
    album.first_piece(before).await;
    tab.page()
        .execute(ClearBrowserCookiesParams::default())
        .await
        .expect("the cookies cleared");
    let before = album.server.exchanges().len();
    tab.reload_when_asked().await;
    assert_eq!(album.answered(Method::HEAD, before).await, StatusCode::NOT_FOUND);
    taken_over(tab).await;
    tab.wait_for(&format!("{}.length === 0", remembered("photos"))).await;
    assert!(tab.eval::<bool>(&format!("{question}.hidden")).await);
    assert!(!tab.eval::<String>(&text_of("photos")).await.contains("private.png"));
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_upload_waits_for_the_network_and_goes_on_once_the_user_says_so() {
    let album = Album::open().await;
    let tab = &album.tab;
    throttle(tab, Some(400_000.0)).await;
    choose(tab, "photos", &[("harbour.png", &PNG, 6 * album::PIECE as usize)]).await;
    album.first_piece(0).await;

    network(tab, true, None).await;
    tab.wait_for(&format!("{}.includes('Connection lost at')", text_of("photos")))
        .await;
    let question = element("photos", ".antilia-resumable-upload-question");
    network(tab, false, None).await;
    tab.wait_for(&format!(
        "!{question}.hidden && {question}.textContent.includes('The connection is back. Resume the uploads?')"
    ))
    .await;
    // Each answer has its icon and its label.
    for answer in ["resume", "cancel"] {
        let button = element("photos", &format!(".antilia-resumable-upload-question-{answer}"));
        assert!(
            tab.eval::<bool>(&format!(
                "{button}.querySelector('svg') !== null && {button}.textContent.trim() !== ''"
            ))
            .await,
            "{answer}"
        );
    }
    tab.click(&within("photos", ".antilia-resumable-upload-question-resume"))
        .await;
    tab.wait_for(&format!("{}.length === 1 && {question}.hidden", kept("photos")))
        .await;
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_piece_the_server_fails_is_tried_again_a_few_times_then_the_upload_fails() {
    let album = Album::open().await;
    let tab = &album.tab;
    let pieces = |after: usize| -> Vec<Option<u16>> {
        statuses(&album.server.exchanges()[after..])
            .into_iter()
            .filter(|(method, _)| method == Method::PATCH)
            .map(|(_, status)| status)
            .collect()
    };

    // Twice failed, the piece goes the third time.
    album.faults.refuse(2);
    choose(tab, "photos", &[("beach.png", &PNG, 100)]).await;
    tab.wait_for(&format!("{}.length === 1", kept("photos"))).await;
    assert_eq!(pieces(0), [Some(503), Some(503), Some(204)]);

    // Failed for ever, it is tried a few times only, ever later, then fails. The page's clock goes faster, so the
    // test does not wait the minute those tries take.
    tab.run(
        "(() => { const later = window.setTimeout.bind(window); window.setTimeout = (run, wait, ...args) => later(run, \
         Math.min(wait ?? 0, 20), ...args); })()",
    )
    .await;
    album.faults.refuse(usize::MAX);
    let before = album.server.exchanges().len();
    choose(tab, "photos", &[("harbour.png", &PNG, 100)]).await;
    tab.wait_for(&format!(
        "{}.includes('The server refused the upload (503)')",
        text_of("photos")
    ))
    .await;
    assert_eq!(pieces(before), [Some(503); TRIES]);
    tab.run("new Promise((done) => setTimeout(done, 500))").await;
    assert_eq!(pieces(before).len(), TRIES, "nothing more once it failed");
    assert_eq!(
        tab.eval::<usize>(&count("photos", "li.antilia-resumable-upload-item-failed"))
            .await,
        1
    );

    // Once the server takes pieces again, "Resume all" starts the failed upload anew.
    album.faults.refuse(0);
    let resume = element("photos", ".antilia-resumable-upload-resume-all");
    assert!(tab.eval::<bool>(&format!("!{resume}.hidden")).await);
    tab.click(&within("photos", ".antilia-resumable-upload-resume-all"))
        .await;
    tab.wait_for(&format!("{}.length === 2 && {resume}.hidden", kept("photos")))
        .await;
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn files_dropped_on_the_picker_are_uploaded() {
    let album = Album::open().await;
    let tab = &album.tab;
    let zone = element("photos", ".antilia-file-picker-zone");
    let over = format!("{zone}.classList.contains('antilia-file-picker-zone-over')");
    let dropped = files(&[("beach.png", &PNG, 100)]);

    tab.run(&format!(
        "{zone}.dispatchEvent(new DragEvent('dragenter', {{ bubbles: true, cancelable: true, dataTransfer: {dropped} \
         }}))"
    ))
    .await;
    assert!(tab.eval::<bool>(&over).await, "the zone shows the files over it");
    tab.run(&format!(
        "{zone}.dispatchEvent(new DragEvent('drop', {{ bubbles: true, cancelable: true, dataTransfer: {dropped} }}))"
    ))
    .await;
    tab.wait_for(&format!("{}.length === 1", kept("photos"))).await;
    assert!(!tab.eval::<bool>(&over).await);
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_upload_the_server_places_on_another_site_is_never_followed() {
    let album = Album::open().await;
    let tab = &album.tab;
    album.faults.elsewhere.store(true, Ordering::SeqCst);

    choose(tab, "photos", &[("beach.png", &PNG, 100)]).await;
    tab.wait_for(&format!("{}.includes('The upload failed')", text_of("photos")))
        .await;
    assert_eq!(statuses(&album.server.exchanges()), [(Method::POST, Some(201))]);
    assert_eq!(tab.eval::<usize>(&format!("{}.length", remembered("photos"))).await, 0);
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_uploads_go_on_through_the_ajax_updates_of_the_page() {
    let album = Album::open().await;
    let tab = &album.tab;
    throttle(tab, Some(400_000.0)).await;
    choose(tab, "photos", &[("harbour.png", &PNG, 6 * album::PIECE as usize)]).await;
    album.first_piece(0).await;
    let item = element("photos", "li.antilia-resumable-upload-item");
    tab.run(&format!("{item}.dataset.mark = 'going'")).await;
    let marked = format!("{} !== null", element("photos", "li[data-mark=\"going\"]"));

    // The theme updates the page's whole `<body>`: the uploader is left as it is, with its toolbar.
    let ajax = album.server.ajax().len();
    tab.click(&by_path("page:dark")).await;
    album.server.wait_for_ajax(ajax + 1).await;
    tab.wait_for("document.body.className.includes('dark')").await;
    assert!(tab.eval::<bool>(&marked).await, "the upload going is where it was");
    assert!(
        !tab.eval::<bool>(&format!(
            "{}.hidden",
            element("photos", ".antilia-resumable-upload-pause-all")
        ))
        .await,
        "the toolbar stays as the module left it"
    );

    // A refused submit updates the form by Ajax, which draws the uploader anew, with the photo it sent: the one going
    // goes on in it, and the question of the uploads left unfinished is not asked, as the page stayed.
    choose(tab, "photos", &[("beach.png", &PNG, 100)]).await;
    tab.wait_for(&format!("{}.length === 1", kept("photos"))).await;
    let ajax = album.server.ajax().len();
    tab.click(&by_path("page:form:save")).await;
    album.server.wait_for_ajax(ajax + 1).await;
    tab.wait_for(&format!(
        "{0} && {0}.dataset.state === 'done' && {0}.querySelector('.antilia-resumable-upload-name').textContent === \
         'beach.png'",
        element("photos", "li[data-upload-id]")
    ))
    .await;
    assert!(tab.eval::<bool>(&marked).await, "the upload going is in the new list");
    assert!(
        tab.eval::<bool>(&format!(
            "{}.hidden",
            element("photos", ".antilia-resumable-upload-question")
        ))
        .await
    );
    throttle(tab, None).await;
    tab.wait_for(&format!("{}.length === 2", kept("photos"))).await;

    tab.type_into(&by_path("page:form:title"), "Summer").await;
    tab.click(&by_path("page:form:save")).await;
    tab.wait_for("byPath('page:kept').textContent.includes('harbour.png')")
        .await;
    assert!(tab.text(&by_path("page:kept")).await.contains("beach.png"));
    album.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_file_input_shows_and_the_form_sends_the_file_whole() {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-browser-album-plain-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let app = album::app(Mode::Development, &folder).expect("the album's folders");
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/")).await;

    let native = element("photos", "input[type=\"file\"]");
    assert!(
        tab.eval::<f64>(&format!("{native}.getBoundingClientRect().width"))
            .await
            > 1.0
    );
    for hidden in [".antilia-file-picker", ".antilia-resumable-upload-toolbar"] {
        assert_eq!(
            tab.eval::<String>(&format!("getComputedStyle({}).display", element("photos", hidden)))
                .await,
            "none",
            "{hidden}"
        );
    }

    let file = folder.join("harbour.png");
    let mut bytes = PNG.to_vec();
    bytes.resize(3000, 0);
    std::fs::write(&file, &bytes).unwrap();
    let input = tab
        .page()
        .find_element(within("photos", "input[type=\"file\"]"))
        .await
        .expect("the file input");
    let chosen = SetFileInputFilesParams::builder()
        .files(vec![file.to_string_lossy().into_owned()])
        .backend_node_id(input.backend_node_id)
        .build()
        .expect("the files to choose");
    tab.page().execute(chosen).await.expect("the file chosen");
    tab.run(&format!(
        "document.querySelector({:?}).value = 'Summer'",
        by_path("page:form:title")
    ))
    .await;
    tab.run(&format!(
        "document.querySelector({:?}).focus()",
        by_path("page:form:save")
    ))
    .await;
    tab.press("Enter").await;
    tab.wait_for("document.body?.textContent.includes('Summer: harbour.png')")
        .await;
    assert!(
        !server
            .exchanges()
            .iter()
            .any(|exchange| exchange.uri.starts_with("/uploads")),
        "the form sends the file whole"
    );
    browser.close().await;
    let _ = std::fs::remove_dir_all(&folder);
}

/// What the server in front of the contract's page holds back, when a test asks it to.
#[derive(Default)]
struct Holds {
    /// The next request about an upload it holds.
    next: Mutex<Option<Hold>>,
    /// How many it held.
    held: AtomicUsize,
}

/// A request about an upload the server never answers.
#[derive(Clone, Copy)]
enum Hold {
    /// A piece, of which the server takes only its first bytes.
    Piece(usize),
    /// A question how far the upload got.
    Asking,
}

impl Holds {
    /// Holds the next request `hold` stands for.
    fn hold(&self, hold: Hold) {
        *self.next.lock().unwrap_or_else(PoisonError::into_inner) = Some(hold);
    }

    /// The hold for a request `method` about an upload, if the server is to hold it.
    fn of(&self, method: &Method) -> Option<Hold> {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        match (*next, method) {
            (Some(Hold::Piece(_)), &Method::PATCH) | (Some(Hold::Asking), &Method::HEAD) => next.take(),
            _ => None,
        }
    }

    /// Waits until the server holds its `count`th request.
    async fn held(&self, count: usize) {
        eventually(
            &format!("the server holding its request {count}"),
            || async { (self.held.load(Ordering::SeqCst) >= count).then_some(()) },
            || format!("it held {}", self.held.load(Ordering::SeqCst)),
        )
        .await;
    }
}

/// `router`, holding the requests about uploads the test asks for.
fn holding(router: Router, holds: Arc<Holds>) -> Router {
    router.layer(from_fn(move |request: Request, next: Next| {
        let holds = Arc::clone(&holds);
        async move {
            let hold = if request.uri().path().starts_with("/uploads/") {
                holds.of(request.method())
            } else {
                None
            };
            match hold {
                None => return next.run(request).await,
                Some(Hold::Piece(bytes)) if bytes > 0 => {
                    let (mut parts, body) = request.into_parts();
                    let mut piece = axum::body::to_bytes(body, usize::MAX).await.expect("the piece");
                    piece.truncate(bytes);
                    parts.headers.insert(CONTENT_LENGTH, HeaderValue::from(piece.len()));
                    let taken = next
                        .run(Request::from_parts(parts, axum::body::Body::from(piece)))
                        .await;
                    assert!(
                        taken.status().is_success(),
                        "the server takes the piece: {}",
                        taken.status()
                    );
                }
                Some(_) => {}
            }
            holds.held.fetch_add(1, Ordering::SeqCst);
            std::future::pending::<Response>().await
        }
    }))
}

#[derive(Default, Serialize, Deserialize)]
struct Photos {
    photos: Vec<Upload>,
}

#[template("uploads_contract.html")]
struct ContractView;

/// A page whose upload field is that of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Photos;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Photos> {
        Ok(Photos::default())
    }

    fn build(_photos: &Photos) -> Box<dyn Component<Photos>> {
        Box::new(ContractView {
            form: Form::new(contract_view::Form {
                photos: UploadField::new(lens!(Photos => photos))
                    .required()
                    .max_files(2)
                    .leaving_without_asking()
                    .max_size(1000)
                    .types(&[FileType::Png, FileType::Jpeg]),
            }),
        })
    }
}

/// A page whose upload field starts its uploads when asked, with the settings of the contract's fixture `settings`.
struct SettingsPage;

impl Page for SettingsPage {
    type Params = ();
    type State = Photos;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Photos> {
        Ok(Photos::default())
    }

    fn build(_photos: &Photos) -> Box<dyn Component<Photos>> {
        Box::new(ContractView {
            form: Form::new(contract_view::Form {
                photos: UploadField::new(lens!(Photos => photos))
                    .required()
                    .any_number_of_files()
                    .at_once(2)
                    .starting_when_asked()
                    .resuming_without_asking()
                    .forgetting()
                    .not_recalling()
                    .max_size(1000)
                    .types(&[FileType::Png, FileType::Jpeg]),
            }),
        })
    }
}

/// The upload field of the contract's page.
const PHOTOS: &str = "[data-antilia-upload][data-place=\"form:photos\"]";

/// The states the server writes, which antilia-widgets' tests check.
const WRITTEN: [&str; 7] = [
    "written",
    "written-button",
    "settings",
    "offering",
    "holding",
    "disabled",
    "no-script",
];

/// The states whose fixture is not the page the module leaves: a file refused before it was sent, with the buttons that
/// resume it shown (advanced-widgets#315).
const NOT_YET: [&str; 1] = ["failed"];

/// Opens the contract's page in a new tab, once the module took its field over.
async fn photos(browser: &Browser, server: &Server) -> Tab {
    opened(browser, server, "/photos").await
}

/// Opens the page at `path` in a new tab, once the module took its field over.
async fn opened(browser: &Browser, server: &Server, path: &str) -> Tab {
    let tab = browser.open(&server.url(path)).await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.tabIndex === -1",
        format!("{PHOTOS} .antilia-file-picker-native")
    ))
    .await;
    tab
}

/// Chooses `chosen` in the file input of the contract's page.
async fn pick(tab: &Tab, chosen: &[(&str, &[u8], usize)]) {
    tab.run(&format!(
        "(() => {{
            const input = document.querySelector({:?});
            input.files = {}.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()",
        format!("{PHOTOS} input[type=\"file\"]"),
        files(chosen)
    ))
    .await;
}

/// The JavaScript expression of the state of the first upload in the contract's page.
const ITEM_STATE: &str = "document.querySelector('[data-place=\"form:photos\"] li.antilia-resumable-upload-item')\
                          ?.dataset.state";

/// The JavaScript expression of the status of the first upload in the contract's page.
const STATUS: &str = "document.querySelector('[data-place=\"form:photos\"] .antilia-upload-status')?.textContent";

/// What in the tab's field breaks the contract's `state`, with its grant and the values only the server knows,
/// `(rendered, fixture's)`, put as the fixture has them.
async fn broken(tab: &Tab, state: &str, fixed: &[(&str, &str)]) -> Vec<String> {
    let grant: String = tab
        .eval(&format!(
            "document.querySelector({:?}).value",
            format!("{PHOTOS} > input[name$=\".grant\"]")
        ))
        .await;
    let html: String = tab.eval("document.documentElement.outerHTML").await;
    let html = fixed
        .iter()
        .chain([&(grant.as_str(), "grant-of-photos")])
        .fold(html, |html, (rendered, fixture)| html.replace(rendered, fixture));
    markup_contract::check(
        &markup_contract::contract("uploader"),
        state,
        &format!("{state}.html"),
        &html,
        PHOTOS,
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_the_module_leaves_keeps_the_states_of_the_contract_of_advanced_widgets() {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-browser-contract-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let store = Uploads::new(DiskStore::new(&folder).expect("the store's folder"));
    let app = App::builder()
        .mount::<ContractPage>("/photos")
        .mount::<SettingsPage>("/settings")
        .texts(texts)
        .widgets()
        .uploads("/uploads", store)
        .mode(Mode::Development)
        .build();
    let holds = Arc::new(Holds::default());
    let server = Server::start(holding(Router::new().bails(app), Arc::clone(&holds))).await;
    let browser = Browser::launch().await;
    let beach: &[(&str, &[u8], usize)] = &[("beach.png", &PNG, 33)];
    let mut checked = BTreeSet::new();
    let mut keeps = |state: &'static str, problems: Vec<String>| {
        assert_eq!(problems, Vec::<String>::new(), "{state}");
        checked.insert(state);
    };

    // Taken over; a file dragged over the zone; one of a type the field does not take.
    let tab = photos(&browser, &server).await;
    keeps("taken", broken(&tab, "taken", &[]).await);
    let zone = format!(
        "document.querySelector({:?})",
        format!("{PHOTOS} .antilia-file-picker-zone")
    );
    let dragged = files(&[("beach.png", &PNG, 33)]);
    tab.run(&format!(
        "{zone}.dispatchEvent(new DragEvent('dragenter', {{ bubbles: true, cancelable: true, dataTransfer: {dragged} }}))"
    ))
    .await;
    tab.wait_for(&format!("{zone}.classList.contains('antilia-file-picker-zone-over')"))
        .await;
    keeps("over", broken(&tab, "over", &[]).await);
    tab.run(&format!(
        "{zone}.dispatchEvent(new DragEvent('dragleave', {{ bubbles: true, cancelable: true, dataTransfer: {dragged} }}))"
    ))
    .await;
    pick(&tab, &[("notes.txt", b"notes", 5)]).await;
    tab.wait_for(&format!(
        "{zone}.classList.contains('antilia-file-picker-zone-invalid')"
    ))
    .await;
    keeps("rejected", broken(&tab, "rejected", &[]).await);

    // A file larger than the field takes.
    let tab = photos(&browser, &server).await;
    pick(&tab, &[("beach.png", &PNG, 1001)]).await;
    tab.wait_for(&format!("{ITEM_STATE} === 'failed'")).await;

    // Chosen in a field that starts its uploads when asked.
    let tab = opened(&browser, &server, "/settings").await;
    pick(&tab, beach).await;
    tab.wait_for(&format!("{ITEM_STATE} === 'ready'")).await;
    // The fixture's refusal of one file too many is that of a field of two files (advanced-widgets#314).
    let refusal = [(
        "<li data-error=\"antilia-upload-too-many\"></li>",
        "<li data-error=\"antilia-upload-too-many\">2 files at most: take one out first.</li>",
    )];
    keeps("ready", broken(&tab, "ready", &refusal).await);

    // A file the server has whole.
    let tab = photos(&browser, &server).await;
    pick(&tab, beach).await;
    tab.wait_for(&format!("{ITEM_STATE} === 'done'")).await;
    let id: String = tab
        .eval("document.querySelector('[data-place=\"form:photos\"] li[data-upload-id]').dataset.uploadId")
        .await;
    keeps("done", broken(&tab, "done", &[(id.as_str(), "u-1")]).await);

    // Paused once the server holds 16 bytes of it; resumed, while the server is asked how far it got.
    let tab = photos(&browser, &server).await;
    holds.hold(Hold::Piece(16));
    pick(&tab, beach).await;
    holds.held(1).await;
    tab.click(&format!("{PHOTOS} button.antilia-resumable-upload-pause"))
        .await;
    // Paused at once, it shows how far the upload got once the server tells.
    tab.wait_for(&format!(
        "{ITEM_STATE} === 'paused' && {STATUS} === 'Paused at 16 byte of 33 byte'"
    ))
    .await;
    keeps("paused", broken(&tab, "paused", &[]).await);
    holds.hold(Hold::Asking);
    tab.click(&format!("{PHOTOS} button.antilia-resumable-upload-play"))
        .await;
    holds.held(2).await;
    tab.wait_for(&format!("{ITEM_STATE} === 'uploading'")).await;
    // The announcer says what the resume did, where the fixture's upload was just starting.
    let announced = [("beach.png: 16 byte of 33 byte", "beach.png: Starting…")];
    keeps("uploading", broken(&tab, "uploading", &announced).await);

    // Offered again on another page, which asks how far it got; discarded.
    let tab = photos(&browser, &server).await;
    let question = format!(
        "document.querySelector({:?})",
        format!("{PHOTOS} .antilia-resumable-upload-question")
    );
    tab.wait_for(&format!("!{question}.hidden")).await;
    keeps("recalled", broken(&tab, "recalled", &[]).await);
    tab.click(&format!("{PHOTOS} .antilia-resumable-upload-question-cancel"))
        .await;
    tab.wait_for(&format!("{question}.hidden && {ITEM_STATE} === undefined"))
        .await;

    // Going while the network went away, and asking once it is back.
    let tab = photos(&browser, &server).await;
    holds.hold(Hold::Piece(0));
    pick(&tab, beach).await;
    holds.held(3).await;
    network(&tab, true, None).await;
    tab.wait_for(&format!("{ITEM_STATE} === 'offline'")).await;
    network(&tab, false, None).await;
    tab.wait_for(&format!("!{question}.hidden")).await;
    keeps("reconnected", broken(&tab, "reconnected", &[]).await);

    let contract = markup_contract::contract("uploader");
    for state in contract.states.keys() {
        assert!(
            WRITTEN.contains(&state.as_str()) || NOT_YET.contains(&state.as_str()) || checked.contains(state.as_str()),
            "the contract's {state} is checked"
        );
    }
    browser.close().await;
    let _ = std::fs::remove_dir_all(&folder);
}

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    photos: Vec<Upload>,
    files: Vec<Upload>,
}

#[template("uploads_trip.html")]
struct TripView;

/// What the trip's handlers heard.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

/// A page of a trip, whose two upload fields go on with each other's uploads: its photos wait until its link starts
/// them, and its files tell their handler of each upload finished.
struct TripPage;

impl Page for TripPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Trip> {
        Ok(Trip::default())
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            form: Form::new(trip_view::Form {
                photos: UploadField::new(lens!(Trip => photos))
                    .context("trip")
                    .starting_when_asked(),
                files: UploadField::new(lens!(Trip => files)).context("trip").on_uploaded(
                    |_, upload, cx: &mut EventContext<'_>| {
                        let heard = cx.extension::<Heard>().expect("the test listens");
                        let said = format!("{} {}", upload.name(), upload.size());
                        heard.0.lock().unwrap_or_else(PoisonError::into_inner).push(said);
                    },
                ),
            }),
            start: Link::new(|_: &mut Trip, cx| resume_uploads(cx, "trip-photos")),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_upload_started_when_asked_and_left_unfinished_goes_on_in_another_field_of_its_context() {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-browser-trip-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let heard = Heard::default();
    let app = App::builder()
        .mount::<TripPage>("/trip")
        .texts(texts)
        .widgets()
        .uploads(
            "/uploads",
            Uploads::new(DiskStore::new(&folder).expect("the store's folder")),
        )
        .extension(heard.clone())
        .mode(Mode::Development)
        .build();
    let holds = Arc::new(Holds::default());
    let server = Server::start(holding(Router::new().bails(app), Arc::clone(&holds))).await;
    let browser = Browser::launch().await;
    let photos = "[data-antilia-upload][data-place=\"form:photos\"]";
    let files_field = "[data-antilia-upload][data-place=\"form:files\"]";
    let item = |of: &str| {
        format!(
            "document.querySelector({:?})",
            format!("{of} li.antilia-resumable-upload-item")
        )
    };

    // The photo waits until the page's link starts it: the server holds its first 16 bytes and never answers.
    let tab = browser.open(&server.url("/trip")).await;
    taken_over(&tab).await;
    tab.run(&format!(
        "(() => {{
            const input = document.querySelector({:?});
            input.files = {}.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()",
        format!("{photos} input[type=\"file\"]"),
        files(&[("beach.png", &PNG, 33)])
    ))
    .await;
    tab.wait_for(&format!("{}?.dataset.state === 'ready'", item(photos)))
        .await;
    let before = server.exchanges().len();
    holds.hold(Hold::Piece(16));
    tab.click(&by_path("start")).await;
    holds.held(1).await;
    let log = uploads(&server.exchanges()[before..]);
    assert!(log.iter().any(|(method, ..)| method == Method::POST), "{log:?}");

    // Another page of the trip offers it in both its fields, once each, the server's offer and the browser's memory
    // of it being the same upload.
    let other = browser.open(&server.url("/trip")).await;
    taken_over(&other).await;
    for of in [photos, files_field] {
        other
            .wait_for(&format!(
                "document.querySelectorAll({:?}).length === 1 && {}.dataset.state === 'interrupted'",
                format!("{of} li.antilia-resumable-upload-item"),
                item(of)
            ))
            .await;
    }

    // Chosen again in the files, it goes on where the server got, and their handler hears of it.
    let before = server.exchanges().len();
    other
        .run(&format!(
            "(() => {{
                const input = document.querySelector({:?});
                input.files = {}.files;
                input.dispatchEvent(new Event('change', {{ bubbles: true }}));
            }})()",
            format!("{files_field} input[type=\"file\"]"),
            files(&[("beach.png", &PNG, 33)])
        ))
        .await;
    other
        .wait_for(&format!("{}?.dataset.state === 'done'", item(files_field)))
        .await;
    let log = uploads(&server.exchanges()[before..]);
    assert!(
        !log.iter().any(|(method, ..)| method == Method::POST),
        "no upload starts anew: {log:?}"
    );
    assert!(
        log.iter()
            .any(|(method, sent, _)| method == Method::PATCH && *sent == Some(16)),
        "{log:?}"
    );
    eventually(
        "the files' handler hearing of the upload",
        || async {
            let heard = heard.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
            (heard == ["beach.png 33"]).then_some(())
        },
        || format!("it heard {:?}", heard.0.lock().unwrap_or_else(PoisonError::into_inner)),
    )
    .await;
    browser.close().await;
    let _ = std::fs::remove_dir_all(&folder);
}
