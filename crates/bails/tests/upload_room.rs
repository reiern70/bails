//! The room the uploaded files Bails keeps may take at once, across requests (#307): counted as their bytes come, in
//! memory and on disk, and given back when their requests end, they are persisted, or their requests are dropped; past
//! it a form's file is refused alone and a resource's multipart body with `503`; and each session to its share.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bails::form::{FeedbackPanel, FilesField, UploadedFile};
use bails::multipart::{Files, MultipartLimits};
use bails::{
    Answer, App, Button, Callers, Component, FileField, Form, Label, Mode, Page, PageContext, Resource, ResourceBody,
    ResourceContext, Result, TextField, lens, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HOST, ORIGIN, RETRY_AFTER};
use http::{Method, Request, Response};
use http_body::Frame;
use serde::{Deserialize, Serialize};
use tower_service::Service;

/// The bounds of the resources' bodies: their fields and the headers of their parts small, so that a body's length
/// tells how much of it its files are.
const LIMITS: MultipartLimits = MultipartLimits::new()
    .parts(8)
    .fields_size(1024)
    .header_size(256)
    .file_name(64);

const NO_ROOM: &str = "cannot take the file now: the server has no room for it. Try again later.";

/// A directory of its own for a test, deleted at its end: the uploads' and the kept files'.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bails-upload-room-{}-{}",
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

/// Where the application keeps the files it persists, in the requests' extensions.
#[derive(Clone)]
struct KeptDir(PathBuf);

// The resources.

/// Keeps the files of a body, persists the one of the field `keep`, and answers with each file's field and size.
async fn take(cx: &ResourceContext<'_>) -> Result<Answer> {
    let body = cx.multipart(&LIMITS, Files::Kept).await?;
    let kept = cx.extension::<KeptDir>().expect("the test keeps its files somewhere");
    if let Some(file) = body.file("keep") {
        file.persist(kept.0.join("kept")).expect("the file is kept");
    }
    let got: Vec<String> = body
        .all_files()
        .iter()
        .map(|(field, file)| format!("{field} {}", file.size()))
        .collect();
    Ok(Answer::text(got.join(", ")))
}

/// Takes files from anyone, as an API's resource: with a session or without.
struct Anyone;

impl Resource for Anyone {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const CALLERS: Callers = Callers::Anyone;
    const BODY: ResourceBody = ResourceBody::streamed().limit(16 * 1024 * 1024);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        take(cx).await
    }
}

/// Takes files from the application's pages.
struct Own;

impl Resource for Own {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed().limit(16 * 1024 * 1024);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        take(cx).await
    }
}

/// Takes files, then gives the session a new id, as a login does, while it keeps them.
struct Renewing;

impl Resource for Renewing {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed().limit(16 * 1024 * 1024);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let body = cx.multipart(&LIMITS, Files::Kept).await?;
        cx.renew_session()?;
        Ok(Answer::text(format!("{} files", body.all_files().len())))
    }
}

// A page with a form that takes files.

#[template("templates/upload_room.html")]
struct RoomView;

#[derive(Default, Serialize, Deserialize)]
struct Claim {
    title: String,
    photo: Option<UploadedFile>,
    attachments: Vec<UploadedFile>,
    got: String,
}

struct RoomPage;

impl Page for RoomPage {
    type Params = ();
    type State = Claim;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Claim> {
        Ok(Claim::default())
    }

    fn build(_state: &Claim) -> Box<dyn Component<Claim>> {
        Box::new(RoomView {
            got: Label::new(|claim: &Claim| claim.got.clone()),
            messages: FeedbackPanel::new(),
            form: Form::new(room_view::Form {
                title: TextField::new(lens!(Claim => title)),
                photo: FileField::new(lens!(Claim => photo)),
                attachments: FilesField::new(lens!(Claim => attachments)),
                save: Button::new(|claim: &mut Claim, cx| {
                    let kept = cx.extension::<KeptDir>().expect("the test keeps its files somewhere");
                    let mut got = vec![claim.title.clone()];
                    if let Some(photo) = &claim.photo {
                        got.push(format!("photo {}", photo.size()));
                        photo.persist(kept.0.join("photo")).expect("the photo is kept");
                    }
                    for file in &claim.attachments {
                        got.push(format!("attachment {}", file.size()));
                    }
                    claim.got = got.join(" | ");
                }),
            }),
        })
    }
}

