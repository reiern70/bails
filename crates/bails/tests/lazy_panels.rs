//! Lazy panels (#771): the page writes a placeholder, and the client's `GET` of its content renders the panel alone,
//! with the page's data, making no version and spending no render.

use bails::lazy::{LAZY_ATTRIBUTE, LAZY_FAILURE_ATTRIBUTE, LAZY_RETRY_ATTRIBUTE, LAZY_SPINNER_ATTRIBUTE};
use bails::{
    App, Component, ComponentExt, Container, Label, LazyPanel, Mode, Page, PageContext, Result, Spinner, template,
};
use bails_test::Tester;
use http::StatusCode;
use http::header::HeaderName;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[template("templates/lazy_panels.html")]
struct LazyView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

struct LazyPage;

impl Page for LazyPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_counter: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(LazyView {
            count: Label::new(|counter: &Counter| counter.count).with_markup_id(),
            increment: Container::empty().on("click", |counter: &mut Counter, cx| {
                counter.count += 1;
                cx.add("count");
            }),
            report: LazyPanel::new(Label::new(|counter: &Counter| format!("Report {} <&>", counter.count)))
                .spinner(Spinner::Dots)
                .loading_text("Loading <the> report")
                .failure_text("Failed \"badly\"")
                .retry_text("Retry"),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<LazyPage>("/lazy")
        .mode(Mode::Development)
        .build()
}

fn ajax() -> HeaderName {
    HeaderName::from_static("bails-ajax")
}

#[tokio::test]
async fn the_page_writes_a_placeholder_with_its_spinner_veil_and_texts() {
    let mut tester = Tester::new(app());
    tester.start::<LazyPage>(()).await;
    tester
        .assert_attribute("report", "aria-busy", "true")
        .assert_attribute("report", "class", "bails-lazy")
        .assert_attribute("report", LAZY_SPINNER_ATTRIBUTE, "dots")
        .assert_attribute("report", LAZY_FAILURE_ATTRIBUTE, "Failed \"badly\"")
        .assert_attribute("report", LAZY_RETRY_ATTRIBUTE, "Retry");
    let html = tester.html();
    assert!(html.contains(
        r#"<span class="bails-lazy-veil" aria-hidden="true"><span class="bails-lazy-spinner"><span></span><span></span><span></span></span></span><span class="bails-lazy-status" role="status">Loading &lt;the&gt; report</span>"#
    ));
    assert!(!html.contains("Report 0"), "the content waits for its load");
    let url = tester
        .element("report")
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned();
    assert!(
        url.starts_with("/lazy?s=") && url.ends_with("&r=report.bails-lazy"),
        "{url}"
    );
}

#[tokio::test]
async fn the_content_loads_by_ajax_alone_as_often_as_asked_and_makes_no_version() {
    let mut tester = Tester::new(app());
    tester.start::<LazyPage>(()).await;
    let url = tester
        .element("report")
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned();

    // A browser without the client gets nothing.
    assert_eq!(tester.fetch_url(url.clone()).await.status(), StatusCode::BAD_REQUEST);

    tester.set_header(ajax(), "1");
    for _ in 0..2 {
        let loaded = tester.fetch_url(url.clone()).await;
        assert_eq!(loaded.status(), StatusCode::OK);
        let answer: Value = loaded.json();
        assert!(answer.get("state").is_none(), "no version: {answer}");
        let update = &answer["updates"][0];
        assert_eq!(update["id"], "bails-report");
        let html = update["html"].as_str().unwrap();
        assert!(html.contains("Report 0 &lt;&amp;&gt;"), "{html}");
        assert!(!html.contains(LAZY_ATTRIBUTE), "{html}");
    }

    // The page's render was not spent: its event runs.
    tester.click("increment").await;
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn a_load_is_a_get_of_the_pages_session() {
    let mut owner = Tester::new(app());
    owner.start::<LazyPage>(()).await;
    let url = owner
        .element("report")
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned();

    let mut stranger = Tester::new(owner.app().clone());
    stranger.set_header(ajax(), "1");
    assert_ne!(stranger.fetch_url(url.clone()).await.status(), StatusCode::OK);

    let post = owner
        .post_component_resource("report", "bails-lazy")
        .header(ajax(), "1")
        .send()
        .await;
    assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
}
