//! A button that posts the page whole while JavaScript is on (#471), as Wicket's `Button` beside an `AjaxButton`: it
//! carries the attribute the client leaves the submit to the browser for, and its post loads the page's new version;
//! the form's other buttons still send it by Ajax.

use bails::ajax::PAGE_SUBMIT_ATTRIBUTE;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, TextField, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

#[template("templates/page_submit.html")]
struct UploadView;

#[derive(Default, Serialize, Deserialize)]
struct Upload {
    name: String,
    said: String,
}

struct UploadPage;

impl Page for UploadPage {
    type Params = ();
    type State = Upload;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Upload> {
        Ok(Upload::default())
    }

    fn build(_upload: &Upload) -> Box<dyn Component<Upload>> {
        Box::new(UploadView {
            form: Form::new(upload_view::Form {
                name: TextField::new(bails::lens!(Upload => name)),
                post: Button::new(|upload: &mut Upload, _cx| upload.said = format!("posted {}", upload.name))
                    .posts_page(),
                send: Button::new(|upload: &mut Upload, cx| {
                    upload.said = format!("sent {}", upload.name);
                    cx.add(&SAID);
                }),
            }),
            said: Label::new(|upload: &Upload| upload.said.clone()).handle(SAID),
        })
    }
}

fn tester() -> Tester {
    Tester::new(
        App::builder()
            .mount::<UploadPage>("/upload")
            .mode(Mode::Development)
            .build(),
    )
}

#[tokio::test]
async fn the_button_that_posts_the_page_says_so() {
    let mut tester = tester();
    tester.start::<UploadPage>(()).await;
    tester.assert_attribute("form:post", PAGE_SUBMIT_ATTRIBUTE, "");
    tester.assert_no_attribute("form:send", PAGE_SUBMIT_ATTRIBUTE);
}

#[tokio::test]
async fn its_post_loads_the_page_and_the_other_button_still_goes_by_ajax() {
    let mut tester = tester();
    tester.start::<UploadPage>(()).await;

    tester.form("form").fill("name", "Ana").submit_with("post").await;
    tester.assert_status(StatusCode::OK);
    assert!(tester.ajax_answer().is_none());
    tester.assert_text("said", "posted Ana");

    tester.form("form").fill("name", "Eva").submit_with("send").await;
    assert!(tester.ajax_answer().is_some());
    tester.assert_text("said", "sent Eva");
}
