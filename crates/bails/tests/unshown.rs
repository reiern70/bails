//! In development, a warning of each message no feedback panel showed (#1160).

mod capture;

use std::fmt;
use std::sync::{Arc, Mutex};

use bails::form::{FeedbackPanel, Level};
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Link, Mode, Page, PageContext, Result, Text, TextField, Texts,
    lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use tracing::field::{self, Field};
use tracing::{Event, Metadata, span};

const FORM: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();

#[template("templates/unshown.html")]
struct GuestView;

#[template("templates/unshown_bare.html")]
struct BareView;

/// A page without a feedback panel.
struct BarePage;

impl Page for BarePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_: &()) -> Box<dyn Component<()>> {
        Box::new(BareView {
            on: Link::new(|_: &mut (), cx| {
                cx.redirect::<GuestPage>(()).expect("the page is mounted");
            }),
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Guest {
    name: String,
    age: u32,
    /// Whether the answers update the panel.
    added: bool,
}

struct GuestPage;

impl Page for GuestPage {
    type Params = ();
    type State = Guest;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Guest> {
        Ok(Guest::default())
    }

    fn build(_guest: &Guest) -> Box<dyn Component<Guest>> {
        Box::new(GuestView {
            form: Form::new(guest_view::Form {
                name: TextField::new(lens!(Guest => name)).required(),
                age: TextField::new(lens!(Guest => age)),
                save: Button::new(|_: &mut Guest, _| {}),
            })
            .on_error(|guest: &mut Guest, cx| {
                cx.add(&FORM);
                if guest.added {
                    cx.add(&MESSAGES);
                }
            })
            .handle(FORM),
            tell: Link::new(|guest: &mut Guest, cx| {
                cx.message(Level::Info, Text::new("told"));
                cx.message(Level::Error, "Refused.");
                cx.add(&MESSAGES);
                guest.added = true;
            }),
            away: Link::new(|_: &mut Guest, cx| {
                cx.message_on_next_page(Level::Error, "Saved, secret.");
                cx.redirect::<BarePage>(()).expect("the page is mounted");
            }),
            messages: FeedbackPanel::new().at_least(Level::Error).handle(MESSAGES),
        })
    }
}

/// The warnings of unshown messages this thread logs, each as its fields.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

impl Warnings {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

#[derive(Default)]
struct Fields(Vec<String>);

impl field::Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.push(format!("{}={value:?}", field.name()));
    }
}

impl tracing::Subscriber for Warnings {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        let text = fields.0.join(" ");
        if text.contains("no feedback panel showed") {
            let (_, about) = text.split_once("level=").expect("the level");
            self.0.lock().unwrap().push(about.to_owned());
        }
        if let Some((_, about)) = text.split_once("the page shows no message left by") {
            assert!(!about.contains("secret"));
            self.0
                .lock()
                .unwrap()
                .push(about.split_once("page=").expect("the page").1.to_owned());
        }
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

async fn tester(mode: Mode) -> Tester {
    let texts = Texts::builder()
        .add("en", "told = You were told.")
        .default_language("en")
        .build()
        .unwrap();
    let app = App::builder()
        .mode(mode)
        .texts(texts)
        .mount::<GuestPage>("/guest")
        .mount::<BarePage>("/bare")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<GuestPage>(()).await;
    tester
}

const REFUSED: [&str; 2] = [
    r#"Error component=form:name key="required""#,
    r#"Error component=form:age key="not-an-integer""#,
];

#[tokio::test]
async fn an_ajax_answer_that_leaves_the_panel_out_is_told_of() {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    let mut tester = tester(Mode::Development).await;

    let sent = [("name", ""), ("age", "secret"), ("save", "")];
    tester.fire_with("form", "submit", &sent).await;
    assert_eq!(warnings.take(), REFUSED);

    // The panel shows errors alone.
    tester.click("tell").await;
    assert_eq!(warnings.take(), [r#"Info component=tell key="told""#]);

    tester.fire_with("form", "submit", &sent).await;
    assert_eq!(warnings.take(), [""; 0]);
}

#[tokio::test]
async fn a_whole_page_is_too() {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    let mut tester = tester(Mode::Development).await;
    tester.set_javascript(false);

    tester.click("tell").await;
    assert_eq!(warnings.take(), [r#"Info component=tell key="told""#]);
}

#[tokio::test]
async fn a_page_that_leaves_a_message_for_the_next_page_kept_is_told_of() {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    let mut tester = tester(Mode::Development).await;

    tester.click("away").await.assert_page::<BarePage>();
    assert_eq!(warnings.take(), [r#""unshown::BarePage" kept=1"#]);

    // The next page has the panel.
    tester.click("on").await.assert_contains("Saved, secret.");
    assert_eq!(warnings.take(), [""; 0]);
}

#[tokio::test]
async fn production_says_nothing() {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    let mut tester = tester(Mode::Production).await;

    // The URL a browser without the client follows for the link: production writes no paths to find it by.
    let html = tester.html().to_owned();
    let start = html.find("href=\"").expect("the page has the link") + "href=\"".len();
    let end = start + html[start..].find('"').expect("the href ends");
    let href = html[start..end].replace("&amp;", "&");
    tester.get(&href).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(warnings.take(), [""; 0]);
}
