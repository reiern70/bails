//! A form that takes the submits of the forms inside it (#1609): what its own fields load, the Ajax behaviors, and a
//! submit sent twice.

use bails::form::{FeedbackPanel, SentTwice, ValidationError};
use bails::load::{Load, Loader};
use bails::{
    App, Button, Component, ComponentExt, Container, Form, Handle, Label, Mode, Model, Page, PageContext, Result,
    TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const LOG: Handle = Handle::new();

#[template("templates/inner_submits.html")]
struct OrderView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    count: u32,
    text: String,
    twice: bool,
    log: Vec<String>,
}

#[derive(Clone)]
struct Stock;

impl Loader<Order> for Stock {
    type Key = ();
    type Value = u32;

    fn key(&self, _order: &Order) {}

    async fn load(&self, _key: &(), _cx: &PageContext<'_>) -> Result<u32> {
        Ok(5)
    }
}

#[derive(Serialize, Deserialize)]
struct Shown {
    twice: bool,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = Shown;
    type State = Order;

    async fn init(Shown { twice }: Shown, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            count: 3,
            twice,
            ..Order::default()
        })
    }

    fn build(_state: &Order) -> Box<dyn Component<Order>> {
        use order_view::order;

        let note = Form::new(order::Note {
            text: TextField::new(lens!(Order => text)),
            own: FeedbackPanel::of("order:note"),
            keep: Button::new(|order: &mut Order, _| order.log.push("keep".into())),
        })
        .sent_twice(SentTwice::Refused)
        .on_submit(|order: &mut Order, _| order.log.push("note".into()))
        .on_error(|_: &mut Order, cx| cx.info(format!("refused@{}", cx.path())))
        .on("submit", |order: &mut Order, cx| {
            order.log.push(format!("ajax@{}", cx.path()));
            cx.add(&LOG);
        });
        Box::new(OrderView {
            log: Label::new(|order: &Order| order.log.join(" ")).handle(LOG),
            feedback: FeedbackPanel::new(),
            order: Form::new(order_view::Order {
                count: TextField::new(lens!(Order => count)).loads(Stock),
                note,
                twice: Container::new(()).visible_when(|order: &Order| order.twice),
            })
            .takes_inner_submits()
            .validator(|order: &Order| {
                let stock = Load::new(Stock, |stock: &u32| *stock).get(order);
                if order.count > stock {
                    return Err(ValidationError::text(format!("Only {stock} left.")));
                }
                Ok(())
            })
            .on_submit(|order: &mut Order, _| order.log.push("order".into()))
            .on_error(|_: &mut Order, cx| cx.info(format!("refused@{}", cx.path())))
            .on("submit", |order: &mut Order, cx| {
                order.log.push(format!("ajax@{}", cx.path()));
                cx.add(&LOG);
            }),
        })
    }
}

async fn tester(twice: bool) -> Tester {
    let app = App::builder()
        .mount::<OrderPage>("/order/{twice}")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<OrderPage>(Shown { twice }).await;
    tester
}

#[tokio::test]
async fn the_fields_of_the_form_processed_load_and_both_forms_ajax_behaviors_answer() {
    let mut tester = tester(false).await;
    tester
        .form("order:note")
        .fill("text", "Hello")
        .submit_with("keep")
        .await;
    tester
        .assert_updated("log")
        .assert_text("log", "keep note order ajax@order:note ajax@order")
        .assert_feedback("feedback", &[]);
}

#[tokio::test]
async fn a_submit_sent_twice_is_refused_as_the_inner_form_says() {
    let mut tester = tester(true).await;
    tester.form("order:note").submit_with("keep").await;
    tester.assert_text("log", "").assert_feedback(
        "feedback",
        &[
            "This form was already sent. Check it before you send it again.",
            "refused@order:note",
            "refused@order",
        ],
    );
}