fn app(scratch: &Scratch, room: Option<u64>, per_session: Option<u64>, memory: usize) -> App {
    let mut builder = App::builder()
        .mount::<RoomPage>("/claim")
        .mount_resource::<Anyone>("/anyone")
        .mount_resource::<Own>("/own")
        .mount_resource::<Renewing>("/renewing")
        .upload_dir(scratch.uploads())
        .upload_memory_limit(memory)
        .extension(KeptDir(scratch.kept()))
        .mode(Mode::Development);
    if let Some(bytes) = room {
        builder = builder.upload_room(bytes);
    }
    if let Some(bytes) = per_session {
        builder = builder.upload_room_per_session(bytes);
    }
    builder.build()
}

/// A visitor of the claim's page: a session of its own.
async fn visitor(app: &App) -> Tester {
    let mut tester = Tester::new(app.clone());
    tester.start::<RoomPage>(()).await;
    tester
}

// A body that comes as the test sends it.

const BOUNDARY: &str = "bails-test-boundary";

fn kind() -> String {
    format!("multipart/form-data; boundary={BOUNDARY}")
}

/// The start of a file part of the field `field`, before its bytes.
fn file_head(field: &str, file_name: &str) -> Bytes {
    Bytes::from(format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{file_name}\"\r\nContent-Type: \
         text/plain\r\n\r\n"
    ))
}

/// The end of a part, and of the body.
fn tail() -> Bytes {
    Bytes::from(format!("\r\n--{BOUNDARY}--\r\n"))
}

/// What a [`Fed`] body gives: the pieces the test sent, then its end or an error, as the connection breaks off.
#[derive(Clone, Default)]
struct Feed(Arc<Mutex<Feeding>>);

#[derive(Default)]
struct Feeding {
    pieces: VecDeque<io::Result<Bytes>>,
    ended: bool,
    waker: Option<Waker>,
}

impl Feed {
    fn change(&self, change: impl FnOnce(&mut Feeding)) {
        let mut feeding = self.0.lock().unwrap();
        change(&mut feeding);
        if let Some(waker) = feeding.waker.take() {
            waker.wake();
        }
    }

    fn send(&self, piece: impl Into<Bytes>) {
        let piece = piece.into();
        self.change(|feeding| feeding.pieces.push_back(Ok(piece)));
    }

    fn end(&self) {
        self.change(|feeding| feeding.ended = true);
    }

    fn break_off(&self) {
        self.change(|feeding| {
            feeding.pieces.push_back(Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "the client went away",
            )));
        });
    }
}

struct Fed(Feed);

impl http_body::Body for Fed {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let mut feeding = self.0.0.lock().unwrap();
        if let Some(piece) = feeding.pieces.pop_front() {
            return Poll::Ready(Some(piece.map(Frame::data)));
        }
        if feeding.ended {
            return Poll::Ready(None);
        }
        feeding.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// A request whose body comes as the test feeds it, running on its own until it is answered: a resource's at `path`,
/// with the session and the request token of `visitor` when it has one.
fn upload(app: &App, path: &str, visitor: Option<&Tester>) -> (Feed, tokio::task::JoinHandle<Response<bails::Body>>) {
    let feed = Feed::default();
    let mut request = Request::post(path)
        .header(HOST, bails_test::HOST_NAME)
        .header(ORIGIN, "http://bails.test")
        .header(CONTENT_TYPE, kind());
    if let Some(visitor) = visitor {
        request = request
            .header(
                COOKIE,
                format!("bails-session={}", visitor.cookie("bails-session").unwrap()),
            )
            .header(bails::resource::TOKEN_HEADER, meta(visitor, "bails-token"));
    }
    let request = request.body(Fed(feed.clone())).unwrap();
    let mut app = app.clone();
    let answer = tokio::spawn(async move { app.call(request).await.unwrap() });
    (feed, answer)
}

fn meta(tester: &Tester, name: &str) -> String {
    let start = format!("<meta name=\"{name}\" content=\"");
    let html = tester.html();
    let at = html.find(&start).expect("the page has its tokens") + start.len();
    html[at..].split('"').next().unwrap().replace("&amp;", "&")
}

/// Waits until `done`, for a second at most, while the requests running on their own go on.
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("never: {what}");
}

