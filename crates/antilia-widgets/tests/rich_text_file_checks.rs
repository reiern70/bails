//! What an application says of the files of its rich text editors (#1231): who reads and who uploads them, the base
//! address, how many images a search finds, the headers and the content they are served with, and the ones taken out.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::rich_text::{
    CHANGE_EVENT, RichTextAttachmentFormat, RichTextAttachmentStore, RichTextDeletion, RichTextEditor,
    RichTextEditorOptions, RichTextFeature, RichTextFileContent, RichTextFiles, RichTextFilesExt, RichTextFilesRemoved,
    RichTextImageStore, RichTextImageType, RichTextServedFile, RichTextState, RichTextStoredImage,
    RichTextUploadOptions, UPLOADED_EVENT,
};
use bails::text::Texts;
use bails::{
    App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, UploadedFile, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const HEARD: Handle = Handle::new();

#[template("templates/rich_text_file_checks.html")]
struct ChecksView;

// Each test runs on its own thread, the application with it.
thread_local! {
    static MAY_UPLOAD: Cell<bool> = const { Cell::new(true) };
    static MAY_READ: Cell<bool> = const { Cell::new(true) };
    static DELETED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static STORED: Cell<usize> = const { Cell::new(0) };
}

const OLD: Duration = Duration::from_secs(1_700_000_000);

fn on_disk() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/templates/rich_text_file_checks.html")
}

struct Images;

impl RichTextImageStore for Images {
    fn store(&self, _image: &UploadedFile, _kind: RichTextImageType) -> io::Result<String> {
        STORED.set(STORED.get() + 1);
        Ok(format!("/files/up{}.png", STORED.get()))
    }

    fn delete(&self, url: &str) -> io::Result<()> {
        DELETED.with_borrow_mut(|deleted| deleted.push(url.to_owned()));
        Ok(())
    }

    fn may_delete(&self, _url: &str) -> io::Result<bool> {
        Ok(true)
    }

    fn find_permanent(&self, _query: &str, _max: usize) -> io::Result<Vec<RichTextStoredImage>> {
        Ok((0..9)
            .map(|n| RichTextStoredImage {
                url: format!("/files/{n}.png"),
                name: n.to_string(),
            })
            .collect())
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        let png = RichTextImageType::Png;
        Ok(match name {
            "bytes.png" => Some(RichTextServedFile::image(b"bytes".to_vec(), png).modified(UNIX_EPOCH + OLD)),
            "disk.png" => Some(RichTextServedFile::image(on_disk(), png)),
            "gone.png" => Some(RichTextServedFile::image(on_disk().with_file_name("none"), png)),
            "stream.png" => {
                let parts = ["in ", "parts"].map(|part| Ok(part.into()));
                let content = RichTextFileContent::stream(futures_util::stream::iter(parts));
                Some(RichTextServedFile::image(content, png))
            }
            _ => None,
        })
    }
}

struct Attachments;

impl RichTextAttachmentStore for Attachments {
    fn store(&self, _file: &UploadedFile, _format: RichTextAttachmentFormat) -> io::Result<String> {
        Ok("/files/up.pdf".to_owned())
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        Ok((name == "a.zip")
            .then(|| RichTextServedFile::attachment(b"zip".to_vec(), RichTextAttachmentFormat::Zip, "a.zip")))
    }
}

fn files() -> RichTextFiles {
    RichTextFiles::new("/files")
        .images(Images)
        .attachments(Attachments)
        .upload_check(|_| MAY_UPLOAD.get())
        .max_found(2)
}

#[derive(Default, Serialize, Deserialize)]
struct Checks {
    saved: String,
    saved_state: RichTextState,
    instant: String,
    instant_state: RichTextState,
    heard: Vec<String>,
}

fn told(by: &str, removed: &RichTextFilesRemoved) -> String {
    format!(
        "{by} {} {} attachments={} deleted={}",
        removed.editor,
        removed.urls.join("+"),
        removed.attachments,
        removed.deleted
    )
}

