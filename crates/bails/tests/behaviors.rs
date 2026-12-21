//! Behaviors (#1128): head items, attributes, events and hooks attached to any component as one object.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::ajax::{AjaxAttributes, TIMER_ATTRIBUTE, Timer};
use bails::behavior::{Behavior, Tag};
use bails::configure::Configure;
use bails::hooks::HookContext;
use bails::push::{PUSH_ATTRIBUTE, Topic};
use bails::{
    Announcement, Answer, App, Component, ComponentExt, Constant, Event, EventContext, Head, Label, Link, ListView,
    Mode, Page, PageContext, Params, RenderContext, ResourceContext, Result, template,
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

#[template("templates/library_behaviors.html")]
struct LibraryView;

#[derive(Serialize, Deserialize)]
struct Orders {
    said: String,
    active: bool,
    hidden: bool,
    ticks: u32,
    rows: u32,
}

struct Saved;

/// What a library adds as one object: each part writes in the state what it heard.
struct Live(&'static str);

impl Live {
    fn say(&self, orders: &mut Orders, what: &str, cx: &mut EventContext<'_>) {
        orders.said += &format!("[{} {what}]", self.0);
        cx.add_self();
    }
}

impl Behavior<Orders> for Live {
    fn is_enabled(&self, orders: &Orders) -> bool {
        orders.active
    }

    fn needs_markup_id(&self) -> bool {
        true
    }

    fn tag(&self, _: &Orders, tag: &mut Tag<'_, '_>) -> Result<()> {
        let url = tag.resource_url("rows");
        tag.set(format!("data-{}-url", self.0), &url);
        Ok(())
    }

    fn events(&self) -> Cow<'static, str> {
        "keyup".into()
    }

    fn on_event(&self, _: &Event, orders: &mut Orders, cx: &mut EventContext<'_>) {
        self.say(orders, "keyup", cx);
    }

    fn ajax_attributes(&self, event: &str) -> Option<AjaxAttributes> {
        assert_eq!(event, "keyup");
        let debounce = if self.0 == "one" { 321 } else { 654 };
        Some(AjaxAttributes::new().debounce(Duration::from_millis(debounce)))
    }

    fn on_configure(&self, orders: &Orders, configure: &mut Configure) {
        if orders.hidden {
            configure.set_visible(false);
        }
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, Orders>) {
        announcement.hear(|_: &Saved, orders: &mut Orders, cx: &mut EventContext<'_>| {
            self.say(orders, "saved", cx);
            Ok(())
        });
    }

    fn topics(&self) -> Vec<Topic> {
        vec![Topic::new("orders")]
    }

    fn on_push(&self, topic: &Topic, data: &serde_json::Value, orders: &mut Orders, cx: &mut EventContext<'_>) {
        self.say(orders, &format!("{topic} {data}"), cx);
    }

    fn on_resource(&self, name: &str, params: &Params, orders: &mut Orders, _: &ResourceContext<'_>) -> Result<Answer> {
        assert_eq!(name, "rows");
        let q = params.get("q").unwrap_or_default();
        Ok(Answer::text(format!("{} {} {q}", self.0, orders.ticks)))
    }
}

struct Ticking;

impl Behavior<Orders> for Ticking {
    fn is_enabled(&self, orders: &Orders) -> bool {
        orders.active
    }

    fn timer(&self) -> Option<Timer<Orders>> {
        Some(Timer::every(Duration::from_millis(700)).when(|orders: &Orders| orders.ticks < 2))
    }

    fn on_timer(&self, orders: &mut Orders, cx: &mut EventContext<'_>) {
        orders.ticks += 1;
        cx.add_self();
    }
}

/// Tells the page's script which row left.
struct Leaving(bool);

impl Behavior<Orders> for Leaving {
    fn is_enabled(&self, orders: &Orders) -> bool {
        orders.active
    }

    fn hears_removal(&self) -> bool {
        self.0
    }

    fn on_remove(&self, _: &Orders, cx: &mut HookContext<'_>) {
        cx.call("left", vec![cx.path().to_string().into()]);
    }
}

struct Library;

impl Page for Library {
    type Params = ();
    type State = Orders;

    async fn init(_: (), _: &PageContext<'_>) -> Result<Orders> {
        Ok(Orders {
            said: String::new(),
            active: true,
            hidden: false,
            ticks: 0,
            rows: 2,
        })
    }

    fn build(_: &Orders) -> Box<dyn Component<Orders>> {
        Box::new(LibraryView {
            total: Label::new(|orders: &Orders| orders.said.clone())
                .with_behavior(Live("one"))
                .with_behavior(Live("two"))
                .with_behavior(Ticking)
                .with_resource("rows", |_, _, _| Ok(Answer::text("own")))
                .on_push("orders", |orders: &mut Orders, _, _| orders.said += "[own push]")
                .on_announce(|_: &Saved, orders: &mut Orders, _| orders.said += "[own saved]")
                .with_placeholder(),
            save: Link::new(|_: &mut Orders, cx| cx.announce(Saved)),
            // Sets the state without rendering the label again, as if the browser still showed the one before.
            set: Link::new(|_: &mut Orders, _| {}).on("click", |orders: &mut Orders, cx| {
                match cx.params().get("what").unwrap_or_default() {
                    "off" => orders.active = false,
                    "hide" => {
                        orders.hidden = true;
                        cx.add("total");
                    }
                    _ => orders.rows -= 1,
                }
                cx.keep_page();
            }),
            rows: ListView::new(
                |orders: &Orders| (0..orders.rows).collect::<Vec<_>>(),
                |key: u32| library_view::Rows {
                    row: Label::new(Constant(key)).with_behavior(Leaving(true)),
                },
            ),
        })
    }
}

