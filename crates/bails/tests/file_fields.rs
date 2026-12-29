//! Bails' own file fields (#177): a `FileField` and a `FilesField` keep their files for the request that brings them,
//! in memory or in a private temporary directory, refused as their bytes come when their limits, which travel signed
//! with their controls, say so; the handler persists them, and whatever it does not is deleted when the request ends,
//! however it ends: answered, refused, panicked or dropped while its body came.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use bails::form::{FeedbackPanel, FileType, FilesField, UploadedFile};
use bails::{
    App, Button, Component, FileField, Form, Label, Mode, Page, PageContext, Result, TextField, UploadProgress, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::Request;
use http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use http_body::Frame;
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/claim.html")]
struct ClaimView;

#[derive(Default, Serialize, Deserialize)]
struct Claim {
    title: String,
    photo: Option<UploadedFile>,
    attachments: Vec<UploadedFile>,
    got: String,
}

/// Where the handler keeps the files it takes.
#[derive(Clone)]
struct Kept(PathBuf);

struct ClaimPage;

impl Page for ClaimPage {
    type Params = ();
    type State = Claim;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Claim> {
        Ok(Claim::default())
    }

    fn build(_state: &Claim) -> Box<dyn Component<Claim>> {
        Box::new(ClaimView {
            got: Label::new(|claim: &Claim| claim.got.clone()),
            messages: FeedbackPanel::new(),
            form: Form::new(claim_view::Form {
                title: TextField::new(lens!(Claim => title)),
                photo: FileField::new(lens!(Claim => photo))
                    .required()
                    .max_size(64)
                    .types(&[FileType::Png, FileType::Jpeg]),
                attachments: FilesField::new(lens!(Claim => attachments))
                    .max_files(3)
                    .max_size(100)
                    .max_total(150)
                    .validator(|files: &[UploadedFile]| {
                        if files.iter().any(|file| file.file_name() == "virus.txt") {
                            Err(bails::form::ValidationError::text("No viruses."))
                        } else {
                            Ok(())
                        }
                    }),
                sent: UploadProgress::new(),
                save: Button::new(|claim: &mut Claim, cx| {
                    let kept = cx.extension::<Kept>().expect("the test keeps its files somewhere");
                    let mut got = vec![claim.title.clone()];
                    if let Some(photo) = &claim.photo {
                        got.push(format!(
                            "{} {} {:?} {}",
                            photo.file_name(),
                            photo.client_type().unwrap_or("-"),
                            photo.file_type(),
                            photo.size()
                        ));
                        photo.persist(kept.0.join("photo")).expect("the photo is kept");
                    }
                    for file in &claim.attachments {
                        let text = String::from_utf8(file.bytes().expect("its bytes")).unwrap();
                        got.push(format!("{} {text}", file.file_name()));
                    }
                    claim.got = got.join(" | ");
                }),
                explode: Button::new(|claim: &mut Claim, _cx| {
                    let photo = claim.photo.as_ref().map(UploadedFile::size);
                    panic!("the handler failed with a photo of {photo:?} bytes");
                }),
            }),
        })
    }
}

#[template("templates/accepts.html")]
struct AcceptsView;

#[derive(Default, Serialize, Deserialize)]
struct Accepts {
    letter: Option<UploadedFile>,
    clips: Vec<UploadedFile>,
    other: Option<UploadedFile>,
}

struct AcceptsPage;

impl Page for AcceptsPage {
    type Params = ();
    type State = Accepts;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Accepts> {
        Ok(Accepts::default())
    }

    fn build(_state: &Accepts) -> Box<dyn Component<Accepts>> {
        Box::new(AcceptsView {
            messages: FeedbackPanel::new(),
            form: Form::new(accepts_view::Form {
                letter: FileField::new(lens!(Accepts => letter))
                    .types(&[FileType::Zip])
                    .accept(".docx"),
                clips: FilesField::new(lens!(Accepts => clips)).accept("video/*"),
                other: FileField::new(lens!(Accepts => other)),
                save: Button::new(|_: &mut Accepts, _cx| {}),
            }),
        })
    }
}

/// The page above with limits of its state (#1845), which an administrator may change while a page is open.
#[template("templates/accepts.html")]
struct LimitedView;

#[derive(Default, Serialize, Deserialize)]
struct Limited {
    letter: Option<UploadedFile>,
    clips: Vec<UploadedFile>,
    other: Option<UploadedFile>,
    largest: u64,
    total: u64,
}

struct LimitedPage;

impl Page for LimitedPage {
    type Params = ();
    type State = Limited;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Limited> {
        Ok(Limited {
            largest: 10,
            total: 15,
            ..Limited::default()
        })
    }

    fn build(_state: &Limited) -> Box<dyn Component<Limited>> {
        Box::new(LimitedView {
            messages: FeedbackPanel::new(),
            form: Form::new(limited_view::Form {
                letter: FileField::new(lens!(Limited => letter))
                    .max_size(1)
                    .max_size_of(|state: &Limited| state.largest),
                clips: FilesField::new(lens!(Limited => clips))
                    .max_size_of(|state: &Limited| state.largest)
                    .max_total_of(|state: &Limited| state.total),
                other: FileField::new(lens!(Limited => other)),
                save: Button::new(|state: &mut Limited, _cx| {
                    state.largest = 20;
                    state.total = 0;
                }),
            }),
        })
    }
}

/// A directory of its own for a test, deleted at its end: the uploads' and the kept files'.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bails-file-fields-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("kept")).unwrap();
        Self(dir)
    }

    fn uploads(&self) -> PathBuf {
        self.0.join("uploads")
    }

    fn kept(&self) -> PathBuf {
        self.0.join("kept")
    }

    /// The files in the upload directory, in Bails' own directory there.
    fn uploaded(&self) -> Vec<PathBuf> {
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
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        if entry.file_type().unwrap().is_dir() {
            found.extend(files(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found
}

fn app(scratch: &Scratch) -> App {
    App::builder()
        .mount::<ClaimPage>("/claim")
        .mount::<AcceptsPage>("/accepts")
        .mount::<LimitedPage>("/limited")
        .upload_dir(scratch.uploads())
        .upload_memory_limit(16)
        .file_count_limit(5)
        .extension(Kept(scratch.kept()))
        .mode(Mode::Development)
        .build()
}

async fn claim(scratch: &Scratch, javascript: bool) -> Tester {
    let mut tester = Tester::new(app(scratch));
    tester.set_javascript(javascript);
    tester.start::<ClaimPage>(()).await;
    tester
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01";
const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff";

#[tokio::test]
async fn the_fields_take_their_files_with_the_client_and_without_and_the_handler_persists_them() {
    for javascript in [true, false] {
        let scratch = Scratch::new();
        let mut tester = claim(&scratch, javascript).await;

        tester
            .form("form")
            .fill("title", "Broken window")
            .attach("photo", "C:\\Users\\ana\\window.png", "Image/PNG", PNG)
            .attach("attachments", "../note.txt", "text/plain", "short")
            .attach("attachments", "estimate.csv", "text/csv", "item,price\nglass,40\n")
            .submit_with("save")
            .await;

        tester
            .assert_status(StatusCode::OK)
            .assert_feedback("messages", &[])
            .assert_text(
                "got",
                "Broken window | window.png image/png Some(Png) 24 | note.txt short | estimate.csv item,price glass,40",
            );
        assert_eq!(fs::read(scratch.kept().join("photo")).unwrap(), PNG, "{javascript}");
        assert_eq!(
            scratch.uploaded(),
            Vec::<PathBuf>::new(),
            "{javascript}: the rest went with the request"
        );
    }
}

#[tokio::test]
async fn a_field_writes_its_control_with_its_grant_and_the_kinds_it_takes() {
    let scratch = Scratch::new();
    let tester = claim(&scratch, true).await;

    let photo = tester.element("form:photo").unwrap();
    let name = photo.attribute("name").unwrap();
    let (field, grant) = name.split_once('~').expect("the name carries the grant");
    assert_eq!(field, "photo");
    assert!(grant.starts_with("v1-64-1-0-3."), "{grant}");
    assert_eq!(photo.attribute("type"), Some("file"));
    assert_eq!(photo.attribute("accept"), Some("image/png,.png,image/jpeg,.jpg,.jpeg"));
    assert_eq!(photo.attribute("aria-required"), Some("true"));
    assert_eq!(photo.attribute("multiple"), None);

    let attachments = tester.element("form:attachments").unwrap();
    assert!(
        attachments
            .attribute("name")
            .unwrap()
            .starts_with("attachments~v1-100-3-150-0.")
    );
    assert_eq!(
        attachments.attribute("type"),
        Some("file"),
        "set on an input without a type"
    );
    assert_eq!(attachments.attribute("multiple"), Some(""));
    assert_eq!(attachments.attribute("accept"), None);
    tester.assert_attribute("form", "enctype", "multipart/form-data");

    let sent = tester.element("form:sent").unwrap();
    assert_eq!(sent.attribute("data-bails-upload-progress"), Some(""));
    assert_eq!(sent.attribute("hidden"), Some(""), "until the client shows it");
    assert_eq!(sent.attribute("value"), None);
    assert_eq!(sent.attribute("aria-label"), Some("Sending"));
    tester.assert_text("form:sent", "Sending the files");
}

#[tokio::test]
async fn a_field_offers_the_files_its_accept_says_and_still_checks_its_types() {
    let scratch = Scratch::new();
    let mut tester = Tester::new(app(&scratch));
    tester.start::<AcceptsPage>(()).await;
    tester
        .assert_attribute("form:letter", "accept", ".docx")
        .assert_attribute("form:clips", "accept", "video/*")
        .assert_attribute("form:other", "accept", ".odt");

    tester
        .form("form")
        .attach("letter", "letter.docx", "application/zip", PNG)
        .submit_with("save")
        .await;
    tester.assert_text("messages", "letter does not take files of the kind of letter.docx.");
    tester
        .form("form")
        .attach("letter", "letter.docx", "application/zip", b"PK\x03\x04\x14\0\x06\0")
        .attach("clips", "clip.mp4", "video/mp4", b"\0\0\0\x18ftypmp42\0\0\0\0")
        .submit_with("save")
        .await;
    tester.assert_text("messages", "");
}

/// Files attached to fields: each the field's name, the file's name and its bytes.
type Attached<'a> = Vec<(&'a str, &'a str, Vec<u8>)>;

#[tokio::test]
async fn a_file_past_its_fields_limits_is_its_fields_error_and_leaves_nothing() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, true).await;
    let big_png = [PNG, &[0; 100]].concat();
    let refusals: [(&str, Attached<'_>, &str); 6] = [
        ("no photo", vec![], "photo is required."),
        (
            "too large",
            vec![("photo", "big.png", big_png)],
            "photo takes files of at most 64 B: big.png is larger.",
        ),
        (
            "a GIF told as a PNG",
            vec![("photo", "a.png", GIF.to_vec())],
            "photo does not take files of the kind of a.png.",
        ),
        (
            "too many",
            vec![
                ("photo", "a.png", PNG.to_vec()),
                ("attachments", "1.txt", b"1".to_vec()),
                ("attachments", "2.txt", b"2".to_vec()),
                ("attachments", "3.txt", b"3".to_vec()),
                ("attachments", "4.txt", b"4".to_vec()),
            ],
            "attachments takes at most 3 files.",
        ),
        (
            "too large together",
            vec![
                ("photo", "a.png", PNG.to_vec()),
                ("attachments", "1.txt", vec![b'1'; 80]),
                ("attachments", "2.txt", vec![b'2'; 80]),
            ],
            "attachments takes at most 150 B of files together.",
        ),
        (
            "the application's own check",
            vec![
                ("photo", "a.png", PNG.to_vec()),
                ("attachments", "virus.txt", b"x".to_vec()),
            ],
            "No viruses.",
        ),
    ];
    for (why, attached, message) in refusals {
        let mut form = tester.form("form").fill("title", "Window");
        for (field, name, bytes) in attached {
            form = form.attach(field, name, "image/png", bytes);
        }
        form.submit_with("save").await;
        tester
            .assert_status(StatusCode::OK)
            .assert_feedback("messages", &[message])
            .assert_value("form:title", "Window")
            .assert_text("got", "");
        assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new(), "{why}");
        assert_eq!(files(&scratch.kept()), Vec::<PathBuf>::new(), "{why}");
    }
}

#[tokio::test]
async fn a_field_reads_its_limits_from_the_state() {
    let scratch = Scratch::new();
    let mut tester = Tester::new(app(&scratch));
    tester.start::<LimitedPage>(()).await;

    let mut send = async |letter: usize, clips: &[usize], messages: &[&str]| {
        let mut form = tester
            .form("form")
            .attach("letter", "letter.txt", "text/plain", vec![b'l'; letter]);
        for size in clips {
            form = form.attach("clips", "clip.txt", "text/plain", vec![b'c'; *size]);
        }
        form.submit_with("save").await;
        tester.assert_feedback("messages", messages);
    };
    send(11, &[], &["letter takes files of at most 10 B: letter.txt is larger."]).await;
    send(10, &[11], &["clips takes files of at most 10 B: clip.txt is larger."]).await;
    send(10, &[8, 8], &["clips takes at most 15 B of files together."]).await;
    send(10, &[8, 7], &[]).await;
    // The handler changed the limits: 20 bytes each, and none for them together.
    send(21, &[], &["letter takes files of at most 20 B: letter.txt is larger."]).await;
    send(20, &[20, 20], &[]).await;
}

#[tokio::test]
async fn more_files_than_the_application_takes_are_refused_whole() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, true).await;

    let mut form = tester.form("form").attach("photo", "a.png", "image/png", PNG);
    for at in 0..5 {
        form = form.attach("attachments", &format!("{at}.txt"), "text/plain", "x");
    }
    form.submit_with("save").await;

    tester.assert_status(StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
}

// What a browser never sends: a grant changed, or another session's or page's, an id made up, a file before the
// request token.

/// A part of a body: a field, or a file with its name, type and bytes.
enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a str, &'a [u8]),
}

