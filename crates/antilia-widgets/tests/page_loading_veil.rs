//! The veil over a page while it loads (#420).

use antilia_widgets::page_loading_veil::{CSS_CLASS, NO_SCRIPT_MEDIA};
use antilia_widgets::{PageLoadingVeil, WidgetsExt};
use bails::{App, Component, ComponentExt, Container, Handle, Label, Mode, Page, PageContext, Result, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const PANEL: Handle = Handle::new();

#[template("templates/page_loading_veil.html")]
struct VeiledView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

struct VeiledPage;

impl Page for VeiledPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_counter: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(VeiledView {
            veil: PageLoadingVeil,
            panel: Container::new(veiled_view::Panel {
                inner_veil: PageLoadingVeil,
                count: Label::new(|counter: &Counter| counter.count.to_string()),
            })
            .handle(PANEL),
            add: Container::empty().on("click", |counter: &mut Counter, cx| {
                counter.count += 1;
                cx.add(&PANEL);
            }),
        })
    }
}

async fn page() -> Tester {
    let app = App::builder()
        .mount::<VeiledPage>("/veiled")
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<VeiledPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn html_tag(tester: &Tester) -> String {
    let html = tester.html();
    let start = html.find("<html").expect("the page has an <html>");
    let end = start + html[start..].find('>').expect("the <html> start tag ends");
    html[start..=end].to_owned()
}

fn head_with(tester: &Tester, part: &str) -> Vec<String> {
    tester
        .head()
        .iter()
        .map(|item| item.key().into_owned())
        .filter(|key| key.contains(part))
        .collect()
}

#[tokio::test]
async fn a_whole_page_is_veiled_on_its_html_and_the_veil_writes_no_element() {
    let tester = page().await;
    let tag = html_tag(&tester);
    assert!(tag.contains(CSS_CLASS), "{tag}");
    assert_eq!(tag.matches(CSS_CLASS).count(), 1, "two veils put the class once: {tag}");
    assert!(
        !tester.html().contains("data-veil"),
        "the veil's own element is left out"
    );
    let body = &tester.html()[tester.html().find("<body").expect("the page has a <body>")..];
    assert!(!body.contains(CSS_CLASS), "the body carries no veil of its own");
    tester.assert_text("panel:count", "0");
}

#[tokio::test]
async fn the_page_links_the_veil_its_lifting_without_script_and_its_module() {
    let tester = page().await;
    let head = tester.head();
    let veil = head
        .iter()
        .find(|item| item.key().contains("/page-loading-veil-") && !item.key().contains("noscript"))
        .expect("the veil's style sheet");
    assert_eq!(veil.media_query(), None, "{veil:?}");
    let lifting = head
        .iter()
        .find(|item| item.key().contains("/page-loading-veil-noscript-"))
        .expect("the style sheet taking the veil away");
    assert_eq!(lifting.media_query(), Some(NO_SCRIPT_MEDIA), "{lifting:?}");
    let module = head_with(&tester, "/widgets/modules/page-loading-veil-");
    assert_eq!(module.len(), 1, "{head:?}");
    let script = head
        .iter()
        .find(|item| item.key().contains("/widgets/modules/page-loading-veil-"))
        .expect("the module");
    assert!(
        script.is_script() && !script.is_classic(),
        "a module, deferred: {script:?}"
    );
    assert!(
        tester.html().contains(r#"media="(scripting: none)""#),
        "the link is written for a browser without script alone"
    );
}

#[tokio::test]
async fn an_ajax_update_of_a_veil_puts_no_veil_back() {
    let mut tester = page().await;
    tester.fire("add", "click").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("panel");
    tester.assert_text("panel:count", "1");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let written = serde_json::to_string(&answer.updates).expect("the updates are JSON");
    assert!(!written.contains(CSS_CLASS), "{written}");
    assert!(written.contains(">1<"), "{written}");
}

#[tokio::test]
async fn the_veils_style_sheets_and_module_are_served() {
    let mut tester = page().await;
    let urls: Vec<String> = tester
        .head()
        .iter()
        .map(|item| item.key().into_owned())
        .filter(|key| key.contains("page-loading-veil"))
        .collect();
    assert_eq!(urls.len(), 3, "{urls:?}");
    for url in urls {
        tester.get(&url).await;
        tester.assert_status(StatusCode::OK);
        let body = tester.html().to_owned();
        if url.ends_with(".js") {
            assert!(body.contains(CSS_CLASS), "{url}: {body}");
            assert!(body.contains("DOMContentLoaded"), "{url}");
        } else if url.contains("noscript") {
            assert!(body.contains("content: none"), "{url}: {body}");
        } else {
            assert!(body.contains("position: fixed") && body.contains("10s"), "{url}");
        }
    }
}
