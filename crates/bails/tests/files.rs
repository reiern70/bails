//! The files of a form (#66): a submit sent as `multipart/form-data`, whose text parts are the form's fields and whose
//! file parts go to the application's `FileParts` as they come, once the request token proved where the request comes
//! from; the text the application gives in place of a file is the field's input, a file it refuses is the field's
//! error, and a file is kept only once the whole body came within the limits. A form that holds a control that takes
//! files is `multipart/form-data` without JavaScript too (#124).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bails::access::{Access, AccessContext, AccessRule};
use bails::form::{FeedbackPanel, Field, FilePart, FileParts, FileSink, FormPart, ValidationError};
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, Constant, Form, Label, Markup, Mode, Page, PageContext,
    RenderContext, Result, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::Request;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN};
use http_body_util::Full;
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/attach.html")]
struct AttachView;

#[derive(Default, Serialize, Deserialize)]
struct Attach {
    title: String,
    photo: String,
    path: String,
    got: String,
}

/// A field that writes the path the request's context gives it as its input is read.
struct Where;

impl Component<Attach> for Where {
    fn render(&self, markup: &Markup, _state: &Attach, cx: &mut RenderContext<'_>) -> Result<()> {
        let name = cx.field_name();
        cx.set_attribute("name", &name);
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, Attach>> {
        Some(FormPart::Field(self))
    }
}

impl Field<Attach> for Where {
    fn update<'a>(
        &'a self,
        _input: &'a [String],
        state: &'a mut Attach,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        state.path = cx.field_path().map(ToString::to_string).unwrap_or_default();
        Box::pin(std::future::ready(Ok(())))
    }
}

struct AttachPage;

impl Page for AttachPage {
    type Params = ();
    type State = Attach;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Attach> {
        Ok(Attach::default())
    }

    fn build(_state: &Attach) -> Box<dyn Component<Attach>> {
        Box::new(AttachView {
            got: Label::new(|attach: &Attach| attach.got.clone()),
            messages: FeedbackPanel::new(),
            form: Form::new(attach_view::Form {
                title: TextField::new(lens!(Attach => title)).required(),
                photo: TextField::new(lens!(Attach => photo)),
                r#where: Where,
                save: Button::new(|attach: &mut Attach, _| {
                    attach.got = format!("{} | {} | {}", attach.title, attach.photo, attach.path);
                }),
            }),
        })
    }
}

/// What the files did, in order.
type Log = Arc<Mutex<Vec<String>>>;

/// Keeps files of 2 to 8 bytes in memory, and refuses those named `refused.png` at once.
struct Files {
    log: Log,
}

struct Sink {
    log: Log,
    name: String,
    bytes: Vec<u8>,
    finished: bool,
}

impl FileParts for Files {
    fn start(&self, part: &FilePart<'_>) -> std::result::Result<Box<dyn FileSink>, ValidationError> {
        let before: Vec<&str> = part.fields().iter().map(|(name, _)| name.as_str()).collect();
        self.log.lock().unwrap().push(format!(
            "start {} {} {} after {}",
            part.name(),
            part.file_name(),
            part.content_type().unwrap_or("-"),
            before.join(",")
        ));
        assert_eq!(part.field("title"), Some("Trip"));
        assert!(part.session_key().is_some_and(|key| !key.as_str().is_empty()));
        if part.file_name() == "refused.png" {
            return Err(ValidationError::new("not-this-one"));
        }
        Ok(Box::new(Sink {
            log: self.log.clone(),
            name: part.file_name().to_owned(),
            bytes: Vec::new(),
            finished: false,
        }))
    }
}

impl FileSink for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::result::Result<(), ValidationError> {
        self.bytes.extend_from_slice(bytes);
        if self.bytes.len() > 8 {
            return Err(ValidationError::new("too-big").with("most", 8));
        }
        Ok(())
    }

    fn end(&mut self) -> std::result::Result<(), ValidationError> {
        if self.bytes.len() < 2 {
            return Err(ValidationError::new("too-small").with("least", 2));
        }
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> std::io::Result<String> {
        self.finished = true;
        self.log.lock().unwrap().push(format!("finish {}", self.name));
        Ok(format!("kept {} ({} bytes)", self.name, self.bytes.len()))
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        if !self.finished {
            self.log.lock().unwrap().push(format!("dropped {}", self.name));
        }
    }
}

