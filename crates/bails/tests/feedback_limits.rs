//! A feedback panel's most messages and their order (#1161), with its filters, beside a fenced panel and with the
//! messages kept for the next page.

use bails::form::{FeedbackPanel, Level};
use bails::{App, Component, Container, Link, Markup, Mode, Page, PageContext, RenderContext, Result, template};
use bails_test::Tester;

#[template("templates/feedback_limits.html")]
struct LimitsView;

/// The page's messages no panel shows.
struct Rest;

impl<S> Component<S> for Rest {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let messages = cx.feedback().messages().to_vec();
        let rest = cx.messages_no_panel_shows(messages)?;
        let texts = rest.iter().filter_map(|message| message.text().plain());
        let text = texts.collect::<Vec<_>>().join(" ");
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

struct LimitsPage;

impl Page for LimitsPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LimitsView {
            two: FeedbackPanel::within("part").at_least(Level::Success).max_messages(2),
            worst: FeedbackPanel::within("part").errors_first().max_messages(3),
            part: Container::new(limits_view::Part {
                inner: FeedbackPanel::within_parent()
                    .ordered_by(|one, other| one.text().plain().cmp(&other.text().plain()))
                    .max_messages(1),
                say: Link::new(|_: &mut (), cx| {
                    cx.info("Info.");
                    cx.success("Success.");
                    cx.error("Error 1.");
                    cx.warning("Warning.");
                    cx.error("Error 2.");
                }),
            }),
            rest: Rest,
        })
    }
}

#[tokio::test]
async fn a_panel_shows_the_first_of_its_messages_in_its_order() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<LimitsPage>("/limits")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<LimitsPage>(()).await;
    tester.set_javascript(false);

    tester.click("part:say").await;

    tester
        .assert_feedback("two", &["Success.", "Error 1."])
        .assert_feedback("worst", &["Error 1.", "Error 2.", "Warning."])
        .assert_feedback("part:inner", &["Error 1."])
        .assert_text("rest", "Info.");
}

#[template("templates/feedback_fenced_limit.html")]
struct FencedView;

struct FencedPage;

impl Page for FencedPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(FencedView {
            all: FeedbackPanel::new().fenced().only(Level::Error),
            part: Container::new(fenced_view::Part {
                inner: FeedbackPanel::within_parent().max_messages(2),
                say: Link::new(|_: &mut (), cx| {
                    cx.info("Info.");
                    cx.error("One.");
                    cx.error("Two.");
                }),
            }),
        })
    }
}

#[tokio::test]
async fn a_fenced_panel_shows_what_the_one_inside_it_leaves_out() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<FencedPage>("/fenced")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<FencedPage>(()).await;
    tester.set_javascript(false);

    tester.click("part:say").await;

    tester
        .assert_feedback("part:inner", &["Info.", "One."])
        .assert_feedback("all", &["Two."]);
}

#[template("templates/feedback_kept_limit.html")]
struct KeptView;

struct KeptPage;

impl Page for KeptPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(KeptView {
            messages: FeedbackPanel::new().errors_first().max_messages(2),
            keep: Link::new(|_: &mut (), cx| {
                cx.message_on_next_page(Level::Info, "Third.");
                cx.message_on_next_page(Level::Warning, "Second.");
                cx.message_on_next_page(Level::Error, "First.");
                cx.redirect::<KeptPage>(()).expect("the page is mounted");
            }),
            rest: Rest,
            say: Link::new(|_: &mut (), cx| {
                cx.message_on_next_page(Level::Error, "Kept.");
                cx.error("Now.");
                cx.error("Later.");
            }),
        })
    }
}

#[tokio::test]
async fn a_message_kept_for_the_next_page_stays_kept_when_the_limit_leaves_it_out() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<KeptPage>("/kept")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<KeptPage>(()).await;
    tester.set_javascript(false);

    tester.click("keep").await;
    tester.assert_feedback("messages", &["First.", "Second."]);

    tester.start::<KeptPage>(()).await;
    tester.assert_feedback("messages", &["Third."]);

    tester.start::<KeptPage>(()).await;
    tester.assert_feedback("messages", &[]);

    tester.click("say").await;
    tester
        .assert_feedback("messages", &["Kept.", "Now."])
        .assert_text("rest", "Later.");
}
