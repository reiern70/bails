//! The files of a form (#66): a submit sent as `multipart/form-data`, whose text parts are the form's fields and whose
//! file parts go to the application's `FileParts` as they come, once the request token proved where the request comes
//! from; the text the application gives in place of a file is the field's input, a file it refuses is the field's
//! error, and a file is kept only once the whole body came within the limits.

use std::sync::{Arc, Mutex};

use bails::form::{FeedbackPanel, Field, FilePart, FileParts, FileSink, FormPart, ValidationError};
use bails::{
    App, BoxFuture, Button, Component, Form, Label, Markup, Mode, Page, PageContext, RenderContext, Result, TextField,
    Texts, lens, template,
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
        assert!(!part.session_key().as_str().is_empty());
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

async fn attach(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.start::<AttachPage>(()).await;
    tester
}

/// A part of a body: a field, or a file with its name, type and bytes.
enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a str, &'a str, &'a [u8]),
}

const BOUNDARY: &str = "----bails-test-boundary";

/// The current page's state and request tokens, as the client sends them first.
fn tokens(tester: &Tester) -> (String, String) {
    let meta = |name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let html = tester.html();
        let at = html.find(&start).expect("the page has its tokens") + start.len();
        html[at..].split('"').next().unwrap().replace("&amp;", "&")
    };
    (meta("bails-state"), meta("bails-token"))
}

/// Posts `parts` as a `multipart/form-data` submit of the form on the current page, as the client does with a form
/// whose file input holds a file; the answer's status, and when it sends the browser to the page's new version, that
/// page becomes the current one.
async fn post(tester: &mut Tester, parts: &[Part<'_>]) -> StatusCode {
    let url = tester
        .element("form")
        .and_then(|form| form.attribute("data-bails-on-submit").map(str::to_owned))
        .expect("the form takes a submit");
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
    let request = Request::post(&url)
        .header(HOST, bails_test::HOST_NAME)
        .header(ORIGIN, "http://bails.test")
        .header(
            COOKIE,
            format!("bails-session={}", tester.cookie("bails-session").unwrap()),
        )
        .header(CONTENT_TYPE, format!("multipart/form-data; boundary={BOUNDARY}"))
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

fn logged(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

#[tokio::test]
async fn a_file_goes_to_the_applications_file_parts_and_its_field_gets_the_text_given_in_its_place() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 1024)).await;
    let (state, token) = tokens(&tester);

    let status = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", &token),
            Part::Text("title", "Trip"),
            Part::File("photo", "../holiday/beach.png", "image/png", b"PNG!"),
            Part::Text("where", ""),
            Part::Text("save", ""),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::SEE_OTHER);
    tester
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
        let (state, token) = tokens(&tester);
        let status = post(
            &mut tester,
            &[
                Part::Text("bails-state", &state),
                Part::Text("bails-token", &token),
                Part::Text("title", "Trip"),
                Part::File("photo", file, "image/png", bytes),
                Part::Text("save", ""),
            ],
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        tester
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
async fn the_files_are_kept_only_once_the_whole_body_came_within_the_limits() {
    let log = Log::default();
    let mut tester = attach(app(Some(&log), 10)).await;
    let (state, token) = tokens(&tester);
    let fields = [
        Part::Text("bails-state", &state),
        Part::Text("bails-token", &token),
        Part::Text("title", "Trip"),
    ];

    let files = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", &token),
            Part::Text("title", "Trip"),
            Part::File("photo", "a.png", "image/png", b"123456"),
            Part::File("photo", "b.png", "image/png", b"123456"),
            Part::Text("save", ""),
        ],
    )
    .await;
    assert_eq!(files, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        logged(&log),
        [
            "start photo a.png image/png after bails-state,bails-token,title",
            "start photo b.png image/png after bails-state,bails-token,title,photo",
            "dropped b.png",
            "dropped a.png",
        ]
    );

    let long = "x".repeat(257);
    let mut parts: Vec<Part<'_>> = fields.into_iter().collect();
    parts.push(Part::Text("where", &long));
    assert_eq!(post(&mut tester, &parts).await, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn without_file_parts_a_file_is_a_bad_request_and_an_empty_file_input_is_nothing() {
    let mut tester = attach(app(None, 1024)).await;
    let (state, token) = tokens(&tester);

    let file = post(
        &mut tester,
        &[
            Part::Text("bails-state", &state),
            Part::Text("bails-token", &token),
            Part::Text("title", "Trip"),
            Part::File("photo", "a.png", "image/png", b"PNG!"),
        ],
    )
    .await;
    assert_eq!(file, StatusCode::BAD_REQUEST);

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