fn app(log: Option<&Log>, file_limit: u64) -> App {
    let texts = Texts::builder()
        .add(
            "en",
            "not-this-one = Not this one.\ntoo-big = { $label } is larger than { $most } bytes.\ntoo-small = { $label } is \
             smaller than { $least } bytes.",
        )
        .build()
        .unwrap();
    let builder = App::builder()
        .mount::<AttachPage>("/attach")
        .texts(texts)
        .body_limit(256)
        .file_limit(file_limit)
        .mode(Mode::Development);
    match log {
        Some(log) => builder.file_parts(Files { log: log.clone() }),
        None => builder,
    }
    .build()
}

/// The attach page, in a browser without the client's Ajax: a submit loads the page's new version whole.
async fn attach(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.set_javascript(false);
    tester.start::<AttachPage>(()).await;
    tester
}

fn logged(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

#[tokio::test]
async fn a_file_goes_to_the_applications_file_parts_and_its_field_gets_the_text_given_in_its_place() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 1024)).await;

    tester
        .form("form")
        .fill("title", "Trip")
        .attach("photo", "../holiday/beach.png", "image/png", b"PNG!")
        .submit_with("save")
        .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_feedback("messages", &[])
        .assert_text("got", "Trip | kept ../holiday/beach.png (4 bytes) | form:where");
    assert_eq!(
        logged(&log),
        [
            "start photo ../holiday/beach.png image/png after bails-state,bails-token,title",
            "finish ../holiday/beach.png",
        ]
    );
}

#[tokio::test]
async fn a_file_the_application_refuses_gives_its_field_an_error_and_is_dropped() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 1024)).await;

    for (file, bytes, message) in [
        ("refused.png", &b"PNG!"[..], "Not this one."),
        ("big.png", &b"0123456789"[..], "photo is larger than 8 bytes."),
        ("tiny.png", &b"P"[..], "photo is smaller than 2 bytes."),
    ] {
        tester
            .form("form")
            .fill("title", "Trip")
            .attach("photo", file, "image/png", bytes)
            .submit_with("save")
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_feedback("messages", &[message])
            .assert_attribute("form:photo", "aria-invalid", "true")
            .assert_value("form:title", "Trip")
            .assert_text("got", "");
    }
    assert_eq!(
        logged(&log),
        [
            "start photo refused.png image/png after bails-state,bails-token,title",
            "start photo big.png image/png after bails-state,bails-token,title",
            "dropped big.png",
            "start photo tiny.png image/png after bails-state,bails-token,title",
            "dropped tiny.png",
        ]
    );
}

#[tokio::test]
async fn the_files_are_kept_only_once_the_whole_body_came_within_the_limits() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 10)).await;

    // Two files larger together than the file limit.
    tester
        .form("form")
        .fill("title", "Trip")
        .attach("photo", "a.png", "image/png", b"123456")
        .attach("photo", "b.png", "image/png", b"123456")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        logged(&log),
        [
            "start photo a.png image/png after bails-state,bails-token,title",
            "start photo b.png image/png after bails-state,bails-token,title,photo",
            "dropped b.png",
            "dropped a.png",
        ]
    );

    // A field after the file that makes the fields larger together than the body limit.
    tester.start::<AttachPage>(()).await;
    tester
        .form("form")
        .fill("title", "Trip")
        .attach("photo", "c.png", "image/png", b"12")
        .fill("where", &"x".repeat(257))
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        logged(&log)[4..],
        [
            "start photo c.png image/png after bails-state,bails-token,title",
            "dropped c.png",
        ]
    );
}

#[tokio::test]
async fn without_file_parts_a_file_is_a_bad_request() {
    let mut tester = attach(app(None, 1024)).await;

    tester
        .form("form")
        .fill("title", "Trip")
        .attach("photo", "a.png", "image/png", b"PNG!")
        .submit_with("save")
        .await;

    tester.assert_status(StatusCode::BAD_REQUEST);
}

// What the client never sends: a file before the request token, a forged token, a file input with no file chosen.

/// A part of a body: a field, or a file with its name, type and bytes.
enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a str, &'a str, &'a [u8]),
}

const BOUNDARY: &str = "----bails-test-boundary";

/// The current page's state and request tokens.
fn tokens(tester: &Tester) -> (String, String) {
    let meta = |name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let html = tester.html();
        let at = html.find(&start).expect("the page has its tokens") + start.len();
        html[at..].split('"').next().unwrap().replace("&amp;", "&")
    };
    (meta("bails-state"), meta("bails-token"))
}

