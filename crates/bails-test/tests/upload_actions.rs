//! The actions beside an Ajax submit's upload (#804): a cancel button whose calls abort the upload on its way, and a
//! link whose calls go beside it, tell the client so, and their events reach their handlers as any other. A call
//! beside an upload spends no render and makes no version (#811): it must leave the page's state as it was.

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::ajax::AjaxAttributes;
use bails::form::UploadedFile;
use bails::{
    App, Button, Component, ComponentExt, FileField, Form, Handle, Label, Mode, Page, PageContext, Result,
    UploadProgress, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const BUMPS_HANDLE: Handle = Handle::new();
const SAID: Handle = Handle::new();

/// How many times the page's counter was bumped by its calls beside the upload, kept out of the page's state.
static BUMPS: AtomicUsize = AtomicUsize::new(0);

#[template("templates/upload_actions.html")]
struct UploadActionsView;

#[derive(Default, Serialize, Deserialize)]
struct Upload {
    photo: Option<UploadedFile>,
    said: String,
}

struct UploadPage;

impl Page for UploadPage {
    type Params = ();
    type State = Upload;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Upload> {
        Ok(Upload::default())
    }

    fn build(_state: &Upload) -> Box<dyn Component<Upload>> {
        Box::new(UploadActionsView {
            said: Label::new(|upload: &Upload| upload.said.clone()).handle(SAID),
            form: Form::new(upload_actions_view::Form {
                photo: FileField::new(lens!(Upload => photo)),
                sent: UploadProgress::new(),
                save: Button::new(|upload: &mut Upload, cx| {
                    upload.said = upload
                        .photo
                        .as_ref()
                        .map(|photo| photo.file_name().to_owned())
                        .unwrap_or_default();
                    cx.add(&SAID);
                }),
                cancel: Label::new(|_: &Upload| "Cancel".to_owned())
                    .on("click", |upload: &mut Upload, cx| {
                        upload.said = "cancelled".to_owned();
                        cx.add(&SAID);
                    })
                    .ajax_attributes("click", AjaxAttributes::new().cancels_upload()),
            }),
            star: Label::new(|_: &Upload| "Star".to_owned())
                .on("click", |upload: &mut Upload, cx| {
                    upload.said = "starred".to_owned();
                    cx.add(&SAID);
                })
                .ajax_attributes("click", AjaxAttributes::new().beside_upload()),
            bumps: Label::new(|_: &Upload| BUMPS.load(Ordering::SeqCst).to_string()).handle(BUMPS_HANDLE),
            bump: Label::new(|_: &Upload| "Bump".to_owned())
                .on("click", |_: &mut Upload, cx| {
                    BUMPS.fetch_add(1, Ordering::SeqCst);
                    cx.add(&BUMPS_HANDLE);
                })
                .ajax_attributes("click", AjaxAttributes::new().beside_upload()),
        })
    }
}

fn tester() -> Tester {
    let app = App::builder()
        .mount::<UploadPage>("/upload")
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

/// What the client adds to a call it sends beside an upload on its way.
const BESIDE: &[(&str, &str)] = &[(bails::ajax::BESIDE_FIELD, "1")];

#[tokio::test]
async fn the_cancel_and_the_call_beside_tell_the_client_and_reach_their_handlers() {
    let mut tester = tester();
    tester.start::<UploadPage>(()).await;
    tester
        .assert_attribute("form:cancel", "data-bails-ajax", r#"{"click":{"cu":true}}"#)
        .assert_attribute("star", "data-bails-ajax", r#"{"click":{"bu":true}}"#);

    tester.fire("star", "click").await;
    tester.assert_status(StatusCode::OK).assert_text("said", "starred");

    tester.fire("form:cancel", "click").await;
    tester.assert_status(StatusCode::OK).assert_text("said", "cancelled");

    tester
        .form("form")
        .attach("photo", "me.png", "image/png", "photo")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK).assert_text("said", "me.png");
}

#[tokio::test]
async fn a_call_beside_spends_no_render_and_keeps_the_version() {
    let mut tester = tester();
    tester.start::<UploadPage>(()).await;
    let before = BUMPS.load(Ordering::SeqCst);
    let url = tester.url().to_owned();

    // Twice from the same render: neither spends it, so each runs its handler, and the page stays on its version.
    tester.fire_with("bump", "click", BESIDE).await;
    tester.assert_status(StatusCode::OK);
    tester.fire_with("bump", "click", BESIDE).await;
    tester.assert_status(StatusCode::OK);
    assert!(BUMPS.load(Ordering::SeqCst) >= before + 2);
    assert_eq!(tester.url(), url, "the page stays on the version it came from");

    // The render is still unspent: the next event, as the upload would be, runs and makes the next version.
    tester.fire("star", "click").await;
    tester.assert_status(StatusCode::OK).assert_text("said", "starred");
    assert_ne!(tester.url(), url);
}

#[tokio::test]
async fn a_call_beside_that_changes_the_state_is_an_error_in_development() {
    let mut tester = tester();
    tester.start::<UploadPage>(()).await;
    tester.fire_with("star", "click", BESIDE).await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("a call beside an upload, changed the page");
}