const BOUNDARY: &str = "----bails-test-boundary";

fn meta(tester: &Tester, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let html = tester.html();
    let at = html.find(&start).expect("the page has its tokens") + start.len();
    html[at..].split('"').next().unwrap().replace("&amp;", "&")
}

/// The name of the control of the field at `path`, with its grant.
fn control(tester: &Tester, path: &str) -> String {
    tester.element(path).unwrap().attribute("name").unwrap().to_owned()
}

fn body(parts: &[Part<'_>]) -> Vec<u8> {
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        match part {
            Part::Text(name, value) => {
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
                body.extend_from_slice(value.as_bytes());
            }
            Part::File(name, file, bytes) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: \
                         application/octet-stream\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(bytes);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

/// A request that posts `body` as a `multipart/form-data` submit of the form on the tester's page.
fn submit<B>(tester: &Tester, body: B) -> Request<B> {
    let url = tester
        .element("form")
        .and_then(|form| form.attribute("data-bails-on-submit").map(str::to_owned))
        .expect("the form takes a submit");
    Request::post(&url)
        .header(HOST, bails_test::HOST_NAME)
        .header(ORIGIN, "http://bails.test")
        .header(
            COOKIE,
            format!("bails-session={}", tester.cookie("bails-session").unwrap()),
        )
        .header(CONTENT_TYPE, format!("multipart/form-data; boundary={BOUNDARY}"))
        .body(body)
        .unwrap()
}

/// Posts `parts`, in their order: the answer's status; when it sends the browser to the page's new version, that page
/// becomes the tester's.
async fn post(tester: &mut Tester, parts: &[Part<'_>]) -> StatusCode {
    let request = submit(tester, Full::new(Bytes::from(body(parts))));
    let answer = tester.app().clone().call(request).await.unwrap();
    let status = answer.status();
    if status == StatusCode::SEE_OTHER {
        let location = answer.headers()[LOCATION].to_str().unwrap().to_owned();
        tester.get(&location).await;
    }
    status
}

#[tokio::test]
async fn a_grant_changed_or_of_another_session_is_its_fields_error_and_its_file_goes_nowhere() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, false).await;
    let other = claim(&scratch, false).await;
    let (state, token) = (meta(&tester, "bails-state"), meta(&tester, "bails-token"));
    let photo = control(&tester, "form:photo");
    let larger = photo.replacen("~v1-64-", "~v1-6400-", 1);
    assert_ne!(photo, larger);
    let others = control(&other, "form:photo");
    assert_ne!(photo, others, "each session has its own grant");
    let big_png = [PNG, &[0; 100]].concat();

    for (why, name, bytes) in [
        ("its limits changed", larger.as_str(), &big_png[..]),
        ("another session's", others.as_str(), PNG),
        ("none", "photo~", PNG),
    ] {
        let status = post(
            &mut tester,
            &[
                Part::Text("bails-state", &state),
                Part::Text("bails-token", &token),
                Part::Text("title", "Window"),
                Part::File(name, "a.png", bytes),
                Part::Text("save", ""),
            ],
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{why}");
        tester.assert_feedback(
            "messages",
            &["photo cannot take the file from this page: reload the page and choose the file again."],
        );
        assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new(), "{why}");
    }
}

#[tokio::test]
async fn an_id_made_up_names_no_file() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, false).await;
    let (state, token) = (meta(&tester, "bails-state"), meta(&tester, "bails-token"));

    let status = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", &token),
            Part::Text("photo", "00112233445566778899aabbccddeeff"),
            Part::Text("save", ""),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::SEE_OTHER);
    tester
        .assert_feedback(
            "messages",
            &["photo cannot take the file from this page: reload the page and choose the file again."],
        )
        .assert_text("got", "");
}