/// Posts `parts`, in their order, as a `multipart/form-data` submit of the form on the current page, which no page
/// offers; the answer's status, and when it sends the browser to the page's new version, that page becomes the current
/// one.
async fn post(tester: &mut Tester, parts: &[Part<'_>]) -> StatusCode {
    let url = submit_url(tester);
    post_to(tester, &url, parts).await
}

/// The URL the form on the current page submits to.
fn submit_url(tester: &Tester) -> String {
    tester
        .element("form")
        .and_then(|form| form.attribute("data-bails-on-submit").map(str::to_owned))
        .expect("the form takes a submit")
}

/// Posts `parts` as [`post`] does, to `url`.
async fn post_to(tester: &mut Tester, url: &str, parts: &[Part<'_>]) -> StatusCode {
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        match part {
            Part::Text(name, value) => {
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
                body.extend_from_slice(value.as_bytes());
            }
            Part::File(name, file, kind, bytes) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: \
                         {kind}\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(bytes);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    send_to(tester, url, &format!("multipart/form-data; boundary={BOUNDARY}"), body).await
}

/// Posts `body`, of `content_type`, as a submit of the form on the current page, which no page offers; the answer's
/// status, and when it sends the browser to the page's new version, that page becomes the current one.
async fn send(tester: &mut Tester, content_type: &str, body: Vec<u8>) -> StatusCode {
    let url = submit_url(tester);
    send_to(tester, &url, content_type, body).await
}

/// Posts `body` as [`send`] does, to `url`.
async fn send_to(tester: &mut Tester, url: &str, content_type: &str, body: Vec<u8>) -> StatusCode {
    let request = Request::post(url)
        .header(HOST, bails_test::HOST_NAME)
        .header(ORIGIN, "http://bails.test")
        .header(
            COOKIE,
            format!("bails-session={}", tester.cookie("bails-session").unwrap()),
        )
        .header(CONTENT_TYPE, content_type)
        .body(Full::new(Bytes::from(body)))
        .unwrap();
    let answer = tester.app().clone().call(request).await.unwrap();
    let status = answer.status();
    if status == StatusCode::SEE_OTHER {
        let location = answer.headers()[LOCATION].to_str().unwrap().to_owned();
        tester.get(&location).await;
    }
    status
}

#[tokio::test]
async fn a_file_goes_nowhere_before_the_request_token_proved_the_request() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 1024)).await;
    let (state, token) = tokens(&tester);

    let after = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("title", "Trip"),
            Part::File("photo", "a.png", "image/png", b"PNG!"),
            Part::Text("bails-token", &token),
        ],
    )
    .await;
    let wrong = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", "forged"),
            Part::Text("title", "Trip"),
            Part::File("photo", "a.png", "image/png", b"PNG!"),
        ],
    )
    .await;

    assert_eq!(after, StatusCode::FORBIDDEN);
    assert_eq!(wrong, StatusCode::FORBIDDEN);
    assert_eq!(logged(&log), Vec::<String>::new());
}

#[tokio::test]
async fn a_body_that_breaks_the_bounds_of_its_parts_is_refused_before_any_file_goes_anywhere() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 1024)).await;
    let (state, token) = tokens(&tester);
    // The page's tokens and a title, then a part with `headers` and `content`, in a body of `boundary`.
    let body = |boundary: &str, headers: &str, content: &str| {
        let field = |name: &str, value: &str| {
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
        };
        format!(
            "{}{}{}--{boundary}\r\n{headers}\r\n\r\n{content}\r\n--{boundary}--\r\n",
            field("bails-state", &state),
            field("bails-token", &token),
            field("title", "Trip"),
        )
        .into_bytes()
    };
    let kind = format!("multipart/form-data; boundary={BOUNDARY}");

    // The headers of a part larger than the parser takes.
    let padded = format!(
        "Content-Disposition: form-data; name=\"title\"\r\nX-Pad: {}",
        "a".repeat(64 * 1024)
    );
    let large = send(&mut tester, &kind, body(BOUNDARY, &padded, "Trip")).await;
    // A part that is a multipart body of its own, as RFC 7578 no longer has it.
    let mixed = "Content-Disposition: form-data; name=\"photo\"\r\nContent-Type: multipart/mixed; boundary=inner";
    let inner = "--inner\r\nContent-Disposition: file; filename=\"a.png\"\r\n\r\nPNG!\r\n--inner--";
    let nested = send(&mut tester, &kind, body(BOUNDARY, mixed, inner)).await;
    // A file's name longer than the parser takes.
    let named = format!(
        "Content-Disposition: form-data; name=\"photo\"; filename=\"{}.png\"\r\nContent-Type: image/png",
        "a".repeat(2000)
    );
    let long_name = send(&mut tester, &kind, body(BOUNDARY, &named, "PNG!")).await;
    // A boundary longer than the 70 characters of RFC 2046.
    let long = "b".repeat(71);
    let file = "Content-Disposition: form-data; name=\"photo\"; filename=\"a.png\"\r\nContent-Type: image/png";
    let long_boundary = send(
        &mut tester,
        &format!("multipart/form-data; boundary={long}"),
        body(&long, file, "PNG!"),
    )
    .await;

    assert_eq!(large, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(nested, StatusCode::BAD_REQUEST);
    assert_eq!(long_name, StatusCode::BAD_REQUEST);
    assert_eq!(long_boundary, StatusCode::BAD_REQUEST);
    assert_eq!(logged(&log), Vec::<String>::new());

    // The same file within the bounds goes to the application.
    let kept = send(&mut tester, &kind, body(BOUNDARY, file, "PNG!")).await;
    assert_eq!(kept, StatusCode::SEE_OTHER);
    assert_eq!(
        logged(&log)[0],
        "start photo a.png image/png after bails-state,bails-token,title"
    );
}

