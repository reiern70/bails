//! Elements an Ajax answer takes out of the page (#1393): the row a handler deletes leaves without the list rendering.

mod capture;

use std::fmt;
use std::sync::{Arc, Mutex};

use bails::form::{Form, TextField};
use bails::{
    AjaxAnswerContext, App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext,
    RepeatingView, Result, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::field::{Field, Visit};
use tracing::{Event, Metadata, Subscriber, span};

const COUNT: Handle = Handle::new();

#[template("templates/inbox.html")]
struct InboxView;

#[template("templates/inbox_message.html")]
struct MessagePanel;

/// What no page has.
static ABSENT: Handle = Handle::new();

/// What each row has.
static ROW: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Inbox {
    messages: Vec<u32>,
    name: String,
}

impl Inbox {
    fn delete(&mut self, key: u32) {
        self.messages.retain(|message| *message != key);
    }
}

struct InboxPage;

impl Page for InboxPage {
    type Params = ();
    type State = Inbox;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Inbox> {
        Ok(Inbox {
            messages: vec![1, 2, 3],
            ..Inbox::default()
        })
    }

    fn build(inbox: &Inbox) -> Box<dyn Component<Inbox>> {
        let list = Handle::new();
        Box::new(InboxView {
            count: Label::new(|inbox: &Inbox| inbox.messages.len()).handle(COUNT),
            list: Container::new(inbox_view::List {
                messages: inbox.messages.iter().fold(RepeatingView::new(), |rows, &key| {
                    let row = MessagePanel {
                        text: Label::new(move |_: &Inbox| format!("Message {key}")),
                        delete: Link::new(move |inbox: &mut Inbox, cx| {
                            inbox.delete(key);
                            cx.remove(&ROW);
                            cx.add(&COUNT);
                        }),
                        hide: Link::new(move |_: &mut Inbox, cx| cx.remove_path(format!("list:messages:{key}"))),
                    }
                    .handle(ROW)
                    .on_remove(move |_: &Inbox, cx| cx.call("left", vec![json!(key)]));
                    rows.child(key.to_string(), row)
                }),
            })
            .handle(list),
            first: Link::new(move |inbox: &mut Inbox, cx| {
                inbox.delete(1);
                cx.remove_inside(&list, "messages:1");
                cx.remove_path("list:messages:1");
            }),
            first_with_list: Link::new(move |inbox: &mut Inbox, cx| {
                inbox.delete(1);
                cx.remove_path("list:messages:1");
                cx.add(&list);
            }),
            keep_and_list: Link::new(move |_: &mut Inbox, cx| {
                cx.remove_path("list:messages:2");
                cx.add(&list);
            }),
            absent: Link::new(|_: &mut Inbox, cx| cx.remove_path("list:messages:9")),
            no_handle: Link::new(|_: &mut Inbox, cx| cx.remove(&ABSENT)),
            root: Link::new(|_: &mut Inbox, cx| cx.remove_path("")),
            malformed: Link::new(|_: &mut Inbox, cx| cx.remove_path("list::1")),
            nothing: Link::new(|_: &mut Inbox, cx| cx.keep_page()),
            form: Form::new(inbox_view::Form {
                name: TextField::new(lens!(Inbox => name)).required(),
            })
            .on_error(|_: &mut Inbox, cx| cx.remove_path("list:messages:1")),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<InboxPage>("/")
        .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| {
            cx.remove(&ABSENT);
            if cx.path().as_str() == "nothing" {
                cx.remove_path("list:messages:3");
            }
        })
        .mode(Mode::Development)
        .build()
}

async fn inbox() -> Tester {
    let mut tester = Tester::new(app());
    tester.get("/").await;
    tester
}

/// The ids of the elements the last answer takes out, and of those it updates.
fn answered(tester: &Tester) -> (Vec<&str>, Vec<&str>) {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    (
        answer.removals.iter().map(String::as_str).collect(),
        answer.updates.iter().map(|update| update.id.as_str()).collect(),
    )
}

/// The keys of the messages the page shows.
fn shown(tester: &Tester) -> Vec<u32> {
    (1..=3)
        .filter(|key| tester.html().contains(&format!("Message {key}<")))
        .collect()
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<String>>);

impl Visit for Logs {
    fn record_debug(&mut self, _field: &Field, value: &dyn fmt::Debug) {
        self.0.lock().unwrap().push_str(&format!("{value:?}\n"));
    }
}

impl Subscriber for Logs {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        event.record(&mut self.clone());
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

#[tokio::test]
async fn a_rows_own_link_takes_the_row_out_by_the_handle_every_row_carries() {
    let mut tester = inbox().await;

    tester.click("list:messages:2:delete").await;

    assert_eq!(answered(&tester), (vec!["bails-list:messages:2"], vec!["bails-count"]));
    assert_eq!(shown(&tester), [1, 3]);
    tester.assert_text("count", "2");
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(
        (answer.append[0].name.as_str(), &answer.append[0].args),
        ("left", &vec![json!(2)])
    );

    tester.click("list:messages:3:delete").await;
    assert_eq!(shown(&tester), [1]);
    tester.reload().await;
    assert_eq!(shown(&tester), [1]);
}

#[tokio::test]
async fn a_row_leaves_below_the_component_a_handle_names_once() {
    let mut tester = inbox().await;

    tester.click("first").await;

    assert_eq!(answered(&tester), (vec!["bails-list:messages:1"], vec![]));
    assert_eq!(shown(&tester), [2, 3]);
}

#[tokio::test]
async fn an_element_the_page_lacks_is_skipped() {
    let mut tester = inbox().await;

    tester.click("absent").await;

    assert_eq!(answered(&tester), (vec!["bails-list:messages:9"], vec![]));
    assert_eq!(shown(&tester), [1, 2, 3]);
}

#[tokio::test]
async fn a_component_the_answer_renders_stays() {
    let mut tester = inbox().await;
    tester.click("keep_and_list").await;
    assert_eq!(answered(&tester), (vec![], vec!["bails-list"]));
    assert_eq!(shown(&tester), [1, 2, 3]);

    tester.click("first_with_list").await;
    assert_eq!(answered(&tester), (vec!["bails-list:messages:1"], vec!["bails-list"]));
    assert_eq!(shown(&tester), [2, 3]);
}

#[tokio::test]
async fn development_warns_of_a_component_that_is_still_in_the_state() {
    for (link, warns) in [("list:messages:2:hide", true), ("list:messages:2:delete", false)] {
        let logs = Logs::default();
        let _guard = capture::set_default(logs.clone());
        let mut tester = inbox().await;

        tester.click(link).await;

        assert_eq!(shown(&tester), [1, 3]);
        let logged = logs.0.lock().unwrap().clone();
        assert_eq!(
            logged.contains("takes `list:messages:2` out of the page, but the state still has it"),
            warns,
            "{link}: {logged}"
        );
    }
}

#[tokio::test]
async fn a_listener_takes_one_out_and_skips_a_handle_nothing_carries() {
    let mut tester = inbox().await;

    tester.click("nothing").await;

    assert_eq!(answered(&tester), (vec!["bails-list:messages:3"], vec![]));
}

#[tokio::test]
async fn a_form_that_refuses_its_input_takes_nothing_out() {
    let mut tester = inbox().await;

    tester.form("form").submit().await;

    assert!(answered(&tester).0.is_empty());
    assert_eq!(shown(&tester), [1, 2, 3]);
}

#[tokio::test]
async fn the_page_itself_a_malformed_path_and_a_handle_nothing_carries_fail_the_event() {
    for link in ["root", "malformed", "no_handle"] {
        let mut tester = inbox().await;
        tester.click(link).await;
        assert_eq!(tester.status(), 500, "{link}");
    }
}

#[tokio::test]
async fn without_the_client_the_page_renders_whole_without_the_row() {
    let mut tester = inbox().await;

    tester.set_javascript(false).click("list:messages:2:delete").await;

    assert!(tester.ajax_answer().is_none());
    assert_eq!(shown(&tester), [1, 3]);
}
