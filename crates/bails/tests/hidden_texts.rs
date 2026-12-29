//! A panel's text that a plain key of the page or of its layout hides (#1869): development logs it, once.

mod capture;

use std::fmt;
use std::sync::{Arc, Mutex};

use bails::{App, Component, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, span};

/// A page whose layout is `hall.html`.
#[template("templates/hidden/hall_page.html")]
struct HallView;

/// A panel for any page.
#[template("templates/hidden/polls.html")]
struct Polls;

struct HallPage;

impl Page for HallPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(HallView { polls: Polls })
    }
}

/// The warnings logged.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for Warnings {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() == Level::WARN
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        struct Message(String);
        impl Visit for Message {
            fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        self.0.lock().unwrap().push(message.0);
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

/// The page rendered twice, its panel's title and the warnings about texts logged meanwhile.
async fn shown(mode: Mode, layout: &str, polls: &str) -> (String, Vec<String>) {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    let texts = Texts::builder()
        .add_template("hall", "en", layout)
        .add_template("polls", "en", polls)
        .build()
        .unwrap();
    let app = App::builder().mount::<HallPage>("/").texts(texts).mode(mode).build();
    let mut tester = Tester::new(app);
    tester.start::<HallPage>(()).await;
    tester.start::<HallPage>(()).await;
    let html = tester.html();
    let title = html.split("<h2>").nth(1).unwrap().split("</h2>").next().unwrap();
    let logged = warnings.0.lock().unwrap();
    let hidden = logged
        .iter()
        .filter(|line| line.starts_with("the text"))
        .cloned()
        .collect();
    (title.to_owned(), hidden)
}

#[tokio::test]
async fn development_logs_once_a_panel_s_text_that_the_layout_s_hides() {
    let (title, logged) = shown(Mode::Development, "title = Halls", "title = Polls").await;
    assert_eq!(title, "Halls");
    assert_eq!(
        logged,
        [
            "the text `title` of `polls` is not shown: `hall`, around it, has a text `title` too, which goes first; \
             give one of the two another key or, to word it in `hall` on purpose, name it `polls-title` there"
        ]
    );

    let (_, logged) = shown(Mode::Production, "title = Halls", "title = Polls").await;
    assert_eq!(logged, [""; 0]);
}

#[tokio::test]
async fn a_text_worded_on_purpose_or_with_a_key_of_its_own_is_not_logged() {
    let on_purpose = "title = Halls\npolls-title = Polls of the hall";
    let (title, logged) = shown(Mode::Development, on_purpose, "title = Polls").await;
    assert_eq!((title.as_str(), logged.len()), ("Polls of the hall", 0));

    // A panel without the text takes the one around it.
    let (title, logged) = shown(Mode::Development, "title = Halls", "other = Polls").await;
    assert_eq!((title.as_str(), logged.len()), ("Halls", 0));
}
