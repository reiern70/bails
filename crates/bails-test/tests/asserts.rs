//! What the tester asserts of controls, of the level of messages and of redirects (#1142).

use bails::form::{FeedbackPanel, Form, Level, TextField};
use bails::{
    App, Component, ComponentExt, Constant, Container, Handle, Link, Mode, Page, PageContext, Result, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const MESSAGES: Handle = Handle::new();

#[template("tests/templates/asserts.html")]
struct AssertsView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    locked: String,
    name: String,
    note: String,
    closed: String,
}

#[derive(Serialize, Deserialize)]
struct Step {
    step: u32,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = Step;
    type State = Order;

    async fn init(params: Step, cx: &PageContext<'_>) -> Result<Order> {
        // Step 2 sends on to step 3.
        if params.step == 2 {
            cx.redirect::<Self>(Step { step: 3 })?;
        }
        Ok(Order::default())
    }

    fn build(_state: &Order) -> Box<dyn Component<Order>> {
        Box::new(AssertsView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            on: Link::new(|_: &mut Order, _| {}),
            off: Link::new(|_: &mut Order, _| {}).enabled_when(Constant(false)),
            twice: Link::new(|_: &mut Order, cx| cx.redirect::<OrderPage>(Step { step: 2 }).unwrap()),
            stay: Link::new(|_: &mut Order, cx| {
                cx.success("Saved");
                cx.error("Too late");
                cx.error("Too many");
                cx.add(&MESSAGES);
            }),
            order: Form::new(asserts_view::Order {
                locked: TextField::new(lens!(Order => locked)),
                name: TextField::new(lens!(Order => name)).required(),
                note: TextField::new(lens!(Order => note)),
                closed: TextField::new(lens!(Order => closed)).enabled_when(Constant(false)),
            }),
            all_closed: Container::empty(),
        })
    }
}

async fn opened() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<OrderPage>("/orders/{step}")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<OrderPage>(Step { step: 1 }).await;
    tester
}

#[tokio::test]
async fn controls_are_enabled_disabled_and_required() {
    let tester = opened().await;
    for path in ["on", "order", "order:name", "order:note", "messages"] {
        tester.assert_enabled(path);
    }
    for path in ["off", "order:closed", "order:locked", "all_closed"] {
        tester.assert_disabled(path);
    }
    tester.assert_required("order:name");
}

#[tokio::test]
#[should_panic(expected = "expected `off` to be enabled, but it is disabled")]
async fn a_disabled_link_is_not_enabled() {
    opened().await.assert_enabled("off");
}

#[tokio::test]
#[should_panic(expected = "expected `on` to be disabled, but it is enabled")]
async fn an_enabled_link_is_not_disabled() {
    opened().await.assert_disabled("on");
}

#[tokio::test]
#[should_panic(expected = "expected `order:note` to be required")]
async fn an_optional_field_is_not_required() {
    opened().await.assert_required("order:note");
}

#[tokio::test]
async fn messages_are_told_by_their_level() {
    let mut tester = opened().await;
    tester
        .click("stay")
        .await
        .assert_messages("messages", Level::Error, &["Too late", "Too many"])
        .assert_messages("messages", Level::Success, &["Saved"])
        .assert_messages("messages", Level::Info, &[])
        .assert_feedback("messages", &["Saved", "Too late", "Too many"]);
    assert!(tester.redirects().is_empty());
}

#[tokio::test]
#[should_panic(expected = "to show the success messages [\"Too late\"]")]
async fn an_error_is_no_success() {
    opened()
        .await
        .click("stay")
        .await
        .assert_messages("messages", Level::Success, &["Too late"]);
}

#[tokio::test]
async fn the_redirects_of_a_step_are_told() {
    for javascript in [true, false] {
        let mut tester = opened().await;
        tester.set_javascript(javascript).click("twice").await;
        assert_eq!(tester.redirects(), ["/orders/2", "/orders/3"]);
        tester.assert_redirect("/orders/3").assert_status(StatusCode::OK);
        assert!(tester.reload().await.redirects().is_empty());
    }
}

#[tokio::test]
async fn redirects_are_not_followed_when_the_test_says_so() {
    let mut tester = opened().await;
    tester.set_follow_redirects(false).click("twice").await;
    tester.assert_redirect("/orders/2");
    assert!(tester.url().starts_with("/orders/1"), "{}", tester.url());

    tester.get("/orders/2").await.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(tester.redirects(), ["/orders/3"]);

    tester
        .set_follow_redirects(true)
        .get("/orders/2")
        .await
        .assert_status(StatusCode::OK);
    assert_eq!(tester.url(), "/orders/3");
}

#[tokio::test]
#[should_panic(expected = "expected the last step to redirect to \"/orders/9\", but its redirects are [\"/orders/2\"")]
async fn another_redirect_fails() {
    opened().await.click("twice").await.assert_redirect("/orders/9");
}