#[tokio::test]
async fn a_grant_of_another_page_of_the_session_is_refused() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, false).await;
    let earlier = control(&tester, "form:photo");
    tester.start::<ClaimPage>(()).await;
    let (state, token) = (meta(&tester, "bails-state"), meta(&tester, "bails-token"));
    assert_ne!(control(&tester, "form:photo"), earlier, "another page, another grant");

    let status = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", &token),
            Part::File(&earlier, "a.png", PNG),
            Part::Text("save", ""),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
    assert_eq!(files(&scratch.kept()), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn a_file_before_the_request_token_is_refused_before_its_bytes_go_anywhere() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, false).await;
    let (state, token) = (meta(&tester, "bails-state"), meta(&tester, "bails-token"));
    let photo = control(&tester, "form:photo");
    let big_png = [PNG, &[0; 40]].concat();

    let status = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::File(&photo, "a.png", &big_png),
            Part::Text("bails-token", &token),
            Part::Text("save", ""),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!scratch.uploads().exists(), "no directory was even made");
}

#[tokio::test]
async fn a_directory_another_application_swept_is_made_again_for_the_next_upload() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, true).await;

    for round in ["first", "second"] {
        tester
            .form("form")
            .fill("title", round)
            .attach("photo", "a.png", "image/png", PNG)
            .attach("attachments", "long.txt", "text/plain", "x".repeat(40))
            .submit_with("save")
            .await;

        tester.assert_status(StatusCode::OK).assert_feedback("messages", &[]);
        assert!(
            tester.html().contains(&format!("{round} | a.png")),
            "{round}: {}",
            tester.html()
        );
        assert_eq!(fs::read(scratch.kept().join("photo")).unwrap(), PNG, "{round}");
        fs::remove_file(scratch.kept().join("photo")).unwrap();
        // As another application of the same user, or another server of this one, sweeps a directory of Bails' own
        // that took no file for a day.
        let dirs: Vec<PathBuf> = fs::read_dir(scratch.uploads())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(dirs.len(), 1, "{round}: {dirs:?}");
        fs::remove_dir_all(&dirs[0]).unwrap();
    }
}

