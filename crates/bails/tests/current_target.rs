//! The partial page answer from anywhere in a request's code (#781): what a service that is given no context adds to
//! the Ajax answer of an event, of an `on_topic` handler's event and of the hooks that run after an event, also from a
//! task the request carries it to; none without JavaScript.

use std::sync::Mutex;

use bails::push::{Push, TopicOf};
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, RepeatingView, Result,
};
use bails::{current, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::json;

const PANEL: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

#[template("templates/current_target.html")]
struct TargetView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
    second: bool,
    pushed: u32,
}

/// Whether each handler found a partial page answer, in order.
static FOUND: Mutex<Vec<bool>> = Mutex::new(Vec::new());

/// A service the handlers call, which takes no context: the counter shows what changed, and the client hears it.
fn counted(count: u32) {
    let target = current::target();
    FOUND.lock().unwrap().push(target.is_some());
    if let Some(target) = target {
        target.update_path("count");
        target.call("counter.changed", vec![count.into()]);
        target.focus_path("bump");
    }
}

struct TargetPage;

impl Page for TargetPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(counter: &Counter) -> Box<dyn Component<Counter>> {
        let id = if counter.second { "b2" } else { "b1" };
        let shown = Label::new(move |_: &Counter| id).on_remove(move |_: &Counter, _cx| {
            if let Some(target) = current::target() {
                target.call("chart.destroy", vec![id.into()]);
            }
        });
        Box::new(TargetView {
            count: Label::new(|counter: &Counter| counter.count).with_markup_id(),
            bump: Link::new(|counter: &mut Counter, _cx| {
                counter.count += 1;
                counted(counter.count);
            })
            .with_markup_id(),
            panel: Container::new(target_view::Panel {
                slot: RepeatingView::new().child(id, shown),
            })
            .handle(PANEL),
            swap: Link::new(|counter: &mut Counter, cx| {
                counter.second = !counter.second;
                cx.add(&PANEL);
            }),
            pushed: Label::new(|counter: &Counter| counter.pushed)
                .on_topic(NEWS, |counter: &mut Counter, _cx, ()| {
                    counter.pushed += 1;
                    if let Some(target) = current::target() {
                        target.update_path("pushed");
                    }
                })
                .with_markup_id(),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<TargetPage>("/target")
        .mode(Mode::Development)
        .websockets()
        .build()
}

#[tokio::test]
async fn code_without_a_context_adds_to_the_answer_of_an_event_and_of_its_hooks() {
    let mut tester = Tester::new(app());
    tester.start::<TargetPage>(()).await;

    tester.click("bump").await;
    tester
        .assert_updated("count")
        .assert_text("count", "1")
        .assert_focus("bump");
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, "counter.changed");
    assert_eq!(calls[0].args, vec![json!(1)]);

    tester.click("swap").await;
    tester.assert_updated("panel").assert_text("panel:slot:b2", "b2");
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, "chart.destroy");
    assert_eq!(calls[0].args, vec![json!("b1")]);
    assert!(current::target().is_none());
}

#[tokio::test]
async fn an_on_push_handler_reaches_the_answer_of_its_event() {
    let app = app();
    let mut tester = Tester::new(app.clone());
    tester.start::<TargetPage>(()).await.connect().await;

    app.pusher().send(NEWS, Push::new().fire_of(NEWS, &()).unwrap());
    tester.receive().await;
    tester.assert_updated("pushed").assert_text("pushed", "1");
}

#[tokio::test]
async fn a_full_page_request_has_no_partial_answer() {
    let mut tester = Tester::new(app());
    tester.start::<TargetPage>(()).await;
    tester.set_javascript(false);
    FOUND.lock().unwrap().clear();

    tester.click("bump").await;
    tester.assert_text("count", "1");
    assert!(FOUND.lock().unwrap().contains(&false));
}
