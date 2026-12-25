//! Names a typo cannot get into (#1708): the DOM's events, topics with the type of their data, and the keys of the
//! texts the code uses, which the check of the texts looks for.

use bails::push::{Audience, DATA_FIELD, PUSH_EVENT, Push, TOPIC_FIELD, Topic, TopicOf};
use bails::{
    App, Args, Component, ComponentExt, Label, Mode, Page, PageContext, Result, Texts, dom, template, text_key,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/typed_names.html")]
struct StockView;

#[derive(Serialize, Deserialize)]
struct Stock {
    left: u32,
}

const STOCK: TopicOf<Stock> = TopicOf::new("stock");
const CHANGED: TopicOf<()> = TopicOf::new("changed");

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    left: u32,
    changes: u32,
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(StockView {
            left: Label::new(|shop: &Shop| shop.left)
                .with_markup_id()
                .on(dom::DBLCLICK, |shop: &mut Shop, cx| {
                    shop.left = 100;
                    cx.add_self();
                })
                .on_topic(STOCK, |shop: &mut Shop, cx, stock| {
                    shop.left = stock.left;
                    cx.add_self();
                })
                .subscribe_to(CHANGED),
            own: Label::new(|shop: &Shop| shop.changes).with_markup_id().on_topic(
                CHANGED.at(42),
                |shop: &mut Shop, cx, ()| {
                    shop.changes += 1;
                    cx.add_self();
                },
            ),
            count: Label::text(text_key!("typed-names-count"), |shop: &Shop| {
                Args::new().with("count", shop.left)
            }),
        })
    }
}

fn texts(en: &str, es: &str) -> Texts {
    Texts::builder()
        .add("en", en)
        .add("es", es)
        .default_language("en")
        .build()
        .expect("the texts read")
}

const TEXT: &str = "typed-names-count = { $count }";

async fn shop() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ShopPage>("/shop")
        .texts(texts(TEXT, TEXT))
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ShopPage>(()).await;
    tester
}

#[tokio::test]
async fn an_event_named_by_its_constant_runs_its_handler() {
    let mut tester = shop().await;
    tester.fire("left", dom::DBLCLICK).await.assert_text("left", "100");
}

#[tokio::test]
async fn a_push_brings_the_topic_s_type_to_its_handler() {
    let mut tester = shop().await;
    tester.connect().await;

    let pusher = tester.app().pusher().clone();
    pusher.send(STOCK, Push::new().fire_of(STOCK, &Stock { left: 3 }).unwrap());
    tester.receive().await;
    tester.assert_text("left", "3").assert_text("own", "0");

    let own = CHANGED.at(42);
    pusher.send(own.clone(), Push::new().fire_of(own, &()).unwrap());
    tester.receive().await;
    tester.assert_text("own", "1");
}

#[tokio::test]
async fn data_of_another_type_is_refused_and_changes_nothing() {
    for data in [r#"{"left":"many"}"#, "null", "[]"] {
        let mut tester = shop().await;
        tester
            .fire_with("left", PUSH_EVENT, &[(TOPIC_FIELD, STOCK.as_str()), (DATA_FIELD, data)])
            .await
            .assert_status(StatusCode::BAD_REQUEST);
    }
}

#[test]
fn a_typed_topic_is_the_topic_of_its_name() {
    assert_eq!(Topic::from(STOCK), Topic::new("stock"));
    assert_eq!(Topic::from(STOCK.at("shop-7")), Topic::new("stock:shop-7"));
    assert_eq!(Audience::from(STOCK), Audience::from(Topic::new("stock")));
}

#[test]
#[should_panic(expected = "is no topic's name")]
fn an_id_no_topic_s_name_can_hold_is_a_mistake_of_the_code() {
    let _ = STOCK.at("two words");
}

#[test]
fn the_check_finds_a_text_the_code_uses_that_is_missing() {
    texts(TEXT, TEXT).check().expect("no text is missing");

    let error = texts(TEXT, "other = Otro").check().expect_err("a text is missing");
    let message = error.message();
    assert!(message.contains("the code uses texts that are missing:\n"), "{message}");
    assert!(message.contains("typed_names.rs:"), "{message}");
    assert!(
        message.contains("uses the text `typed-names-count`, missing in es"),
        "{message}"
    );
}

#[test]
fn a_text_of_a_component_s_path_or_of_a_template_s_bundle_is_found() {
    let in_path = "form-typed-names-count = { $count }";
    texts(in_path, in_path)
        .check()
        .expect("the key after a path is the text");
    texts("untyped-names-count = 1", "untyped-names-count = 1")
        .check()
        .expect_err("another key that ends alike is not the text");

    Texts::builder()
        .add_template("shop", "en", TEXT)
        .build()
        .expect("the texts read")
        .check()
        .expect("the template's bundle has it");
}
