//! Every Ajax answer announced (#1404): with the application's leave, a component that listens for an `AjaxAnswer`
//! adds itself to each Ajax answer that updates components, whatever event it answers, and to no other.

use std::time::Duration;

use bails::ajax::Timer;
use bails::push::TopicOf;
use bails::{
    AjaxAnswer, App, AppBuilder, Button, Component, ComponentExt, Form, Handle, Label, Link, Mode, Page, PageContext,
    Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const OTHER: Handle = Handle::new();

const STOCK: TopicOf<()> = TopicOf::new("stock");

#[template("templates/ajax_answered.html")]
struct AnsweredView;

#[derive(Default, Serialize, Deserialize)]
struct Cart {
    items: u32,
    name: String,
}

/// What the handler of `told` announces, and `other` hears.
struct Told;

struct CartPage;

impl Page for CartPage {
    type Params = ();
    type State = Cart;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Cart> {
        Ok(Cart::default())
    }

    fn build(_cart: &Cart) -> Box<dyn Component<Cart>> {
        Box::new(AnsweredView {
            // Repaints in every answer, and says what it answers.
            count: Label::new(|cart: &Cart| cart.items).with_markup_id().on_announce(
                |answer: &AjaxAnswer, _cart: &mut Cart, cx| {
                    cx.add_self();
                    cx.call("answered", vec![answer.event().into(), answer.path().as_str().into()]);
                },
            ),
            // Hidden, so it hears nothing.
            hidden: Label::new(|cart: &Cart| cart.items)
                .with_markup_id()
                .visible_when(|_: &Cart| false)
                .on_announce(|_: &AjaxAnswer, _cart: &mut Cart, cx| cx.add_self()),
            other: Label::new(|cart: &Cart| cart.items)
                .on("dblclick", |cart: &mut Cart, cx| {
                    cart.items += 1;
                    cx.add_self();
                })
                .on_timer(Timer::every(Duration::from_secs(5)), |cart: &mut Cart, cx| {
                    cart.items += 1;
                    cx.add_self();
                })
                .on_topic(STOCK, |cart: &mut Cart, cx, ()| {
                    cart.items += 1;
                    cx.add_self();
                })
                .on_announce(|_: &Told, _cart: &mut Cart, cx| cx.add_self())
                .handle(OTHER),
            add: Link::new(|cart: &mut Cart, cx| {
                cart.items += 1;
                cx.add(&OTHER);
            }),
            // Adds nothing itself: a listener of what it announces does.
            told: Link::new(|cart: &mut Cart, cx| {
                cart.items += 1;
                cx.announce(Told);
            }),
            // Adds nothing: the browser loads the page's new version.
            nothing: Link::new(|cart: &mut Cart, _cx| cart.items += 1),
            away: Link::new(|_: &mut Cart, cx| {
                cx.add(&OTHER);
                cx.redirect::<CartPage>(()).expect("the page is mounted");
            }),
            form: Form::new(answered_view::Form {
                name: TextField::new(lens!(Cart => name)).required(),
                save: Button::new(|cart: &mut Cart, cx| {
                    cart.items += 1;
                    cx.add(&OTHER);
                }),
            })
            // A refused submit keeps the page only when its handler adds components.
            .on_error(|_: &mut Cart, cx| cx.add(&OTHER)),
        })
    }
}

fn builder(announced: bool) -> AppBuilder {
    App::builder()
        .mount::<CartPage>("/")
        .mode(Mode::Development)
        .announce_ajax_answers(announced)
        .on_announce(|answer: &AjaxAnswer, cx| cx.call("heard", vec![answer.event().into()]))
}

async fn page(announced: bool) -> Tester {
    let mut tester = Tester::new(builder(announced).build());
    tester.get("/").await;
    tester
}

/// The ids of the elements the last answer updates.
fn updated(tester: &Tester) -> Vec<&str> {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.updates.iter().map(|update| update.id.as_str()).collect()
}

/// The names and arguments of the calls of the last answer.
fn calls(tester: &Tester) -> Vec<String> {
    tester
        .calls()
        .into_iter()
        .map(|call| format!("{}{}", call.name, serde_json::Value::from(call.args)))
        .collect()
}

#[tokio::test]
async fn a_listener_adds_itself_to_an_answer_that_updates_components() {
    let mut tester = page(true).await;
    tester.click("add").await;
    assert_eq!(updated(&tester), ["bails-count", "bails-other"]);
    // The application's listeners hear it first, as for any announcement to the page.
    assert_eq!(calls(&tester), [r#"heard["click"]"#, r#"answered["click","add"]"#]);
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn a_submit_is_answered_too_and_a_refused_one() {
    let mut tester = page(true).await;
    tester.form("form").fill("name", "Ana").submit_with("save").await;
    assert_eq!(updated(&tester), ["bails-count", "bails-other"]);
    assert_eq!(calls(&tester)[1], r#"answered["submit","form"]"#);

    let mut tester = page(true).await;
    tester.form("form").submit_with("save").await;
    assert_eq!(updated(&tester), ["bails-count", "bails-other"]);
}

#[tokio::test]
async fn a_behavior_s_event_a_timer_s_tick_and_a_push_s_topic_are_answered_too() {
    for (event, fields) in [
        ("dblclick", &[][..]),
        ("timer", &[][..]),
        ("push", &[("topic", "stock")][..]),
    ] {
        let mut tester = page(true).await;
        tester.fire_with("other", event, fields).await;
        assert_eq!(updated(&tester), ["bails-other", "bails-count"], "{event}");
        assert_eq!(calls(&tester)[1], format!(r#"answered["{event}","other"]"#));
        tester.assert_text("count", "1");
    }
}

#[tokio::test]
async fn an_event_over_the_page_s_socket_is_answered_too() {
    let mut tester = Tester::new(builder(true).websockets().build());
    tester.get("/").await;
    tester.connect().await;
    assert!(tester.events_by_socket());
    tester.click("add").await;
    assert_eq!(updated(&tester), ["bails-count", "bails-other"]);
    assert_eq!(calls(&tester), [r#"heard["click"]"#, r#"answered["click","add"]"#]);
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn an_answer_that_only_a_listener_of_the_handler_s_announcement_updates_is_announced() {
    let mut tester = page(true).await;
    tester.click("told").await;
    assert_eq!(updated(&tester), ["bails-other", "bails-count"]);
    assert_eq!(calls(&tester)[1], r#"answered["click","told"]"#);
}

#[tokio::test]
async fn an_answer_that_loads_the_page_or_leaves_it_is_not_announced() {
    for link in ["nothing", "away"] {
        let mut tester = page(true).await;
        tester.click(link).await;
        assert!(calls(&tester).is_empty(), "{link}: {:?}", calls(&tester));
        let partial = tester
            .ajax_answer()
            .is_some_and(|answer| answer.redirect.is_none() && !answer.reload && !answer.updates.is_empty());
        assert!(!partial, "{link}");
    }
}

#[tokio::test]
async fn without_the_applications_leave_nothing_is_announced() {
    let mut tester = page(false).await;
    tester.click("add").await;
    assert_eq!(updated(&tester), ["bails-other"]);
    assert!(calls(&tester).is_empty());
}

#[tokio::test]
async fn without_javascript_nothing_is_announced() {
    let mut tester = page(true).await;
    tester.set_javascript(false).click("add").await;
    assert!(tester.ajax_answer().is_none());
    assert!(calls(&tester).is_empty());
    tester.assert_text("count", "1");
}
