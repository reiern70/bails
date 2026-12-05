//! The album, driven by the tester: its two uploaders, a form refused without photos, and photos and notes sent whole
//! with the submit, as when the uploader does not start, which the album keeps; the uploads in pieces are tested with
//! the tus server in `bails-widgets`, and in a browser in `bails-browser-tests`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use album::{AlbumPage, NOTES_SIZE, PHOTO_SIZE, PIECE};
use bails::{App, Body, Mode};
use bails_test::Tester;
use http::{Request, StatusCode};
use tower_service::Service;

/// The first bytes of a PNG image, and a few more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

/// A new, empty folder for a test's files.
fn folder() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "bails-album-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

async fn album(folder: &Path) -> Tester {
    let mut tester = Tester::new(album::app(Mode::Development, folder).unwrap());
    tester.start::<AlbumPage>(()).await;
    tester
}

/// The content of the page's `<meta>` named `name`, or the value of its hidden input named `name`.
fn value(tester: &Tester, before: &str) -> String {
    let html = tester.html();
    let at = html.find(before).unwrap_or_else(|| panic!("the page has {before}")) + before.len();
    html[at..].split('"').next().unwrap().replace("&amp;", "&")
}

/// Posts the album's form with `title` and `files`, each a field's name, a file's name and its bytes, as
/// `multipart/form-data` without the client's Ajax, as a browser does with a form whose file inputs hold files: the
/// page's state and request token first, then each field's grant before its file. Follows the answer to the page's
/// new version.
async fn post(tester: &mut Tester, title: &str, files: &[(&str, &str, &[u8])]) -> StatusCode {
    const BOUNDARY: &str = "----album-boundary";
    let mut parts = vec![
        (
            "bails-state".to_owned(),
            None,
            value(tester, r#"<meta name="bails-state" content=""#).into_bytes(),
        ),
        (
            "bails-token".to_owned(),
            None,
            value(tester, r#"<meta name="bails-token" content=""#).into_bytes(),
        ),
        ("title".to_owned(), None, title.as_bytes().to_vec()),
    ];
    for (field, file, bytes) in files {
        let grant = value(tester, &format!(r#"<input type="hidden" name="{field}.grant" value=""#));
        parts.push((format!("{field}.grant"), None, grant.into_bytes()));
        parts.push(((*field).to_owned(), Some(*file), bytes.to_vec()));
    }
    parts.push(("save".to_owned(), None, Vec::new()));
    let mut body = Vec::new();
    for (name, file, bytes) in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"").as_bytes());
        if let Some(file) = file {
            body.extend_from_slice(
                format!("; filename=\"{file}\"\r\nContent-Type: application/octet-stream").as_bytes(),
            );
        }
        body.extend_from_slice(b"\r\n\r\n");
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());

    let url = tester
        .element("page:form")
        .and_then(|form| form.attribute("data-bails-on-submit").map(str::to_owned))
        .expect("the form takes a submit");
    let request = Request::post(&url)
        .header("host", bails_test::HOST_NAME)
        .header("origin", format!("http://{}", bails_test::HOST_NAME))
        .header(
            "cookie",
            format!("bails-session={}", tester.cookie("bails-session").unwrap()),
        )
        .header("content-type", format!("multipart/form-data; boundary={BOUNDARY}"))
        .body(Body::from(body))
        .unwrap();
    let mut app: App = tester.app().clone();
    let answer = app.call(request).await.unwrap();
    let status = answer.status();
    if status == StatusCode::SEE_OTHER {
        let location = answer.headers()["location"].to_str().unwrap().to_owned();
        tester.get(&location).await;
    }
    status
}

#[tokio::test]
async fn the_page_has_an_uploader_for_the_photos_and_one_for_the_notes() {
    let folder = folder();
    let tester = album(&folder).await;

    for (path, size, files, accept) in [
        ("page:form:photos", PHOTO_SIZE, 4, "image/png,.png,image/jpeg"),
        ("page:form:notes", NOTES_SIZE, 1, "text/*"),
    ] {
        tester.assert_attribute(path, "data-antilia", "uploader");
        let element = tester.element(path).unwrap();
        let options: serde_json::Value =
            serde_json::from_str(element.attribute("data-antilia-options").unwrap()).unwrap();
        assert_eq!(options["fileMaxSize"], size, "{path}");
        assert_eq!(options["maxFiles"], files, "{path}");
        assert_eq!(options["chunkSize"], PIECE, "{path}");
        assert!(options["accept"].as_str().unwrap().starts_with(accept), "{path}");
    }
    tester
        .assert_attribute("page:form:photos", "aria-required", "true")
        .assert_text("page:kept:empty", "Nothing yet.");
}

#[tokio::test]
async fn an_album_without_photos_is_refused() {
    let folder = folder();
    let mut tester = album(&folder).await;

    tester
        .form("page:form")
        .fill("title", "Summer")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("page:messages", &["photos is required."])
        .assert_attribute("page:form:photos", "aria-invalid", "true")
        .assert_text("page:kept:empty", "Nothing yet.");
}

#[tokio::test]
async fn photos_and_notes_sent_whole_with_the_form_are_kept_in_the_album() {
    let folder = folder();
    let mut tester = album(&folder).await;

    // A photo that is no image is refused, and the title kept.
    let status = post(&mut tester, "Summer", &[("photos", "beach.png", b"no image at all")]).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    tester
        .assert_feedback("page:messages", &["The file is not of a type this field takes."])
        .assert_value("page:form:title", "Summer");

    let status = post(
        &mut tester,
        "Summer",
        &[("photos", "beach.png", PNG), ("notes", "notes.txt", b"Sunny all week.")],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    tester
        .assert_feedback("page:messages", &["Saved."])
        .assert_text("page:kept:rows:0:file", "beach.png (image/png, 33 B)")
        .assert_text("page:kept:rows:0:album", "Summer")
        .assert_text("page:kept:rows:1:file", "notes.txt (text/plain, 15 B)");
    let mut kept: Vec<Vec<u8>> = std::fs::read_dir(folder.join("album"))
        .unwrap()
        .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
        .collect();
    kept.sort();
    assert_eq!(kept, [b"Sunny all week.".to_vec(), PNG.to_vec()]);
    assert_eq!(std::fs::read_dir(folder.join("incoming")).unwrap().count(), 0);
}
