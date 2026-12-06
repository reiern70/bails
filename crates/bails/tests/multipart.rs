//! `multipart/form-data` bodies of resources (#178): their fields, and their files, kept by Bails or given to the
//! application's `FileParts` as their bytes come, within bounds of their own; a file refused alone, and none kept when
//! the body breaks a bound or breaks off; names cleaned to be shown; and a parser that never holds more than a piece of
//! the body, however its parts are cut.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bails::form::{FilePart, FileParts, FileSink, ValidationError};
use bails::multipart::{Files, MultipartLimits};
use bails::{
    Answer, App, BoxFuture, Callers, Component, Error, ErrorKind, Label, Markup, Page, PageContext, Params,
    RenderContext, Resource, ResourceBody, ResourceContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const KIB: usize = 1024;

/// The bounds of the resources' bodies in these tests.
const LIMITS: MultipartLimits = MultipartLimits::new()
    .parts(8)
    .field_size(32)
    .fields_size(48)
    .files(3)
    .file_size(16)
    .file_name(64);

/// A directory of its own for a test, deleted at its end.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "bails-multipart-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// The files Bails keeps in it now, each with its permissions on Unix.
    fn kept(&self) -> Vec<(PathBuf, u32)> {
        kept_in(&self.0)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// The files in the directories Bails made in `base`, each with its permissions on Unix (0 elsewhere).
fn kept_in(base: &Path) -> Vec<(PathBuf, u32)> {
    let mut kept = Vec::new();
    for dir in fs::read_dir(base).unwrap().flatten() {
        let Ok(files) = fs::read_dir(dir.path()) else {
            continue;
        };
        for file in files.flatten() {
            kept.push((file.path(), mode(&file.path())));
        }
    }
    kept
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).map_or(0, |metadata| metadata.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn mode(_path: &Path) -> u32 {
    0
}

/// Where the application keeps its uploads, in the requests' extensions.
#[derive(Clone)]
struct UploadDir(PathBuf);

// What the application's sinks saw.

#[derive(Default)]
struct Seen {
    /// Each file started: its field, its name as it came, and whether the request had a session.
    started: Mutex<Vec<String>>,
    /// The largest piece a sink was given.
    largest: AtomicU64,
    written: AtomicU64,
    finished: AtomicU64,
    /// The sinks dropped without finishing: what they kept was deleted.
    deleted: AtomicU64,
    /// The pieces a test's body made so far.
    made: AtomicU64,
}

impl Seen {
    fn get(counter: &AtomicU64) -> u64 {
        counter.load(Ordering::SeqCst)
    }

    fn started(&self) -> Vec<String> {
        self.started.lock().unwrap().clone()
    }
}

/// The application's files: it refuses those whose names start with `bad`, and its sinks those named `capped` past
/// 1 KiB.
struct Recorder(Arc<Seen>);

impl FileParts for Recorder {
    fn start(&self, part: &FilePart<'_>) -> std::result::Result<Box<dyn FileSink>, ValidationError> {
        let session = if part.session_key().is_some() {
            "session"
        } else {
            "no session"
        };
        self.0
            .started
            .lock()
            .unwrap()
            .push(format!("{} {} {session}", part.name(), part.file_name()));
        if part.file_name().starts_with("bad") {
            return Err(ValidationError::new("not-this-one"));
        }
        Ok(Box::new(Counting {
            seen: self.0.clone(),
            cap: part.file_name().starts_with("capped").then_some(1024),
            written: 0,
            finished: false,
        }))
    }
}

struct Counting {
    seen: Arc<Seen>,
    cap: Option<u64>,
    written: u64,
    finished: bool,
}

impl FileSink for Counting {
    fn write(&mut self, bytes: &[u8]) -> std::result::Result<(), ValidationError> {
        self.written += bytes.len() as u64;
        self.seen.largest.fetch_max(bytes.len() as u64, Ordering::SeqCst);
        self.seen.written.fetch_add(bytes.len() as u64, Ordering::SeqCst);
        if self.cap.is_some_and(|cap| self.written > cap) {
            return Err(ValidationError::new("too-big"));
        }
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> io::Result<String> {
        self.finished = true;
        self.seen.finished.fetch_add(1, Ordering::SeqCst);
        Ok(format!("{} bytes", self.written))
    }
}

impl Drop for Counting {
    fn drop(&mut self) {
        if !self.finished {
            self.seen.deleted.fetch_add(1, Ordering::SeqCst);
        }
    }
}

// The resources.

/// What a body brought, as JSON: its fields, its files kept with their names, sizes, bytes and the permissions of the
/// files Bails kept for them on disk, and the files refused.
fn report(cx: &ResourceContext<'_>, body: &bails::Multipart) -> Result<Answer> {
    let files: Vec<Value> = body
        .all_files()
        .iter()
        .map(|(field, file)| {
            json!([
                field,
                file.file_name(),
                file.size(),
                file.client_type(),
                String::from_utf8_lossy(&file.bytes().unwrap()),
            ])
        })
        .collect();
    let on_disk: Vec<u32> = cx
        .extension::<UploadDir>()
        .map(|dir| kept_in(&dir.0).into_iter().map(|(_, mode)| mode).collect())
        .unwrap_or_default();
    let refused: Vec<Value> = body
        .refused()
        .iter()
        .map(|(field, error)| json!([field, error.key()]))
        .collect();
    Answer::json(&json!({
        "fields": body.fields(),
        "files": files,
        "on_disk": on_disk,
        "refused": refused,
        "photo": body.file("photo").map(|file| file.file_name().to_owned()),
        "photos": body.files("photo").count(),
        "caption": body.field("caption"),
    }))
}

/// Keeps the files of a body of up to 64 KiB.
struct Kept;

impl Resource for Kept {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed().limit(64 * KIB as u64);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let body = cx.multipart(&LIMITS, Files::Kept).await?;
        report(cx, &body)
    }
}

/// Gives the files of a body of up to 32 MiB to the application's [`Recorder`].
struct Given;

impl Resource for Given {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed().limit(32 * KIB as u64 * KIB as u64);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let seen = cx.extension::<Arc<Seen>>().expect("the seen").clone();
        let limits = MultipartLimits::new().files(4);
        let body = cx.multipart(&limits, Files::Parts(&Recorder(seen))).await?;
        report(cx, &body)
    }
}

/// Takes files from anyone, as a webhook.
struct Hook;

impl Resource for Hook {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const CALLERS: Callers = Callers::Anyone;
    const BODY: ResourceBody = ResourceBody::streamed().limit(64 * KIB as u64);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let seen = cx.extension::<Arc<Seen>>().expect("the seen").clone();
        let body = cx.multipart(&LIMITS, Files::Parts(&Recorder(seen))).await?;
        report(cx, &body)
    }
}

/// Reads its body whole, then as multipart.
struct Whole;

impl Resource for Whole {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let body = cx.multipart(&LIMITS, Files::Kept).await?;
        report(cx, &body)
    }
}

