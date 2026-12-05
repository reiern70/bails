//! The attributes of an element's Ajax calls (#186): a component sets them for its events, its own or a behavior's;
//! the application's listeners change those of every event after it; the element gets those that are not the
//! client's default as JSON, in the page and in an Ajax answer, and none while it sends no event. A behavior answers
//! several events, and tells which came, and the child an element's child selector matched.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::ajax::{AJAX_ATTRIBUTE, AjaxAttributes, Channel, EventPropagation, Throttle};
use bails::{
    AjaxAttributesContext, AjaxRequestListener, App, AppBuilder, Component, ComponentExt, Container, Label, Link, Mode,
    Page, PageContext, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/tuned.html")]
struct TunedView;

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    count: u32,
    heard: String,
}

struct TunedPage;

impl Page for TunedPage {
    type Params = ();
    type State = Tally;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Tally> {
        Ok(Tally::default())
    }

    fn build(_tally: &Tally) -> Box<dyn Component<Tally>> {
        Box::new(TunedView {
            count: Label::new(|tally: &Tally| tally.count),
            heard: Label::new(|tally: &Tally| tally.heard.clone()),
            add: Link::new(|tally: &mut Tally, cx| {
                tally.count += 1;
                cx.add("count");
                cx.add("add");
            })
            // The link's own click, and a behavior's.
            .ajax_attributes("click", AjaxAttributes::new().channel(Channel::active("save")))
            .ajax_attributes("click", AjaxAttributes::new().timeout(Duration::from_secs(2)))
            .on("dblclick", |tally: &mut Tally, cx| {
                tally.count += 2;
                cx.add("count");
            })
            .ajax_attributes(
                "dblclick",
                AjaxAttributes::new().throttle_with(Throttle::new(Duration::from_millis(500)).id("twice")),
            ),
            plain: Link::new(|tally: &mut Tally, cx| {
                tally.count += 1;
                cx.add("count");
            }),
            off: Link::new(|_: &mut Tally, _cx| {})
                .ajax_attributes("click", AjaxAttributes::new().prevent_default())
                .enabled_when(|_: &Tally| false),
            keys: Container::empty()
                .on("keydown keyup", |tally: &mut Tally, cx| {
                    tally.heard = cx.event().to_owned();
                    cx.add("heard");
                })
                .ajax_attributes(
                    "keydown keyup",
                    AjaxAttributes::new()
                        .debounce(Duration::from_millis(300))
                        .propagation(EventPropagation::Stop),
                ),
            rows: Container::empty()
                .on("click", |tally: &mut Tally, cx| {
                    tally.heard = cx.child().unwrap_or("none").to_owned();
                    cx.add("heard");
                })
                .ajax_attributes("click", AjaxAttributes::new().child_selector("li")),
        })
    }
}

/// What the listeners saw, in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

/// Every call waits 9 seconds for its answer unless its component chose otherwise, and notes what it saw.
struct Timeouts {
    log: Log,
}

impl AjaxRequestListener for Timeouts {
    fn update_ajax_attributes(&self, cx: &AjaxAttributesContext<'_>, attributes: &mut AjaxAttributes) {
        assert!(cx.page_context().is_some(), "a page renders for a request");
        self.log.0.lock().unwrap().push(format!(
            "{} of {}: {:?}",
            cx.event(),
            cx.path(),
            attributes.channel.as_ref().map(ToString::to_string)
        ));
        attributes.timeout.get_or_insert(Duration::from_secs(9));
    }
}

fn builder() -> AppBuilder {
    App::builder().mode(Mode::Development).mount::<TunedPage>("/tuned")
}

async fn started(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.start::<TunedPage>(()).await;
    tester
}

