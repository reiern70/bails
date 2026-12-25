//! A page whose state token holds the state itself writes it few times, however many links it has (#999): the client adds
//! it to the links, and a browser without the client gets a page whose links hold it.

use bails::lazy::LAZY_ATTRIBUTE;
use bails::{
    Answer, App, Component, ComponentExt, Handle, Label, LazyPanel, Link, Markup, MemoryStore, Mode, Page, PageContext,
    Params, RenderContext, Result, SealedStore, SealingKey, template,
};
use bails_test::Tester;
use http::header::REFERER;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[template("templates/long_state.html")]
struct LongView;

#[derive(Serialize, Deserialize)]
struct Long {
    count: u32,
    text: String,
}

struct LongPage;

impl Page for LongPage {
    type Params = ();
    type State = Long;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Long> {
        Ok(Long {
            count: 0,
            text: "state".repeat(100),
        })
    }

    fn build(_long: &Long) -> Box<dyn Component<Long>> {
        Box::new(LongView {
            count: Label::new(|long: &Long| long.count).handle(COUNT),
            more: Link::new(|long: &mut Long, cx| {
                long.count += 1;
                cx.add(&COUNT);
            }),
            other: Link::new(|long: &mut Long, _cx| long.count += 10),
            lazy: LazyPanel::new(Label::new(|long: &Long| format!("Loaded {}", long.count))),
        })
    }
}

fn tester() -> Tester {
    let app = App::builder()
        .mount::<LongPage>("/long")
        .store(SealedStore::signed(vec![SealingKey::generate(1)]))
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

/// The version's token of the page `tester` shows, which its `bails-state` holds with the render's id.
fn token(tester: &Tester) -> String {
    let (_, rest) = tester
        .html()
        .split_once("name=\"bails-state\" content=\"")
        .expect("the page holds its state");
    rest.split('~').next().unwrap().to_owned()
}

/// The `href`s of the page's two links that send events.
fn links(tester: &Tester) -> Vec<String> {
    let links: Vec<String> = tester
        .html()
        .split(" href=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap().replace("&amp;", "&"))
        .filter(|href| href.contains("e="))
        .collect();
    assert_eq!(links.len(), 2, "{}", tester.html());
    links
}

#[tokio::test]
async fn the_client_gets_links_without_the_token_and_answers_that_hold_it_once() {
    let mut tester = tester();
    tester.start::<LongPage>(()).await;

    let token_then = token(&tester);
    assert!(token_then.len() > 500);
    assert!(links(&tester).iter().all(|link| link.starts_with("/long?e=")));
    // The client adds it to the URL of a lazy panel's content too (#1014).
    tester.assert_attribute("lazy", LAZY_ATTRIBUTE, "/long?r=lazy.bails-lazy");
    // In the meta element, and where a browser without the client goes.
    assert_eq!(tester.html().matches(&token_then).count(), 2);
    tester.assert_contains(&format!(
        "<noscript><meta http-equiv=\"refresh\" content=\"0;url=/long?s={token_then}&amp;bails-links=1\"></noscript>"
    ));

    tester.click("more").await.assert_text("count", "1");

    let token_now = token(&tester);
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.base.as_deref(), Some("/long"));
    assert_eq!(answer.url, None);
    assert_eq!(serde_json::to_string(answer).unwrap().matches(&token_now).count(), 1);
    assert_eq!(tester.url(), format!("/long?s={token_now}"));
    tester.reload().await.assert_text("count", "1");
}

/// A page with links to a component's resource, and no other.
#[template("templates/long_state_file.html")]
struct FileView;

struct File;

impl Component<Long> for File {
    fn render(&self, markup: &Markup, state: &Long, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_link_url("text");
        cx.set_attribute("href", &url);
        cx.render_element(markup, &(), state)
    }
}

struct FilePage;

impl Page for FilePage {
    type Params = ();
    type State = Long;

    async fn init(params: (), cx: &PageContext<'_>) -> Result<Long> {
        LongPage::init(params, cx).await
    }

    fn build(_long: &Long) -> Box<dyn Component<Long>> {
        Box::new(FileView {
            file: File.with_resource("text", |_: &Params, long: &mut Long, _cx| {
                Ok(Answer::bytes("text/plain", long.text.clone()))
            }),
        })
    }
}

#[tokio::test]
async fn a_link_to_a_resource_leaves_the_token_to_the_client_and_holds_it_without_one() {
    let app = App::builder()
        .mount::<FilePage>("/file")
        .store(SealedStore::signed(vec![SealingKey::generate(1)]))
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<FilePage>(()).await;
    tester.assert_attribute("file", "href", "/file?r=file.text&s=");
    // In the meta element, and where a browser without the client goes.
    assert_eq!(tester.html().matches(&token(&tester)).count(), 2);
    let file = tester.fetch_url("/file?r=file.text&s=").await;
    assert_eq!(file.text(), "state".repeat(100));

    tester.set_javascript(false);
    tester.start::<FilePage>(()).await;
    let url = format!("/file?s={}&r=file.text", token(&tester));
    tester.assert_attribute("file", "href", &url);
    assert_eq!(tester.fetch_url(url).await.text(), "state".repeat(100));
}

#[tokio::test]
async fn without_the_client_the_links_hold_the_token_and_work() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<LongPage>(()).await;

    let shown = format!("/long?s={}", token(&tester));
    assert_eq!(tester.url(), format!("{shown}&bails-links=1"));
    assert!(links(&tester).iter().all(|link| link.starts_with(&shown)));
    tester.assert_not_contains("http-equiv");

    tester.click("more").await.assert_text("count", "1");
    assert!(tester.url().ends_with("&bails-links=1"), "{}", tester.url());
    tester.click("other").await.assert_text("count", "11");
}

#[tokio::test]
async fn a_link_without_the_token_goes_to_its_page_with_links_that_hold_it() {
    let mut tester = tester();
    tester.start::<LongPage>(()).await;
    let fresh = links(&tester).remove(0);
    tester.click("more").await;
    let url = tester.url().to_owned();

    // The client did not load: the link was followed as it is, from the page's address.
    tester.set_header(REFERER, &format!("https://example.com{url}"));
    tester.get(&fresh).await.assert_text("count", "1");
    assert_eq!(tester.url(), format!("{url}&bails-links=1"));

    // From an address without a token, or another page's, the page starts again.
    for from in [
        "https://example.com/long",
        "https://example.com/other?s=1.2",
        "https://example.com/long?s=%0d%0a",
    ] {
        tester.set_header(REFERER, from);
        tester.get(&fresh).await.assert_text("count", "0");
        assert_eq!(tester.url(), "/long?bails-links=1");
        assert!(links(&tester).iter().all(|link| link.starts_with("/long?s=")));
    }
}

#[tokio::test]
async fn a_short_token_stays_in_the_links_and_the_answers_url() {
    let app = App::builder()
        .mount::<LongPage>("/long")
        .store(MemoryStore::new())
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<LongPage>(()).await;

    assert!(links(&tester).iter().all(|link| link.starts_with("/long?s=")));
    tester.assert_not_contains("http-equiv");
    tester.click("more").await;
    let answer = tester.ajax_answer().unwrap();
    assert!(answer.url.is_some() && answer.base.is_none());
}
