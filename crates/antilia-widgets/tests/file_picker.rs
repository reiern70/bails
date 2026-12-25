//! The file picker, the upload bar and the field uploading to its resource (#407): the picker wraps a file input with
//! its limits and tells its handler of the files chosen, within caps; the field's resource takes the files within its
//! limits and answers a receipt sealed for the session, whose event tells the handler of the files received, and of a
//! failure, a refusal or a cancel in the page's language; the buttons start and cancel its upload by calls.

use std::sync::atomic::{AtomicUsize, Ordering};

use antilia_widgets::upload::{
    ChosenFile, Design, FilePicker, FileType, ReceivedFile, UploadProgressBar, UploadToResourceField, cancel_upload,
    fail_upload, start_upload,
};
use antilia_widgets::{Button as WidgetButton, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Button, Component, ComponentExt, Error, ErrorKind, FileField, FilesField, Form, Handle, Label, Mode, Page,
    PageContext, Result, Texts, UploadedFile, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const TOLD: Handle = Handle::new();

#[template("templates/file_picker.html")]
struct DeskView;

/// The first bytes of a PNG image, and a few more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

/// The files the resource of `sent` gave its handler.
static RECEIVED: AtomicUsize = AtomicUsize::new(0);

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    photos: Vec<UploadedFile>,
    document: Option<UploadedFile>,
    told: Vec<String>,
}

impl Desk {
    fn tell(&mut self, said: impl Into<String>) {
        self.told.push(said.into());
    }
}

