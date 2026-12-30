//! The attributes of an element's Ajax calls (#186): a component sets them for its events, its own or a behavior's;
//! the application's listeners change those of every event after it; the element gets those that are not the
//! client's default as JSON, in the page and in an Ajax answer, and none while it sends no event. A behavior answers
//! several events, and tells which came, and the child an element's child selector matched. A handler reads the call's
//! parameters typed, and fails the event at one that is no value of its type, as a bad request.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::ajax::{AJAX_ATTRIBUTE, AjaxAttributes, Channel, EventPropagation, LISTENS_ATTRIBUTE, Throttle};
use bails::{
    AjaxAttributesContext, AjaxRequestListener, App, AppBuilder, Children, Component, ComponentExt, Container,
    EventContext, Handle, Label, Link, Markup, Mode, Page, PageContext, RenderContext, Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const ADD: Handle = Handle::new();
const COUNT: Handle = Handle::new();
const HEARD: Handle = Handle::new();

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
            count: Label::new(|tally: &Tally| tally.count).handle(COUNT),
            heard: Label::new(|tally: &Tally| tally.heard.clone()).handle(HEARD),
            add: Link::new(|tally: &mut Tally, cx| {
                tally.count += 1;
                cx.add(&COUNT);
                cx.add(&ADD);
            })
            // The link's own click, and a behavior's.
            .ajax_attributes("click", AjaxAttributes::new().channel(Channel::active("save")))
            .ajax_attributes("click", AjaxAttributes::new().timeout(Duration::from_secs(2)))
            .on("dblclick", |tally: &mut Tally, cx| {
                tally.count += 2;
                cx.add(&COUNT);
            })
            .ajax_attributes(
                "dblclick",
                AjaxAttributes::new().throttle_with(Throttle::new(Duration::from_millis(500)).id("twice")),
            )
            .handle(ADD),
            plain: Link::new(|tally: &mut Tally, cx| {
                tally.count += 1;
                cx.add(&COUNT);
            }),
            off: Link::new(|_: &mut Tally, _cx| {})
                .ajax_attributes("click", AjaxAttributes::new().prevent_default())
                .enabled_when(|_: &Tally| false),
            keys: Container::empty()
                .on("keydown keyup", |tally: &mut Tally, cx| {
                    tally.heard = match cx.key() {
                        Some(pressed) => format!("{} {pressed}", cx.event()),
                        None => cx.event().to_owned(),
                    };
                    cx.add(&HEARD);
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
                    cx.add(&HEARD);
                })
                .ajax_attributes("click", AjaxAttributes::new().child_selector("li")),
            pick: Link::new(
                |tally: &mut Tally, cx| match (cx.param::<u32>("row"), cx.param_values::<String>("tag")) {
                    (Ok(row), Ok(tags)) => {
                        tally.count += 1;
                        tally.heard = format!("{row:?} [{}]", tags.join(","));
                        cx.add(&COUNT);
                        cx.add(&HEARD);
                    }
                    (Err(error), _) | (_, Err(error)) => {
                        tally.count += 100;
                        cx.fail(error);
                    }
                },
            )
            .ajax_attributes(
                "click",
                AjaxAttributes::new()
                    .param("row", "7")
                    .dynamic_params("tags")
                    .indicator("picking"),
            ),
            own: Link::new(|tally: &mut Tally, cx| match cx.param::<String>("bails-child") {
                Ok(child) => tally.heard = format!("{child:?}"),
                Err(error) => cx.fail(error),
            }),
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
            "click of pick: None",
            "click of own: None",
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

#[tokio::test]
async fn a_handler_reads_the_key_and_the_modifiers_held() {
    let mut tester = started(builder().build()).await;

    for (key, held, heard) in [
        ("K", "ctrl shift", "keydown Ctrl+Shift+K"),
        ("k", "", "keydown K"),
        ("+", "alt meta", "keydown Alt+Meta++"),
        (" ", "ctrl", "keydown Ctrl+Space"),
        ("Enter", "ctrlshift", "keydown Enter"),
        ("Control", "ctrl", "keydown Ctrl"),
        // No key: empty, too long, with a control character.
        ("", "ctrl", "keydown"),
        (&"x".repeat(33), "", "keydown"),
        (
            "a
", "", "keydown",
        ),
    ] {
        let fields = [("bails-key", key), ("bails-modifiers", held)];
        tester.fire_with("keys", "keydown", &fields).await;
        tester.assert_text("heard", heard);
    }
    tester.fire("keys", "keyup").await;
    tester.assert_text("heard", "keyup");
}

/// A widget whose script fires `toggle` and `close`, in a component that hears the browser's.
struct Fires;

impl Component<Tally> for Fires {
    fn render(&self, markup: &Markup, tally: &Tally, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.event_url("toggle");
        cx.set_attribute("data-bails-on-toggle", &url);
        cx.render_element(markup, &() as &dyn Children<Tally>, tally)
    }
}

#[template("templates/heard.html")]
struct HeardView;

struct HeardPage;

impl Page for HeardPage {
    type Params = ();
    type State = Tally;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Tally> {
        Ok(Tally::default())
    }

    fn build(_tally: &Tally) -> Box<dyn Component<Tally>> {
        let ignore = |_: &mut Tally, _: &mut EventContext<'_>| {};
        Box::new(HeardView {
            many: Container::empty().on("click toggle itemMoved", ignore).on(
                "shown.bs.modal item:moved_on",
                |tally: &mut Tally, cx| {
                    tally.heard = cx.event().to_owned();
                    cx.add(&HEARD);
                },
            ),
            heard: Label::new(|tally: &Tally| tally.heard.clone()).handle(HEARD),
            often: Container::empty().on("scroll", ignore),
            tuned: Container::empty()
                .on("scroll", ignore)
                .ajax_attributes("scroll", AjaxAttributes::new().debounce(Duration::from_secs(1))),
            script: Container::empty()
                .on("toggle", ignore)
                .ajax_attributes("toggle", AjaxAttributes::new().fired_by_script()),
            widget: Fires.on("toggle ended", ignore),
            off: Container::empty().on("toggle", ignore).enabled_when(|_: &Tally| false),
        })
    }
}

#[tokio::test]
async fn an_element_names_the_events_the_client_does_not_always_hear() {
    let mut tester = Tester::new(
        App::builder()
            .mount::<HeardPage>("/heard")
            .mode(Mode::Development)
            .build(),
    );
    tester.get("/heard").await;

    tester.assert_attribute(
        "many",
        LISTENS_ATTRIBUTE,
        "toggle itemMoved shown.bs.modal item:moved_on",
    );
    tester.assert_no_attribute("many", AJAX_ATTRIBUTE);
    tester.assert_attribute("often", LISTENS_ATTRIBUTE, "scroll");
    tester.assert_attribute("often", AJAX_ATTRIBUTE, r#"{"scroll":{"tr":{"d":200}}}"#);
    tester.assert_attribute("tuned", AJAX_ATTRIBUTE, r#"{"scroll":{"tr":{"d":1000,"p":true}}}"#);
    tester.assert_no_attribute("script", LISTENS_ATTRIBUTE);
    tester.assert_no_attribute("script", AJAX_ATTRIBUTE);
    tester.assert_attribute("widget", LISTENS_ATTRIBUTE, "ended");
    tester.assert_no_attribute("off", LISTENS_ATTRIBUTE);

    tester.assert_event_url("many", "shown.bs.modal", "/heard?e=many.shown.bs.modal");
    for name in ["shown.bs.modal", "item:moved_on"] {
        tester.fire("many", name).await;
        tester.assert_text("heard", name);
    }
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

#[tokio::test]
async fn a_handler_reads_the_call_s_parameters_typed() {
    let mut tester = started(builder().build()).await;
    tester.assert_attribute(
        "pick",
        AJAX_ATTRIBUTE,
        r#"{"click":{"ep":[["row","7"]],"dep":["tags"],"i":"picking"}}"#,
    );

    // What the client sends: the element's parameter, then those of the page script's function.
    tester
        .fire_with("pick", "click", &[("row", "7"), ("tag", "red"), ("tag", "blue")])
        .await;
    tester.assert_text("heard", "Some(7) [red,blue]");

    // Without them, as without the client, the handler does without.
    tester.fire("pick", "click").await;
    tester.assert_text("heard", "None []").assert_text("count", "2");
}

#[tokio::test]
async fn a_parameter_that_is_no_value_of_its_type_fails_the_event_as_a_bad_request() {
    let long = "1".repeat(4097);
    for (name, value, says) in [
        ("row", "seven", "the parameter `row` is no u32"),
        ("row", "-1", "the parameter `row` is no u32"),
        (
            "tag",
            long.as_str(),
            "the parameter `tag` has 4097 bytes, more than 4096: a handler reads a longer one with \
             `cx.params().get(\"tag\")`",
        ),
    ] {
        let mut tester = started(builder().build()).await;

        tester.fire_with("pick", "click", &[(name, value)]).await;

        tester.assert_status(StatusCode::BAD_REQUEST).assert_contains(says);
        assert!(tester.ajax_answer().is_none());
        // The state stays as it was before the event.
        tester.start::<TunedPage>(()).await;
        tester.assert_text("count", "0");
    }
}

#[tokio::test]
async fn bails_own_fields_are_no_parameters() {
    let mut tester = started(builder().build()).await;

    tester.fire_with("own", "click", &[("bails-child", "row-1")]).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("`bails-child` is Bails' own field");
}

#[test]
#[should_panic(expected = "is Bails' own, no parameter's name")]
fn an_element_s_parameter_has_a_name_of_its_own() {
    let _ = AjaxAttributes::new().param("bails-token", "x");
}

#[tokio::test]
async fn in_production_the_answer_to_a_failed_event_tells_nothing_of_why() {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Production)
            .mount::<TunedPage>("/tuned")
            .build(),
    );
    tester.get("/tuned").await;
    // The URL a browser without the client follows for the link whose handler fails the event.
    let html = tester.html().to_owned();
    let at = html.find("e=own.click").expect("the page has the link");
    let start = html[..at].rfind("href=\"").expect("the link has an href") + "href=\"".len();
    let end = start + html[start..].find('"').expect("the href ends");
    let href = html[start..end].replace("&amp;", "&");

    tester.get(&href).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!tester.html().contains("Bails' own"), "{}", tester.html());

    tester.get("/tuned").await;
    tester.set_header(http::HeaderName::from_static("bails-ajax"), "1");
    tester.get(&href).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(tester.html(), "Internal Server Error");
}
