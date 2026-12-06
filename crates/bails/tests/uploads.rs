//! Resources that take uploads (#178): bodies streamed as they come, within limits of their own, to mounted resources
//! and to components' resources, and nothing of a body read before the request was checked.
//!
//! What the application's JavaScript sends is driven with the tester. What the protocol says, the bodies never read,
//! the declared sizes and the bodies that stop coming, goes through requests built by hand.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context, Poll};

use bails::access::{Access, AccessContext, AccessRule, Requested};
use bails::form::{FileSink, ValidationError};
use bails::push::Timer;
use bails::{
    Answer, App, BoxFuture, Callers, Component, ComponentExt, Error, ErrorKind, Label, Markup, Page, PageContext,
    Params, RenderContext, Resource, ResourceBody, ResourceContext, Result, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http::{Method, Request, StatusCode};
use http_body::Frame;
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower_service::Service;

const MIB: usize = 1024 * 1024;

// What the sinks saw.

/// What the resources' sinks and the tests' bodies did, shared through the requests' extensions.
#[derive(Default)]
struct Stats {
    /// The pieces a body made so far.
    made: AtomicU64,
    /// The pieces a sink took so far.
    taken: AtomicU64,
    /// The most pieces made and not taken yet, at once.
    most_in_flight: AtomicU64,
    written: AtomicU64,
    finished: AtomicU64,
    /// The sinks dropped without finishing: what they kept was deleted.
    deleted: AtomicU64,
}

impl Stats {
    fn get(counter: &AtomicU64) -> u64 {
        counter.load(Ordering::SeqCst)
    }

    /// `count` pieces of `size` bytes, each made only when the application asks for it, noting how many were made
    /// and not taken yet.
    fn pieces(self: &Arc<Self>, count: usize, size: usize) -> impl Iterator<Item = Bytes> + Send + 'static {
        let stats = self.clone();
        (0..count).map(move |_| {
            let made = stats.made.fetch_add(1, Ordering::SeqCst) + 1;
            let taken = stats.taken.load(Ordering::SeqCst);
            stats.most_in_flight.fetch_max(made - taken, Ordering::SeqCst);
            Bytes::from(vec![7u8; size])
        })
    }
}

/// A sink that counts what it is given and keeps nothing; it refuses a file past `refuse_past` bytes.
struct Counting {
    stats: Arc<Stats>,
    refuse_past: Option<u64>,
    written: u64,
    finished: bool,
}

impl Counting {
    fn new(stats: Arc<Stats>, refuse_past: Option<u64>) -> Box<Self> {
        Box::new(Self {
            stats,
            refuse_past,
            written: 0,
            finished: false,
        })
    }
}

impl FileSink for Counting {
    fn write(&mut self, bytes: &[u8]) -> std::result::Result<(), ValidationError> {
        self.written += bytes.len() as u64;
        self.stats.taken.fetch_add(1, Ordering::SeqCst);
        self.stats.written.fetch_add(bytes.len() as u64, Ordering::SeqCst);
        match self.refuse_past {
            Some(most) if self.written > most => Err(ValidationError::new("file-too-large")),
            _ => Ok(()),
        }
    }

    fn finish(mut self: Box<Self>) -> io::Result<String> {
        self.finished = true;
        self.stats.finished.fetch_add(1, Ordering::SeqCst);
        Ok(format!("kept {} bytes", self.written))
    }
}

impl Drop for Counting {
    fn drop(&mut self) {
        if !self.finished {
            self.stats.deleted.fetch_add(1, Ordering::SeqCst);
        }
    }
}

// The resources.

/// Takes files of up to 128 MiB by `POST` or `PUT`, streamed into a sink, which refuses those past the size the
/// request's `x-refuse-past` header names.
struct Inbox;