// However a request ends, its files go.

#[tokio::test]
async fn a_handler_that_panics_leaves_no_file() {
    let scratch = Scratch::new();
    let mut tester = claim(&scratch, true).await;

    tester
        .form("form")
        .attach("photo", "a.png", "image/png", PNG)
        .attach("attachments", "a.txt", "text/plain", "x".repeat(90))
        .submit_with("explode")
        .await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(tester.html().contains("a photo of Some(24) bytes"), "{}", tester.html());
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
}

/// A body that gives its chunks, then nothing more, ever: a client that stopped sending.
struct Stalled(VecDeque<Bytes>);

impl http_body::Body for Stalled {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, Self::Error>>> {
        match self.0.pop_front() {
            Some(chunk) => Poll::Ready(Some(Ok(Frame::data(chunk)))),
            None => Poll::Pending,
        }
    }
}

/// Posts the first parts of a submit whose body then stalls, with `file` as the last part's bytes so far, and waits a
/// moment; then drops the request, as a server does when the connection is lost.
async fn stall(scratch: &Scratch, tester: &Tester, file: &[u8], while_stalled: impl FnOnce(&[PathBuf])) {
    let (state, token) = (meta(tester, "bails-state"), meta(tester, "bails-token"));
    let photo = control(tester, "form:attachments");
    let mut start = body(&[Part::Text("bails-state", &state), Part::Text("bails-token", &token)]);
    start.truncate(start.len() - format!("--{BOUNDARY}--\r\n").len());
    start.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{photo}\"; filename=\"a.txt\"\r\nContent-Type: \
             text/plain\r\n\r\n"
        )
        .as_bytes(),
    );
    let chunks = VecDeque::from([Bytes::from(start), Bytes::copy_from_slice(file)]);
    let request = submit(tester, Stalled(chunks));
    // The request's future, boxed, which dropping drops.
    let mut answer = tester.app().clone().call(request);
    tokio::select! {
        _ = &mut answer => panic!("a stalled body has no answer"),
        () = tokio::time::sleep(Duration::from_millis(200)) => {}
    }
    while_stalled(&scratch.uploaded());
    drop(answer);
}

