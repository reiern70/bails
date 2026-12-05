//! The album, driven by the tester: its two uploaders, a form refused without photos, and photos and notes sent whole
//! with the submit, as when the uploader does not start, which the album keeps; the uploads in pieces are tested with
//! the tus server in `antilia-widgets`, and in a browser in `bails-browser-tests`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use album::{AlbumPage, NOTES_SIZE, PHOTO_SIZE, PIECE};
use bails::Mode;
use bails_test::{StatusCode, Tester};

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
    tester
        .form("page:form")
        .fill("title", "Summer")
        .attach("photos", "beach.png", "image/png", b"no image at all")
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_feedback("page:messages", &["The file is not of a type this field takes."])
        .assert_value("page:form:title", "Summer");

    tester
        .form("page:form")
        .fill("title", "Summer")
        .attach("photos", "beach.png", "image/png", PNG)
        .attach("notes", "notes.txt", "text/plain", b"Sunny all week.")
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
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
