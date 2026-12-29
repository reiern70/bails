//! A QR code (#1890) in a page: a named picture that does not tell its text, and a page that fails without telling it.

use antilia_widgets::{QrCode, WidgetTextsExt};
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/qr_code.html")]
struct EnrolmentView;

#[derive(Serialize, Deserialize)]
struct Enrolment {
    uri: String,
}

#[derive(Serialize, Deserialize)]
struct Start {
    times: usize,
}

struct EnrolmentPage;

impl Page for EnrolmentPage {
    type Params = Start;
    type State = Enrolment;

    async fn init(Start { times }: Start, _cx: &PageContext<'_>) -> Result<Enrolment> {
        Ok(Enrolment {
            uri: "s3cret".repeat(times),
        })
    }

    fn build(_enrolment: &Enrolment) -> Box<dyn Component<Enrolment>> {
        Box::new(EnrolmentView {
            code: QrCode::new(|enrolment: &Enrolment| enrolment.uri.clone()).width(160),
        })
    }
}

async fn page(times: usize) -> Tester {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<EnrolmentPage>("/enrolment/{times}")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.get(&format!("/enrolment/{times}")).await;
    tester
}

#[tokio::test]
async fn a_page_draws_the_code_and_does_not_write_its_text() {
    let tester = page(5).await;
    tester.assert_status(StatusCode::OK);
    let code = tester.element("code").expect("the code is there");
    let html = code.html();
    assert!(html.contains("class=\"mine antilia-qr-code\""), "{html}");
    assert!(html.contains("role=\"img\" aria-label=\"QR code\""), "{html}");
    assert!(html.contains("width=\"160\" height=\"160\""), "{html}");
    assert!(!html.contains("s3cret"), "{html}");
}

#[tokio::test]
async fn a_text_too_long_fails_the_page_without_telling_it() {
    let tester = page(500).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!tester.html().contains("s3cret"));
}