fn kept(app: &App) -> u64 {
    app.upload_room()
        .expect("the application gives its uploads a room")
        .kept()
}

// The tests.

#[tokio::test]
async fn without_a_room_nothing_is_counted() {
    let scratch = Scratch::new();
    let app = app(&scratch, None, None, 0);
    assert_eq!(app.upload_room(), None);
    let mut tester = visitor(&app).await;

    let answer = tester
        .post_resource::<Anyone>(())
        .attach("photo", "a.txt", "text/plain", vec![b'a'; 4096])
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(answer.text(), "photo 4096");
}

#[tokio::test]
async fn two_uploads_at_once_past_the_room_refuse_the_second_and_leave_nothing_of_it() {
    // On disk, and in memory, which counts the same.
    for memory in [0, 64 * 1024] {
        let scratch = Scratch::new();
        let app = app(&scratch, Some(100), None, memory);
        let mut tester = visitor(&app).await;
        let on_disk = usize::from(memory == 0);

        // A first upload holds 60 bytes of its file while the rest of its body has not come.
        let (first, answer) = upload(&app, "/anyone", None);
        first.send(file_head("photo", "first.txt"));
        first.send(vec![b'1'; 60]);
        until("the first file's bytes are kept", || kept(&app) == 60).await;
        assert_eq!(scratch.uploaded().len(), on_disk);

        // A resource's body past the room: refused whole, to try again later.
        let second = tester
            .post_resource::<Anyone>(())
            .attach("photo", "second.txt", "text/plain", vec![b'2'; 50])
            .send()
            .await;
        assert_eq!(second.status(), StatusCode::SERVICE_UNAVAILABLE, "{memory}");
        assert_eq!(second.header(RETRY_AFTER), Some("5"));
        assert_eq!(second.text(), "Service Unavailable", "nothing of sizes or paths");
        assert_eq!(kept(&app), 60, "it gave back what it took");
        assert_eq!(scratch.uploaded().len(), on_disk, "{memory}: nothing of it kept");

        // A form's file past the room: refused alone, the form showing its error with what the user typed.
        tester
            .form("form")
            .fill("title", "Window")
            .attach("photo", "third.png", "image/png", vec![b'3'; 50])
            .submit_with("save")
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_feedback("messages", &[&format!("photo {NO_ROOM}")])
            .assert_value("form:title", "Window")
            .assert_text("got", "");
        assert_eq!(kept(&app), 60);
        assert_eq!(scratch.uploaded().len(), on_disk, "{memory}: nothing of it kept");
        assert_eq!(app.upload_room().unwrap().refused(), 2);

        // The first ends: it takes its file, and gives its room back.
        first.send(tail());
        first.end();
        let answer = answer.await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(kept(&app), 0);
        assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());

        // Then the others fit.
        let second = tester
            .post_resource::<Anyone>(())
            .attach("photo", "second.txt", "text/plain", vec![b'2'; 50])
            .send()
            .await;
        assert_eq!(second.status(), StatusCode::OK);
        assert_eq!(second.text(), "photo 50");
        tester
            .form("form")
            .fill("title", "Window")
            .attach("photo", "third.png", "image/png", vec![b'3'; 50])
            .submit_with("save")
            .await;
        tester
            .assert_feedback("messages", &[])
            .assert_text("got", "Window | photo 50");
        assert_eq!(kept(&app), 0);
    }
}

