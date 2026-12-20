//! Behaviors (#1128): head items, attributes, events and hooks attached to any component as one object.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use bails::behavior::{Behavior, Tag};
use bails::{
    App, Component, ComponentExt, Event, EventContext, Head, Label, Mode, Page, PageContext, RenderContext, Result,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/behaviors.html")]
struct CountView;

#[derive(Serialize, Deserialize)]
struct Count {
    count: u32,
    open: bool,
}

/// Counts clicks while the page is open, and notes its renders.
struct Counting {
    name: &'static str,
    heard: Arc<Mutex<Vec<String>>>,
}

impl Counting {
    fn hear(&self, what: &str) {
        self.heard.lock().unwrap().push(format!("{} {what}", self.name));
    }
}

impl Behavior<Count> for Counting {
    fn is_enabled(&self, state: &Count) -> bool {
        state.open
    }

    fn head(&self, _state: &Count, head: &mut Head<'_>) -> Result<()> {
        head.script(format!("/{}.js", self.name));
        Ok(())
    }

    fn tag(&self, state: &Count, tag: &mut Tag<'_, '_>) -> Result<()> {
        let path = tag.context().path().to_string();
        tag.set("data-last", self.name)
            .set(format!("data-{}", self.name), &format!("{path} <{}>", state.count))
            .append("class", self.name, " ")
            .remove("title")
            .set_flag("data-counting");
        Ok(())
    }

    fn before_render(&self, _state: &Count, _cx: &mut RenderContext<'_>) {
        self.hear("before");
    }

    fn after_render(&self, _state: &Count, _cx: &mut RenderContext<'_>) {
        self.hear("after");
    }

    fn needs_markup_id(&self) -> bool {
        true
    }

    fn events(&self) -> Cow<'static, str> {
        "click dblclick".into()
    }

    fn on_event(&self, event: &Event, state: &mut Count, cx: &mut EventContext<'_>) {
        self.hear(event.name());
        state.count += 1;
        state.open = state.count < 2;
        cx.add("count");
    }
}

struct Counter;

impl Page for Counter {
    type Params = ();
    type State = Count;

    async fn init(_: (), _: &PageContext<'_>) -> Result<Count> {
        Ok(Count { count: 0, open: true })
    }

    fn build(_: &Count) -> Box<dyn Component<Count>> {
        let heard = bails::current::extension::<Arc<Mutex<Vec<String>>>>().unwrap_or_default();
        let counting = |name| Counting {
            name,
            heard: heard.clone(),
        };
        Box::new(CountView {
            count: Label::new(|state: &Count| state.count)
                .with_behavior(counting("one"))
                .with_behavior(counting("two")),
            plain: Label::new(|state: &Count| state.count).with_head(|state: &Count, head| {
                head.style(format!("/plain-{}.css", state.count));
            }),
        })
    }
}

fn tester() -> Tester {
    Tester::new(App::builder().mode(Mode::Development).mount::<Counter>("/").build())
}

#[tokio::test]
async fn behaviors_give_head_items_and_attributes_in_their_order() {
    let mut tester = tester();
    tester.get("/").await;
    let html = tester.html();
    for wanted in [
        "/one.js",
        "/two.js",
        "/plain-0.css",
        "class=\"count one two\"",
        "data-last=\"two\"",
        "data-one=\"count &lt;0&gt;\"",
        "data-bails-on-click=",
        "data-bails-on-dblclick=",
        "id=\"bails-count\"",
        " data-counting",
    ] {
        assert!(html.contains(wanted), "{wanted} in {html}");
    }
    assert!(!html.contains("title=\"old\""), "{html}");
    assert_eq!(html.matches("data-bails-on-click=").count(), 1, "{html}");
}

#[tokio::test]
async fn a_behavior_answers_its_events_until_it_is_disabled() {
    let heard = Arc::new(Mutex::new(Vec::<String>::new()));
    let mut tester = tester().with_extension(heard.clone());
    tester.get("/").await;
    let hears = || std::mem::take(&mut *heard.lock().unwrap());
    assert_eq!(hears(), ["one before", "two before", "one after", "two after"]);

    tester.click("count").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(
        hears(),
        ["one click", "one before", "two before", "one after", "two after"]
    );
    assert!(
        tester.html().contains("data-one=\"count &lt;1&gt;\""),
        "{}",
        tester.html()
    );

    tester.fire("count", "dblclick").await;
    assert_eq!(hears(), ["one dblclick"]);
    let html = tester.html();
    assert!(html.contains(">2</p>"), "{html}");
    assert!(!html.contains("data-one"), "{html}");
    assert!(!html.contains("data-bails-on-click"), "{html}");
    assert!(html.contains("title=\"old\""), "{html}");
}