#[tokio::test]
async fn a_submit_with_files_sent_again_runs_once_and_keeps_its_files_once() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 1024)).await;
    let (state, token) = tokens(&tester);
    let parts = [
        Part::Text("bails-state", &state),
        Part::Text("bails-token", &token),
        Part::Text("title", "Trip"),
        Part::File("photo", "a.png", "image/png", b"PNG!"),
        Part::Text("save", ""),
    ];

    let first = post(&mut tester, &parts).await;
    let made = tester.url().to_owned();
    // The same body again, as a double click sends it: its page's render was spent (#176), so it ends before its file,
    // which goes nowhere, and the browser goes to the version the first made.
    let again = post(&mut tester, &parts).await;

    assert_eq!((first, again), (StatusCode::SEE_OTHER, StatusCode::SEE_OTHER));
    assert_eq!(tester.url(), made);
    tester.assert_text("got", "Trip | kept a.png (4 bytes) | form:where");
    assert_eq!(
        logged(&log),
        [
            "start photo a.png image/png after bails-state,bails-token,title",
            "finish a.png",
        ]
    );
}

/// Refuses the attach page to everybody once it is shut.
struct Shut(Arc<AtomicBool>);

impl AccessRule for Shut {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        match cx.is::<AttachPage>() && self.0.load(Ordering::Relaxed) {
            true => Access::Deny,
            false => Access::Allow,
        }
    }
}

#[tokio::test]
async fn the_files_of_a_submit_no_page_or_component_takes_are_not_kept() {
    let shut = Arc::new(AtomicBool::new(false));
    let log = Log::default();
    let app = App::builder()
        .mount::<AttachPage>("/attach")
        .access_rule(Shut(shut.clone()))
        .file_parts(Files { log: log.clone() })
        .mode(Mode::Development)
        .build();
    let mut tester = attach(app).await;
    let (state, token) = tokens(&tester);
    let parts = [
        Part::Text("bails-state", &state),
        Part::Text("bails-token", &token),
        Part::Text("title", "Trip"),
        Part::File("photo", "a.png", "image/png", b"PNG!"),
        Part::Text("save", ""),
    ];
    let started_and_dropped = [
        "start photo a.png image/png after bails-state,bails-token,title",
        "dropped a.png",
    ];

    shut.store(true, Ordering::Relaxed);
    let denied = post(&mut tester, &parts).await;

    assert_eq!(denied, StatusCode::FORBIDDEN);
    assert_eq!(logged(&log), started_and_dropped);

    shut.store(false, Ordering::Relaxed);
    log.lock().unwrap().clear();
    let mut tester = attach(tester.app().clone()).await;
    let (state, token) = tokens(&tester);
    let url = submit_url(&tester);
    let elsewhere = url.replace("form.submit", "nowhere.submit");
    assert_ne!(elsewhere, url);
    let unknown = post_to(
        &mut tester,
        &elsewhere,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", &token),
            Part::Text("title", "Trip"),
            Part::File("photo", "a.png", "image/png", b"PNG!"),
        ],
    )
    .await;

    assert!(unknown.is_client_error(), "{unknown}");
    assert_eq!(logged(&log), started_and_dropped);
}

#[tokio::test]
async fn a_file_input_with_no_file_chosen_is_nothing() {
    let mut tester = attach(app(None, 1024)).await;
    let (state, token) = tokens(&tester);

    // As a browser sends a form whose enctype is multipart/form-data without the client.
    let nothing = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", &token),
            Part::Text("title", "Trip"),
            Part::File("photo", "", "application/octet-stream", b""),
            Part::Text("save", ""),
        ],
    )
    .await;

    assert_eq!(nothing, StatusCode::SEE_OTHER);
    tester.assert_text("got", "Trip | | form:where");
}