#[tokio::test]
async fn the_room_is_given_back_when_a_request_ends_persisted_files_included() {
    let scratch = Scratch::new();
    let app = app(&scratch, Some(1000), None, 16);
    let mut tester = visitor(&app).await;

    // One file persisted, one left to go with the request, and one in memory.
    let answer = tester
        .post_resource::<Anyone>(())
        .attach("keep", "kept.txt", "text/plain", vec![b'k'; 300])
        .attach("photo", "gone.txt", "text/plain", vec![b'g'; 300])
        .attach("photo", "small.txt", "text/plain", "small")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(answer.text(), "keep 300, photo 300, photo 5");
    assert_eq!(fs::read(scratch.kept().join("kept")).unwrap(), vec![b'k'; 300]);
    assert_eq!(kept(&app), 0);
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());

    // The room is whole again: a body that takes all of it fits.
    let answer = tester
        .post_resource::<Anyone>(())
        .attach("photo", "all.txt", "text/plain", vec![b'a'; 1000])
        .send()
        .await;
    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());

    // A form's photo persisted by its handler, an attachment left.
    tester
        .form("form")
        .fill("title", "Door")
        .attach("photo", "door.png", "image/png", vec![b'd'; 400])
        .attach("attachments", "note.txt", "text/plain", vec![b'n'; 400])
        .submit_with("save")
        .await;
    tester.assert_text("got", "Door | photo 400 | attachment 400");
    assert_eq!(kept(&app), 0);
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
    assert_eq!(app.upload_room().unwrap().refused(), 0);
}

#[tokio::test]
async fn a_request_dropped_or_broken_off_while_its_body_comes_gives_its_room_back() {
    let scratch = Scratch::new();
    let app = app(&scratch, Some(100), None, 0);

    // The client goes away: the server drops the request's future.
    let (feed, answer) = upload(&app, "/anyone", None);
    feed.send(file_head("photo", "a.txt"));
    feed.send(vec![b'a'; 60]);
    until("the file's bytes are kept", || kept(&app) == 60).await;
    answer.abort();
    assert!(answer.await.unwrap_err().is_cancelled());
    assert_eq!(kept(&app), 0);
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());

    // The body breaks off.
    let (feed, answer) = upload(&app, "/anyone", None);
    feed.send(file_head("photo", "a.txt"));
    feed.send(vec![b'a'; 60]);
    until("the file's bytes are kept", || kept(&app) == 60).await;
    feed.break_off();
    assert_eq!(answer.await.unwrap().status(), StatusCode::BAD_REQUEST);
    assert_eq!(kept(&app), 0);
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn each_session_keeps_to_its_share_and_those_without_one_share_one() {
    let scratch = Scratch::new();
    let app = app(&scratch, None, Some(100), 0);
    let mut ana = visitor(&app).await;
    let mut bea = visitor(&app).await;

    // Ana holds 60 bytes of her share.
    let (feed, answer) = upload(&app, "/own", Some(&ana));
    feed.send(file_head("photo", "a.txt"));
    feed.send(vec![b'a'; 60]);
    until("Ana's bytes are kept", || kept(&app) == 60).await;
    assert_eq!(app.upload_room().unwrap().sessions(), 1);

    // 50 more of hers do not fit; 50 of Bea's do.
    let more = ana
        .post_resource::<Own>(())
        .attach("photo", "b.txt", "text/plain", vec![b'b'; 50])
        .send()
        .await;
    assert_eq!(more.status(), StatusCode::SERVICE_UNAVAILABLE);
    ana.form("form")
        .attach("photo", "b.png", "image/png", vec![b'b'; 50])
        .submit_with("save")
        .await;
    ana.assert_feedback("messages", &[&format!("photo {NO_ROOM}")]);
    let beas = bea
        .post_resource::<Own>(())
        .attach("photo", "b.txt", "text/plain", vec![b'b'; 50])
        .send()
        .await;
    assert_eq!(beas.status(), StatusCode::OK, "{}", beas.text());

    // The requests without a session share one share.
    let (nobody, nobodys) = upload(&app, "/anyone", None);
    nobody.send(file_head("photo", "n.txt"));
    nobody.send(vec![b'n'; 60]);
    until("the bytes without a session are kept", || kept(&app) == 120).await;
    assert_eq!(app.upload_room().unwrap().sessions(), 2);
    let (other, others) = upload(&app, "/anyone", None);
    other.send(file_head("photo", "o.txt"));
    other.send(vec![b'o'; 50]);
    other.send(tail());
    other.end();
    assert_eq!(others.await.unwrap().status(), StatusCode::SERVICE_UNAVAILABLE);

    for (feed, answer) in [(feed, answer), (nobody, nobodys)] {
        feed.send(tail());
        feed.end();
        assert_eq!(answer.await.unwrap().status(), StatusCode::OK);
    }
    let room = app.upload_room().unwrap();
    assert_eq!((room.kept(), room.sessions(), room.refused()), (0, 0, 3));

    // Ana's share is whole again.
    let more = ana
        .post_resource::<Own>(())
        .attach("photo", "b.txt", "text/plain", vec![b'b'; 100])
        .send()
        .await;
    assert_eq!(more.status(), StatusCode::OK);
}