impl Resource for Inbox {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST, Method::PUT];
    const BODY: ResourceBody = ResourceBody::streamed().limit(128 * MIB as u64);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        assert!(cx.body().is_empty(), "a streamed body is no whole one");
        let stats = cx.extension::<Arc<Stats>>().expect("the stats").clone();
        let refuse_past = cx
            .headers()
            .get("x-refuse-past")
            .and_then(|value| value.to_str().ok()?.parse().ok());
        let body = cx.body_stream()?;
        assert_eq!(body.limit(), 128 * MIB as u64);
        assert_eq!(
            cx.body_stream().unwrap_err().kind(),
            ErrorKind::Internal,
            "a stream is taken once"
        );
        match body.write_to(Counting::new(stats, refuse_past)).await? {
            Ok(kept) => Answer::json(&json!({ "kept": kept })),
            Err(refused) => Ok(Answer::text(format!("{refused:?}")).with_status(StatusCode::UNPROCESSABLE_ENTITY)),
        }
    }
}

/// Streams its bodies, keeping the application's limit.
struct Small;

impl Resource for Small {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let stats = cx.extension::<Arc<Stats>>().expect("the stats").clone();
        let body = cx.body_stream()?;
        let kept = body.write_to(Counting::new(stats, None)).await?;
        Ok(Answer::text(kept.expect("nothing is refused")))
    }
}

/// A webhook: from anyone, streamed, counted piece by piece.
struct Hook;

impl Resource for Hook {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const CALLERS: Callers = Callers::Anyone;
    const BODY: ResourceBody = ResourceBody::streamed().limit(4096);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let mut body = cx.body_stream()?;
        let mut pieces = 0;
        while body.chunk().await?.is_some() {
            pieces += 1;
        }
        Answer::json(&json!({ "bytes": body.read(), "pieces": pieces, "session": cx.session_id().is_some() }))
    }
}

/// Takes compressed bodies as they come, compressed.
struct Compressed;

impl Resource for Compressed {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed().limit(4096).encoded();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let mut body = cx.body_stream()?;
        while body.chunk().await?.is_some() {}
        Ok(Answer::text(body.read().to_string()))
    }
}

#[derive(Serialize, Deserialize)]
struct Door {
    door: u8,
}

/// Refuses door 0 to everyone, and sends anyone at door 1 to sign in.
struct Guarded;

impl Resource for Guarded {
    type Params = Door;
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed();

    async fn respond(_params: Door, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text("in"))
    }

    fn access(params: &Door, _cx: &AccessContext<'_>) -> Access {
        match params.door {
            0 => Access::Deny,
            1 => Access::SignIn,
            _ => Access::Allow,
        }
    }
}

/// Takes bodies of up to 16 bytes, whole.
struct Tiny;

impl Resource for Tiny {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::whole().limit(16);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        assert!(cx.body_stream().is_err(), "a whole body has no stream");
        Ok(Answer::text(format!("{} bytes", cx.body().len())))
    }
}

// The page, with a drop zone that posts files to itself.

#[template("templates/uploads.html")]
struct UploadsView;

#[derive(Default, Serialize, Deserialize)]
struct Board {
    received: u64,
    notes: Vec<String>,
}

/// A drop zone: its resource `file` streams uploads of up to 4 KiB, and `note` takes a form whole.
struct DropZone;

impl Component<Board> for DropZone {
    fn render(&self, markup: &Markup, state: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("file");
        cx.set_attribute("data-upload-url", &url);
        cx.render_element(markup, &(), state)
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        match name {
            "file" => ResourceBody::streamed().limit(4096),
            _ => ResourceBody::whole(),
        }
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        board: &'a mut Board,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            match name {
                "file" => {
                    let mut body = cx.body_stream()?;
                    while body.chunk().await?.is_some() {}
                    board.received += body.read();
                    Answer::json(&json!({ "received": board.received }))
                }
                "note" => {
                    assert!(cx.body_stream().is_err(), "a whole body has no stream");
                    let text = params.get("text").unwrap_or_default().to_owned();
                    board.notes.push(text);
                    Answer::json(&board.notes)
                }
                _ => Err(Error::new(ErrorKind::NotFound, format!("no resource {name}"))),
            }
        })
    }
}

struct UploadsPage;

impl Page for UploadsPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_state: &Board) -> Box<dyn Component<Board>> {
        Box::new(UploadsView {
            drop: DropZone,
            received: Label::new(|board: &Board| board.received.to_string()),
            hidden: DropZone.visible_when(|_: &Board| false),
        })
    }
}

