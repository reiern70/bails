//! A form with limits of its own for what its submits bring (#1584), larger or smaller than the application's: with the
//! client and without, for its fields, its files and their number.

use bails::form::{FilesField, UploadedFile};
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Handle, Label, Mode, Page, PageContext, Result,
    TextArea, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const GOT: Handle = Handle::new();
const LARGE: Handle = Handle::new();
const OUTER_INNER: Handle = Handle::new();
const SMALL: Handle = Handle::new();

#[template("templates/album.html")]
struct AlbumView;

#[derive(Default, Serialize, Deserialize)]
struct Album {
    text: String,
    note: String,
    files: Vec<UploadedFile>,
    got: String,
}

struct AlbumPage;

fn take(album: &mut Album, cx: &mut bails::EventContext<'_>) {
    album.got = format!("{} and {} files", album.text.len(), album.files.len());
    album.files.clear();
    album.text.clear();
    cx.add(&GOT);
}

impl Page for AlbumPage {
    type Params = ();
    type State = Album;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Album> {
        Ok(Album::default())
    }

    fn build(_state: &Album) -> Box<dyn Component<Album>> {
        Box::new(AlbumView {
            got: Label::new(|album: &Album| album.got.clone()).handle(GOT),
            large: Form::new(album_view::Large {
                errors: FeedbackPanel::new(),
                text: TextArea::new(lens!(Album => text)).max_length(100_000),
                files: FilesField::new(lens!(Album => files)),
                save: Button::new(take),
            })
            .body_limit(20_000)
            .file_limit(5000)
            .file_count_limit(4)
            .on_error(|_, cx| cx.add(&LARGE))
            .handle(LARGE),
            small: Form::new(album_view::Small {
                errors: FeedbackPanel::new(),
                text: TextArea::new(lens!(Album => text)).max_length(100_000),
                files: FilesField::new(lens!(Album => files)),
                save: Button::new(take),
            })
            .body_limit(1000)
            .file_limit(100)
            .file_count_limit(1)
            .on_error(|_, cx| cx.add(&SMALL))
            .handle(SMALL),
            plain: Form::new(album_view::Plain {
                errors: FeedbackPanel::new(),
                text: TextArea::new(lens!(Album => text)).max_length(100_000),
                files: FilesField::new(lens!(Album => files)),
                save: Button::new(take),
            }),
            outer: Form::new(album_view::Outer {
                text: TextArea::new(lens!(Album => note)).max_length(100_000),
                inner: Form::new(album_view::outer::Inner {
                    text: TextArea::new(lens!(Album => text)).required().max_length(100_000),
                    save: Button::new(take),
                })
                .on_error(|_, cx| cx.add(&OUTER_INNER))
                .handle(OUTER_INNER),
            })
            .body_limit(20_000),
            outside: Button::new(take).submits("outer:inner"),
        })
    }
}

async fn album(javascript: bool) -> Tester {
    let app = App::builder()
        .mount::<AlbumPage>("/album")
        .body_limit(4000)
        .file_limit(1000)
        .file_count_limit(2)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<AlbumPage>(()).await;
    tester
}

/// Submits the form at `form` with a text of `text` bytes, and `files` of so many bytes.
async fn submit(tester: &mut Tester, form: &str, text: usize, files: &[usize]) {
    let mut sent = tester.form(form).fill("text", &"x".repeat(text));
    for size in files {
        sent = sent.attach("files", "a.txt", "text/plain", "y".repeat(*size));
    }
    sent.submit_with("save").await;
}

#[tokio::test]
async fn a_form_takes_more_than_the_application_and_the_others_do_not() {
    for javascript in [true, false] {
        let mut tester = album(javascript).await;
        submit(&mut tester, "large", 15_000, &[]).await;
        tester
            .assert_status(StatusCode::OK)
            .assert_text("got", "15000 and 0 files");
        submit(&mut tester, "large", 15_000, &[1500, 1500, 1000]).await;
        tester
            .assert_status(StatusCode::OK)
            .assert_text("got", "15000 and 3 files");

        for (text, files) in [(15_000, &[][..]), (15_000, &[1]), (1, &[600, 600]), (1, &[1, 1, 1])] {
            let mut tester = album(javascript).await;
            submit(&mut tester, "plain", text, files).await;
            tester.assert_status(StatusCode::PAYLOAD_TOO_LARGE);
        }
    }
}

#[tokio::test]
async fn past_the_larger_limits_of_a_form_its_submit_is_cut_off() {
    for (text, files) in [(30_000, &[][..]), (1, &[3000, 3000]), (1, &[1; 5])] {
        let mut tester = album(true).await;
        submit(&mut tester, "large", text, files).await;
        tester.assert_status(StatusCode::PAYLOAD_TOO_LARGE);
    }
}

#[tokio::test]
async fn past_the_smaller_limits_of_a_form_it_says_so_and_takes_nothing() {
    for javascript in [true, false] {
        for (text, files, said) in [
            (2000, &[][..], "This form takes at most 1000 B of text: shorten it."),
            (1, &[200], "This form takes at most 100 B of files together."),
            (1, &[1, 1], "This form takes at most 1 file."),
        ] {
            let mut tester = album(javascript).await;
            submit(&mut tester, "small", text, files).await;
            tester
                .assert_status(StatusCode::OK)
                .assert_messages("small:errors", bails::form::Level::Error, &[said])
                .assert_text("got", "");
            submit(&mut tester, "small", 1, &[100]).await;
            tester.assert_text("got", "1 and 1 files");
        }
    }
}

#[tokio::test]
async fn a_form_an_ajax_answer_renders_again_keeps_the_limits_of_the_one_around_it() {
    let mut tester = album(true).await;
    // Its text is required: refused, the inner form alone is rendered again.
    tester.form("outer:inner").submit_with("save").await;
    tester.assert_status(StatusCode::OK).assert_text("got", "");
    tester
        .form("outer:inner")
        .fill("text", &"x".repeat(15_000))
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("got", "15000 and 0 files");
}

#[tokio::test]
async fn a_form_inside_another_may_bring_what_the_one_around_it_may() {
    for javascript in [true, false] {
        let mut tester = album(javascript).await;
        tester
            .form("outer:inner")
            .fill("text", &"x".repeat(15_000))
            .submit_with("save")
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_text("got", "15000 and 0 files");
        tester
            .form("outer:inner")
            .fill("text", &"x".repeat(14_000))
            .submit_from("outside")
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_text("got", "14000 and 0 files");
    }
}
