//! A page sets the status and the headers of its answer (#1122), and stays a page that takes events.

use bails::{
    App, Component, ComponentExt, DataPage, ErrorKind, Handle, Label, Link, Loaded, Mode, PageContext, Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use http::header::{CACHE_CONTROL, CONTENT_TYPE, HeaderName, HeaderValue, SET_COOKIE, X_FRAME_OPTIONS};
use serde::{Deserialize, Serialize};

const STATE: Handle = Handle::new();

const ROBOTS: HeaderName = HeaderName::from_static("x-robots-tag");

#[template("templates/page_answer.html")]
struct ProductView;

#[derive(Serialize, Deserialize)]
struct Product {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct Shown {
    asked: u32,
}

/// A product no longer sold.
struct ProductPage;

impl DataPage for ProductPage {
    type Params = Product;
    type State = Shown;
    type Data = ();

    async fn init(_params: Product, _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown { asked: 0 })
    }

    async fn load(_state: &Shown, cx: &PageContext<'_>) -> Result<()> {
        cx.set_status(StatusCode::GONE)?;
        cx.set_header(ROBOTS, HeaderValue::from_static("noindex"))?;
        cx.set_header(CACHE_CONTROL, HeaderValue::from_static("private, max-age=60"))?;
        assert!(cx.set_header(SET_COOKIE, HeaderValue::from_static("a=b")).is_err());
        cx.set_cookie(bails::cookie::Cookie::new("seen", "yes"))
    }

    fn build(_page: &Loaded<Shown, ()>) -> Box<dyn Component<Loaded<Shown, ()>>> {
        Box::new(ProductView {
            state: Label::new(|page: &Loaded<Shown, ()>| format!("asked {}", page.asked)).handle(STATE),
            notify: Link::new(|page: &mut Loaded<Shown, ()>, cx: &mut bails::EventContext<'_>| {
                page.asked += 1;
                cx.add(&STATE);
            }),
        })
    }
}

fn app() -> bails::AppBuilder {
    App::builder()
        .mount::<ProductPage>("/products/{id}")
        .mode(Mode::Development)
}

fn assert_gone(tester: &Tester) {
    tester.assert_status(StatusCode::GONE);
    assert_eq!(tester.headers()[ROBOTS], "noindex");
    assert_eq!(tester.headers()[CACHE_CONTROL], "private, max-age=60");
    assert_eq!(tester.headers()[CONTENT_TYPE], "text/html; charset=utf-8");
    assert_eq!(tester.headers()[X_FRAME_OPTIONS], "SAMEORIGIN");
}

#[tokio::test]
async fn a_page_with_a_status_of_its_own_keeps_its_session_and_takes_events() {
    let mut tester = Tester::new(app().build());

    tester.start::<ProductPage>(Product { id: 7 }).await;
    assert_gone(&tester);
    assert_eq!(tester.cookie("seen"), Some("yes"));

    tester.click("notify").await;
    tester.assert_updated("state").assert_text("state", "asked 1");

    tester.reload().await;
    assert_gone(&tester);
    tester.assert_text("state", "asked 1");
}

#[tokio::test]
async fn without_javascript_the_event_s_redirect_stays_and_the_page_it_shows_has_the_status() {
    let mut tester = Tester::new(app().build());
    tester.set_javascript(false);

    tester.start::<ProductPage>(Product { id: 7 }).await;
    tester.click("notify").await;

    assert_gone(&tester);
    tester.assert_text("state", "asked 1");
}

#[tokio::test]
async fn a_page_shown_for_an_error_has_the_error_s_status_and_its_own_headers() {
    let app = app()
        .error_page::<ProductPage>(ErrorKind::NotFound, Product { id: 0 })
        .build();
    let mut tester = Tester::new(app);

    tester.get("/nowhere").await;

    tester.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(tester.headers()[ROBOTS], "noindex");
    tester.assert_text("state", "asked 0");
}