/// Refuses the components' resources of a request with an `x-deny` header.
struct DenyMarked;

impl AccessRule for DenyMarked {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        if cx.requested() == Requested::ComponentResource && cx.header("x-deny").is_some() {
            Access::Deny
        } else {
            Access::Allow
        }
    }
}

fn app(stats: &Arc<Stats>) -> App {
    App::builder()
        .mount::<UploadsPage>("/uploads")
        .mount_resource::<Inbox>("/inbox")
        .mount_resource::<Small>("/small")
        .mount_resource::<Hook>("/hook")
        .mount_resource::<Compressed>("/compressed")
        .mount_resource::<Guarded>("/guarded/{door}")
        .mount_resource::<Tiny>("/tiny")
        .body_limit(1024)
        .access_rule(DenyMarked)
        .extension(stats.clone())
        .build()
}

// Bodies of requests built by hand.

/// A body that notes whether anything asked for its bytes.
struct Watched {
    read: Arc<AtomicBool>,
}

impl http_body::Body for Watched {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        self.read.store(true, Ordering::SeqCst);
        Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(b"a byte")))))
    }
}

/// A body that gives one piece, then never another.
struct Stalled {
    given: bool,
}

impl http_body::Body for Stalled {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        if self.given {
            return Poll::Pending;
        }
        self.given = true;
        Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(b"first")))))
    }
}

/// A browser whose requests are built by hand.
struct Browser {
    app: App,
    cookie: Option<String>,
}

struct Answered {
    status: StatusCode,
    body: String,
}

impl Answered {
    /// The content of the `<meta name="…">` element.
    fn meta(&self, name: &str) -> String {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = self
            .body
            .find(&start)
            .unwrap_or_else(|| panic!("no meta {name} in {}", self.body))
            + start.len();
        self.body[from..].split('"').next().unwrap().replace("&amp;", "&")
    }
}

impl Browser {
    fn new(app: App) -> Self {
        Self { app, cookie: None }
    }

    async fn send<B>(&mut self, request: http::request::Builder, body: B) -> Answered
    where
        B: http_body::Body<Data = Bytes> + Send + 'static,
        B::Error: Into<bails::BoxError>,
    {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = self.app.call(request.body(body).unwrap()).await.unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        Answered {
            status: parts.status,
            body: String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap(),
        }
    }

    /// Opens the uploads page, which makes the session: the page's state token, without its render, and the session's
    /// request token.
    async fn open(&mut self) -> (String, String) {
        let page = self.send(Request::get("/uploads"), http_body_util::Empty::new()).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.body);
        let state = page.meta("bails-state");
        let state = state.split('~').next().unwrap().to_owned();
        (state, page.meta("bails-token"))
    }

    /// Sends `request` with a body that notes whether it was read: the answer, and whether it was.
    async fn send_unread(&mut self, request: http::request::Builder) -> (Answered, bool) {
        let read = Arc::new(AtomicBool::new(false));
        let answered = self.send(request, Watched { read: read.clone() }).await;
        (answered, read.load(Ordering::SeqCst))
    }
}

fn post(url: &str) -> http::request::Builder {
    Request::post(url).header(ORIGIN, "http://app.test")
}

// The tests.

#[tokio::test]
async fn a_large_body_goes_to_its_sink_piece_by_piece_and_never_whole() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));
    tester.start::<UploadsPage>(()).await;

    // 64 MiB, in pieces of 64 KiB made only when the application asks for them.
    let answer = tester
        .post_resource::<Inbox>(())
        .pieces("application/octet-stream", stats.pieces(1024, 64 * 1024))
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(
        answer.json::<Value>(),
        json!({ "kept": format!("kept {} bytes", 64 * MIB) })
    );
    assert_eq!(Stats::get(&stats.written), 64 * MIB as u64);
    assert_eq!(Stats::get(&stats.made), 1024);
    assert!(
        Stats::get(&stats.most_in_flight) <= 2,
        "{} pieces were held at once",
        Stats::get(&stats.most_in_flight)
    );
    assert_eq!((Stats::get(&stats.finished), Stats::get(&stats.deleted)), (1, 0));
}

