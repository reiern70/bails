//! The actions beside an Ajax submit's upload (#804): a cancel button whose calls abort the upload on its way, and a
//! link whose calls go beside it, tell the client so, and their events reach their handlers as any other.

use bails::ajax::AjaxAttributes;
use bails::form::UploadedFile;
use bails::{
    App, Button, Component, ComponentExt, FileField, Form, Label, Mode, Page, PageContext, Result, UploadProgress,
    lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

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
            said: Label::new(|upload: &Upload| upload.said.clone()).with_markup_id(),
            form: Form::new(upload_actions_view::Form {
                photo: FileField::new(lens!(Upload => photo)),
                sent: UploadProgress::new(),
                save: Button::new(|upload: &mut Upload, cx| {
                    upload.said = upload
                        .photo
                        .as_ref()
                        .map(|photo| photo.file_name().to_owned())
                        .unwrap_or_default();
                    cx.add("said");
                }),
                cancel: Label::new(|_: &Upload| "Cancel".to_owned())
                    .on("click", |upload: &mut Upload, cx| {
                        upload.said = "cancelled".to_owned();
                        cx.add("said");
                    })
                    .ajax_attributes("click", AjaxAttributes::new().cancels_upload()),
            }),
            star: Label::new(|_: &Upload| "Star".to_owned())
                .on("click", |upload: &mut Upload, cx| {
                    upload.said = "starred".to_owned();
                    cx.add("said");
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
