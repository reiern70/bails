//! A `Button` with no form to submit (#1849): development logs it, once.

mod capture;

use std::fmt;
use std::sync::{Arc, Mutex};

use bails::{App, Button, Component, ComponentExt, Form, Handle, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, span};

#[template("templates/button_alone.html")]
struct ButtonsView;

struct ButtonsPage;

impl Page for ButtonsPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        let form = Handle::new();
        let button = || Button::new(|_: &mut (), _| {});
        Box::new(ButtonsView {
            alone: button(),
            form: Form::new(buttons_view::Form { inside: button() }).handle(form),
            named: button().submits(&form),
        })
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

/// The warnings about buttons that two renders of the page log.
async fn logged(mode: Mode) -> Vec<String> {
    let warnings = Warnings::default();
    let _guard = capture::set_default(warnings.clone());
    let mut tester = Tester::new(App::builder().mount::<ButtonsPage>("/").mode(mode).build());
    tester.start::<ButtonsPage>(()).await;
    tester.start::<ButtonsPage>(()).await;
    let logged = warnings.0.lock().unwrap();
    logged.iter().filter(|line| line.contains("Button")).cloned().collect()
}

#[tokio::test]
async fn development_logs_once_a_button_with_no_form_to_submit() {
    let logged_in_development = logged(Mode::Development).await;
    let [warning] = &logged_in_development[..] else {
        panic!("{logged_in_development:?}");
    };
    assert!(
        warning.contains(
            "button_alone.html:5:1: the Button `alone` has no form around it to submit, so its handler never runs"
        ),
        "{warning}"
    );
    assert_eq!(logged(Mode::Production).await, [""; 0]);
}
