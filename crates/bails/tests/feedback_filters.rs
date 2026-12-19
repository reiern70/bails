//! Feedback panels that show only the messages of some levels, or those a predicate takes (#942), within the components
//! they show, and beside a fenced panel (#949).

use bails::form::{FeedbackPanel, Level};
use bails::{App, Component, Container, Link, Mode, Page, PageContext, Result, template};
use bails_test::Tester;

#[template("templates/feedback_filters.html")]
struct FiltersView;

struct FiltersPage;

impl Page for FiltersPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(FiltersView {
            errors: FeedbackPanel::new().only(Level::Error),
            problems: FeedbackPanel::within("part").at_least(Level::Warning),
            short: FeedbackPanel::new()
                .matching(|message| message.text().plain().is_some_and(|text| text.len() < 8))
                .matching(|message| message.level() != Level::Error),
            outer: FeedbackPanel::new().fenced(),
            part: Container::new(filters_view::Part {
                inner: FeedbackPanel::within_parent()
                    .at_least(Level::Warning)
                    .matching(|message| message.text().plain() != Some("Old.")),
                say: Link::new(|_: &mut (), cx| {
                    cx.info("Info.");
                    cx.success("Success.");
                    cx.warning("Warning.");
                    cx.warning("Old.");
                    cx.error("Error.");
                    cx.message_for(bails::ComponentPath::root(), Level::Error, "Elsewhere.");
                    cx.message_on_next_page(Level::Error, "Next.");
                    cx.message_on_next_page(Level::Info, "Later.");
                }),
            }),
        })
    }
}

#[tokio::test]
async fn a_panel_shows_the_messages_of_its_components_its_level_and_its_predicates_take() {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<FiltersPage>("/filters")
            .build(),
    );
    tester.start::<FiltersPage>(()).await;
    tester.set_javascript(false);
    tester.click("part:say").await;

    tester
        .assert_feedback("errors", &["Next.", "Error.", "Elsewhere."])
        .assert_feedback("problems", &["Warning.", "Old.", "Error."])
        .assert_feedback("short", &["Later.", "Info.", "Old."])
        .assert_feedback("part:inner", &["Warning.", "Error."])
        // What no panel inside takes, the fenced one around it shows.
        .assert_feedback("outer", &["Next.", "Later.", "Info.", "Success.", "Elsewhere."]);
}