async fn library() -> Tester {
    let app = App::builder().mode(Mode::Development).mount::<Library>("/").build();
    let mut tester = Tester::new(app);
    tester.start::<Library>(()).await;
    tester
}

fn attribute(tester: &Tester, name: &str) -> String {
    let element = tester.element("total").expect("the label");
    element.attribute(name).unwrap_or_default().to_owned()
}

#[tokio::test]
async fn behaviors_hear_announcements_after_the_component_while_enabled() {
    let mut tester = library().await;
    tester.click("save").await;
    tester.assert_text("total", "[own saved][one saved][two saved]");

    tester.fire_with("set", "click", &[("what", "off")]).await;
    tester.click("save").await;
    tester.get("/").await;
    tester.assert_text("total", "");
}

#[tokio::test]
async fn behaviors_answer_pushes_of_their_topics_while_enabled() {
    let mut tester = library().await;
    // One token of the topic they share.
    let tokens = attribute(&tester, PUSH_ATTRIBUTE);
    assert_eq!(tokens.split_whitespace().count(), 1, "{tokens}");
    let push = [("topic", "orders"), ("data", "7")];
    tester.fire_with("total", "push", &push).await;
    tester.assert_text("total", "[own push][one orders 7][two orders 7]");

    tester.fire_with("total", "push", &[("topic", "others")]).await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_behaviors_timer_ticks_while_it_runs() {
    let mut tester = library().await;
    tester.assert_attribute("total", TIMER_ATTRIBUTE, "700");
    tester.fire("total", "timer").await;
    tester.assert_attribute("total", TIMER_ATTRIBUTE, "700");
    tester.fire("total", "timer").await;
    tester.assert_no_attribute("total", TIMER_ATTRIBUTE);

    // A tick on its way as the behavior was disabled.
    let mut tester = library().await;
    tester.fire_with("set", "click", &[("what", "off")]).await;
    tester.fire("total", "timer").await;
    tester.assert_status(StatusCode::OK);
    assert!(tester.ajax_answer().is_some_and(|answer| answer.updates.is_empty()));
}

#[tokio::test]
async fn behaviors_resources_clash_with_no_other() {
    let mut tester = library().await;
    let (one, two) = (attribute(&tester, "data-one-url"), attribute(&tester, "data-two-url"));
    assert_ne!(one, two);
    let own = {
        let (before, name) = one.rsplit_once("total.").expect("the resource of the label");
        assert!(name.starts_with("behavior-") && name.ends_with("-rows"), "{name}");
        format!("{before}total.rows")
    };
    for (url, wanted) in [
        (format!("{one}&q=a"), "one 0 a"),
        (format!("{two}&q=b"), "two 0 b"),
        (own, "own"),
    ] {
        tester.get(&url).await;
        tester.assert_status(StatusCode::OK);
        assert_eq!(tester.html(), wanted);
    }

    let mut tester = library().await;
    tester.fire_with("set", "click", &[("what", "off")]).await;
    let name = one.rsplit_once('.').unwrap().1;
    let refused = tester.post_component_resource("total", name).send().await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_behavior_configures_its_component_and_sets_how_its_events_are_sent() {
    let mut tester = library().await;
    let ajax = attribute(&tester, bails::ajax::AJAX_ATTRIBUTE);
    assert!(
        ajax.contains("321") && !ajax.contains("654"),
        "the first behavior answers: {ajax}"
    );
    tester.fire("total", "keyup").await;
    tester.assert_text("total", "[one keyup]");

    tester.fire_with("set", "click", &[("what", "hide")]).await;
    tester.assert_updated("total");
    assert!(!tester.html().contains("[one keyup]"), "{}", tester.html());
}

#[tokio::test]
async fn a_behavior_runs_when_its_component_leaves() {
    let mut tester = library().await;
    tester.fire_with("set", "click", &[("what", "row")]).await;
    let calls = tester.ajax_answer().expect("an Ajax answer").append.clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].name.as_str(), &calls[0].args[0]),
        ("left", &"rows:1:row".into())
    );

    tester.fire_with("set", "click", &[("what", "off")]).await;
    tester.fire_with("set", "click", &[("what", "row")]).await;
    assert!(tester.ajax_answer().expect("an Ajax answer").append.is_empty());
}

#[test]
fn only_a_behavior_that_hears_its_removal_is_looked_for() {
    let label = |hears| Label::new(Constant(1)).with_behavior(Leaving(hears));
    assert!(Component::<Orders>::hears_presence(&label(true)) && !Component::<Orders>::is_deaf(&label(true)));
    assert!(!Component::<Orders>::hears_presence(&label(false)) && Component::<Orders>::is_deaf(&label(false)));
}

#[test]
#[should_panic(expected = "a component has one timer")]
fn a_component_has_one_timer_with_its_behaviors() {
    let _ = Label::new(Constant(1)).with_behavior(Ticking).with_behavior(Ticking);
}

#[test]
#[should_panic(expected = "starts the names of the behaviors' own")]
fn a_components_resource_takes_no_behaviors_name() {
    let _ =
        ComponentExt::<Orders>::with_resource(Label::new(Constant(1)), "behavior-rows", |_, _, _| Ok(Answer::text("")));
}