#[tokio::test]
async fn an_upload_gives_back_to_the_session_it_began_in_when_the_session_gets_a_new_id() {
    let scratch = Scratch::new();
    let app = app(&scratch, None, Some(100), 0);
    let mut tester = visitor(&app).await;
    let before = tester.cookie("bails-session").unwrap().to_owned();

    let answer = tester
        .post_resource::<Renewing>(())
        .attach("photo", "a.txt", "text/plain", vec![b'a'; 80])
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_ne!(
        tester.cookie("bails-session").unwrap(),
        before,
        "the session has a new id"
    );
    let room = app.upload_room().unwrap();
    assert_eq!(
        (room.kept(), room.sessions()),
        (0, 0),
        "nothing is left counted for the old one"
    );
}

#[tokio::test]
async fn a_body_whose_length_says_its_files_cannot_fit_is_refused_before_they_are_kept() {
    let scratch = Scratch::new();
    let app = app(&scratch, Some(16 * 1024), None, 0);
    let mut tester = visitor(&app).await;

    // A resource's: before any of it is read.
    let made = Arc::new(AtomicUsize::new(0));
    let making = made.clone();
    let pieces = std::iter::once(file_head("photo", "big.bin"))
        .chain((0..64).map(|_| Bytes::from(vec![b'b'; 1024])))
        .chain(std::iter::once(tail()))
        .inspect(move |_| {
            making.fetch_add(1, Ordering::SeqCst);
        });
    let answer = tester
        .post_resource::<Anyone>(())
        .pieces(&kind(), pieces)
        .header(CONTENT_LENGTH, &(64 * 1024 + 200).to_string())
        .send()
        .await;
    assert_eq!(answer.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(made.load(Ordering::SeqCst), 0, "none of it was read");

    // A form's: each of its files refused, the small one too, as they could not all be kept; the rest of the form
    // kept.
    tester
        .form("form")
        .fill("title", "Roof")
        .attach("photo", "small.png", "image/png", vec![b's'; 10])
        .attach(
            "attachments",
            "huge.bin",
            "application/octet-stream",
            vec![b'h'; 10 * 1024 * 1024],
        )
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_feedback(
            "messages",
            &[&format!("photo {NO_ROOM}"), &format!("attachments {NO_ROOM}")],
        )
        .assert_value("form:title", "Roof")
        .assert_text("got", "");
    let room = app.upload_room().unwrap();
    assert_eq!(
        (room.kept(), room.refused()),
        (0, 2),
        "each body refused once, before any of its bytes"
    );
    assert_eq!(scratch.uploaded(), Vec::<PathBuf>::new());
}
