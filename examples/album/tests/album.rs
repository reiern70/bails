//! The album, driven by the tester: its two uploaders, a form refused without photos, and photos and notes sent whole
//! with the submit, as when the uploader does not start, which the album keeps; the uploads in pieces are tested with
//! the tus server in `antilia-widgets`, and in a browser in `bails-browser-tests`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use album::{AlbumPage, Folder, NOTES_SIZE, PHOTO_SIZE, PIECE, texts};
use antilia_widgets::upload::{DiskStore, Uploads};
use bails::Mode;
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use site_bar::COOKIE;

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
        tester
            .assert_attribute(path, "data-antilia-upload", "/uploads")
            .assert_attribute(path, "data-max-size", &size.to_string())
            .assert_attribute(path, "data-max-files", &files.to_string())
            .assert_attribute(path, "data-chunk-size", &PIECE.to_string());
        let element = tester.element(path).unwrap().html().to_owned();
        assert!(element.contains(&format!(r#" accept="{accept}"#)), "{element}");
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
        .assert_feedback("page:messages", &["Please add at least one photo."])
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

#[tokio::test]
async fn a_file_past_the_folders_limit_is_not_kept() {
    let folder = folder();
    let kept = folder.join("visitor");
    std::fs::create_dir_all(&kept).unwrap();
    let uploads = Uploads::new(DiskStore::new(folder.join("incoming")).unwrap());
    // Room for the photo, 33 bytes, and not for the notes besides.
    let app = album::builder(Mode::Development, uploads, Some(Folder::new(&kept).with_limit(40))).build();
    let mut tester = Tester::new(app);
    tester.start::<AlbumPage>(()).await;

    tester
        .form("page:form")
        .fill("title", "Summer")
        .attach("photos", "beach.png", "image/png", PNG)
        .attach("notes", "notes.txt", "text/plain", b"Sunny all week.")
        .submit_with("save")
        .await;
    tester
        .assert_feedback(
            "page:messages",
            &["notes.txt was not kept: the album holds 40 B at most.", "Saved."],
        )
        .assert_text("page:kept:rows:0:file", "beach.png (image/png, 33 B)");
    assert!(tester.element("page:kept:rows:1:file").is_none());
    let kept: Vec<Vec<u8>> = std::fs::read_dir(&kept)
        .unwrap()
        .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(kept, [PNG.to_vec()]);
    // The notes left the uploads' store too.
    assert_eq!(std::fs::read_dir(folder.join("incoming")).unwrap().count(), 0);
}

#[tokio::test]
async fn without_a_folder_nothing_is_kept() {
    let folder = folder();
    let uploads = Uploads::new(DiskStore::new(folder.join("incoming")).unwrap());
    let mut tester = Tester::new(album::builder(Mode::Development, uploads, None).build());
    tester.start::<AlbumPage>(()).await;

    tester
        .form("page:form")
        .fill("title", "Summer")
        .attach("photos", "beach.png", "image/png", PNG)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("page:messages", &["The album has nowhere to keep its files."])
        .assert_text("page:kept:empty", "Nothing yet.");
}

#[tokio::test]
async fn the_album_speaks_english_spanish_french_and_german() {
    for (language, [title, hint, required, wrong, saved]) in [
        (
            "en",
            [
                "Album",
                "Up to four images, PNG, JPEG, GIF or WebP, of up to 8 MB each.",
                "Please add at least one photo.",
                "The file is not of a type this field takes.",
                "Saved.",
            ],
        ),
        (
            "es",
            [
                "Álbum",
                "Hasta cuatro imágenes, PNG, JPEG, GIF o WebP, de hasta 8 MB cada una.",
                "Añada al menos una foto.",
                "El archivo no es de un tipo que admita este campo.",
                "Guardado.",
            ],
        ),
        (
            "fr",
            [
                "Album",
                "Jusqu’à quatre images, PNG, JPEG, GIF ou WebP, de 8\u{a0}Mo au plus chacune.",
                "Ajoutez au moins une photo.",
                "Le fichier n’est pas d’un type que ce champ accepte.",
                "Enregistré.",
            ],
        ),
        (
            "de",
            [
                "Album",
                "Bis zu vier Bilder, PNG, JPEG, GIF oder WebP, mit je höchstens 8 MB.",
                "Bitte fügen Sie mindestens ein Foto hinzu.",
                "Die Datei ist von keiner Art, die dieses Feld annimmt.",
                "Gespeichert.",
            ],
        ),
    ] {
        let folder = folder();
        let mut tester = Tester::new(album::app(Mode::Development, &folder).unwrap());
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<AlbumPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<title>{title}</title>"));
        tester.assert_contains(hint);

        tester
            .form("page:form")
            .fill("title", "Summer")
            .submit_with("save")
            .await;
        tester.assert_feedback("page:messages", &[required]);

        tester
            .form("page:form")
            .fill("title", "Summer")
            .attach("photos", "beach.png", "image/png", b"no image at all")
            .submit_with("save")
            .await;
        tester.assert_feedback("page:messages", &[wrong]);

        tester
            .form("page:form")
            .fill("title", "Summer")
            .attach("photos", "beach.png", "image/png", PNG)
            .submit_with("save")
            .await;
        tester.assert_feedback("page:messages", &[saved]);
        let _ = std::fs::remove_dir_all(&folder);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}

#[tokio::test]
async fn a_theme_link_updates_the_whole_page_in_its_theme() {
    let folder = folder();
    let mut tester = album(&folder).await;

    tester.click("page:dark").await;
    tester.assert_status(StatusCode::OK);
    let class = tester.element("page").unwrap().attribute("class").unwrap().to_owned();
    assert!(class.split(' ').any(|class| class == "antilia-theme-dark"), "{class}");
}

#[tokio::test]
async fn the_body_is_in_the_page_theme_and_in_the_look_chosen_on_the_site() {
    let folder = folder();
    let mut tester = Tester::new(album::app(Mode::Development, &folder).unwrap());
    tester.set_cookie(COOKIE, "dark.daisyui");
    tester.start::<AlbumPage>(()).await;
    let class = tester.element("page").unwrap().attribute("class").unwrap().to_owned();
    for wanted in ["antilia-theme", "antilia-theme-dark", "antilia-look-daisyui"] {
        assert!(class.split(' ').any(|class| class == wanted), "{wanted} in {class}");
    }

    // The look stays on the body the theme's link updates.
    tester.click("page:light").await;
    let class = tester.element("page").unwrap().attribute("class").unwrap().to_owned();
    for wanted in ["antilia-theme-default", "antilia-look-daisyui"] {
        assert!(class.split(' ').any(|class| class == wanted), "{wanted} in {class}");
    }
}

#[tokio::test]
async fn a_refused_album_is_updated_by_ajax_with_its_messages() {
    let folder = folder();
    let mut tester = album(&folder).await;

    tester
        .fire_with("page:form", "submit", &[("title", ""), ("save", "")])
        .await;
    tester.assert_status(StatusCode::OK).assert_feedback(
        "page:messages",
        &["Please give the album a title.", "Please add at least one photo."],
    );
    // The answer updates the form and its messages: the page stays, and the uploads going in it go on.
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.redirect, None);
    let mut updated: Vec<&str> = answer.updates.iter().map(|update| update.id.as_str()).collect();
    updated.sort_unstable();
    assert_eq!(updated, ["bails-page:form", "bails-page:messages"]);
}
