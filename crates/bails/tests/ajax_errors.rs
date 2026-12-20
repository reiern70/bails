//! The error page of a failed Ajax request (#1138): its sealed URL, its status, the mounted page, and the message that
//! stays the default.

use bails::ajax::{ERROR_PAGE_HEADER, ERROR_PATH};
use bails::app::AjaxErrors;
use bails::{
    App, AppBuilder, Component, ComponentExt, Error, ErrorKind, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::{StatusCode, Tester};

#[template("templates/counter.html")]
struct WorkView;

struct WorkPage;

impl Page for WorkPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<String> {
        Ok("ready".into())
    }

    fn build(_: &String) -> Box<dyn Component<String>> {
        Box::new(WorkView {
            count: Label::new(|text: &String| text.clone()).with_markup_id(),
            increment: Link::new(|_: &mut String, cx| {
                cx.fail(Error::new(
                    ErrorKind::Unavailable,
                    format!("the press is <busy> {}", "é".repeat(3000)),
                ));
            }),
        })
    }
}

/// The mounted page of an error, which shows its status.
struct BusyPage;

impl Page for BusyPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<String> {
        let error = cx.error_page().expect("the page is shown for an error");
        Ok(format!(
            "{} {:?} details={}",
            error.status().as_u16(),
            error.kind(),
            error.details().is_some()
        ))
    }

    fn build(state: &String) -> Box<dyn Component<String>> {
        WorkPage::build(state)
    }
}

fn app(errors: AjaxErrors) -> AppBuilder {
    App::builder()
        .mode(Mode::Development)
        .mount::<WorkPage>("/work")
        .ajax_errors(errors)
}

#[tokio::test]
async fn a_failed_event_shows_the_error_page_with_its_status() {
    for (base, socket) in [(None, false), (Some("/shop"), false), (None, true)] {
        let mut builder = app(AjaxErrors::Page).websockets();
        if let Some(base) = base {
            builder = builder.base_path(base);
        }
        let mut tester = Tester::new(builder.build());
        tester.set_websocket(socket);
        tester.start::<WorkPage>(()).await;
        tester
            .click("increment")
            .await
            .assert_status(StatusCode::SERVICE_UNAVAILABLE)
            .assert_contains("<h1>")
            .assert_contains("the press is &lt;busy&gt;");
        let path = format!("{}{ERROR_PATH}?e=", base.unwrap_or_default());
        assert!(tester.url().starts_with(&path), "{}", tester.url());
        assert!(!tester.url().contains("busy"), "the error is sealed: {}", tester.url());
    }
}

#[tokio::test]
async fn the_mounted_page_of_the_error_is_shown() {
    let builder = app(AjaxErrors::Page)
        .mount::<BusyPage>("/busy")
        .error_page::<BusyPage>(ErrorKind::Unavailable, ());
    let mut tester = Tester::new(builder.build());
    tester.start::<WorkPage>(()).await;
    tester
        .click("increment")
        .await
        .assert_status(StatusCode::SERVICE_UNAVAILABLE)
        .assert_text("count", "503 Unavailable details=true");
}

#[tokio::test]
async fn an_error_that_is_not_the_applications_is_not_found() {
    let mut tester = Tester::new(app(AjaxErrors::Page).build());
    tester.start::<WorkPage>(()).await;
    tester.click("increment").await;
    let url = tester.url().to_owned();
    let mut other = Tester::new(app(AjaxErrors::Page).build());
    for url in [url.as_str(), ERROR_PATH, "/_bails/error?e=", "/_bails/error?e=AAAA"] {
        other.get(url).await.assert_status(StatusCode::NOT_FOUND);
    }
    let cut = &url[..url.len() - 2];
    tester.get(cut).await.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn by_default_the_answer_names_no_page() {
    let mut tester = Tester::new(app(AjaxErrors::default()).build());
    tester.start::<WorkPage>(()).await;
    tester
        .click("increment")
        .await
        .assert_status(StatusCode::SERVICE_UNAVAILABLE);
    assert!(!tester.headers().contains_key(ERROR_PAGE_HEADER));
    assert!(!tester.url().contains(ERROR_PATH));
    tester.get(ERROR_PATH).await.assert_status(StatusCode::NOT_FOUND);
}
