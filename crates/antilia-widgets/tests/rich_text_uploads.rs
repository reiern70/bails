//! The uploads of the rich text editor (#422): the images and the files checked and kept by the stores, the grants
//! the server opens again, what is deleted at once or once saved and never what the browser made up, the images kept
//! permanently, and the resource that serves what the stores keep.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::io;
use std::sync::{LazyLock, Mutex};

use antilia_widgets::rich_text::{
    CHANGE_EVENT, RichTextAttachmentFormat, RichTextAttachmentStore, RichTextDeletion, RichTextEditor,
    RichTextEditorOptions, RichTextFeature, RichTextFiles, RichTextFilesExt, RichTextFormat, RichTextImageDimensions,
    RichTextImageStore, RichTextImageType, RichTextScan, RichTextScanner, RichTextServedFile, RichTextState,
    RichTextStoredImage, RichTextTool, RichTextUploadKind, RichTextUploadOptions, RichTextUploadScanner,
    UPLOADED_EVENT,
};
use antilia_widgets::{Look, WidgetTextsExt, WidgetsExt};
use bails::form::FeedbackPanel;
use bails::text::Texts;
use bails::{App, Button, Component, Form, Language, Mode, Page, PageContext, Result, UploadedFile, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[template("templates/rich_text_uploads.html")]
struct UploadsView;

/// What the stores of the tests did, by address.
#[derive(Default)]
struct Kept {
    files: Vec<(String, Vec<u8>, bool)>,
    deleted: BTreeSet<String>,
    permanent: Vec<(String, String)>,
}

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.lock().unwrap()
}

const PATH: &str = "/files";

fn keep(file: &UploadedFile, extension: &str, image: bool) -> io::Result<String> {
    let mut kept = kept();
    let name = format!("f{}.{extension}", kept.files.len());
    kept.files.push((name.clone(), file.bytes()?, image));
    Ok(format!("{PATH}/{name}"))
}

/// Whether the user of the tests may delete the file of `url`: not another's, nor when the store cannot tell.
fn may_delete(url: &str) -> io::Result<bool> {
    if url.contains("unknown") {
        return Err(io::Error::other("the store is down"));
    }
    Ok(!url.contains("another"))
}

struct Images;

impl RichTextImageStore for Images {
    fn store(&self, image: &UploadedFile, kind: RichTextImageType) -> io::Result<String> {
        keep(image, kind.extension(), true)
    }

    fn delete(&self, url: &str) -> io::Result<()> {
        kept().deleted.insert(url.to_owned());
        Ok(())
    }

    fn may_delete(&self, url: &str) -> io::Result<bool> {
        may_delete(url)
    }

    fn store_permanently(&self, url: &str, name: &str) -> io::Result<()> {
        kept().permanent.push((url.to_owned(), name.to_owned()));
        Ok(())
    }

    fn is_permanent(&self, url: &str) -> bool {
        kept().permanent.iter().any(|(kept, _)| kept == url)
    }

    fn find_permanent(&self, query: &str, max: usize) -> io::Result<Vec<RichTextStoredImage>> {
        Ok(kept()
            .permanent
            .iter()
            .filter(|(_, name)| name.contains(query))
            .map(|(url, name)| RichTextStoredImage {
                url: url.clone(),
                name: name.clone(),
            })
            .take(max)
            .collect())
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        Ok(kept()
            .files
            .iter()
            .find(|(kept, _, image)| kept == name && *image)
            .map(|(_, bytes, _)| RichTextServedFile::image(bytes.clone(), RichTextImageType::Png)))
    }
}

struct Attachments;

impl RichTextAttachmentStore for Attachments {
    fn store(&self, file: &UploadedFile, format: RichTextAttachmentFormat) -> io::Result<String> {
        keep(file, format.extension(), false)
    }

    fn may_delete(&self, url: &str) -> io::Result<bool> {
        may_delete(url)
    }

    fn is_stored(&self, url: &str) -> bool {
        url.starts_with("https://store.example.com/")
    }

    fn delete(&self, url: &str) -> io::Result<()> {
        kept().deleted.insert(url.to_owned());
        Ok(())
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        Ok(kept()
            .files
            .iter()
            .find(|(kept, _, image)| kept == name && !*image)
            .map(|(_, bytes, _)| {
                RichTextServedFile::attachment(bytes.clone(), RichTextAttachmentFormat::Zip, "a b.zip")
            }))
    }
}

