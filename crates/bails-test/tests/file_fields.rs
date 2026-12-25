//! Bails' own file fields in the tester (#177): a file attached to a `FileField` or a `FilesField` reaches the field as
//! the browser sends it, with the client and without, and a form can hold them beside a file input whose files go to
//! the application's `FileParts` (#66): each file goes where its control says.

use std::io;

use bails::form::{FilePart, FileParts, FileSink, FilesField, UploadedFile, ValidationError};
use bails::{
    App, Button, Component, ComponentExt, FileField, Form, Handle, Label, Mode, Page, PageContext, Result, TextField,
    lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const GOT: Handle = Handle::new();

#[template("templates/papers.html")]
struct PapersView;

#[derive(Default, Serialize, Deserialize)]
struct Papers {
    name: String,
    photo: Option<UploadedFile>,
    scans: Vec<UploadedFile>,
    signed: String,
    got: String,
}

struct PapersPage;

impl Page for PapersPage {
    type Params = ();
    type State = Papers;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Papers> {
        Ok(Papers::default())
    }

    fn build(_state: &Papers) -> Box<dyn Component<Papers>> {
        Box::new(PapersView {
            got: Label::new(|papers: &Papers| papers.got.clone()).handle(GOT),
            form: Form::new(papers_view::Form {
                name: TextField::new(lens!(Papers => name)),
                photo: FileField::new(lens!(Papers => photo)).max_size(1024),
                scans: FilesField::new(lens!(Papers => scans)).max_files(2),
                signed: TextField::new(lens!(Papers => signed)),
                save: Button::new(|papers: &mut Papers, cx| {
                    let read = |file: &UploadedFile| {
                        format!(
                            "{}={}",
                            file.file_name(),
                            String::from_utf8(file.bytes().unwrap()).unwrap()
                        )
                    };
                    let photo = papers.photo.as_ref().map(read).unwrap_or_default();
                    let scans: Vec<String> = papers.scans.iter().map(read).collect();
                    papers.got = format!("{} | {photo} | {} | {}", papers.name, scans.join(","), papers.signed);
                    cx.add(&GOT);
                }),
            }),
        })
    }
}

/// The application's own files: it keeps their size alone, as the text its field gets.
struct Sizes;

struct Size(usize);

impl FileParts for Sizes {
    fn start(&self, part: &FilePart<'_>) -> std::result::Result<Box<dyn FileSink>, ValidationError> {
        assert_eq!(part.name(), "signed", "a file field's file never comes here");
        Ok(Box::new(Size(0)))
    }
}

impl FileSink for Size {
    fn write(&mut self, bytes: &[u8]) -> std::result::Result<(), ValidationError> {
        self.0 += bytes.len();
        Ok(())
    }

    fn finish(self: Box<Self>) -> io::Result<String> {
        Ok(format!("{} bytes", self.0))
    }
}

#[tokio::test]
async fn each_file_goes_where_its_control_says_with_the_client_and_without() {
    for javascript in [true, false] {
        let app = App::builder()
            .mount::<PapersPage>("/papers")
            .file_parts(Sizes)
            .mode(Mode::Development)
            .build();
        let mut tester = Tester::new(app);
        tester.set_javascript(javascript);
        tester.start::<PapersPage>(()).await;

        tester
            .form("form")
            .fill("name", "Ana")
            .attach("photo", "me.png", "image/png", "photo")
            .attach("scans", "1.txt", "text/plain", "one")
            .attach("scans", "2.txt", "text/plain", "two")
            .attach("signed", "contract.pdf", "application/pdf", "%PDF-1.7")
            .submit_with("save")
            .await;

        tester
            .assert_status(StatusCode::OK)
            .assert_text("got", "Ana | me.png=photo | 1.txt=one,2.txt=two | 8 bytes");
    }
}

#[tokio::test]
async fn a_files_name_is_shown_cleaned_and_escaped() {
    let app = App::builder()
        .mount::<PapersPage>("/papers")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(false);
    tester.start::<PapersPage>(()).await;

    // A name with markup, and a character that turns the text so `exe.png` would show as `png.exe`.
    tester
        .form("form")
        .attach(
            "photo",
            "C:\\fakepath\\<img src=x onerror=alert(1)>\u{202e}gnp.exe",
            "image/png",
            "photo",
        )
        .submit_with("save")
        .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("got", "| <img src=x onerror=alert(1)>gnp.exe=photo | |");
    assert!(
        tester
            .html()
            .contains("&lt;img src=x onerror=alert(1)&gt;gnp.exe=photo"),
        "{}",
        tester.html()
    );
    assert!(!tester.html().contains('\u{202e}'));
}

#[tokio::test]
async fn a_field_left_without_a_file_takes_none() {
    for javascript in [true, false] {
        let app = App::builder()
            .mount::<PapersPage>("/papers")
            .mode(Mode::Development)
            .build();
        let mut tester = Tester::new(app);
        tester.set_javascript(javascript);
        tester.start::<PapersPage>(()).await;

        tester.form("form").fill("name", "Ana").submit_with("save").await;

        tester.assert_status(StatusCode::OK).assert_text("got", "Ana | | |");
    }
}
