//! A button that posts the page whole while the client runs (#471): the browser posts the form, which loads the page's
//! new version, and no Ajax request goes; the form's other button still sends it by Ajax.

use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, TextField, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_id};
use http::Method;
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

#[template("page_submit.html")]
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_button_that_posts_the_page_loads_it_anew_and_the_other_goes_by_ajax() {
    let app = App::builder()
        .mount::<UploadPage>("/upload")
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/upload")).await;
    let ready = "window.Bails !== undefined && document.readyState === 'complete'";
    tab.wait_for(ready).await;
    tab.run("window.unloaded = false").await;

    tab.type_into(&by_id("bails-form:name"), "Ana").await;
    tab.click("button[data-bails-page-submit]").await;
    tab.wait_for(
        "window.unloaded === undefined && document.getElementById('bails-said')?.textContent === 'posted Ana'",
    )
    .await;
    tab.wait_for(ready).await;
    assert!(server.ajax().is_empty(), "{:?}", server.ajax());
    assert!(
        server
            .exchanges()
            .iter()
            .any(|exchange| exchange.method == Method::POST && exchange.fields.iter().any(|(name, _)| name == "post")),
        "the browser posted the form with the button"
    );

    tab.run("document.getElementById('bails-form:name').value = ''").await;
    tab.type_into(&by_id("bails-form:name"), "Eva").await;
    tab.click("button:not([data-bails-page-submit])").await;
    tab.wait_for("document.getElementById('bails-said').textContent === 'sent Eva'")
        .await;
    assert_eq!(server.ajax().len(), 1);
    browser.close().await;
}