fn files() -> RichTextFiles {
    static FILES: LazyLock<RichTextFiles> =
        LazyLock::new(|| RichTextFiles::new(PATH).images(Images).attachments(Attachments));
    FILES.clone()
}

#[derive(Default, Serialize, Deserialize)]
struct Texts3 {
    article: String,
    article_state: RichTextState,
    instant: String,
    instant_state: RichTextState,
    locked: String,
    locked_state: RichTextState,
    notes: String,
    notes_saved: String,
    notes_state: RichTextState,
}

struct UploadsPage;

// Each test runs on its own thread, the application with it.
thread_local! {
    /// The text the page is shown with next, in place of its own.
    static SHOWN: Cell<Option<String>> = const { Cell::new(None) };
}

/// What the scanner of the tests scanned: the names and kinds.
static SCANNED: LazyLock<Mutex<Vec<(String, RichTextUploadKind)>>> = LazyLock::new(Mutex::default);

/// Refuses a file holding `EICAR`, and cannot scan one holding `BROKEN`.
struct Antivirus;

impl RichTextUploadScanner for Antivirus {
    fn scan(&self, file: &UploadedFile, kind: RichTextUploadKind, language: &Language) -> io::Result<RichTextScan> {
        SCANNED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((file.file_name().to_owned(), kind));
        let bytes = file.bytes()?;
        if bytes.windows(6).any(|window| window == b"BROKEN") {
            return Err(io::Error::other("the antivirus is down"));
        }
        Ok(if bytes.windows(5).any(|window| window == b"EICAR") {
            RichTextScan::Refused(format!("{} holds a virus ({language}).", file.file_name()))
        } else {
            RichTextScan::Clean
        })
    }
}

fn options(deletion: RichTextDeletion, dialog: bool) -> RichTextEditorOptions {
    RichTextEditorOptions {
        features: RichTextEditorOptions::default()
            .features
            .into_iter()
            .chain([RichTextFeature::Attachment])
            .collect(),
        uploads: RichTextUploadOptions {
            image_max_size: 2000,
            image_types: vec![RichTextImageType::Png, RichTextImageType::Jpeg],
            image_max_dimensions: Some(RichTextImageDimensions::new(800, 600)),
            image_max_count: Some(3),
            image_dialog: dialog,
            image_scaling: true,
            permanent_images: true,
            image_deletion: deletion,
            attachment_max_size: 3000,
            attachment_formats: vec![RichTextAttachmentFormat::Pdf, RichTextAttachmentFormat::Csv],
            attachment_dialog: dialog,
            ..RichTextUploadOptions::default()
        },
        ..RichTextEditorOptions::default()
    }
}

impl Page for UploadsPage {
    type Params = ();
    type State = Texts3;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Texts3> {
        if let Some(text) = SHOWN.take() {
            return Ok(Texts3 {
                article: text.clone(),
                instant: text,
                ..Texts3::default()
            });
        }
        Ok(Texts3 {
            article: "<p>Shown <img src=\"/files/shown.png\"></p>".to_owned(),
            instant: "<p>Instant <img src=\"/files/instant-shown.png\"></p>".to_owned(),
            locked: "<p>Locked</p>".to_owned(),
            notes: "[a.pdf](/files/a.pdf) [b](https://store.example.com/b) [c](https://example.com/c.pdf) \
                    ![d](/files/d.png) [e](/elsewhere/e.pdf)"
                .to_owned(),
            notes_saved: "[f.csv](/files/f.csv)".to_owned(),
            ..Texts3::default()
        })
    }