#[tokio::test]
async fn a_body_past_its_limit_is_refused_and_its_sink_deletes_what_it_kept() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));
    tester.start::<UploadsPage>(()).await;

    // The application's limit, 1 KiB, which a streamed body keeps unless its resource says otherwise.
    let whole = tester
        .post_resource::<Small>(())
        .pieces("application/octet-stream", stats.pieces(4, 256))
        .send()
        .await;
    assert_eq!(whole.status(), StatusCode::OK, "{}", whole.text());
    assert_eq!(whole.text(), "kept 1024 bytes");

    let over = tester
        .post_resource::<Small>(())
        .pieces("application/octet-stream", stats.pieces(5, 256))
        .send()
        .await;
    assert_eq!(over.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!((Stats::get(&stats.finished), Stats::get(&stats.deleted)), (1, 1));
    assert_eq!(
        Stats::get(&stats.written),
        1024 + 1024,
        "the piece past the limit never reached the sink"
    );
}

#[tokio::test]
async fn a_body_that_says_it_is_too_large_is_refused_before_it_is_read() {
    let stats = Arc::new(Stats::default());
    let mut browser = Browser::new(app(&stats));
    let (_, token) = browser.open().await;

    for (url, length) in [("/inbox", "999999999999"), ("/small", "1025"), ("/tiny", "17")] {
        let (answered, read) = browser
            .send_unread(post(url).header("bails-token", &token).header(CONTENT_LENGTH, length))
            .await;
        assert_eq!(
            answered.status,
            StatusCode::PAYLOAD_TOO_LARGE,
            "{url}: {}",
            answered.body
        );
        assert!(!read, "{url}: the body was read");
    }

    // At its limit, a whole body is read.
    let (answered, read) = browser
        .send_unread(post("/tiny").header("bails-token", &token).header(CONTENT_LENGTH, "16"))
        .await;
    assert_eq!(answered.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", answered.body);
    assert!(read, "the body says 16 bytes, and brings more");
}

#[tokio::test]
async fn nothing_of_a_body_is_read_before_the_request_was_checked() {
    let stats = Arc::new(Stats::default());
    let mut browser = Browser::new(app(&stats));
    let mut stranger = Browser::new(app(&stats));
    let (_, token) = browser.open().await;
    let site = "http://app.test";

    let refusals: Vec<(&str, http::request::Builder, StatusCode)> = vec![
        (
            "a method it does not take",
            Request::get("/inbox"),
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            "a method it does not take",
            Request::delete("/inbox")
                .header(ORIGIN, site)
                .header("bails-token", &token),
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            "its own access",
            post("/guarded/0").header("bails-token", &token),
            StatusCode::FORBIDDEN,
        ),
        (
            "nobody signed in",
            post("/guarded/1").header("bails-token", &token),
            StatusCode::FORBIDDEN,
        ),
        (
            "another site",
            Request::post("/inbox")
                .header(ORIGIN, "https://evil.example")
                .header("bails-token", &token),
            StatusCode::FORBIDDEN,
        ),
        ("no token", post("/inbox"), StatusCode::FORBIDDEN),
        (
            "a forged token",
            post("/inbox").header("bails-token", "forged"),
            StatusCode::FORBIDDEN,
        ),
        (
            "a token in a form's body, which a streamed body cannot bring",
            post("/inbox").header(CONTENT_TYPE, "application/x-www-form-urlencoded"),
            StatusCode::FORBIDDEN,
        ),
        (
            "a compressed body",
            post("/inbox")
                .header("bails-token", &token)
                .header(CONTENT_ENCODING, "gzip"),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
    ];
    for (why, request, status) in refusals {
        let (answered, read) = browser.send_unread(request).await;
        assert_eq!(answered.status, status, "{why}: {}", answered.body);
        assert!(!read, "{why}: the body was read");
    }

    let (answered, read) = stranger.send_unread(post("/inbox").header("bails-token", &token)).await;
    assert_eq!(answered.status, StatusCode::FORBIDDEN, "no session");
    assert!(!read, "no session: the body was read");

    assert_eq!(Stats::get(&stats.taken), 0);
    // A door that lets the request in reads its body.
    let (answered, read) = browser
        .send_unread(post("/guarded/2").header("bails-token", &token))
        .await;
    assert_eq!(answered.status, StatusCode::OK, "{}", answered.body);
    assert!(!read, "the resource did not ask for its body");
}

#[tokio::test]
async fn a_token_in_a_forms_body_is_checked_once_the_body_was_read() {
    let stats = Arc::new(Stats::default());
    let mut browser = Browser::new(app(&stats));
    let (_, token) = browser.open().await;
    let form = |token: &str| http_body_util::Full::new(Bytes::from(format!("bails-token={token}")));

    let taken = browser
        .send(
            post("/tiny").header(CONTENT_TYPE, "application/x-www-form-urlencoded"),
            form(&token[..4.min(token.len())]),
        )
        .await;
    assert_eq!(taken.status, StatusCode::FORBIDDEN, "a wrong token");

    // The token is longer than the resource takes: its body is refused before its token is checked.
    let too_long = browser
        .send(
            post("/tiny").header(CONTENT_TYPE, "application/x-www-form-urlencoded"),
            form(&token),
        )
        .await;
    assert_eq!(too_long.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn a_body_that_breaks_off_leaves_nothing_kept() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));
    tester.start::<UploadsPage>(()).await;

    let answer = tester
        .post_resource::<Inbox>(())
        .pieces("application/octet-stream", stats.pieces(8, 1024))
        .breaks_off()
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
    assert_eq!(Stats::get(&stats.written), 8 * 1024);
    assert_eq!((Stats::get(&stats.finished), Stats::get(&stats.deleted)), (0, 1));
}

#[tokio::test]
async fn a_sink_that_refuses_a_file_deletes_it_and_the_rest_is_not_read() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));
    tester.start::<UploadsPage>(()).await;

    let answer = tester
        .post_resource::<Inbox>(())
        .header("x-refuse-past".parse().unwrap(), "2048")
        .pieces("application/octet-stream", stats.pieces(100, 1024))
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::UNPROCESSABLE_ENTITY, "{}", answer.text());
    assert!(answer.text().contains("file-too-large"), "{}", answer.text());
    assert_eq!(Stats::get(&stats.made), 3, "no piece was asked for after the refusal");
    assert_eq!((Stats::get(&stats.finished), Stats::get(&stats.deleted)), (0, 1));
}

