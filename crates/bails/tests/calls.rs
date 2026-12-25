//! The calls a handler asks to make in the next page the browser shows (#63): made with an Ajax answer that keeps the
//! page, in order with the others; otherwise kept in the session and made by the page the browser loads, once: this
//! page's new version, without JavaScript too, or the page a redirect names, after a login or a logout as well. And the
//! token of the version being rendered, which a component reads (#63).

use bails::ajax::Call;
use bails::{
    App, Component, ComponentExt, Handle, Label, Link, Markup, Mode, Page, PageContext, RenderContext, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::json;

const COUNT: Handle = Handle::new();

#[template("templates/calls.html")]
struct CallsView;

#[template("templates/done.html")]
struct DoneView;

#[derive(Serialize, Deserialize)]
struct Saves {
    count: u32,
}

/// Writes the token of the version of the page's state being rendered.
struct Version;

impl Component<Saves> for Version {
    fn render(&self, markup: &Markup, _saves: &Saves, cx: &mut RenderContext<'_>) -> Result<()> {
        let token = cx.state_token().unwrap_or("none").to_owned();
        cx.open_tag(markup);
        cx.out().text(&token);
        cx.close_tag(markup);
        Ok(())
    }
}

fn notify(text: &str) -> Call {
    Call {
        name: "notify".into(),
        args: vec![json!(text)],
    }
}

struct SavesPage;

impl Page for SavesPage {
    type Params = ();
    type State = Saves;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Saves> {
        Ok(Saves { count: 0 })
    }

    fn build(_saves: &Saves) -> Box<dyn Component<Saves>> {
        Box::new(CallsView {
            count: Label::new(|saves: &Saves| saves.count).handle(COUNT),
            version: Version,
            // Keeps the page: the answer makes the calls, in the order they were asked for.
            save: Link::new(|saves: &mut Saves, cx| {
                saves.count += 1;
                cx.add(&COUNT);
                cx.call("highlight", vec![json!("bails-count")]);
                cx.call_on_next_page("notify", vec![json!("Saved.")]);
                cx.call("scrollToTop", Vec::new());
            }),
            // Adds nothing: the browser loads the page's new version, which makes the call.
            quiet: Link::new(|saves: &mut Saves, cx| {
                saves.count += 1;
                cx.call_on_next_page("notify", vec![json!("Saved quietly.")]);
            }),
            // Sends the browser to another page, which makes the call.
            done: Link::new(|saves: &mut Saves, cx| {
                saves.count += 1;
                cx.call_on_next_page("notify", vec![json!("Saved, and done.")]);
                cx.add(&COUNT);
                cx.redirect::<DonePage>(()).expect("the page is mounted");
            }),
            login: Link::new(|_saves: &mut Saves, cx| {
                cx.renew_session();
                cx.call_on_next_page("notify", vec![json!("Welcome.")]);
            }),
            logout: Link::new(|_saves: &mut Saves, cx| {
                cx.call_on_next_page("notify", vec![json!("Goodbye.")]);
                cx.end_session();
                cx.call_on_next_page("notify", vec![json!("See you.")]);
            }),
        })
    }
}

struct DonePage;

impl Page for DonePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(DoneView)
    }
}

async fn saves() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<SavesPage>("/saves")
        .mount::<DonePage>("/done")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SavesPage>(()).await;
    tester
}

#[tokio::test]
async fn an_ajax_answer_that_keeps_the_page_makes_the_calls_in_their_order() {
    let mut tester = saves().await;
    assert_eq!(tester.calls(), [], "a page loaded without calls kept for it makes none");

    tester.click("save").await;

    tester.assert_updated("count").assert_text("count", "1");
    let names: Vec<_> = tester.calls().into_iter().map(|call| call.name).collect();
    assert_eq!(names, ["highlight", "notify", "scrollToTop"]);
    assert_eq!(tester.ajax_answer().unwrap().append[1], notify("Saved."));

    tester.reload().await;
    assert_eq!(tester.calls(), [], "the answer made it: the session keeps nothing");
}

#[tokio::test]
async fn a_handler_that_keeps_nothing_sends_the_browser_to_the_new_version_which_makes_the_call_once() {
    let mut tester = saves().await;

    tester.click("quiet").await;

    assert!(
        tester.ajax_answer().unwrap().redirect.is_some(),
        "the call keeps no page"
    );
    tester.assert_text("count", "1");
    assert_eq!(tester.calls(), [notify("Saved quietly.")]);
    tester.assert_contains(
        r#"<meta name="bails-calls" content="[{&quot;name&quot;:&quot;notify&quot;,&quot;args&quot;:[&quot;Saved quietly.&quot;]}]">"#,
    );

    tester.reload().await;
    tester.assert_text("count", "1");
    assert_eq!(tester.calls(), [], "loaded again, the page makes it no more");
    tester.assert_not_contains("bails-calls");
}

#[tokio::test]
async fn without_javascript_the_page_loaded_after_the_redirect_makes_the_calls() {
    let mut tester = saves().await;
    tester.set_javascript(false);

    tester.click("save").await;

    assert!(tester.ajax_answer().is_none());
    tester.assert_text("count", "1");
    assert_eq!(
        tester.calls(),
        [notify("Saved.")],
        "only the call that follows the browser: the others were for the Ajax answer"
    );
}

#[tokio::test]
async fn the_page_a_handler_sends_the_browser_to_makes_the_calls() {
    let mut tester = saves().await;

    tester.click("done").await;

    tester.assert_page::<DonePage>();
    assert_eq!(tester.calls(), [notify("Saved, and done.")]);

    tester.start::<SavesPage>(()).await;
    assert_eq!(tester.calls(), []);
}

#[tokio::test]
async fn the_calls_follow_a_login_and_a_logout() {
    let mut tester = saves().await;

    tester.click("login").await;
    assert_eq!(tester.calls(), [notify("Welcome.")], "kept under the session's new id");

    tester.click("logout").await;
    assert_eq!(
        tester.calls(),
        [notify("Goodbye."), notify("See you.")],
        "the handler's calls, before the logout and after it"
    );
}

#[tokio::test]
async fn a_component_reads_the_token_of_the_version_it_renders() {
    let mut tester = saves().await;
    let version = |tester: &Tester| tester.element("version").unwrap().text().to_owned();
    let first = version(&tester);
    assert_eq!(
        tester.html().matches(&format!("content=\"{first}~")).count(),
        1,
        "the token of the page's state: {first}"
    );

    tester.click("quiet").await;
    let second = version(&tester);
    assert_ne!(second, first, "an event makes a new version");
    assert!(tester.url().contains(&second), "{}", tester.url());

    tester.reload().await;
    assert_eq!(version(&tester), second, "the same version, shown again");
}