    fn build(_texts: &Texts3) -> Box<dyn Component<Texts3>> {
        Box::new(UploadsView {
            messages: FeedbackPanel::new(),
            form: Form::new(uploads_view::Form {
                article: RichTextEditor::new(lens!(Texts3 => article), lens!(Texts3 => article_state))
                    .options(options(RichTextDeletion::OnSave, false))
                    .files(files()),
                instant: RichTextEditor::new(lens!(Texts3 => instant), lens!(Texts3 => instant_state))
                    .options({
                        let mut options = options(RichTextDeletion::AtOnce, true);
                        options.uploads.scanner = Some(RichTextScanner::new(Antivirus));
                        options
                    })
                    .files(files()),
                locked: RichTextEditor::new(lens!(Texts3 => locked), lens!(Texts3 => locked_state))
                    .options(RichTextEditorOptions {
                        read_only: true,
                        ..options(RichTextDeletion::OnSave, false)
                    })
                    .files(files()),
                notes: RichTextEditor::new(lens!(Texts3 => notes), lens!(Texts3 => notes_state))
                    .options(RichTextEditorOptions {
                        format: RichTextFormat::Markdown,
                        ..options(RichTextDeletion::OnSave, false)
                    })
                    .saved(lens!(Texts3 => notes_saved))
                    .files(files()),
                save: Button::new(|texts: &mut Texts3, _cx| {
                    files().saved(&texts.article, &mut texts.article_state);
                }),
            }),
        })
    }
}

async fn page() -> Tester {
    page_in(Look::ANTILIA).await
}