#[tokio::test]
async fn an_element_gets_the_attributes_its_component_set_for_each_of_its_events() {
    let tester = started(builder().build()).await;

    tester
        .assert_attribute(
            "add",
            AJAX_ATTRIBUTE,
            r#"{"click":{"ch":"save|active","rt":2000},"dblclick":{"tr":{"id":"twice","d":500}}}"#,
        )
        .assert_attribute(
            "keys",
            AJAX_ATTRIBUTE,
            r#"{"keydown":{"tr":{"d":300,"p":true},"sp":"stop"},"keyup":{"tr":{"d":300,"p":true},"sp":"stop"}}"#,
        )
        .assert_attribute("rows", AJAX_ATTRIBUTE, r#"{"click":{"sel":"li"}}"#)
        // Without attributes, or without the event's attribute, as while disabled, the element gets none.
        .assert_no_attribute("plain", AJAX_ATTRIBUTE)
        .assert_no_attribute("off", AJAX_ATTRIBUTE)
        .assert_no_attribute("count", AJAX_ATTRIBUTE);
    assert!(
        tester.html().contains("data-bails-ajax=\"{&quot;click&quot;:"),
        "{}",
        tester.html()
    );
}

#[tokio::test]
async fn the_application_s_listeners_change_the_attributes_of_every_event_after_the_component() {
    let log = Log::default();
    let mut tester = started(builder().ajax_request_listener(Timeouts { log: log.clone() }).build()).await;

    tester
        .assert_attribute(
            "add",
            AJAX_ATTRIBUTE,
            r#"{"click":{"ch":"save|active","rt":2000},"dblclick":{"tr":{"id":"twice","d":500},"rt":9000}}"#,
        )
        .assert_attribute("plain", AJAX_ATTRIBUTE, r#"{"click":{"rt":9000}}"#)
        .assert_no_attribute("off", AJAX_ATTRIBUTE);
    assert_eq!(
        log.take(),
        [
            "click of add: Some(\"save|active\")",
            "dblclick of add: None",
            "click of plain: None",
            "keydown of keys: None",
            "keyup of keys: None",
            "click of rows: None",
        ]
    );

    // An Ajax answer renders the components it updates with them too.
    tester.click("add").await;
    tester.assert_updated("add").assert_attribute(
        "add",
        AJAX_ATTRIBUTE,
        r#"{"click":{"ch":"save|active","rt":2000},"dblclick":{"tr":{"id":"twice","d":500},"rt":9000}}"#,
    );
    assert_eq!(
        log.take(),
        ["click of add: Some(\"save|active\")", "dblclick of add: None"]
    );
}

#[tokio::test]
async fn a_behavior_answers_each_of_its_events_and_tells_which_came() {
    let mut tester = started(builder().build()).await;
    let element = tester.element("keys").expect("the page shows the keys");
    assert!(element.attribute("data-bails-on-keydown").is_some());
    assert!(element.attribute("data-bails-on-keyup").is_some());

    tester.fire("keys", "keyup").await;
    tester.assert_text("heard", "keyup");
    tester.fire("keys", "keydown").await;
    tester.assert_text("heard", "keydown");

    // The link's own click and its behavior's double click both reach it.
    tester.click("add").await;
    tester.fire("add", "dblclick").await;
    tester.assert_text("count", "3");
}

#[tokio::test]
async fn a_handler_reads_the_child_its_element_s_selector_matched() {
    let mut tester = started(builder().build()).await;

    tester.fire_with("rows", "click", &[("bails-child", "row-2")]).await;
    tester.assert_text("heard", "row-2");

    tester.fire("rows", "click").await;
    tester.assert_text("heard", "none");
}

#[test]
#[should_panic(expected = "`key!` is no event's name")]
fn a_behavior_s_events_are_names() {
    let _ = Container::empty().on("keyup key!", |_: &mut Tally, _cx| {});
}

#[test]
#[should_panic(expected = "names no event")]
fn attributes_are_for_some_event() {
    let _ = ComponentExt::<Tally>::ajax_attributes(Container::empty(), "  ", AjaxAttributes::new());
}
