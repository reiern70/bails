//! Files attached to a form (#111): a submit that holds a file goes as `multipart/form-data`, as the client sends it
//! (#66), and without JavaScript as the form's `enctype` says, as a browser sends it (#124): the page's tokens first,
//! then the form's fields in their order, each file in its input's place, then the button. A file input in a
//! component's element, as an upload field writes it, is the component's; the tester attaches only what a user could
//! choose.

use std::sync::{Arc, Mutex};

use bails::form::{Field, FilePart, FileParts, FileSink, FormPart, ValidationError};
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, Constant, Container, Form, Handle, Label, Markup, Mode, Page,
    PageContext, RenderContext, Result, TextField, lens, template,
};
use bails_test::{StatusCode, Tester};
use http::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};

const GOT: Handle = Handle::new();
const SENT: Handle = Handle::new();

#[template("templates/attach.html")]
struct AttachView;

#[derive(Default, Serialize, Deserialize)]
struct Attach {
    title: String,
    photo: String,
    locked: String,
    got: String,
    sent: String,
}

/// A hidden field that writes, as its input is read, the type of the body that brought it.
struct Kind;

impl Component<Attach> for Kind {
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

impl Field<Attach> for Kind {
    fn update<'a>(
        &'a self,
        _input: &'a [String],
        state: &'a mut Attach,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let kind = cx.headers().get(CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
        state.sent = kind
            .and_then(|kind| kind.split(';').next())
            .unwrap_or_default()
            .to_owned();
        Box::pin(std::future::ready(Ok(())))
    }
}

/// The fields of the attach page's form: a macro, as the form's children are of the type the template gives.
macro_rules! fields {
    () => {
        attach_view::Form {
            title: TextField::new(lens!(Attach => title)),
            photo: TextField::new(lens!(Attach => photo)),
            papers: Container::empty(),
            locked: TextField::new(lens!(Attach => locked)).enabled_when(Constant(false)),
            kind: Kind,
            save: Button::new(|attach: &mut Attach, cx| {
                attach.got = format!("{} | {}", attach.title, attach.photo);
                cx.add(&GOT);
                cx.add(&SENT);
            }),
        }
    };
}

/// The attach page, whose form is `multipart/form-data` as it holds file inputs.
struct AttachPage;

impl Page for AttachPage {
    type Params = ();
    type State = Attach;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Attach> {
        Ok(Attach::default())
    }

    fn build(_state: &Attach) -> Box<dyn Component<Attach>> {
        Box::new(AttachView {
            got: Label::new(|attach: &Attach| attach.got.clone()).handle(GOT),
            sent: Label::new(|attach: &Attach| attach.sent.clone()).handle(SENT),
            form: Form::new(fields!()),
        })
    }
}

/// The attach page, whose form says it is `application/x-www-form-urlencoded`, as a page that forgot its files.
struct PlainPage;

impl Page for PlainPage {
    type Params = ();
    type State = Attach;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Attach> {
        Ok(Attach::default())
    }

    fn build(_state: &Attach) -> Box<dyn Component<Attach>> {
        Box::new(AttachView {
            got: Label::new(|attach: &Attach| attach.got.clone()).handle(GOT),
            sent: Label::new(|attach: &Attach| attach.sent.clone()).handle(SENT),
            form: Form::new(fields!()).set_attribute("enctype", Constant("application/x-www-form-urlencoded")),
        })
    }
}

/// What the files did, in order.
type Log = Arc<Mutex<Vec<String>>>;

/// Keeps the files in memory, and logs each with the fields before it and its bytes.
struct Files {
    log: Log,
}

struct Sink {
    log: Log,
    name: String,
    bytes: Vec<u8>,
}

impl FileParts for Files {
    fn start(&self, part: &FilePart<'_>) -> std::result::Result<Box<dyn FileSink>, ValidationError> {
        let before: Vec<&str> = part.fields().iter().map(|(name, _)| name.as_str()).collect();
        self.log.lock().unwrap().push(format!(
            "{} {} {} after {}",
            part.name(),
            part.file_name(),
            part.content_type().unwrap_or("-"),
            before.join(",")
        ));
        Ok(Box::new(Sink {
            log: self.log.clone(),
            name: part.file_name().to_owned(),
            bytes: Vec::new(),
        }))
    }
}

impl FileSink for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::result::Result<(), ValidationError> {
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    fn finish(self: Box<Self>) -> std::io::Result<String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("{} holds {}", self.name, self.bytes.escape_ascii()));
        Ok(format!("kept {}", self.name))
    }
}