#[tokio::test]
async fn a_body_that_stops_coming_is_answered_with_408() {
    let stats = Arc::new(Stats::default());
    let mut browser = Browser::new(app(&stats));
    // The runtime's timer, whose every wait is over at once.
    let timer = Timer::new(|_| Box::pin(std::future::ready(())));

    let answered = browser
        .send(post("/hook").extension(timer), Stalled { given: false })
        .await;

    assert_eq!(answered.status, StatusCode::REQUEST_TIMEOUT, "{}", answered.body);
}

#[tokio::test]
async fn a_webhook_streams_its_body_without_a_session_or_a_token() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));

    let answer = tester
        .post_resource::<Hook>(())
        .without_token()
        .pieces("application/json", stats.pieces(3, 100))
        .send()
        .await;
    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(
        answer.json::<Value>(),
        json!({ "bytes": 300, "pieces": 3, "session": false })
    );

    let over = tester
        .post_resource::<Hook>(())
        .without_token()
        .pieces("application/json", stats.pieces(5, 1000))
        .send()
        .await;
    assert_eq!(over.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn a_compressed_body_goes_only_to_a_resource_that_takes_it_compressed() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));
    tester.start::<UploadsPage>(()).await;

    let refused = tester
        .post_resource::<Inbox>(())
        .header(CONTENT_ENCODING, "gzip")
        .body("application/octet-stream", vec![1u8; 10])
        .send()
        .await;
    assert_eq!(refused.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let identity = tester
        .post_resource::<Inbox>(())
        .header(CONTENT_ENCODING, "identity")
        .body("application/octet-stream", vec![1u8; 10])
        .send()
        .await;
    assert_eq!(identity.status(), StatusCode::OK, "{}", identity.text());

    let taken = tester
        .post_resource::<Compressed>(())
        .header(CONTENT_ENCODING, "gzip")
        .body("application/octet-stream", vec![1u8; 10])
        .send()
        .await;
    assert_eq!(taken.status(), StatusCode::OK, "{}", taken.text());
    assert_eq!(taken.text(), "10", "it is counted as it came");
}