#[tokio::test]
async fn a_request_dropped_while_its_body_comes_leaves_no_file() {
    let scratch = Scratch::new();
    let tester = claim(&scratch, true).await;

    stall(&scratch, &tester, &[b'x'; 60], |uploaded| {
        assert_eq!(uploaded.len(), 1, "on disk while it comes");
        assert_eq!(fs::read(&uploaded[0]).unwrap(), [b'x'; 60]);
    })
    .await;

    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn a_file_larger_than_its_field_takes_is_refused_as_its_bytes_come_not_after() {
    let scratch = Scratch::new();
    let tester = claim(&scratch, true).await;

    // 101 bytes of a field that takes 100: refused while the rest of the body has not come.
    stall(&scratch, &tester, &[b'x'; 101], |uploaded| {
        assert_eq!(uploaded, Vec::<PathBuf>::new(), "dropped at once");
    })
    .await;

    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
}

/// What `app` answers at the path that tells how much of the upload `id` came, to the browser of `cookie`.
async fn upload_status(app: &App, id: &str, cookie: Option<&str>) -> String {
    let mut request = Request::get(format!("{}?u={id}", bails::ajax::UPLOAD_PATH)).header(HOST, bails_test::HOST_NAME);
    if let Some(cookie) = cookie {
        request = request.header(COOKIE, format!("bails-session={cookie}"));
    }
    let answer = app
        .clone()
        .call(request.body(Full::new(Bytes::new())).unwrap())
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    assert_eq!(answer.headers()[CACHE_CONTROL], "no-store");
    assert!(!answer.headers().contains_key(SET_COOKIE), "it makes no session");
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn the_session_that_sends_an_upload_alone_hears_how_much_of_it_came() {
    let scratch = Scratch::new();
    let tester = claim(&scratch, true).await;
    let mut other = Tester::new(tester.app().clone());
    other.start::<ClaimPage>(()).await;
    let cookie = tester.cookie("bails-session").unwrap().to_owned();
    let (state, token) = (meta(&tester, "bails-state"), meta(&tester, "bails-token"));
    let photo = control(&tester, "form:attachments");
    let whole = body(&[
        Part::Text("bails-upload", "up-1"),
        Part::Text("bails-state", &state),
        Part::Text("bails-token", &token),
        Part::File(&photo, "a.txt", &[b'x'; 60]),
    ]);
    let came = whole.len() - 80;
    let mut request = submit(
        &tester,
        Stalled(VecDeque::from([Bytes::copy_from_slice(&whole[..came])])),
    );
    request
        .headers_mut()
        .insert(CONTENT_LENGTH, whole.len().to_string().parse().unwrap());
    let app = tester.app();
    assert_eq!(upload_status(app, "up-1", Some(&cookie)).await, "{}");

    let mut answer = app.clone().call(request);
    tokio::select! {
        _ = &mut answer => panic!("a stalled body has no answer"),
        () = tokio::time::sleep(Duration::from_millis(200)) => {}
    }
    assert_eq!(
        upload_status(app, "up-1", Some(&cookie)).await,
        format!("{{\"loaded\":{came},\"total\":{}}}", whole.len())
    );
    assert_eq!(upload_status(app, "up-2", Some(&cookie)).await, "{}");
    assert_eq!(upload_status(app, "up-1", None).await, "{}");
    let stranger = other.cookie("bails-session").unwrap().to_owned();
    assert_eq!(upload_status(app, "up-1", Some(&stranger)).await, "{}");

    drop(answer);
    assert_eq!(upload_status(app, "up-1", Some(&cookie)).await, "{}");
}
