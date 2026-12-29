//! An event that only passes something on, as one of signalling does (#1862).

use bails::push::{Push, TopicOf};
use bails::{App, Component, ComponentExt, Container, Label, Link, Mode, Page, PageContext, Result, template};
use bails_test::{Tester, without_renders};
use serde_json::{Value, json};

const CALL: TopicOf<Value> = TopicOf::new("call");

#[template("templates/unchanged_events.html")]
struct UnchangedEventsView;

struct CallPage;

impl Page for CallPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(0)
    }

    fn build(_state: &u32) -> Box<dyn Component<u32>> {
        Box::new(UnchangedEventsView {
            call: Container::empty().subscribe_to(CALL).on("signal", |_: &mut u32, cx| {
                let signal = cx.params().get("data").unwrap_or_default().len();
                cx.push(CALL, Push::new().fire_of(CALL, &json!(signal)).expect("JSON"));
                cx.keep_page();
            }),
            count: Label::new(|count: &u32| *count),
            add: Link::new(|count: &mut u32, cx| {
                *count += 1;
                cx.keep_page();
            }),
        })
    }
}

async fn started() -> Tester {
    let app = App::builder()
        .mount::<CallPage>("/call")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<CallPage>(()).await;
    tester
}

#[tokio::test]
async fn an_event_that_only_passes_something_on_keeps_the_version_and_the_url() {
    let mut tester = started().await;
    let mut states = Vec::new();
    for _ in 0..3 {
        tester.fire_with("call", "signal", &[("data", "x")]).await;
        let answer = tester.ajax_answer().expect("an Ajax answer");
        states.push(without_renders(answer.state.as_deref().unwrap()).to_owned());
        assert_eq!((&answer.url, &answer.base), (&None, &None));
    }
    states.dedup();
    assert_eq!(states.len(), 1, "one version: {states:?}");
    assert_eq!(tester.url(), "/call");

    tester.click("add").await;
    assert_ne!(tester.url(), "/call");
}