// A page whose component takes photos.

#[template("templates/multipart.html")]
struct AlbumView;

#[derive(Default, Serialize, Deserialize)]
struct Album {
    names: Vec<String>,
}

/// Takes photos by its resource `add`, a multipart body streamed, and keeps their names.
struct Photos;

impl Component<Album> for Photos {
    fn render(&self, markup: &Markup, state: &Album, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("add");
        cx.set_attribute("action", &url);
        cx.render_element(markup, &(), state)
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        match name {
            "add" => ResourceBody::streamed().limit(64 * KIB as u64),
            _ => ResourceBody::whole(),
        }
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        _params: &'a Params,
        album: &'a mut Album,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            if name != "add" {
                return Err(Error::new(ErrorKind::NotFound, format!("no resource {name}")));
            }
            let body = cx.multipart(&LIMITS, Files::Kept).await?;
            for photo in body.files("photo") {
                album.names.push(photo.file_name().to_owned());
            }
            Ok(Answer::text(album.names.join(", ")))
        })
    }
}

struct AlbumPage;

impl Page for AlbumPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_state: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            photos: Photos,
            names: Label::new(|album: &Album| album.names.join(", ")),
        })
    }
}

fn app(seen: &Arc<Seen>, uploads: &Scratch) -> App {
    App::builder()
        .mount::<AlbumPage>("/album")
        .mount_resource::<Kept>("/kept")
        .mount_resource::<Given>("/given")
        .mount_resource::<Hook>("/hook")
        .mount_resource::<Whole>("/whole")
        .upload_dir(&uploads.0)
        .upload_memory_limit(0)
        .extension(seen.clone())
        .extension(UploadDir(uploads.0.clone()))
        .build()
}

async fn tester(seen: &Arc<Seen>, uploads: &Scratch) -> Tester {
    let mut tester = Tester::new(app(seen, uploads));
    tester.start::<AlbumPage>(()).await;
    tester
}

