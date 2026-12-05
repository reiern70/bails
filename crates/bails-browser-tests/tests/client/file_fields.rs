//! Bails' own file fields (#177) in a real browser: a `FileField` and a `FilesField` post their files with the client
//! and without it, the handler persists what it keeps, and a file the field refuses, as too large or of another kind,
//! is its error and leaves nothing on the server's disk. With the client, the form's `UploadProgress` and the topic
//! `/ajax/call/progress` show how much of the files went, and the veil waits for the last byte.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use bails::form::{FeedbackPanel, FileType, FilesField, UploadedFile};
use bails::{
    App, Button, Component, FileField, Form, Label, Mode, Page, PageContext, TextField, UploadProgress, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

use crate::no_client::{text_of, without_client};
use crate::uploads::throttle;

#[template("claim.html")]
struct ClaimView;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Claim {
    title: String,
    photo: Option<UploadedFile>,
    attachments: Vec<UploadedFile>,
    got: String,
}

/// Where the handler keeps the photos it takes.
#[derive(Clone)]
struct Kept(PathBuf);

pub(crate) struct ClaimPage;

impl Page for ClaimPage {
    type Params = ();
    type State = Claim;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Claim> {
        Ok(Claim::default())
    }

    fn build(_state: &Claim) -> Box<dyn Component<Claim>> {
        Box::new(ClaimView {
            got: Label::new(|claim: &Claim| claim.got.clone()),
            messages: FeedbackPanel::new(),
            form: Form::new(claim_view::Form {
                title: TextField::new(lens!(Claim => title)),
                photo: FileField::new(lens!(Claim => photo))
                    .max_size(1024)
                    .types(&[FileType::Png]),
                attachments: FilesField::new(lens!(Claim => attachments)).max_files(3),
                sent: UploadProgress::new(),
                save: Button::new(|claim: &mut Claim, cx| {
                    let mut got = vec![claim.title.clone()];
                    if let Some(photo) = &claim.photo {
                        got.push(format!("{} {}", photo.file_name(), photo.size()));
                        let kept = cx.extension::<Kept>().expect("the test keeps its photos somewhere");
                        photo.persist(kept.0.join("photo.png")).expect("the photo is kept");
                    }
                    got.extend(
                        claim
                            .attachments
                            .iter()
                            .map(|file| format!("{} {}", file.file_name(), file.size())),
                    );
                    claim.got = got.join(" | ");
                    // The page stays, so that what its scripts heard stays too.
                    cx.add("got");
                }),
            }),
        })
    }
}

/// A directory of its own for a test, deleted at its end: the uploads' and the kept photos'.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bails-browser-files-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("kept")).unwrap();
        Self(dir)
    }

    pub(crate) fn uploads(&self) -> PathBuf {
        self.0.join("uploads")
    }

    fn kept(&self) -> PathBuf {
        self.0.join("kept")
    }

    /// The files left in the upload directory.
    pub(crate) fn uploaded(&self) -> Vec<PathBuf> {
        files(&self.uploads())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            found.extend(files(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found
}

/// The claim page's application, which keeps its uploads in `scratch`, and its photos there too.
pub(crate) fn app(scratch: &Scratch) -> App {
    App::builder()
        .mount::<ClaimPage>("/")
        .upload_dir(scratch.uploads())
        .upload_memory_limit(16)
        .extension(Kept(scratch.kept()))
        .mode(Mode::Development)
        .build()
}

/// Chooses `files`, each a name, a type and its bytes, in the file input `selector`, as the file dialog does.
pub(crate) async fn choose(tab: &Tab, selector: &str, files: &[(&str, &str, Vec<u8>)]) {
    let files: Vec<String> = files
        .iter()
        .map(|(name, kind, bytes)| format!("new File([new Uint8Array({bytes:?})], {name:?}, {{ type: {kind:?} }})"))
        .collect();
    tab.run(&format!(
        "(() => {{
            const chosen = new DataTransfer();
            for (const file of [{}]) chosen.items.add(file);
            const input = document.querySelector({selector:?});
            input.files = chosen.files;
            input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        }})()",
        files.join(", ")
    ))
    .await;
}

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01";