fn options(image_deletion: RichTextDeletion) -> RichTextEditorOptions {
    let mut options = RichTextEditorOptions {
        uploads: RichTextUploadOptions {
            image_deletion,
            permanent_images: true,
            ..RichTextUploadOptions::default()
        },
        ..RichTextEditorOptions::default()
    };
    options.features.extend([RichTextFeature::Attachment]);
    options
}

struct ChecksPage;

impl Page for ChecksPage {
    type Params = ();
    type State = Checks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Checks> {
        let text = "<p><img src=\"/files/a.png\"><a class=\"antilia-attachment antilia-attachment-pdf\" \
                    href=\"/files/b.pdf\">b</a></p>";
        Ok(Checks {
            saved: text.to_owned(),
            instant: text.to_owned(),
            ..Checks::default()
        })
    }

    fn build(_checks: &Checks) -> Box<dyn Component<Checks>> {
        Box::new(ChecksView {
            heard: Label::new(|checks: &Checks| checks.heard.join(" | "))
                .handle(HEARD)
                .on_announce(|removed: &RichTextFilesRemoved, checks: &mut Checks, cx| {
                    cx.add(&HEARD);
                    checks.heard.push(told("page", removed));
                }),
            saved: RichTextEditor::new(lens!(Checks => saved), lens!(Checks => saved_state))
                .options(options(RichTextDeletion::OnSave))
                .files(files())
                .on_removed(|checks, _cx, removed| checks.heard.push(told("handler", removed))),
            instant: RichTextEditor::new(lens!(Checks => instant), lens!(Checks => instant_state))
                .options(options(RichTextDeletion::AtOnce))
                .files(files())
                .on_removed(|checks, _cx, removed| checks.heard.push(told("handler", removed))),
        })
    }
}