// A body built by hand.

const BOUNDARY: &str = "bails-test-boundary";

fn kind() -> String {
    format!("multipart/form-data; boundary={BOUNDARY}")
}

/// A part of `headers` and `content`, with its boundary before it.
fn part(headers: &str, content: &[u8]) -> Vec<u8> {
    let mut part = format!("--{BOUNDARY}\r\n{headers}\r\n\r\n").into_bytes();
    part.extend_from_slice(content);
    part.extend_from_slice(b"\r\n");
    part
}

fn end() -> Vec<u8> {
    format!("--{BOUNDARY}--\r\n").into_bytes()
}

fn file_headers(name: &str, file_name: &str) -> String {
    format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{file_name}\"\r\nContent-Type: text/plain")
}

fn field_headers(name: &str) -> String {
    format!("Content-Disposition: form-data; name=\"{name}\"")
}

// The tests.

#[tokio::test]
async fn the_fields_and_the_files_come_with_names_cleaned_to_be_shown_and_the_files_go_with_the_request() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;

    let answer = tester
        .post_resource::<Kept>(())
        .field("caption", "Holiday")
        .attach("photo", "../../etc/passwd", "Text/Plain", "root")
        .attach("photo", "invoice\u{202e}txt.exe", "application/octet-stream", "MZ")
        .attach("scan", "C:\\Users\\ana\\scan.txt", "text/plain", "scanned")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    let got: Value = answer.json();
    assert_eq!(got["fields"], json!([["caption", "Holiday"]]));
    assert_eq!(got["caption"], "Holiday");
    assert_eq!(
        got["files"],
        json!([
            ["photo", "passwd", 4, "text/plain", "root"],
            ["photo", "invoicetxt.exe", 2, "application/octet-stream", "MZ"],
            ["scan", "scan.txt", 7, "text/plain", "scanned"],
        ])
    );
    assert_eq!(got["photo"], "passwd");
    assert_eq!(got["photos"], 2);
    assert_eq!(got["refused"], json!([]));
    // Each file was kept on disk while the request was handled, readable by the server's user alone.
    let modes = got["on_disk"].as_array().unwrap();
    assert_eq!(modes.len(), 3);
    if cfg!(unix) {
        assert!(modes.iter().all(|mode| *mode == 0o600), "{modes:?}");
    }
    // And deleted when it ended.
    assert_eq!(uploads.kept(), []);
}

#[tokio::test]
async fn a_file_refused_is_dropped_alone_and_the_others_are_kept() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;

    // Larger than the 16 bytes a file may have.
    let kept = tester
        .post_resource::<Kept>(())
        .attach("photo", "a.txt", "text/plain", "small")
        .attach("photo", "b.txt", "text/plain", "x".repeat(17))
        .attach("photo", "c.txt", "text/plain", "small too")
        .send()
        .await;
    assert_eq!(kept.status(), StatusCode::OK, "{}", kept.text());
    let got: Value = kept.json();
    let names: Vec<&str> = got["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file[1].as_str().unwrap())
        .collect();
    assert_eq!(names, ["a.txt", "c.txt"]);
    assert_eq!(got["refused"], json!([["photo", "file-too-large"]]));
    assert_eq!(uploads.kept(), []);

    // Refused by the application as it starts, and by its sink as its bytes come.
    let given = tester
        .post_resource::<Given>(())
        .attach("photo", "bad.txt", "text/plain", "no")
        .attach("photo", "capped.txt", "text/plain", "x".repeat(2000))
        .attach("photo", "good.txt", "text/plain", "yes")
        .field("caption", "after")
        .send()
        .await;
    assert_eq!(given.status(), StatusCode::OK, "{}", given.text());
    let got: Value = given.json();
    assert_eq!(got["fields"], json!([["photo", "3 bytes"], ["caption", "after"]]));
    assert_eq!(got["refused"], json!([["photo", "not-this-one"], ["photo", "too-big"]]));
    assert_eq!(
        seen.started(),
        [
            "photo bad.txt session",
            "photo capped.txt session",
            "photo good.txt session",
        ]
    );
    assert_eq!((Seen::get(&seen.finished), Seen::get(&seen.deleted)), (1, 1));
}