fn app(log: Option<&Log>) -> App {
    let builder = App::builder()
        .mount::<AttachPage>("/attach")
        .mount::<PlainPage>("/plain")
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

fn logged(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

#[tokio::test]
async fn attached_files_go_as_multipart_each_in_its_inputs_place_with_and_without_javascript() {
    for javascript in [true, false] {
        let log = Log::default();
        let mut tester = attach(app(Some(&log))).await;
        tester.set_javascript(javascript);

        tester
            .form("form")
            .fill("title", "Trip")
            .attach("photo", "beach \"1\".png", "image/png", b"PNG!")
            .attach("papers", "a.txt", "text/plain", "Line one.\r\n--not a boundary")
            .attach("papers", "b.bin", "", [0, 159, 146, 150])
            .submit_with("save")
            .await;

        tester
            .assert_status(StatusCode::OK)
            .assert_text("got", "Trip | kept beach %221%22.png")
            .assert_text("sent", "multipart/form-data");
        assert_eq!(
            logged(&log),
            [
                "photo beach %221%22.png image/png after bails-state,bails-token,title",
                "papers a.txt text/plain after bails-state,bails-token,title,photo,papers.note",
                "papers b.bin application/octet-stream after bails-state,bails-token,title,photo,papers.note,papers",
                "beach %221%22.png holds PNG!",
                "a.txt holds Line one.\\r\\n--not a boundary",
                "b.bin holds \\x00\\x9f\\x92\\x96",
            ],
            "javascript: {javascript}"
        );
    }
}

#[tokio::test]
async fn a_submit_without_files_goes_as_a_form_and_one_with_a_file_needs_the_applications_file_parts() {
    let mut tester = attach(app(None)).await;

    tester.form("form").fill("title", "Trip").submit_with("save").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("got", "Trip |")
        .assert_text("sent", "application/x-www-form-urlencoded");

    tester
        .form("form")
        .attach("photo", "a.png", "image/png", b"PNG!")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
#[should_panic(expected = "cannot attach a file to `title`: the form `form` has no file input at `form:title`")]
async fn a_file_goes_only_to_a_file_input() {
    let mut tester = attach(app(None)).await;
    tester.form("form").attach("title", "a.png", "image/png", b"PNG!");
}

#[tokio::test]
#[should_panic(expected = "cannot attach a file to `nowhere`: the form `form` has no file input at `form:nowhere`")]
async fn a_file_goes_only_to_a_field_of_the_form() {
    let mut tester = attach(app(None)).await;
    tester.form("form").attach("nowhere", "a.png", "image/png", b"PNG!");
}

#[tokio::test]
#[should_panic(expected = "cannot attach a file to `locked`: it is disabled")]
async fn a_disabled_file_input_takes_no_file() {
    let mut tester = attach(app(None)).await;
    tester.form("form").attach("locked", "a.png", "image/png", b"PNG!");
}

#[tokio::test]
#[should_panic(expected = "cannot attach a second file to `photo`")]
async fn a_file_input_without_multiple_takes_one_file() {
    let mut tester = attach(app(None)).await;
    tester
        .form("form")
        .attach("photo", "a.png", "image/png", b"PNG!")
        .attach("photo", "b.png", "image/png", b"PNG!");
}

#[tokio::test]
#[should_panic(expected = "cannot attach a file without a name to `photo`")]
async fn a_chosen_file_has_a_name() {
    let mut tester = attach(app(None)).await;
    tester.form("form").attach("photo", "", "image/png", b"PNG!");
}

#[tokio::test]
async fn without_javascript_a_multipart_form_goes_as_multipart_without_files_too() {
    let mut tester = attach(app(None)).await;
    tester.set_javascript(false);
    tester.assert_attribute("form", "enctype", "multipart/form-data");

    // Each file input without a file is a part without a file name or bytes, which the server takes for no file.
    tester.form("form").fill("title", "Trip").submit_with("save").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("got", "Trip |")
        .assert_text("sent", "multipart/form-data");
}

#[tokio::test]
async fn without_javascript_an_urlencoded_form_sends_the_names_of_its_files_only() {
    let log = Log::default();
    let mut tester = Tester::new(app(Some(&log)));
    tester.start::<PlainPage>(()).await;
    tester.set_javascript(false);

    // As a browser without JavaScript: each file's name, and no file.
    tester
        .form("form")
        .fill("title", "Trip")
        .attach("photo", "beach.png", "image/png", b"PNG!")
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("got", "Trip | beach.png")
        .assert_text("sent", "application/x-www-form-urlencoded");
    assert_eq!(logged(&log), Vec::<String>::new());

    // The client sends the file whatever the form's enctype.
    tester.set_javascript(true);
    tester
        .form("form")
        .fill("title", "Trip")
        .attach("photo", "beach.png", "image/png", b"PNG!")
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("got", "Trip | kept beach.png")
        .assert_text("sent", "multipart/form-data");
    assert_eq!(
        logged(&log),
        [
            "photo beach.png image/png after bails-state,bails-token,title",
            "beach.png holds PNG!"
        ]
    );
}