async fn page_in(look: Look) -> Tester {
    let texts = Texts::builder()
        .add("en", "empty = Nothing")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<UploadsPage>("/uploads")
        .rich_text_files(files())
        .default_look(move |_| look)
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<UploadsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// A PNG's first bytes, of `width` by `height`, then `rest` bytes.
fn png(width: u32, height: u32, rest: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend(vec![0; rest]);
    bytes
}

/// Uploads `bytes` named `name` to the resource `resource` of the editor at `path`: the answer's status and JSON.
async fn upload(tester: &mut Tester, path: &str, resource: &str, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let fetched = tester
        .post_component_resource(path, resource)
        .attach("file", name, "application/octet-stream", bytes)
        .send()
        .await;
    let json = serde_json::from_slice(fetched.bytes()).unwrap_or(Value::Null);
    (fetched.status(), json)
}

fn told(grant: &str, permanent: bool, dropped: bool) -> String {
    serde_json::json!([{ "grant": grant, "permanent": permanent, "dropped": dropped }]).to_string()
}

#[tokio::test]
async fn an_editor_with_stores_writes_its_upload_tools_forms_dialogs_and_resources() {
    let tester = page().await;
    let article = tester.element("form:article").unwrap().html().to_owned();
    for part in [
        "data-tool=\"images\"",
        "data-tool=\"storedImage\"",
        "data-tool=\"attachment\"",
        "data-tool=\"attachments\"",
        "class=\"antilia-rich-text-dropzone\" data-dropzone=\"image\"",
        "data-field=\"permanent\"",
        "data-dropzone=\"attachment\"",
        "<template class=\"antilia-rich-text-texts\">",
        "data-text=\"upload-too-big\">{0} is {1} pixels, larger than {2}.</li>",
        "data-dialog=\"scale\"><div class=\"modal-dialog-overlay\" popover=\"manual\" hidden=\"\">",
        "data-files=\"image\"",
        "accept=\"image/png,image/jpeg\"",
        "accept=\".pdf,.csv\"",
        "data-antilia-rich-text-image=\"/uploads?",
        "data-antilia-rich-text-attachment=",
        "data-antilia-rich-text-stored=",
        "data-bails-on-rich-text-uploaded=",
        "class=\"antilia-rich-text-message\"",
    ] {
        assert!(article.contains(part), "{part} in {article}");
    }
    assert!(
        !article.contains("data-antilia-rich-text-image=\"/uploads?s="),
        "the state goes at send"
    );
    let options: Value = serde_json::from_str(
        tester
            .element("form:article")
            .unwrap()
            .attribute("data-antilia-rich-text-editor")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        options["images"],
        serde_json::json!({
            "maxSize": 2000, "maxSizeText": "2 KB", "types": ["image/png", "image/jpeg"], "names": "PNG, JPEG",
            "maxWidth": 800, "maxHeight": 600, "maxCount": 3, "dialog": false, "scaling": true, "permanent": true,
        })
    );
    assert_eq!(options["attachments"]["names"], "PDF, CSV");
    // The editor of the dialog has a button in its form, and its dialogs.
    let instant = tester.element("form:instant").unwrap().html().to_owned();
    assert!(instant.contains("data-action=\"dialog\""));
    assert!(instant.contains("data-dialog=\"image\"") && instant.contains("data-dialog=\"attachment\""));
    // A read only editor uploads nothing.
    let locked = tester.element("form:locked").unwrap().html().to_owned();
    assert!(!locked.contains("data-antilia-rich-text-image") && !locked.contains("antilia-rich-text-texts"));
}

#[tokio::test]
async fn an_editor_of_markdown_tells_which_links_of_its_texts_are_files_attached() {
    let tester = page().await;
    let files = |path: &str| {
        tester
            .element(path)
            .unwrap()
            .attribute("data-antilia-rich-text-files")
            .map(|files| serde_json::from_str::<Vec<String>>(files).unwrap())
    };
    assert_eq!(
        files("form:notes").unwrap(),
        ["/files/a.pdf", "/files/f.csv", "https://store.example.com/b"]
    );
    assert_eq!(files("form:article"), None, "HTML keeps the class of a file");
}

#[tokio::test]
async fn the_dialogs_of_the_uploads_take_the_classes_of_the_look() {
    let antilia = page().await.element("form:instant").unwrap().html().to_owned();
    let bootstrap = page_in(Look::BOOTSTRAP).await;
    let bootstrap = bootstrap.element("form:instant").unwrap().html().to_owned();
    let daisyui = page_in(Look::DAISYUI).await;
    let daisyui = daisyui.element("form:instant").unwrap().html().to_owned();
    for (html, parts) in [
        (
            &antilia,
            &[
                "<div class=\"dialog-theme-default antilia-rich-text-dialog\" data-dialog=\"image\">",
                "<div class=\"modal-dialog modal-dialog-medium modal-dialog-sized\" role=\"dialog\"",
                "<div class=\"modal-dialog-content\"><div class=\"modal-dialog-header\"><h2 class=\"modal-dialog-title\"",
                "class=\"modal-dialog-close\" data-action=\"cancel\"",
                "<div class=\"modal-dialog-footer\">",
                "class=\"ant-button ant-button--primary ant-button--small\" data-action=\"insert\"",
                "class=\"ant-button ant-button--secondary ant-button--small\" data-action=\"cancel\"",
                "data-check-class=\"antilia-rich-text-form-check\"",
                "data-checkbox-class=\"antilia-rich-text-form-checkbox\"",
            ][..],
        ),
        (
            &bootstrap,
            &[
                "<div class=\"modal-dialog-content modal-content\"><div class=\"modal-dialog-header modal-header\">",
                "<h2 class=\"modal-dialog-title modal-title fs-5\"",
                "class=\"modal-dialog-close btn-close\" data-action=\"cancel\"",
                "<div class=\"modal-dialog-body modal-body\">",
                "<div class=\"modal-dialog-footer modal-footer\">",
                "class=\"ant-button btn ant-button--primary btn-primary ant-button--small btn-sm\" data-action=\"insert\"",
                "class=\"ant-button btn ant-button--secondary btn-secondary ant-button--small btn-sm\" data-action=\"choose\"",
                "class=\"ant-button btn ant-button--secondary btn-secondary ant-button--small btn-sm\" data-action=\"dialog\"",
                "data-check-class=\"antilia-rich-text-form-check form-check\"",
                "data-checkbox-class=\"antilia-rich-text-form-checkbox form-check-input\"",
            ][..],
        ),
        (
            &daisyui,
            &[
                "class=\"modal-dialog-close btn btn-sm btn-circle btn-ghost\" data-action=\"cancel\"",
                "<div class=\"modal-dialog-footer modal-action\">",
            ][..],
        ),
    ] {
        for part in parts {
            assert!(html.contains(part), "{part} in {html}");
        }
    }
}

#[tokio::test]
async fn an_image_is_checked_by_its_bytes_and_size_before_the_store_keeps_it() {
    let mut tester = page().await;
    let (status, json) = upload(&mut tester, "form:article", "image", "sea.png", &png(640, 480, 20)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let url = json["url"].as_str().unwrap().to_owned();
    assert!(url.starts_with("/files/f") && url.ends_with(".png"));
    assert!(json["grant"].as_str().is_some_and(|grant| grant.contains('.')));

    for (name, bytes, status, said) in [
        (
            "big.png",
            png(1600, 480, 20),
            StatusCode::PAYLOAD_TOO_LARGE,
            "big.png is 1600 × 480 pixels, larger than 800 × 600.",
        ),
        (
            "heavy.png",
            png(10, 10, 3000),
            StatusCode::PAYLOAD_TOO_LARGE,
            "heavy.png is larger than 2 KB.",
        ),
        (
            "fake.png",
            b"GIF89a\x01\0\x01\0".to_vec(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "fake.png is not an image of a type the editor takes: PNG, JPEG.",
        ),
        (
            "text.png",
            b"<svg onload=alert(1)>".to_vec(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "text.png is not an image of a type the editor takes: PNG, JPEG.",
        ),
    ] {
        let (got, json) = upload(&mut tester, "form:article", "image", name, &bytes).await;
        let error = json["error"]
            .as_str()
            .map(|error| error.replace(['\u{2068}', '\u{2069}'], ""));
        assert_eq!((got, error.as_deref()), (status, Some(said)), "{name}");
        assert!(json.get("url").is_none());
    }

    // A read only editor takes none, and a GET none.
    let (status, _) = upload(&mut tester, "form:locked", "image", "sea.png", &png(10, 10, 0)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_file_attached_is_told_by_its_bytes_and_answered_with_its_format_and_size() {
    let mut tester = page().await;
    let pdf = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n1 0 obj\n<<>>\nendobj\n";
    let (status, json) = upload(&mut tester, "form:article", "attachment", "Report.pdf", pdf).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        (json["kind"].as_str(), json["size"].as_str()),
        (Some("pdf"), Some("35 B"))
    );
    let (status, json) = upload(
        &mut tester,
        "form:article",
        "attachment",
        "tool.pdf",
        b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xff\xff\0\0",
    )
    .await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(
        json["error"]
            .as_str()
            .map(|error| error.replace(['\u{2068}', '\u{2069}'], ""))
            .as_deref(),
        Some("tool.pdf is not a file of a type the editor takes: PDF, CSV.")
    );
}

#[tokio::test]
async fn what_is_taken_out_goes_once_saved_and_never_what_the_browser_made_up() {
    let mut tester = page().await;
    let (_, json) = upload(&mut tester, "form:article", "image", "sea.png", &png(64, 48, 0)).await;
    let (url, grant) = (
        json["url"].as_str().unwrap().to_owned(),
        json["grant"].as_str().unwrap().to_owned(),
    );
    let (_, json) = upload(&mut tester, "form:article", "image", "lost.png", &png(64, 48, 0)).await;
    let (lost, lost_grant) = (
        json["url"].as_str().unwrap().to_owned(),
        json["grant"].as_str().unwrap().to_owned(),
    );
    tester
        .fire_with(
            "form:article",
            UPLOADED_EVENT,
            &[("uploads", &told(&grant, false, false))],
        )
        .await
        .assert_status(StatusCode::OK);
    tester
        .fire_with(
            "form:article",
            UPLOADED_EVENT,
            &[("uploads", &told(&lost_grant, false, false))],
        )
        .await
        .assert_status(StatusCode::OK);
    let with = format!("<p>Shown <img src=\"/files/shown.png\"><img src=\"{url}\"><img src=\"/files/other.png\"></p>");
    tester.fire_with("form:article", CHANGE_EVENT, &[("text", &with)]).await;
    tester
        .fire_with("form:article", CHANGE_EVENT, &[("text", "<p>Nothing left</p>")])
        .await
        .assert_status(StatusCode::OK);
    assert!(!kept().deleted.contains(&url), "not before it is saved");

    // The form sends the text the browser has, as the module keeps it in the field.
    tester
        .form("form")
        .fill("article", "<p>Nothing left</p>")
        .submit_with("save")
        .await
        .assert_status(StatusCode::OK);
    let deleted = kept().deleted.clone();
    for gone in ["/files/shown.png", url.as_str(), lost.as_str()] {
        assert!(deleted.contains(gone), "{gone} in {deleted:?}");
    }
    assert!(
        !deleted.contains("/files/other.png"),
        "an address the browser made up stays"
    );
}

/// The issue #1661: a user writes the address of another's file into a text of their own, saves it, opens it again
/// and takes it out.
#[tokio::test]
async fn a_file_of_another_user_in_a_text_saved_before_is_never_deleted() {
    let own = "<img src=\"/files/own-1661.png\"><a class=\"antilia-attachment antilia-attachment-pdf\" \
               href=\"/files/own-1661.pdf\">own</a>";
    let others = "<img src=\"/files/another-1661.png\"><img src=\"/files/unknown-1661.png\">\
                  <a class=\"antilia-attachment antilia-attachment-pdf\" href=\"/files/another-1661.pdf\">a</a>";
    for editor in ["article", "instant"] {
        let mut tester = page().await;
        // a text the application kept, as the page starts with it once opened again
        let text = format!("<p>{own}{others}</p>");
        SHOWN.set(Some(text));
        tester.start::<UploadsPage>(()).await;
        tester
            .fire_with(
                &format!("form:{editor}"),
                CHANGE_EVENT,
                &[("text", "<p>Nothing left</p>")],
            )
            .await
            .assert_status(StatusCode::OK);
        tester
            .form("form")
            .fill(editor, "<p>Nothing left</p>")
            .submit_with("save")
            .await
            .assert_status(StatusCode::OK);
        let mut kept = kept();
        for gone in ["/files/own-1661.png", "/files/own-1661.pdf"] {
            assert!(kept.deleted.remove(gone), "{editor}: {gone} in {:?}", kept.deleted);
        }
        let others: Vec<_> = kept.deleted.iter().filter(|url| url.contains("1661")).collect();
        assert!(others.is_empty(), "{editor}: {others:?}");
    }
}

#[tokio::test]
async fn at_once_what_is_taken_out_goes_as_the_server_hears_of_it_and_what_comes_back_stays() {
    let mut tester = page().await;
    tester
        .fire_with("form:instant", CHANGE_EVENT, &[("text", "<p>Instant</p>")])
        .await
        .assert_status(StatusCode::OK);
    assert!(kept().deleted.contains("/files/instant-shown.png"));

    // An upload the user dropped before it went into the text goes too.
    let (_, json) = upload(&mut tester, "form:instant", "image", "drop.png", &png(8, 8, 0)).await;
    let (url, grant) = (
        json["url"].as_str().unwrap().to_owned(),
        json["grant"].as_str().unwrap().to_owned(),
    );
    tester
        .fire_with(
            "form:instant",
            UPLOADED_EVENT,
            &[("uploads", &told(&grant, false, true))],
        )
        .await
        .assert_status(StatusCode::OK);
    assert!(kept().deleted.contains(&url));
}

#[tokio::test]
async fn a_grant_is_the_editors_own_and_an_image_kept_permanently_is_found_and_never_deleted() {
    let mut tester = page().await;
    let (_, json) = upload(
        &mut tester,
        "form:article",
        "image",
        "harbour-at-dawn.png",
        &png(8, 8, 0),
    )
    .await;
    let (url, grant) = (
        json["url"].as_str().unwrap().to_owned(),
        json["grant"].as_str().unwrap().to_owned(),
    );

    tester
        .fire_with(
            "form:article",
            UPLOADED_EVENT,
            &[("uploads", &told(&grant, true, false))],
        )
        .await
        .assert_status(StatusCode::OK);
    assert!(
        kept()
            .permanent
            .contains(&(url.clone(), "harbour-at-dawn.png".to_owned()))
    );

    let found = tester
        .fetch_url(format!("{}&q=harbour", resource(&tester, "stored")))
        .await;
    assert_eq!(found.status(), StatusCode::OK);
    let json: Value = found.json();
    assert_eq!(json["images"][0]["url"].as_str(), Some(url.as_str()));

    let with = format!("<p><img src=\"{url}\"></p>");
    tester.fire_with("form:article", CHANGE_EVENT, &[("text", &with)]).await;
    tester
        .fire_with("form:article", CHANGE_EVENT, &[("text", "<p></p>")])
        .await;
    tester.form("form").submit_with("save").await;
    assert!(!kept().deleted.contains(&url), "kept permanently");

    // Another editor's grant, or a forged one, is refused.
    tester
        .fire_with(
            "form:instant",
            UPLOADED_EVENT,
            &[("uploads", &told(&grant, false, false))],
        )
        .await
        .assert_status(StatusCode::BAD_REQUEST);
    let mut tester = page().await;
    tester
        .fire_with(
            "form:article",
            UPLOADED_EVENT,
            &[("uploads", &told("e30.AAAA", false, false))],
        )
        .await
        .assert_status(StatusCode::BAD_REQUEST);
}

/// The URL of the resource `name` of the article, with the page's state.
fn resource(tester: &Tester, name: &str) -> String {
    let address = tester
        .element("form:article")
        .unwrap()
        .attribute(&format!("data-antilia-rich-text-{name}"))
        .unwrap()
        .to_owned();
    let start = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let at = html.find(start).expect("the page has its state") + start.len();
    let state = html[at..].split('"').next().unwrap().to_owned();
    format!("{address}&s={state}")
}

#[tokio::test]
async fn the_resource_of_the_uploads_serves_what_the_stores_open() {
    let mut tester = page().await;
    let bytes = png(8, 8, 4);
    let (_, json) = upload(&mut tester, "form:article", "image", "sea.png", &bytes).await;
    let url = json["url"].as_str().unwrap().to_owned();
    let served = tester.fetch_url(url).await;
    assert_eq!(served.status(), StatusCode::OK);
    assert_eq!(served.content_type(), Some("image/png"));
    assert_eq!(served.bytes(), &bytes[..]);

    let pdf = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n";
    let (_, json) = upload(&mut tester, "form:article", "attachment", "r.pdf", pdf).await;
    let served = tester.fetch_url(json["url"].as_str().unwrap().to_owned()).await;
    assert_eq!(served.file_name().as_deref(), Some("a b.zip"));

    for missing in ["/files/none.png", "/files/.hidden", "/files/a%2Fb"] {
        assert_eq!(
            tester.fetch_url(missing).await.status(),
            StatusCode::NOT_FOUND,
            "{missing}"
        );
    }
}

#[test]
fn the_upload_tools_need_their_features() {
    assert_eq!(RichTextTool::StoredImage.feature(), Some(RichTextFeature::Image));
    assert_eq!(RichTextTool::Attachments.feature(), Some(RichTextFeature::Attachment));
    assert_eq!(
        RichTextFiles::new("/files").address_of("a-b_c.png").as_deref(),
        Some("/files/a-b_c.png")
    );
    assert_eq!(RichTextFiles::new("/files").address_of("../x"), None);
}

#[tokio::test]
async fn the_scanner_refuses_what_it_finds_or_cannot_scan_before_the_store_keeps_it() {
    let mut tester = page().await;
    let mut infected = png(10, 10, 4);
    infected.extend(b"EICAR");
    let pdf = b"%PDF-1.4\nEICAR\n".to_vec();
    let broken = b"%PDF-1.4\nBROKEN\n".to_vec();
    let (status, json) = upload(&mut tester, "form:instant", "image", "clean.png", &png(10, 10, 4)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    for (resource, name, bytes, said) in [
        ("image", "virus.png", &infected, "virus.png holds a virus (en)."),
        ("attachment", "virus.pdf", &pdf, "virus.pdf holds a virus (en)."),
        (
            "attachment",
            "broken.pdf",
            &broken,
            "broken.pdf could not be checked, so the editor does not take it.",
        ),
    ] {
        let (status, json) = upload(&mut tester, "form:instant", resource, name, bytes).await;
        let error = json["error"]
            .as_str()
            .map(|error| error.replace(['\u{2068}', '\u{2069}'], ""));
        assert_eq!(
            (status, error.as_deref()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(said)),
            "{name}"
        );
        assert!(json.get("url").is_none() && json.get("grant").is_none(), "{name}");
        let stored = kept().files.iter().any(|(_, kept, _)| kept == bytes);
        assert!(!stored, "the store kept {name}");
    }
    let scanned = SCANNED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    for (name, kind) in [
        ("clean.png", RichTextUploadKind::Image(RichTextImageType::Png)),
        ("virus.png", RichTextUploadKind::Image(RichTextImageType::Png)),
        (
            "virus.pdf",
            RichTextUploadKind::Attachment(RichTextAttachmentFormat::Pdf),
        ),
    ] {
        assert!(scanned.contains(&(name.to_owned(), kind)), "{name} in {scanned:?}");
    }

    // Without a scanner, the file goes to the store; a file refused before scanning is not scanned.
    let (status, _) = upload(&mut tester, "form:article", "image", "virus.png", &infected).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = upload(&mut tester, "form:instant", "image", "fake.png", b"GIF89a\x01\0\x01\0").await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(
        !SCANNED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .any(|(name, _)| name == "fake.png")
    );
}
