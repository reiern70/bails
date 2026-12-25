//! The topics of pushes given as text (#1721), deprecated for `TopicOf`: they do what they did, and what the typed forms
//! do, and a topic whose name is known only at run time goes into the typed ones.

use bails::push::{Audience, DATA_FIELD, PUSH_ATTRIBUTE, PUSH_EVENT, Push, TOPIC_FIELD, Topic, TopicOf};
use bails::{App, Component, ComponentExt, Label, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[template("templates/string_topics.html")]
struct TopicsView;

#[derive(Serialize, Deserialize)]
struct Stock {
    left: u32,
}

const STOCK: TopicOf<Stock> = TopicOf::new("stock");
const NEWS: TopicOf<()> = TopicOf::new("news");

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    text: u32,
    typed: u32,
    parsed: u32,
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    #[allow(deprecated)]
    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        let parsed = Topic::parse("stock").expect("a topic's name");
        Box::new(TopicsView {
            text: Label::new(|shop: &Shop| shop.text)
                .with_markup_id()
                .on_push("stock", |shop: &mut Shop, cx, data| {
                    shop.text = data["left"].as_u64().map_or(1000, |left| left as u32);
                    cx.add_self();
                }),
            typed: Label::new(|shop: &Shop| shop.typed).with_markup_id().on_topic(
                STOCK,
                |shop: &mut Shop, cx, stock| {
                    shop.typed = stock.left;
                    cx.add_self();
                },
            ),
            parsed: Label::new(|shop: &Shop| shop.parsed).with_markup_id().on_topic(
                parsed,
                |shop: &mut Shop, cx, data: Value| {
                    shop.parsed = data["left"].as_u64().map_or(1000, |left| left as u32);
                    cx.add_self();
                },
            ),
            text_only: Label::new(|_: &Shop| "text").subscribe("news"),
            typed_only: Label::new(|_: &Shop| "typed").subscribe_to(NEWS),
        })
    }
}

async fn shop() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ShopPage>("/shop")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ShopPage>(()).await;
    tester
}

/// The tokens of the topics the component at `path` subscribes the page to.
fn tokens(tester: &Tester, path: &str) -> String {
    let element = tester.element(path).expect("the element");
    element.attribute(PUSH_ATTRIBUTE).expect("the tokens").to_owned()
}

#[test]
#[allow(deprecated)]
fn a_topic_given_as_text_is_the_typed_one_of_its_name() {
    assert_eq!(Audience::topic("stock"), Audience::from(STOCK));
    assert_eq!(Audience::topic("stock".to_owned()), Audience::from(STOCK));
    assert_eq!(
        Audience::topic("user:42"),
        Audience::from(TopicOf::<()>::new("user").at(42))
    );

    let typed = Push::new().fire_of(STOCK, &Stock { left: 3 }).unwrap();
    assert_eq!(Push::new().fire("stock", json!({ "left": 3 })), typed);
    let parsed = Topic::parse("stock").unwrap();
    assert_eq!(Push::new().fire_of(parsed, &json!({ "left": 3 })).unwrap(), typed);
    assert_eq!(
        Push::new().fire("news", Value::Null),
        Push::new().fire_of(NEWS, &()).unwrap()
    );
}

#[test]
#[should_panic(expected = "is no topic's name")]
#[allow(deprecated)]
fn text_that_is_no_topic_s_name_is_a_mistake_of_the_code() {
    let _ = Push::new().fire("two words", Value::Null);
}

#[test]
fn a_name_read_at_run_time_that_is_no_topic_s_is_an_error() {
    let error = Topic::parse("two words").unwrap_err();
    assert_eq!(error.kind(), bails::ErrorKind::BadRequest);
}

#[tokio::test]
async fn every_form_subscribes_the_page_with_the_same_token() {
    let tester = shop().await;
    let text = tokens(&tester, "text");
    assert!(text.starts_with("stock~"), "{text}");
    assert_eq!(tokens(&tester, "typed"), text);
    assert_eq!(tokens(&tester, "parsed"), text);

    let news = tokens(&tester, "text_only");
    assert!(news.starts_with("news~"), "{news}");
    assert_eq!(tokens(&tester, "typed_only"), news);
}

#[tokio::test]
#[allow(deprecated)]
async fn a_push_of_either_form_reaches_the_subscribers_of_both() {
    let mut tester = shop().await;
    tester.connect().await;
    let pusher = tester.app().pusher().clone();

    pusher.send(
        Audience::topic("stock"),
        Push::new().fire("stock", json!({ "left": 3 })),
    );
    tester.receive().await;
    tester
        .assert_text("text", "3")
        .assert_text("typed", "3")
        .assert_text("parsed", "3");

    pusher.send(STOCK, Push::new().fire_of(STOCK, &Stock { left: 5 }).unwrap());
    tester.receive().await;
    tester
        .assert_text("text", "5")
        .assert_text("typed", "5")
        .assert_text("parsed", "5");

    pusher.send(Topic::parse("others").unwrap(), Push::reload());
    tester.assert_no_push();
}

#[tokio::test]
async fn data_of_another_type_is_refused_by_the_typed_form_alone_and_changes_nothing() {
    let push = [(TOPIC_FIELD, "stock"), (DATA_FIELD, r#"{"left":"many"}"#)];

    let mut tester = shop().await;
    tester.fire_with("typed", PUSH_EVENT, &push).await;
    tester.assert_status(StatusCode::BAD_REQUEST);
    let mut tester = shop().await;
    tester.fire_with("typed", PUSH_EVENT, &push).await;
    tester.get("/shop").await;
    tester.assert_status(StatusCode::OK).assert_text("typed", "0");

    for untyped in ["text", "parsed"] {
        let mut tester = shop().await;
        tester.fire_with(untyped, PUSH_EVENT, &push).await;
        tester.assert_status(StatusCode::OK).assert_text(untyped, "1000");
    }
}

#[tokio::test]
async fn a_typed_subscriber_answers_its_own_topics_alone() {
    for topic in ["news", "stock:42", "stoc", "stock~x", ""] {
        let mut tester = shop().await;
        tester
            .fire_with(
                "typed",
                PUSH_EVENT,
                &[(TOPIC_FIELD, topic), (DATA_FIELD, r#"{"left":3}"#)],
            )
            .await;
        let status = tester.status();
        assert!(
            status == StatusCode::NOT_FOUND || status == StatusCode::BAD_REQUEST,
            "`{topic}`: {status}"
        );
    }
}