async fn open(server: &Server, client: bool) -> (Browser, Tab) {
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    let started = tab.eval::<bool>("window.Bails !== undefined").await;
    assert_eq!(started, client, "the page runs with the client: {client}");
    (browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn with_the_client_and_without_the_fields_post_their_files_and_the_handler_keeps_them() {
    for client in [true, false] {
        let scratch = Scratch::new();
        let router = Router::new().bails(app(&scratch));
        let server = Server::start(if client { router } else { without_client(router) }).await;
        let (browser, tab) = open(&server, client).await;

        tab.type_into(&by_id("bails-form:title"), "Window").await;
        choose(
            &tab,
            "#bails-form\\:photo",
            &[("window.png", "image/png", PNG.to_vec())],
        )
        .await;
        choose(
            &tab,
            "#bails-form\\:attachments",
            &[
                ("note.txt", "text/plain", b"a note".to_vec()),
                ("estimate.csv", "text/csv", vec![b'9'; 300]),
            ],
        )
        .await;
        tab.click(&by_id("bails-form:save")).await;
        tab.wait_for(&format!(
            "{} === 'Window | window.png 24 | note.txt 6 | estimate.csv 300'",
            text_of("bails-got")
        ))
        .await;

        assert_eq!(
            fs::read(scratch.kept().join("photo.png")).unwrap(),
            PNG,
            "client: {client}"
        );
        assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new(), "client: {client}");
        let posts: Vec<_> = server
            .exchanges()
            .into_iter()
            .filter(|exchange| exchange.event().is_some())
            .collect();
        assert_eq!(posts.len(), 1, "{posts:?}");
        assert_eq!(posts[0].is_ajax(), client);
        browser.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_file_the_field_refuses_is_its_error_and_leaves_nothing_on_disk() {
    for client in [true, false] {
        let scratch = Scratch::new();
        let router = Router::new().bails(app(&scratch));
        let server = Server::start(if client { router } else { without_client(router) }).await;
        let (browser, tab) = open(&server, client).await;
        let big = [PNG, &[0; 2000]].concat();
        let gif = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
        let many: Vec<(&str, &str, Vec<u8>)> = (0..4).map(|_| ("a.txt", "text/plain", vec![b'a'; 40])).collect();

        for (photo, attachments, message) in [
            (big, vec![], "photo takes files of at most 1 KB: big.png is larger."),
            (gif, vec![], "photo does not take files of the kind of big.png."),
            (PNG.to_vec(), many, "attachments takes at most 3 files."),
        ] {
            choose(&tab, "#bails-form\\:photo", &[("big.png", "image/png", photo)]).await;
            choose(&tab, "#bails-form\\:attachments", &attachments).await;
            tab.click(&by_id("bails-form:save")).await;
            tab.wait_for(&format!(
                "document.readyState === 'complete' && {} === {message:?}",
                text_of("bails-messages")
            ))
            .await;
            assert_eq!(
                tab.eval::<Option<String>>("document.getElementById('bails-got')?.textContent")
                    .await,
                Some(String::new())
            );
            assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new(), "client: {client}: {message}");
        }
        browser.close().await;
    }
}

/// What the page heard of a progress of its files: the topic's arguments, and the bar and the veil then.
#[derive(Debug, Deserialize)]
struct Told {
    event: String,
    loaded: u64,
    total: u64,
    shown: bool,
    value: f64,
    max: f64,
    veiled: bool,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_bar_and_the_progress_topic_show_how_much_of_the_files_went_and_the_veil_waits_for_the_last_byte() {
    let scratch = Scratch::new();
    let server = Server::start(Router::new().bails(app(&scratch))).await;
    let (browser, tab) = open(&server, true).await;
    const BAR: &str = "document.querySelector('[data-bails-upload-progress]')";
    assert!(
        tab.eval::<bool>(&format!("{BAR}.hidden")).await,
        "hidden until files go"
    );

    // The bytes go slowly enough to be told as they go, and the veil would show at once, but for the bar.
    throttle(&tab, Some(1_000_000.0)).await;
    tab.run(&format!(
        "(() => {{
            window.told = [];
            Bails.configure({{ veilDelay: 0 }});
            Bails.Event.subscribe(Bails.Event.Topic.AJAX_CALL_PROGRESS, (_event, attrs, loaded, total) => {{
                const bar = {BAR};
                told.push({{
                    event: attrs.e, loaded, total, shown: !bar.hidden, value: bar.value, max: bar.max,
                    veiled: document.querySelector('.bails-veil') !== null
                }});
            }});
            const chosen = new DataTransfer();
            chosen.items.add(new File([new Uint8Array(600000).fill(97)], 'large.txt', {{ type: 'text/plain' }}));
            const input = document.getElementById('bails-form:attachments');
            input.files = chosen.files;
        }})()"
    ))
    .await;
    tab.click(&by_id("bails-form:save")).await;
    tab.wait_for(&format!("{} === ' | large.txt 600000'", text_of("bails-got")))
        .await;

    let told: Vec<Told> = tab.eval("told").await;
    assert!(
        told.iter().any(|told| told.total > 0 && told.loaded < told.total),
        "some of the bytes went before the others: {told:?}"
    );
    let last = told.last().unwrap();
    assert!(last.total > 600_000, "the whole body: {last:?}");
    assert_eq!(last.loaded, last.total);
    for (before, after) in told.iter().zip(told.iter().skip(1)) {
        assert!(before.loaded <= after.loaded, "{told:?}");
    }
    for told in &told {
        assert_eq!(told.event, "submit");
        assert!(told.shown && !told.veiled, "{told:?}");
        if told.total > 0 {
            assert_eq!((told.value, told.max), (told.loaded as f64, told.total as f64));
        }
    }
    assert!(tab.eval::<bool>(&format!("{BAR}.hidden")).await, "hidden again");
    assert!(tab.eval::<bool>("document.querySelector('.bails-veil') === null").await);
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
    browser.close().await;
}
