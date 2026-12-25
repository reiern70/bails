//! The application's listeners of its Ajax answers (#152): they run, in order, for every answer that updates a page,
//! whether its event came by Ajax, over the page's socket or from a topic a push fired; they see what the handler asked
//! for, the page and its state, and add components, which a page without them leaves out, the focus and calls; they see
//! the answer as it goes; and they do not run for answers that send the browser elsewhere. An element names the Ajax
//! call listeners of the page's scripts that run around its calls in the browser.

use std::sync::{Arc, Mutex};

use bails::ajax::Call;
use bails::form::FeedbackPanel;
use bails::push::TopicOf;
use bails::{
    AjaxAnswerContext, AjaxRequestListener, AjaxResponse, App, AppBuilder, Component, ComponentExt, ComponentPath,
    Container, Handle, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const FEEDBACK: Handle = Handle::new();
const NEWS_HANDLE: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

#[template("templates/listened.html")]
struct ListenedView;

#[template("templates/unlistened.html")]
struct UnlistenedView;

#[derive(Default, Serialize, Deserialize)]
struct Basket {
    count: u32,
    heard: u32,
}

/// A page with a feedback panel, which the listener updates with every answer.
struct ListenedPage;

impl Page for ListenedPage {
    type Params = ();
    type State = Basket;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Basket> {
        Ok(Basket::default())
    }

    fn build(_basket: &Basket) -> Box<dyn Component<Basket>> {
        Box::new(ListenedView {
            feedback: FeedbackPanel::new().handle(FEEDBACK),
            count: Label::new(|basket: &Basket| basket.count).handle(COUNT),
            news: Container::new(listened_view::News {
                heard: Label::new(|basket: &Basket| basket.heard),
            })
            .on_topic(NEWS, |basket: &mut Basket, cx, ()| {
                basket.heard += 1;
                cx.add(&NEWS_HANDLE);
            })
            .handle(NEWS_HANDLE),
            add: Link::new(|basket: &mut Basket, cx| {
                basket.count += 1;
                cx.success("Added.");
                cx.add(&COUNT);
                cx.call("highlight", Vec::new());
            })
            .ajax_call_listener("confirm-add")
            .ajax_call_listener("audit")
            .with_markup_id(),
            keep: Link::new(|_: &mut Basket, cx| {
                cx.info("Nothing changed.");
                cx.keep_page();
            }),
            away: Link::new(|basket: &mut Basket, cx| {
                basket.count += 1;
                cx.add(&COUNT);
                cx.redirect::<UnlistenedPage>(()).expect("the page is mounted");
            }),
            // Adds nothing: the browser loads the page's new version.
            whole: Link::new(|basket: &mut Basket, _cx| basket.count += 1),
        })
    }
}

/// A page without a feedback panel.
struct UnlistenedPage;

impl Page for UnlistenedPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(0)
    }

    fn build(_count: &u32) -> Box<dyn Component<u32>> {
        Box::new(UnlistenedView {
            count: Label::new(|count: &u32| *count).handle(COUNT),
            more: Link::new(|count: &mut u32, cx| {
                *count += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

/// What the listeners saw, in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn note(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

/// Updates the feedback panel with every answer, and notes what it saw before and after.
struct Feedback {
    log: Log,
}

impl AjaxRequestListener for Feedback {
    fn on_before_respond(&self, cx: &mut AjaxAnswerContext<'_>) {
        let page = if cx.is_page::<ListenedPage>() {
            "listened"
        } else if cx.is_page::<UnlistenedPage>() {
            "unlistened"
        } else {
            "other"
        };
        let updates: Vec<&str> = cx.updates().map(ComponentPath::as_str).collect();
        let messages: Vec<&str> = cx
            .messages()
            .iter()
            .filter_map(|message| message.text().plain())
            .collect();
        let count = cx
            .state::<Basket>()
            .map(|basket| basket.count)
            .or_else(|| cx.state::<u32>().copied());
        self.log.note(format!(
            "before {} to {} on {page}: updates {updates:?}, messages {messages:?}, count {count:?}",
            cx.event(),
            cx.path()
        ));
        cx.add(&FEEDBACK);
    }

    fn on_after_respond(&self, cx: &AjaxAnswerContext<'_>, answer: &mut AjaxResponse) {
        let updates: Vec<&str> = answer.updates.iter().map(|update| update.id.as_str()).collect();
        let calls: Vec<&str> = answer.append.iter().map(|call| call.name.as_str()).collect();
        self.log
            .note(format!("after {}: updates {updates:?}, calls {calls:?}", cx.event()));
        answer.append.push(Call {
            name: "listened".into(),
            args: Vec::new(),
        });
    }
}

fn builder(log: &Log) -> AppBuilder {
    let second = log.clone();
    App::builder()
        .mode(Mode::Development)
        .mount::<ListenedPage>("/listened")
        .mount::<UnlistenedPage>("/unlistened")
        .ajax_request_listener(Feedback { log: log.clone() })
        // A closure is a listener too, which runs before the answer renders, after the listeners added before it.
        .ajax_request_listener(move |cx: &mut AjaxAnswerContext<'_>| {
            let updates: Vec<&str> = cx.updates().map(ComponentPath::as_str).collect();
            second.note(format!("second sees {updates:?}"));
            cx.call("second", Vec::new());
        })
}

async fn listened(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.start::<ListenedPage>(()).await;
    tester
}

fn names(tester: &Tester) -> Vec<String> {
    tester.calls().into_iter().map(|call| call.name).collect()
}

#[tokio::test]
async fn every_answer_that_updates_a_page_updates_its_feedback_panel_too() {
    let log = Log::default();
    let mut tester = listened(builder(&log).build()).await;
    tester.assert_feedback("feedback", &[]);

    tester.click("add").await;

    tester
        .assert_updated("count")
        .assert_text("count", "1")
        .assert_updated("feedback")
        .assert_feedback("feedback", &["Added."]);

    // A handler that keeps the page and adds nothing: the listener's component is the answer's only one.
    tester.click("keep").await;
    tester
        .assert_not_updated("count")
        .assert_updated("feedback")
        .assert_feedback("feedback", &["Nothing changed."]);
}

#[tokio::test]
async fn a_page_without_the_component_a_listener_adds_leaves_it_out() {
    let log = Log::default();
    let mut tester = Tester::new(builder(&log).build());
    tester.start::<UnlistenedPage>(()).await;

    tester.click("more").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_updated("count")
        .assert_text("count", "1");
    assert_eq!(tester.ajax_answer().unwrap().updates.len(), 1, "the count alone");
    assert_eq!(
        log.take(),
        [
            "before click to more on unlistened: updates [\"count\"], messages [], count Some(1)",
            "second sees [\"count\"]",
            "after click: updates [\"bails-count\"], calls [\"second\"]",
        ]
    );
}

#[tokio::test]
async fn the_listeners_run_in_order_and_see_the_event_the_page_its_state_and_the_answer() {
    let log = Log::default();
    let mut tester = listened(builder(&log).build()).await;

    tester.click("add").await;

    assert_eq!(
        log.take(),
        [
            "before click to add on listened: updates [\"count\"], messages [\"Added.\"], count Some(1)",
            "second sees [\"count\", \"feedback\"]",
            "after click: updates [\"bails-count\", \"bails-feedback\"], calls [\"highlight\", \"second\"]",
        ]
    );
    // The handler's calls, then the listeners' before the answer rendered, then those added to the answer.
    assert_eq!(names(&tester), ["highlight", "second", "listened"]);
}

#[tokio::test]
async fn the_listeners_run_for_the_event_of_a_topic_a_push_fired() {
    let log = Log::default();
    let mut tester = listened(builder(&log).build()).await;

    tester.fire_with("news", "push", &[("topic", "news")]).await;

    tester
        .assert_updated("news")
        .assert_text("news:heard", "1")
        .assert_updated("feedback");
    assert_eq!(
        log.take()[0],
        "before push to news on listened: updates [\"news\"], messages [], count Some(0)"
    );
}

#[tokio::test]
async fn the_listeners_run_for_the_events_sent_over_the_page_s_socket() {
    let log = Log::default();
    let mut tester = listened(builder(&log).websockets().build()).await;
    tester.connect().await;
    assert!(tester.events_by_socket());

    tester.click("add").await;

    tester
        .assert_text("count", "1")
        .assert_updated("feedback")
        .assert_feedback("feedback", &["Added."]);
    assert_eq!(names(&tester), ["highlight", "second", "listened"]);
    assert_eq!(log.take().len(), 3);
}

#[tokio::test]
async fn the_listeners_do_not_run_for_answers_that_send_the_browser_elsewhere() {
    let log = Log::default();
    let app = builder(&log).build();

    let mut tester = listened(app.clone()).await;
    tester.click("away").await;
    tester.assert_page::<UnlistenedPage>();

    let mut tester = listened(app.clone()).await;
    tester.click("whole").await;
    tester.assert_page::<ListenedPage>().assert_text("count", "1");

    let mut tester = listened(app).await;
    tester.set_javascript(false).click("add").await;
    tester
        .assert_text("count", "1")
        .assert_feedback("feedback", &["Added."]);

    assert_eq!(log.take(), Vec::<String>::new());
}

#[tokio::test]
async fn a_listener_moves_the_focus_where_the_page_has_the_component() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ListenedPage>("/listened")
        .mount::<UnlistenedPage>("/unlistened")
        .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| cx.focus_path("add"))
        .build();
    let mut tester = listened(app.clone()).await;

    tester.click("add").await;
    tester.assert_focus("add");

    let mut tester = Tester::new(app);
    tester.start::<UnlistenedPage>(()).await;
    tester.click("more").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.ajax_answer().unwrap().focus, None);
}

#[tokio::test]
async fn a_listener_that_adds_a_malformed_path_or_the_page_s_root_is_an_internal_error() {
    for path in ["news::heard", ""] {
        let app = App::builder()
            .mode(Mode::Development)
            .mount::<ListenedPage>("/listened")
            .ajax_request_listener(move |cx: &mut AjaxAnswerContext<'_>| cx.add_path(path))
            .build();
        let mut tester = listened(app).await;

        tester.click("add").await;

        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        tester.assert_contains("an Ajax listener added");
    }
}

#[tokio::test]
async fn an_element_names_the_ajax_call_listeners_of_its_calls() {
    let log = Log::default();
    let mut tester = listened(builder(&log).build()).await;

    tester.assert_attribute("add", "data-bails-call-listeners", "confirm-add audit");

    tester.click("add").await;
    tester.assert_text("count", "1");
}

#[test]
#[should_panic(expected = "`confirm add` is no Ajax call listener's name")]
fn an_ajax_call_listener_s_name_is_a_single_word() {
    let _ = Link::new(|_: &mut Basket, _cx| {}).ajax_call_listener("confirm add");
}