#[tokio::test]
async fn a_component_streams_an_upload_to_itself() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));
    tester.start::<UploadsPage>(()).await;

    let answer = tester
        .post_component_resource("drop", "file")
        .pieces("application/octet-stream", stats.pieces(4, 1000))
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(answer.json::<Value>(), json!({ "received": 4000 }));
    assert!(answer.header("bails-state").is_some(), "the page's next version");

    let over = tester
        .post_component_resource("drop", "file")
        .pieces("application/octet-stream", stats.pieces(5, 1000))
        .send()
        .await;
    assert_eq!(over.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let refused = tester
        .post_component_resource("drop", "file")
        .token("forged")
        .pieces("application/octet-stream", stats.pieces(1, 10))
        .send()
        .await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_components_form_body_is_read_once_the_request_was_checked() {
    let stats = Arc::new(Stats::default());
    let mut tester = Tester::new(app(&stats));
    tester.start::<UploadsPage>(()).await;

    let answer = tester
        .post_component_resource("drop", "note")
        .body("application/x-www-form-urlencoded", "text=hello")
        .send()
        .await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(answer.json::<Value>(), json!(["hello"]));
}

#[tokio::test]
async fn nothing_of_a_components_body_is_read_before_the_request_was_checked() {
    let stats = Arc::new(Stats::default());
    let mut browser = Browser::new(app(&stats));
    let (state, token) = browser.open().await;
    let url = |path: &str, name: &str| format!("/uploads?s={state}&r={path}.{name}");

    let refusals: Vec<(&str, http::request::Builder, StatusCode)> = vec![
        (
            "the application's rule",
            post(&url("drop", "file"))
                .header("bails-token", &token)
                .header("x-deny", "1"),
            StatusCode::FORBIDDEN,
        ),
        (
            "a hidden component",
            post(&url("hidden", "file")).header("bails-token", &token),
            StatusCode::FORBIDDEN,
        ),
        (
            "a forged token",
            post(&url("drop", "file")).header("bails-token", "forged"),
            StatusCode::FORBIDDEN,
        ),
        (
            "another site",
            Request::post(url("drop", "file"))
                .header(ORIGIN, "https://evil.example")
                .header("bails-token", &token),
            StatusCode::FORBIDDEN,
        ),
        (
            "a method it does not take",
            Request::put(url("drop", "file"))
                .header(ORIGIN, "http://app.test")
                .header("bails-token", &token),
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            "a body that says it is too large",
            post(&url("drop", "file"))
                .header("bails-token", &token)
                .header(CONTENT_LENGTH, "4097"),
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            "a compressed body",
            post(&url("drop", "file"))
                .header("bails-token", &token)
                .header(CONTENT_ENCODING, "br"),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
    ];
    for (why, request, status) in refusals {
        let (answered, read) = browser.send_unread(request).await;
        assert_eq!(answered.status, status, "{why}: {}", answered.body);
        assert!(!read, "{why}: the body was read");
    }

    // A `GET` reads no body: the stream it gets ends at once.
    let (answered, read) = browser.send_unread(Request::get(url("drop", "file"))).await;
    assert_eq!(answered.status, StatusCode::OK, "{}", answered.body);
    assert!(!read, "a GET's body was read");

    // A request that brings its token in its body is read first, and cannot be streamed then.
    let form = format!("bails-token={token}");
    let in_the_body = browser
        .send(
            post(&url("drop", "file")).header(CONTENT_TYPE, "application/x-www-form-urlencoded"),
            http_body_util::Full::new(Bytes::from(form)),
        )
        .await;
    assert_eq!(in_the_body.status, StatusCode::BAD_REQUEST, "{}", in_the_body.body);
}