fn names(files: &[ChosenFile]) -> String {
    files
        .iter()
        .map(|file| format!("{} {} {}", file.name(), file.size(), file.content_type()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn received(files: &[ReceivedFile]) -> String {
    files
        .iter()
        .map(|file| format!("{} {} {}", file.name(), file.size(), file.content_type()))
        .collect::<Vec<_>>()
        .join(", ")
}

struct DeskPage;

impl Page for DeskPage {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk::default())
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        Box::new(DeskView {
            form: Form::new(desk_view::Form {
                photos: FilePicker::new(
                    FilesField::new(lens!(Desk => photos))
                        .max_files(3)
                        .max_size(1000)
                        .max_total(2000)
                        .types(&[FileType::Png]),
                )
                .design(Design::DropZone)
                .on_chosen(|desk: &mut Desk, files, cx| {
                    desk.tell(format!("chosen: {}", names(files)));
                    cx.add(&TOLD);
                }),
                progress: UploadProgressBar::new(),
                save: Button::new(|desk: &mut Desk, cx| {
                    let count = desk.photos.len();
                    desk.tell(format!("saved {count}"));
                    cx.add(&TOLD);
                }),
            })
            .on_error(|_: &mut Desk, cx| {
                fail_upload(cx, "form:progress", &format!("<b>{}", "é".repeat(600)));
            }),
            single: Form::new(desk_view::Single {
                document: FilePicker::new(FileField::new(lens!(Desk => document)).max_size(1000)),
            }),
            sent: UploadToResourceField::new()
                .several(true)
                .max_files(2)
                .max_size(100)
                .max_total(150)
                .types(&[FileType::Png, FileType::Pdf])
                .on_receive(|_: &Desk, files, _cx| {
                    if files.iter().any(|file| file.file_name() == "virus.png") {
                        return Err(Error::new(ErrorKind::BadRequest, "the application refuses it"));
                    }
                    RECEIVED.fetch_add(files.len(), Ordering::SeqCst);
                    Ok(())
                })
                .on_success(|desk: &mut Desk, files, cx| {
                    desk.tell(format!("received: {}", received(files)));
                    cx.add(&TOLD);
                })
                .on_failure(|desk: &mut Desk, reason, cx| {
                    desk.tell(format!("failed: {reason}"));
                    cx.add(&TOLD);
                })
                .on_cancel(|desk: &mut Desk, cx| {
                    desk.tell("canceled");
                    cx.add(&TOLD);
                })
                .on_chosen(|desk: &mut Desk, files, cx| {
                    desk.tell(format!("chosen to send: {}", names(files)));
                    cx.add(&TOLD);
                }),
            sent_progress: UploadProgressBar::of("sent-files"),
            dropped: UploadToResourceField::new()
                .types(&[FileType::Zip])
                .accept(".docx")
                .design(Design::DropZone)
                .at_once(),
            start: WidgetButton::labelled(|_: &Desk| "Start".to_owned())
                .on("click", |_: &mut Desk, cx| start_upload(cx, "sent-files", true, false)),
            stop: WidgetButton::labelled(|_: &Desk| "Stop".to_owned())
                .on("click", |_: &mut Desk, cx| cancel_upload(cx, "sent-files")),
            told: Label::new(|desk: &Desk| desk.told.join(" | ")).handle(TOLD),
        })
    }
}

#[template("templates/file_picker_div.html")]
struct DivView;

/// A page whose field uploading to its resource is a `<div>`, which holds no files.
struct DivPage;

impl Page for DivPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(DivView {
            sent: UploadToResourceField::new(),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<DeskPage>("/")
        .mount::<DivPage>("/div")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn desk() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<DeskPage>(()).await;
    tester
}

/// The outer HTML of the element at `path`.
fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

/// The tag of the file input in `html`.
fn input(html: &str) -> &str {
    let start = html.find("<input").expect("a file input");
    let end = start + html[start..].find('>').expect("the end of its tag");
    &html[start..=end]
}

/// The receipt of the files the resource of `sent` took.
async fn upload(tester: &mut Tester, files: &[(&str, &str, &[u8])]) -> String {
    let mut post = tester.post_component_resource("sent", "upload");
    for (name, kind, bytes) in files {
        post = post.attach("files", name, kind, bytes);
    }
    let answer = post.send().await;
    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    let body: serde_json::Value = answer.json();
    body["receipt"].as_str().expect("a receipt").to_owned()
}

/// Why the resource of `sent` refused the files, with its status.
async fn refused(tester: &mut Tester, files: &[(&str, &str, &[u8])]) -> (StatusCode, String) {
    let mut post = tester.post_component_resource("sent", "upload");
    for (name, kind, bytes) in files {
        post = post.attach("files", name, kind, bytes);
    }
    let answer = post.send().await;
    let body: serde_json::Value = serde_json::from_str(answer.text()).unwrap_or_default();
    (answer.status(), body["reason"].as_str().unwrap_or_default().to_owned())
}

#[tokio::test]
async fn a_picker_wraps_its_file_input_with_its_limits_and_the_texts_of_its_module() {
    let tester = desk().await;
    let photos = tester.element("form:photos").expect("the picker");
    assert_eq!(photos.name(), "div");
    assert_eq!(photos.attribute("data-antilia-file-picker"), Some("drop-zone"));
    assert_eq!(photos.attribute("data-max-size"), Some("2000"));
    assert_eq!(photos.attribute("data-file-max-size"), Some("1000"));
    assert_eq!(photos.attribute("data-file-count-max"), Some("3"));
    assert_eq!(photos.attribute("data-locale"), Some("en"));
    let id = photos.attribute("id").expect("the picker's id").to_owned();
    assert!(
        photos
            .attribute("data-bails-on-chosen")
            .is_some_and(|url| url.contains("form:photos.chosen")),
        "{}",
        photos.html()
    );
    let html = photos.html();
    let native = input(html);
    assert!(native.contains(&format!(r#"id="{id}-control""#)), "{native}");
    assert!(native.contains("antilia-file-picker-native"), "{native}");
    assert!(native.contains(" multiple"), "{native}");
    assert!(native.contains(r#"accept="image/png"#), "{native}");
    assert!(html.contains("antilia-file-picker-zone"), "{html}");
    assert!(
        html.contains(&format!(r#"aria-describedby="{id}-summary {id}-error""#)),
        "{html}"
    );
    assert!(html.contains(r#"<li data-text="too-large">"#), "{html}");
    assert!(!html.contains("<script"), "{html}");

    let document = tester.element("single:document").expect("the picker");
    assert_eq!(document.attribute("data-antilia-file-picker"), Some("button"));
    assert_eq!(document.attribute("data-file-count-max"), None);
    assert_eq!(document.attribute("data-bails-on-chosen"), None);
    assert!(!input(document.html()).contains(" multiple"), "{}", document.html());
    assert!(
        document.html().contains("antilia-file-picker-choose"),
        "{}",
        document.html()
    );
    assert!(
        tester.html().contains("/_bails/widgets/modules/file-picker-"),
        "the module is in the head"
    );
}

#[tokio::test]
async fn the_files_chosen_are_told_to_the_handler_within_caps() {
    let mut tester = desk().await;
    tester
        .fire_with(
            "form:photos",
            "chosen",
            &[(
                "files",
                r#"[{"name":"a.png","size":12,"type":"image/png"},{"name":"b.txt","size":3}]"#,
            )],
        )
        .await;
    tester.assert_text("told", "chosen: a.png 12 image/png, b.txt 3");

    let long = "x".repeat(300);
    let kind = "y".repeat(200);
    let files = serde_json::json!([{ "name": long, "size": 1, "type": kind }]).to_string();
    tester.fire_with("sent", "chosen", &[("files", &files)]).await;
    let told = tester.element("told").expect("the label").text().to_owned();
    assert!(
        told.ends_with(&format!("chosen to send: {} 1", "x".repeat(255))),
        "a name is cut, a long type dropped: {told}"
    );

    let many = serde_json::json!(vec![serde_json::json!({ "name": "a", "size": 1 }); 1001]).to_string();
    tester.fire_with("form:photos", "chosen", &[("files", &many)]).await;
    tester.assert_status(StatusCode::BAD_REQUEST);
    let mut tester = desk().await;
    tester.fire_with("form:photos", "chosen", &[("files", "{}")]).await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_field_names_its_resource_its_event_and_its_bar() {
    let tester = desk().await;
    let sent = tester.element("sent").expect("the field");
    assert_eq!(sent.attribute("id"), Some("sent-files"));
    assert_eq!(sent.attribute("data-antilia-file-picker"), Some("button"));
    assert_eq!(sent.attribute("data-antilia-upload-to"), Some("/?r=sent.upload"));
    assert!(
        sent.attribute("data-bails-on-uploaded")
            .is_some_and(|url| url.contains("sent.uploaded")),
        "{}",
        sent.html()
    );
    assert!(sent.attribute("data-bails-on-chosen").is_some(), "{}", sent.html());
    assert_eq!(sent.attribute("data-antilia-upload-at-once"), None);
    let native = input(sent.html());
    assert!(native.contains(r#"id="sent-files-control""#), "{native}");
    assert!(native.contains(r#"name="files""#), "{native}");
    assert!(native.contains(" multiple"), "{native}");
    assert!(native.contains("application/pdf"), "{native}");

    let dropped = tester.element("dropped").expect("the field");
    assert_eq!(dropped.attribute("data-antilia-file-picker"), Some("drop-zone"));
    assert_eq!(dropped.attribute("data-antilia-upload-at-once"), Some(""));
    assert_eq!(dropped.attribute("data-bails-on-chosen"), None);
    assert!(!input(dropped.html()).contains(" multiple"), "{}", dropped.html());
    assert!(
        input(dropped.html()).contains(r#"accept=".docx""#),
        "{}",
        dropped.html()
    );

    let bar = tester.element("sent_progress").expect("the bar");
    assert_eq!(bar.attribute("data-antilia-upload-progress"), Some("sent-files"));
    assert!(bar.attribute("hidden").is_some(), "{}", bar.html());
    let own = tester.element("form:progress").expect("the bar of the form");
    assert_eq!(own.attribute("data-antilia-upload-progress"), Some(""));
    assert!(written(&tester, "form:progress").contains("antilia-upload-progress"));
}

#[tokio::test]
async fn a_field_on_another_element_than_a_file_input_is_refused() {
    let mut tester = Tester::new(app());
    tester.get("/div").await;
    assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn the_resource_takes_the_files_and_its_receipt_tells_the_handler_of_them() {
    let mut tester = desk().await;
    let before = RECEIVED.load(Ordering::SeqCst);
    let receipt = upload(
        &mut tester,
        &[
            ("beach.png", "image/png", PNG),
            ("notes.pdf", "application/pdf", b"%PDF-1.4\n%"),
        ],
    )
    .await;
    assert!(RECEIVED.load(Ordering::SeqCst) >= before + 2);
    tester
        .fire_with("sent", "uploaded", &[("outcome", "done"), ("receipt", &receipt)])
        .await;
    tester.assert_text("told", "received: beach.png 33 image/png, notes.pdf 10 application/pdf");
}

#[tokio::test]
async fn the_resource_refuses_files_beyond_its_limits() {
    let mut tester = desk().await;
    let large = [PNG, &[0; 80]].concat();
    assert_eq!(
        refused(&mut tester, &[("large.png", "image/png", &large)]).await,
        (StatusCode::PAYLOAD_TOO_LARGE, "too-large".to_owned())
    );
    let mut half = PNG.to_vec();
    half.resize(80, 0);
    assert_eq!(
        refused(
            &mut tester,
            &[("a.png", "image/png", &half), ("b.png", "image/png", &half)]
        )
        .await,
        (StatusCode::PAYLOAD_TOO_LARGE, "too-much".to_owned())
    );
    assert_eq!(
        refused(&mut tester, &[("notes.txt", "image/png", b"Sunny.")]).await,
        (StatusCode::UNSUPPORTED_MEDIA_TYPE, "wrong-type".to_owned())
    );
    let (status, _) = refused(&mut tester, &[]).await;
    assert!(status.is_client_error(), "no file: {status}");
    let (status, _) = refused(
        &mut tester,
        &[
            ("a.png", "image/png", PNG),
            ("b.png", "image/png", PNG),
            ("c.png", "image/png", PNG),
        ],
    )
    .await;
    assert!(status.is_client_error(), "three files of two: {status}");
    let (status, _) = refused(&mut tester, &[("virus.png", "image/png", PNG)]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the application's handler refuses it");
}

#[tokio::test]
async fn a_receipt_holds_for_its_field_in_its_session_only() {
    let mut tester = desk().await;
    let receipt = upload(&mut tester, &[("beach.png", "image/png", PNG)]).await;

    tester
        .fire_with("dropped", "uploaded", &[("outcome", "done"), ("receipt", &receipt)])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);

    let mut other = desk().await;
    other
        .fire_with("sent", "uploaded", &[("outcome", "done"), ("receipt", &receipt)])
        .await;
    other.assert_status(StatusCode::BAD_REQUEST);

    let (json, tag) = receipt.split_once('.').expect("a sealed receipt");
    let mut forged = json.to_owned();
    forged.pop();
    forged.push(if json.ends_with('A') { 'B' } else { 'A' });
    let mut tester = desk().await;
    tester
        .fire_with(
            "sent",
            "uploaded",
            &[("outcome", "done"), ("receipt", &format!("{forged}.{tag}"))],
        )
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
    let mut tester = desk().await;
    tester
        .fire_with("sent", "uploaded", &[("outcome", "done"), ("receipt", "")])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_failure_a_refusal_and_a_cancel_are_told_in_the_pages_language() {
    let mut tester = desk().await;
    tester
        .fire_with("sent", "uploaded", &[("outcome", "failed"), ("status", "0")])
        .await;
    tester.assert_text("told", "failed: The connection to the server broke off");
    tester
        .fire_with("sent", "uploaded", &[("outcome", "failed"), ("status", "500")])
        .await;
    tester
        .fire_with("sent", "uploaded", &[("outcome", "refused"), ("reason", "too-large")])
        .await;
    tester.fire_with("sent", "uploaded", &[("outcome", "canceled")]).await;
    let told = tester.element("told").expect("the label").text().to_owned();
    let said: Vec<&str> = told.split(" | ").collect();
    assert_eq!(said.len(), 4, "{told}");
    assert!(said[1].starts_with("failed: ") && said[1].contains("500"), "{told}");
    assert!(said[2].starts_with("failed: ") && said[2].contains("100"), "{told}");
    assert_eq!(said[3], "canceled");

    tester.fire_with("sent", "uploaded", &[("outcome", "lost")]).await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_buttons_start_and_cancel_the_upload_by_calls() {
    let mut tester = desk().await;
    tester.click("start").await;
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, "antilia.upload.start");
    assert_eq!(
        calls[0].args,
        vec![serde_json::json!({ "id": "sent-files", "leaving": true, "requests": false })]
    );
    tester.click("stop").await;
    let calls = tester.calls();
    assert_eq!(calls[0].name, "antilia.upload.cancel");
    assert_eq!(calls[0].args, vec![serde_json::json!({ "id": "sent-files" })]);
}

#[tokio::test]
async fn the_server_tells_a_forms_bar_why_its_files_were_refused() {
    let mut tester = desk().await;
    tester
        .form("form")
        .attach("photos", "big.png", "image/png", [PNG, &[0; 1000]].concat())
        .submit_with("save")
        .await;
    let calls: Vec<_> = tester
        .calls()
        .into_iter()
        .filter(|call| call.name == "antilia.upload.fail")
        .collect();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let sent = &calls[0].args[0];
    let id = sent["id"].as_str().expect("an id");
    assert!(
        written(&tester, "form:progress").contains(&format!("id=\"{id}\"")),
        "{id}"
    );
    assert_eq!(sent["message"], format!("<b>{}", "é".repeat(497)), "capped");
    tester.assert_text("told", "");
}