// The enctype of a form (#124): a form that holds a control that takes files is sent as `multipart/form-data` by a
// browser without JavaScript too, which would send a file's name only as `application/x-www-form-urlencoded`.

#[template("templates/enctype.html")]
struct EnctypeView;

#[derive(Default, Serialize, Deserialize)]
struct Shapes {
    title: String,
    file: String,
}

/// A field that writes its file input itself, inside its element, as an upload field does.
struct OwnFileInput;

impl Component<Shapes> for OwnFileInput {
    fn render(&self, markup: &Markup, _state: &Shapes, cx: &mut RenderContext<'_>) -> Result<()> {
        let name = cx.field_name();
        cx.open_tag(markup);
        cx.takes_files();
        let out = cx.out();
        out.markup("<input type=\"file\"");
        out.attribute("name", &name);
        out.markup(">");
        cx.close_tag(markup);
        Ok(())
    }
}

struct EnctypePage;

impl Page for EnctypePage {
    type Params = ();
    type State = Shapes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shapes> {
        Ok(Shapes::default())
    }

    fn build(_state: &Shapes) -> Box<dyn Component<Shapes>> {
        let file = || TextField::new(lens!(Shapes => file));
        Box::new(EnctypeView {
            photo: Form::new(enctype_view::Photo { file: file() }),
            plain: Form::new(enctype_view::Plain {
                title: TextField::new(lens!(Shapes => title)),
            }),
            given: Form::new(enctype_view::Given { file: file() }),
            told: Form::new(enctype_view::Told { file: file() }).set_attribute("enctype", Constant("text/plain")),
            locked: Form::new(enctype_view::Locked {
                file: file().enabled_when(Constant(false)),
            }),
            hidden: Form::new(enctype_view::Hidden {
                file: file().visible_when(Constant(false)),
            }),
            off: Form::new(enctype_view::Off { file: file() }).enabled_when(Constant(false)),
            outer: Form::new(enctype_view::Outer {
                title: TextField::new(lens!(Shapes => title)),
                inner: Form::new(enctype_view::outer::Inner { file: file() }),
            }),
            raw: Form::new(enctype_view::Raw { file: OwnFileInput }),
        })
    }
}

/// The start tag of the element of the component at `path`, as the page writes it in development.
fn start_tag<'a>(html: &'a str, path: &str) -> &'a str {
    let at = html
        .find(&format!(" bails:path=\"{path}\""))
        .unwrap_or_else(|| panic!("the page shows no `{path}`: {html}"));
    let start = html[..at].rfind('<').expect("the start of the tag");
    let end = at + html[at..].find('>').expect("the end of the tag");
    &html[start..=end]
}

#[tokio::test]
async fn a_form_that_holds_a_control_that_takes_files_is_multipart_unless_its_element_says_otherwise() {
    let app = App::builder()
        .mount::<EnctypePage>("/enctype")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<EnctypePage>(()).await;

    // A file field, one in a form inside, and a component that writes its file input itself make their forms, and
    // the forms around them, multipart; they post.
    for form in ["photo", "outer", "raw"] {
        tester
            .assert_attribute(form, "enctype", "multipart/form-data")
            .assert_attribute(form, "method", "post");
    }
    // A form inside a form is a <div> (#142): the outer <form>, which the browser posts, is multipart, and holds the
    // page's tokens, before the file.
    let inner = start_tag(tester.html(), "outer:inner");
    assert!(
        inner.starts_with("<div ") && !inner.contains("method=") && !inner.contains("enctype="),
        "{inner}"
    );
    let outer = tester.html().find(start_tag(tester.html(), "outer")).unwrap();
    let tokens = tester.html()[outer..].find("name=\"bails-token\"").unwrap();
    let file = tester.html()[outer..].find("type=\"file\"").unwrap();
    assert!(tokens < file, "{}", &tester.html()[outer..]);
    // A form without files, or whose files the browser does not send, has none.
    for form in ["plain", "locked", "hidden", "off"] {
        tester.assert_no_attribute(form, "enctype");
    }
    tester.assert_no_attribute("off", "method");
    // An enctype of the form's own, in its markup or from a behavior, stays as it is, alone.
    tester
        .assert_attribute("given", "enctype", "application/x-www-form-urlencoded")
        .assert_attribute("told", "enctype", "text/plain");
    for form in ["given", "told", "outer"] {
        assert_eq!(start_tag(tester.html(), form).matches("enctype=").count(), 1, "{form}");
    }
}
