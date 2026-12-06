//! The claims, driven by the tester, with the client and without it: the fields write their controls with what they
//! take, a claim without a photo or with a file the fields do not take is refused with the field's text, and a claim
//! with its photo and attachments is sent, its files kept under the handler's own names; the bar of how much of them
//! went is tested in a browser in `bails-browser-tests`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use bails::Mode;
use bails_test::{StatusCode, Tester};
use claims::{ClaimsPage, texts};
use http::header::ACCEPT_LANGUAGE;

/// The first bytes of a PNG image, and a few more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

/// A new, empty folder for a test's files, deleted at its end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "bails-claims-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&folder);
        Self(folder)
    }

    /// The names of the files kept, in order.
    fn kept(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn claims(folder: &Path, javascript: bool) -> Tester {
    let mut tester = Tester::new(claims::app(Mode::Development, folder).unwrap());
    tester.set_javascript(javascript);
    tester.start::<ClaimsPage>(()).await;
    tester
}

#[tokio::test]
async fn the_fields_take_what_their_limits_say_and_the_bar_waits_hidden() {
    let folder = Folder::new();
    let tester = claims(&folder.0, true).await;

    let photo = tester.element("page:form:photo").unwrap();
    assert_eq!(photo.attribute("type"), Some("file"));
    assert_eq!(photo.attribute("accept"), Some("image/png,.png,image/jpeg,.jpg,.jpeg"));
    assert_eq!(photo.attribute("aria-required"), Some("true"));
    let attachments = tester.element("page:form:attachments").unwrap();
    assert_eq!(attachments.attribute("multiple"), Some(""));
    assert!(attachments.attribute("name").unwrap().starts_with("attachments~"));
    tester
        .assert_attribute("page:form", "enctype", "multipart/form-data")
        .assert_attribute("page:form:sent", "hidden", "")
        .assert_attribute("page:form:sent", "data-bails-upload-progress", "")
        .assert_text("page:claims:none", "No claim yet.");
}

#[tokio::test]
async fn a_claim_with_its_photo_and_attachments_is_sent_and_its_files_kept() {
    for javascript in [true, false] {
        let folder = Folder::new();
        let mut tester = claims(&folder.0, javascript).await;

        tester
            .form("page:form")
            .fill("what", "The kitchen window")
            .attach("photo", "C:\\photos\\window.png", "image/png", PNG)
            .attach(
                "attachments",
                "estimate.pdf",
                "application/pdf",
                "%PDF-1.7\n".repeat(200),
            )
            .attach("attachments", "notes.txt", "text/plain", "It broke on Monday.")
            .submit_with("save")
            .await;

        tester
            .assert_status(StatusCode::OK)
            .assert_feedback("page:messages", &["The claim was sent."])
            .assert_text(
                "page:claims:rows:0:files",
                "window.png (PNG, 33 B), estimate.pdf (PDF, 2 KB), notes.txt (text, 19 B)",
            )
            .assert_text("page:claims:rows:0:what", "The kitchen window");
        assert_eq!(
            folder.kept(),
            ["claim-1-0.png", "claim-1-1.pdf", "claim-1-2.txt"],
            "{javascript}"
        );
        assert_eq!(fs::read(folder.0.join("claim-1-0.png")).unwrap(), PNG);
    }
}

#[tokio::test]
async fn a_claim_without_a_photo_or_with_a_file_the_fields_do_not_take_is_refused() {
    for javascript in [true, false] {
        let folder = Folder::new();
        let mut tester = claims(&folder.0, javascript).await;

        tester
            .form("page:form")
            .fill("what", "A door")
            .submit_with("save")
            .await;
        tester.assert_feedback("page:messages", &["Please add a photo of it."]);

        tester
            .form("page:form")
            .fill("what", "A door")
            .attach(
                "photo",
                "door.png",
                "image/png",
                b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0".as_slice(),
            )
            .attach(
                "attachments",
                "run.exe",
                "application/pdf",
                b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xff\xff".as_slice(),
            )
            .submit_with("save")
            .await;
        tester.assert_feedback(
            "page:messages",
            &[
                "The photo does not take files of the kind of door.png.",
                "The attachments field does not take files of the kind of run.exe.",
            ],
        );
        tester.assert_text("page:claims:none", "No claim yet.");
        assert_eq!(folder.kept(), Vec::<String>::new(), "{javascript}");
    }
}

#[tokio::test]
async fn a_file_past_the_folders_limit_is_not_kept() {
    let folder = Folder::new();
    fs::create_dir_all(&folder.0).unwrap();
    // Room for the photo, 33 bytes, and not for the notes besides.
    let app = claims::builder(Mode::Development, Some(claims::Folder::new(&folder.0).with_limit(40))).build();
    for javascript in [true, false] {
        let mut tester = Tester::new(app.clone());
        tester.set_javascript(javascript);
        tester.start::<ClaimsPage>(()).await;
        tester
            .form("page:form")
            .fill("what", "A window")
            .attach("photo", "window.png", "image/png", PNG)
            .attach("attachments", "notes.txt", "text/plain", "It broke on Monday.")
            .submit_with("save")
            .await;
        let kept = folder.kept();
        if javascript {
            tester.assert_feedback(
                "page:messages",
                &[
                    "notes.txt was not kept: the claims hold 40 B at most.",
                    "The claim was sent.",
                ],
            );
            assert_eq!(kept, ["claim-1-0.png"]);
        } else {
            // The folder is full already: not even the photo is kept.
            tester.assert_feedback(
                "page:messages",
                &[
                    "window.png was not kept: the claims hold 40 B at most.",
                    "notes.txt was not kept: the claims hold 40 B at most.",
                    "The claim was sent.",
                ],
            );
            assert_eq!(kept, ["claim-1-0.png"]);
        }
    }
}

#[tokio::test]
async fn without_a_folder_nothing_is_kept() {
    let mut tester = Tester::new(claims::builder(Mode::Development, None).build());
    tester.start::<ClaimsPage>(()).await;
    tester
        .form("page:form")
        .fill("what", "A window")
        .attach("photo", "window.png", "image/png", PNG)
        .submit_with("save")
        .await;
    tester.assert_feedback("page:messages", &["The claims have nowhere to keep their files."]);
}

#[tokio::test]
async fn the_claims_speak_english_spanish_french_and_german() {
    for (language, [title, sending, required, wrong, sent, files]) in [
        (
            "en",
            [
                "Repair claims",
                "Sending the files",
                "Please add a photo of it.",
                "The attachments field does not take files of the kind of run.exe.",
                "The claim was sent.",
                "window.png (PNG, 33 B), notes.txt (text, 19 B)",
            ],
        ),
        (
            "es",
            [
                "Avisos de reparación",
                "Enviando los archivos",
                "Añada una foto.",
                "El campo de adjuntos no admite archivos del tipo de run.exe.",
                "Se envió el aviso.",
                "window.png (PNG, 33 B), notes.txt (texto, 19 B)",
            ],
        ),
        (
            "fr",
            [
                "Demandes de réparation",
                "Envoi des fichiers",
                "Ajoutez une photo.",
                "Le champ des pièces jointes n’accepte pas les fichiers du type de run.exe.",
                "La demande a été envoyée.",
                "window.png (PNG, 33 B), notes.txt (texte, 19 B)",
            ],
        ),
        (
            "de",
            [
                "Reparaturmeldungen",
                "Die Dateien werden gesendet",
                "Bitte fügen Sie ein Foto hinzu.",
                "Das Feld für Anhänge nimmt keine Dateien von der Art von run.exe.",
                "Die Meldung wurde gesendet.",
                "window.png (PNG, 33 B), notes.txt (Text, 19 B)",
            ],
        ),
    ] {
        let folder = Folder::new();
        let mut tester = Tester::new(claims::app(Mode::Development, &folder.0).unwrap());
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<ClaimsPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_attribute("page:form:sent", "aria-label", sending);

        tester
            .form("page:form")
            .fill("what", "A door")
            .submit_with("save")
            .await;
        tester.assert_feedback("page:messages", &[required]);

        tester
            .form("page:form")
            .fill("what", "A door")
            .attach("photo", "door.png", "image/png", PNG)
            .attach(
                "attachments",
                "run.exe",
                "application/pdf",
                b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xff\xff".as_slice(),
            )
            .submit_with("save")
            .await;
        tester.assert_feedback("page:messages", &[wrong]);

        tester
            .form("page:form")
            .fill("what", "The kitchen window")
            .attach("photo", "window.png", "image/png", PNG)
            .attach("attachments", "notes.txt", "text/plain", "It broke on Monday.")
            .submit_with("save")
            .await;
        tester
            .assert_feedback("page:messages", &[sent])
            .assert_text("page:claims:rows:0:files", files);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