async fn page_of(served: RichTextFiles) -> Tester {
    let texts = Texts::builder()
        .add("en", "empty = Nothing")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ChecksPage>("/checks")
        .rich_text_files(served)
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ChecksPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn upload(tester: &mut Tester, resource: &str, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let fetched = tester
        .post_component_resource("saved", resource)
        .attach("file", name, "application/octet-stream", bytes)
        .send()
        .await;
    let json = serde_json::from_slice(fetched.bytes()).unwrap_or(Value::Null);
    (fetched.status(), json)
}

fn stored(tester: &Tester) -> String {
    let element = tester.element("saved").unwrap();
    let address = element.attribute("data-antilia-rich-text-stored").unwrap();
    let state = tester
        .html()
        .split_once("<meta name=\"bails-state\" content=\"")
        .and_then(|(_, rest)| rest.split('"').next())
        .expect("the page has its state");
    format!("{address}&s={state}")
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x08\0\0\0\x08";

#[tokio::test]
async fn a_file_the_check_refuses_is_not_found_and_one_it_allows_is_asked_for_again() {
    let served = files().read_check(|name, _cx| MAY_READ.get() && name != "a.zip");
    let mut tester = page_of(served).await;
    let file = tester.fetch_url("/files/bytes.png").await;
    assert_eq!(file.status(), StatusCode::OK);
    assert_eq!(file.header("cache-control"), Some("private, no-cache"));
    assert_eq!(tester.fetch_url("/files/a.zip").await.status(), StatusCode::NOT_FOUND);
    MAY_READ.set(false);
    let file = tester.fetch_url("/files/bytes.png").await;
    assert_eq!(file.status(), StatusCode::NOT_FOUND);
    assert!(!file.bytes().starts_with(b"bytes"));
}

#[tokio::test]
async fn files_are_served_in_a_sandbox_with_their_date_from_memory_disk_or_a_stream() {
    let mut tester = page_of(files()).await;
    let disk = std::fs::read(on_disk()).unwrap();
    for (name, bytes, dated) in [
        ("bytes.png", &b"bytes"[..], true),
        ("disk.png", &disk[..], true),
        ("stream.png", b"in parts", false),
        ("a.zip", b"zip", false),
    ] {
        let file = tester.fetch_url(format!("/files/{name}")).await;
        assert_eq!(file.status(), StatusCode::OK, "{name}");
        assert_eq!(file.bytes(), bytes, "{name}");
        assert_eq!(file.header("content-security-policy"), Some("sandbox"), "{name}");
        assert_eq!(file.header("x-content-type-options"), Some("nosniff"), "{name}");
        assert_eq!(file.header("cache-control"), Some("private, max-age=3600"), "{name}");
        assert_eq!(file.header("last-modified").is_some(), dated, "{name}");
    }
    let file = tester.fetch_url("/files/bytes.png").await;
    assert_eq!(file.header("last-modified"), Some("Tue, 14 Nov 2023 22:13:20 GMT"));
    assert_eq!(
        tester.fetch_url("/files/gone.png").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_user_the_check_refuses_uploads_finds_and_deletes_nothing() {
    let mut tester = page_of(files()).await;
    let (status, json) = upload(&mut tester, "image", "a.png", PNG).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let grant = json["grant"].as_str().unwrap().to_owned();
    let found: Value = tester.fetch_url(stored(&tester)).await.json();
    assert_eq!(found["images"].as_array().map(Vec::len), Some(2), "{found}");

    MAY_UPLOAD.set(false);
    let (status, _) = upload(&mut tester, "image", "a.png", PNG).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = upload(&mut tester, "attachment", "a.pdf", b"%PDF-1.4\n").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(STORED.get(), 1);
    assert_eq!(tester.fetch_url(stored(&tester)).await.status(), StatusCode::FORBIDDEN);

    tester
        .fire_with("instant", CHANGE_EVENT, &[("text", "<p>None</p>")])
        .await
        .assert_status(StatusCode::OK);
    let heard = tester.element("heard").unwrap().text().to_owned();
    assert!(
        heard.contains("handler instant /files/a.png attachments=false deleted=false"),
        "{heard}"
    );
    let dropped = serde_json::json!([{ "grant": grant, "dropped": true }]).to_string();
    tester
        .fire_with("saved", UPLOADED_EVENT, &[("uploads", &dropped)])
        .await
        .assert_status(StatusCode::FORBIDDEN);
    assert_eq!(DELETED.take(), Vec::<String>::new());
}

#[tokio::test]
async fn the_editor_and_the_page_hear_of_the_files_taken_out() {
    let mut tester = page_of(files()).await;
    tester
        .fire_with("saved", CHANGE_EVENT, &[("text", "<p>None</p>")])
        .await
        .assert_status(StatusCode::OK);
    assert_eq!(
        tester.element("heard").unwrap().text(),
        "handler saved /files/a.png attachments=false deleted=false | \
         handler saved /files/b.pdf attachments=true deleted=false | \
         page saved /files/a.png attachments=false deleted=false | \
         page saved /files/b.pdf attachments=true deleted=false"
    );
    assert_eq!(DELETED.take(), Vec::<String>::new());

    let mut tester = page_of(files()).await;
    let kept = "<p><a class=\"antilia-attachment antilia-attachment-pdf\" href=\"/files/b.pdf\">b</a></p>";
    tester
        .fire_with("instant", CHANGE_EVENT, &[("text", kept)])
        .await
        .assert_status(StatusCode::OK);
    assert_eq!(
        tester.element("heard").unwrap().text(),
        "handler instant /files/a.png attachments=false deleted=true | \
         page instant /files/a.png attachments=false deleted=true"
    );
    assert_eq!(DELETED.take(), ["/files/a.png"]);

    // An upload dropped before it went into the text.
    let mut tester = page_of(files()).await;
    let (_, json) = upload(&mut tester, "image", "a.png", PNG).await;
    let dropped = serde_json::json!([{ "grant": json["grant"], "dropped": true }]).to_string();
    tester
        .fire_with("saved", UPLOADED_EVENT, &[("uploads", &dropped)])
        .await
        .assert_status(StatusCode::OK);
    let heard = tester.element("heard").unwrap().text().to_owned();
    assert!(
        heard.contains("page saved /files/up1.png attachments=false deleted=true"),
        "{heard}"
    );
}
