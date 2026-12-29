//! The texts of widgets that take a `Text`, in the page's language, where a string may stand too (#1854): the label of
//! a button, the title of a collapsible panel, and the title and the points of a chart.

use antilia_widgets::chart::{Chart, Point};
use antilia_widgets::{Button, ButtonOptions, CollapsiblePanel, WidgetsExt, font_awesome};
use bails::{App, Component, Mode, Page, PageContext, Result, Text, Texts, lens, template};
use bails_test::Tester;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const TEXTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/widget_texts");

#[template("templates/widget_texts.html")]
struct PollView;

#[derive(Default, Serialize, Deserialize)]
struct Poll {
    open: bool,
    votes: u32,
}

struct PollPage;

impl Page for PollPage {
    type Params = ();
    type State = Poll;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Poll> {
        Ok(Poll { open: true, votes: 3 })
    }

    fn build(_poll: &Poll) -> Box<dyn Component<Poll>> {
        Box::new(PollView {
            panel: CollapsiblePanel::new(lens!(Poll => open), |poll: &Poll| {
                Text::new("votes").with("count", poll.votes)
            }),
            save: Button::new(|_: &Poll| ButtonOptions::new(Text::new("save"))),
            only: Button::new(|_: &Poll| {
                ButtonOptions::new(Text::new("save"))
                    .icon(font_awesome::ERASER)
                    .icon_only()
            }),
            chart: Chart::new(|poll: &Poll| {
                vec![
                    Point::new(Text::new("yes"), f64::from(poll.votes)),
                    Point::new(Text::new("no"), 1.0),
                    Point::new("Ana", 2.0),
                ]
            })
            .title(|_: &Poll| Text::new("result")),
        })
    }
}

async fn opened(language: &str) -> Tester {
    let texts = Texts::builder().dir(TEXTS).default_language("en").build().unwrap();
    let app = App::builder()
        .mount::<PollPage>("/poll")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester.start::<PollPage>(()).await;
    tester
}

#[tokio::test]
async fn the_widgets_show_their_texts_in_the_language_of_the_page() {
    for (language, votes, save, yes, no, result) in [
        ("en", "3 votes", "Save", "Yes", "No", "The result"),
        ("es", "3 votos", "Guardar", "Sí", "En contra", "El resultado"),
    ] {
        let tester = opened(language).await;
        tester
            .assert_contains(&format!("{votes}</summary>"))
            .assert_text("save", save)
            .assert_attribute("only", "title", save)
            .assert_attribute("only", "aria-label", save)
            .assert_contains(&format!("<title>{result}</title>"))
            .assert_contains(&format!("<title>{yes}: 3</title>"))
            .assert_contains(&format!("<title>{no}: 1</title>"))
            .assert_contains("<title>Ana: 2</title>");
    }
}
