//! Messages that follow the browser to the next page it shows (#278): a handler keeps them in the session, and the
//! first page that renders them in a feedback panel, or a component that takes them, shows them once, after a
//! redirect, a post/redirect/get without JavaScript, a login and a logout; an Ajax answer that keeps the page shows them
//! in the panels it updates.

use bails::form::{FeedbackPanel, Level};
use bails::{
    App, Component, ComponentExt, EventContext, Handle, Link, Markup, Mode, Page, PageContext, RenderContext, Result,
    template,
};
use bails_test::Tester;
use serde_json::json;

const MESSAGES: Handle = Handle::new();

#[template("templates/next_page_messages.html")]
struct MessagesView;

#[template("templates/next_page_done.html")]
struct DoneView;

#[template("templates/next_page_bare.html")]
struct BareView;

/// Writes the values left for the next page under `left`, which it takes.
struct Left;

impl Component<()> for Left {
    fn render(&self, markup: &Markup, _state: &(), cx: &mut RenderContext<'_>) -> Result<()> {
        let left: Vec<String> = cx
            .left_for_next_page("left")
            .into_iter()
            .map(|value| value.as_str().unwrap_or_default().to_owned())
            .collect();
        cx.open_tag(markup);
        cx.out().text(&left.join(","));
        cx.close_tag(markup);
        Ok(())
    }
}

fn logout(_: &mut (), cx: &mut EventContext<'_>) {
    cx.message_on_next_page(Level::Info, "Goodbye.");
    cx.end_session();
    cx.message_on_next_page(Level::Info, "See you.");
    cx.redirect::<MessagesPage>(()).expect("the page is mounted");
}

struct MessagesPage;

impl Page for MessagesPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(MessagesView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            page_only: FeedbackPanel::new().without_next_page(),
            left: Left,
            save: Link::new(|_: &mut (), cx| {
                cx.message_on_next_page(Level::Success, "Saved.");
                cx.add(&MESSAGES);
            }),
            quiet: Link::new(|_: &mut (), cx| {
                cx.info("Of this page.");
                cx.message_on_next_page(Level::Success, "Saved quietly.");
                cx.leave_for_next_page("left", json!("a"));
            }),
            away: Link::new(|_: &mut (), cx| {
                cx.message_on_next_page(Level::Success, "Saved, and away.");
                cx.redirect::<BarePage>(()).expect("the page is mounted");
            }),
            done: Link::new(|_: &mut (), cx| {
                cx.message_on_next_page(Level::Success, "Saved, and done.");
                cx.redirect::<DonePage>(()).expect("the page is mounted");
            }),
            login: Link::new(|_: &mut (), cx| {
                cx.renew_session();
                cx.message_on_next_page(Level::Info, "Welcome.");
            }),
            logout: Link::new(logout),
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
        Box::new(DoneView {
            messages: FeedbackPanel::next_page(),
        })
    }
}

/// A page without a feedback panel, which leaves the messages kept.
struct BarePage;

impl Page for BarePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(BareView {
            logout: Link::new(logout),
        })
    }
}

async fn tester() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<MessagesPage>("/messages")
        .mount::<DonePage>("/done")
        .mount::<BarePage>("/bare")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<MessagesPage>(()).await;
    tester
}

const SAVED: &str = r#"<li class="bails-feedback-success">Saved.</li>"#;

#[tokio::test]
async fn an_ajax_answer_that_keeps_the_page_shows_them_in_the_panels_it_updates() {
    let mut tester = tester().await;

    tester.click("save").await;

    tester.assert_updated("messages").assert_text("messages", "Saved.");
    tester.reload().await;
    tester.assert_not_contains(SAVED);
}

#[tokio::test]
async fn the_page_s_new_version_shows_them_once_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = tester().await;
        tester.set_javascript(javascript);

        tester.click("quiet").await;

        tester.assert_text("messages", "Saved quietly.Of this page.");
        tester.assert_text("page_only", "Of this page.");
        tester.assert_text("left", "a");
        tester.start::<MessagesPage>(()).await;
        tester.assert_text("messages", "");
        tester.assert_text("left", "");
    }
}

#[tokio::test]
async fn the_page_a_redirect_names_shows_them() {
    let mut tester = tester().await;

    tester.click("done").await;

    tester.assert_page::<DonePage>();
    tester.assert_contains(r#"<li class="bails-feedback-success">Saved, and done.</li>"#);
    tester.start::<DonePage>(()).await;
    tester.assert_not_contains("Saved, and done.");
}

#[tokio::test]
async fn a_page_that_shows_none_leaves_them_kept() {
    let mut tester = tester().await;
    tester.set_javascript(false);

    tester.click("away").await;
    tester.assert_page::<BarePage>();
    tester.start::<MessagesPage>(()).await;

    tester.assert_text("messages", "Saved, and away.");
}

#[tokio::test]
async fn they_follow_a_login_and_a_logout() {
    let mut tester = tester().await;

    tester.click("login").await;
    tester.assert_text("messages", "Welcome.");

    tester.click("away").await;
    tester.click("logout").await;
    tester.assert_page::<MessagesPage>();
    // The message kept before the logout is the old session's, and goes with it.
    tester.assert_text("messages", "Goodbye.See you.");
}