#[tokio::test]
async fn a_body_past_any_of_its_bounds_is_refused_and_keeps_no_file() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;

    let file = |name: &str| part(&file_headers("photo", name), b"bytes");
    let field = |value: &str| part(&field_headers("caption"), value.as_bytes());
    let cases: Vec<(&str, Vec<Vec<u8>>, StatusCode)> = vec![
        (
            "more parts than 8",
            (0..9).map(|_| field("a")).collect(),
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "a field of more than 32 bytes",
            vec![file("a.txt"), field(&"a".repeat(33))],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "fields of more than 48 bytes together",
            vec![file("a.txt"), field(&"a".repeat(30)), field(&"a".repeat(30))],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "more files than 3",
            vec![file("a.txt"), file("b.txt"), file("c.txt"), file("d.txt")],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "headers of more than 8 KiB",
            vec![
                file("a.txt"),
                part(
                    &format!("{}\r\nX-Pad: {}", field_headers("caption"), "a".repeat(32 * KIB)),
                    b"a",
                ),
            ],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "a file's name of more than 64 bytes",
            vec![file("a.txt"), file(&format!("{}.txt", "a".repeat(64)))],
            StatusCode::BAD_REQUEST,
        ),
        (
            "a body of more than 64 KiB",
            vec![
                file("a.txt"),
                part(&file_headers("photo", "b.txt"), &vec![b'a'; 64 * KIB]),
            ],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "a part that is a multipart body of its own",
            vec![
                file("a.txt"),
                part(
                    "Content-Disposition: form-data; name=\"photo\"\r\nContent-Type: multipart/mixed; boundary=inner",
                    b"--inner\r\nContent-Disposition: file; filename=\"b.txt\"\r\n\r\nb\r\n--inner--",
                ),
            ],
            StatusCode::BAD_REQUEST,
        ),
        (
            "a body that ends before its last boundary",
            vec![
                file("a.txt"),
                b"--bails-test-boundary\r\nContent-Disposition: form-data; name=\"x\"\r\n\r\nx".to_vec(),
            ],
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (case, parts, status) in cases {
        let mut body = parts.concat();
        if !case.contains("ends before") {
            body.extend(end());
        }
        let kept = tester
            .post_resource::<Kept>(())
            .body(&kind(), body.clone())
            .send()
            .await;
        assert_eq!(kept.status(), status, "{case}: {}", kept.text());
        assert_eq!(uploads.kept(), [], "{case}");
    }

    // The same through the application's sinks, which delete what they kept.
    let many = [0, 1, 2, 3, 4].map(|n| part(&file_headers("photo", &format!("{n}.txt")), b"bytes"));
    let given = tester
        .post_resource::<Given>(())
        .body(&kind(), [many.concat(), end()].concat())
        .send()
        .await;
    assert_eq!(given.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!((Seen::get(&seen.finished), Seen::get(&seen.deleted)), (0, 4));

    // A boundary longer than the 70 characters of RFC 2046, and a body that is no multipart.
    let long = "b".repeat(71);
    let long_boundary = tester
        .post_resource::<Kept>(())
        .body(
            &format!("multipart/form-data; boundary={long}"),
            format!(
                "--{long}\r\n{}\r\n\r\nx\r\n--{long}--\r\n",
                file_headers("photo", "a.txt")
            ),
        )
        .send()
        .await;
    assert_eq!(long_boundary.status(), StatusCode::BAD_REQUEST);
    let json = tester
        .post_resource::<Kept>(())
        .body("application/json", "{}")
        .send()
        .await;
    assert_eq!(json.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[tokio::test]
async fn a_body_that_breaks_off_keeps_no_file() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;
    // A file whole, then another whose bytes break off.
    let start = Bytes::from(
        [
            part(&file_headers("photo", "a.txt"), b"whole"),
            format!("--{BOUNDARY}\r\n{}\r\n\r\n", file_headers("photo", "b.txt")).into_bytes(),
        ]
        .concat(),
    );
    let pieces = move || std::iter::once(start.clone()).chain((0..10).map(|_| Bytes::from_static(b"half of it")));

    let kept = tester
        .post_resource::<Kept>(())
        .pieces(&kind(), pieces())
        .breaks_off()
        .send()
        .await;
    assert_eq!(kept.status(), StatusCode::BAD_REQUEST);
    assert_eq!(uploads.kept(), []);

    let given = tester
        .post_resource::<Given>(())
        .pieces(&kind(), pieces())
        .breaks_off()
        .send()
        .await;
    assert_eq!(given.status(), StatusCode::BAD_REQUEST);
    assert_eq!(seen.started(), ["photo a.txt session", "photo b.txt session"]);
    assert_eq!((Seen::get(&seen.finished), Seen::get(&seen.deleted)), (0, 2));
}

#[tokio::test]
async fn a_large_file_reaches_its_sink_in_small_pieces_as_it_comes() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;
    // 16 MiB in pieces of 1 MiB, each made only when the application asks for it.
    let head = Bytes::from(format!("--{BOUNDARY}\r\n{}\r\n\r\n", file_headers("video", "big.bin")));
    let made = seen.clone();
    let middle = (0..16).map(move |_| {
        made.made.fetch_add(1, Ordering::SeqCst);
        Bytes::from(vec![7u8; KIB * KIB])
    });
    let tail = Bytes::from(format!("\r\n--{BOUNDARY}--\r\n"));
    let pieces = std::iter::once(head).chain(middle).chain(std::iter::once(tail));

    let answer = tester.post_resource::<Given>(()).pieces(&kind(), pieces).send().await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    let got: Value = answer.json();
    assert_eq!(got["fields"], json!([["video", "16777216 bytes"]]));
    assert_eq!(Seen::get(&seen.written), 16 * KIB as u64 * KIB as u64);
    // The parser took the body 8 KiB at a time.
    assert!(
        Seen::get(&seen.largest) <= 8 * KIB as u64,
        "{}",
        Seen::get(&seen.largest)
    );
}

#[tokio::test]
async fn headers_or_a_preamble_that_never_end_are_refused_after_a_few_pieces() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;

    // Headers that go on and on, made only as the application asks for them.
    let made = seen.clone();
    let head = Bytes::from(format!("--{BOUNDARY}\r\n{}\r\n", field_headers("caption")));
    let padding = (0..100_000).map(move |_| {
        made.made.fetch_add(1, Ordering::SeqCst);
        Bytes::from(format!("X-Pad: {}\r\n", "a".repeat(4 * KIB)))
    });
    let headers = tester
        .post_resource::<Given>(())
        .pieces(&kind(), std::iter::once(head).chain(padding))
        .send()
        .await;
    assert_eq!(headers.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let pieces = Seen::get(&seen.made);
    assert!(pieces <= 8, "the parser took {pieces} pieces of 4 KiB of headers");

    // Bytes before the first boundary that never end.
    seen.made.store(0, Ordering::SeqCst);
    let made = seen.clone();
    let preamble = (0..100_000).map(move |_| {
        made.made.fetch_add(1, Ordering::SeqCst);
        Bytes::from(vec![b'a'; 4 * KIB])
    });
    let before = tester.post_resource::<Given>(()).pieces(&kind(), preamble).send().await;
    assert_eq!(before.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let pieces = Seen::get(&seen.made);
    assert!(
        pieces <= 8,
        "the parser took {pieces} pieces of 4 KiB before the first boundary"
    );
    assert_eq!(seen.started(), Vec::<String>::new());
}

#[tokio::test]
async fn a_resource_for_anyone_gives_its_sinks_no_session() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = Tester::new(app(&seen, &uploads));

    let answer = tester
        .post_resource::<Hook>(())
        .without_token()
        .attach("photo", "a.txt", "text/plain", "hook")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(seen.started(), ["photo a.txt no session"]);
    assert_eq!(Seen::get(&seen.finished), 1);
}

#[tokio::test]
async fn a_resource_that_reads_its_body_whole_reads_it_as_multipart_too() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;

    let answer = tester
        .post_resource::<Whole>(())
        .field("caption", "Whole")
        .attach("photo", "a.txt", "text/plain", "abc")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    let got: Value = answer.json();
    assert_eq!(got["caption"], "Whole");
    assert_eq!(got["files"], json!([["photo", "a.txt", 3, "text/plain", "abc"]]));
}

#[tokio::test]
async fn a_component_takes_files_with_its_resource() {
    let seen = Arc::new(Seen::default());
    let uploads = Scratch::new();
    let mut tester = tester(&seen, &uploads).await;

    let answer = tester
        .post_component_resource("photos", "add")
        .attach(
            "photo",
            "<img src=x onerror=alert(1)>\u{202e}gnp.exe",
            "image/png",
            "PNG!",
        )
        .attach("photo", "two.png", "image/png", "PNG!")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    // The name as the resource answers it, cleaned; a page escapes it as any text (`file_fields.rs` in bails-test).
    assert_eq!(answer.text(), "<img src=x onerror=alert(1)>gnp.exe, two.png");
    assert!(answer.header("bails-state").is_some(), "the new version is saved");
    assert_eq!(uploads.kept(), []);
}
