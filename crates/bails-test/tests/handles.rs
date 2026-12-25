//! The tester finds a component by its handle (#1376), wherever the page has it.

use bails::form::{Button, CheckBox, DropDownChoice, Form, TextField};
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, ListView, Mode, Page, PageContext, Result, lens,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const PANEL: Handle = Handle::new();

#[template("tests/templates/handles.html")]
struct HandlesView;

const SHOWN: Handle = Handle::new();
const MORE: Handle = Handle::new();
const SWAP: Handle = Handle::new();
const INNER: Handle = Handle::new();
const ORDER: Handle = Handle::new();
const NAME: Handle = Handle::new();
const GIFT: Handle = Handle::new();
const SIZE: Handle = Handle::new();
const STREET: Handle = Handle::new();
const SAVE: Handle = Handle::new();
const ROW: Handle = Handle::new();
/// Beside [`SHOWN`], on the same component.
const COUNT: Handle = Handle::new();
const ABSENT: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Order {
    count: u32,
    hidden: bool,
    name: String,
    gift: bool,
    size: String,
    street: String,
    saved: bool,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(HandlesView {
            shown: Label::new(|order: &Order| {
                let Order {
                    count,
                    name,
                    gift,
                    size,
                    street,
                    saved,
                    ..
                } = order;
                format!("{count} {name} {gift} {size} {street} {saved}")
            })
            .handle(SHOWN)
            .handle(COUNT),
            more: Link::new(|order: &mut Order, cx| {
                order.count += 1;
                cx.add(&SHOWN);
                cx.focus(&MORE);
            })
            .handle(MORE),
            swap: Link::new(|order: &mut Order, cx| {
                order.hidden = !order.hidden;
                cx.add(&PANEL);
            })
            .handle(SWAP),
            panel: Container::new(handles_view::Panel {
                inner: Label::new(|_: &Order| "Inner")
                    .handle(INNER)
                    .visible_when(|order: &Order| !order.hidden),
            })
            .handle(PANEL),
            order: Form::new(handles_view::Order {
                name: TextField::new(lens!(Order => name)).handle(NAME),
                gift: CheckBox::new(lens!(Order => gift)).handle(GIFT),
                size: DropDownChoice::new(lens!(Order => size), |_: &Order| vec!["S".to_owned(), "L".to_owned()])
                    .handle(SIZE),
                address: Container::new(handles_view::order::Address {
                    street: TextField::new(lens!(Order => street)).handle(STREET),
                }),
                save: Button::new(|order: &mut Order, _| order.saved = true).handle(SAVE),
            })
            .handle(ORDER),
            other: Form::new(handles_view::Other {
                name: TextField::new(lens!(Order => name)).handle(NAME),
            }),
            rows: ListView::new(
                |_: &Order| vec![1_u32, 2],
                |_key: u32| handles_view::Rows {
                    row: Label::new(|_: &Order| "Row").handle(ROW),
                },
            ),
        })
    }
}

async fn opened() -> Tester {
    let app = App::builder().mode(Mode::Development).mount::<OrderPage>("/").build();
    let mut tester = Tester::new(app);
    tester.start::<OrderPage>(()).await;
    tester
}

#[tokio::test]
async fn a_component_is_clicked_and_read_by_its_handle() {
    let mut tester = opened().await;
    tester.click(&MORE).await;
    tester
        .assert_text(&SHOWN, "1 false false")
        .assert_updated(&SHOWN)
        .assert_updated(&COUNT)
        .assert_not_updated(&MORE)
        .assert_not_updated(&ABSENT)
        .assert_focus(&MORE)
        .assert_visible(&INNER)
        .assert_enabled(&MORE);
    assert_eq!(tester.event_url(&MORE, "click"), tester.event_url("more", "click"));

    // What an Ajax answer brought is found too, and a hidden component is not.
    tester.click(&MORE).await.assert_text(&COUNT, "2 false false");
    tester.click(&SWAP).await.assert_invisible(&INNER);
    tester.click(&SWAP).await.assert_text(&INNER, "Inner");
    assert!(tester.element(&ABSENT).is_none());
}

#[tokio::test]
async fn a_form_is_filled_and_submitted_by_handles() {
    let mut tester = opened().await;
    // The other form has a field that carries the same handle.
    tester
        .form(&ORDER)
        .fill(&NAME, "Ana")
        .fill("address:street", "Elm")
        .fill(&STREET, "Oak")
        .check(&GIFT, true)
        .select(&SIZE, "L")
        .submit_with(&SAVE)
        .await
        .assert_text(&SHOWN, "0 Ana true L Oak true");
}

#[tokio::test]
#[should_panic(expected = "2 components of the page carry the handle made at")]
async fn a_handle_two_carry_names_neither() {
    opened().await.assert_text(&ROW, "Row");
}

#[tokio::test]
#[should_panic(expected = "the page shows no component that carries the handle made at")]
async fn a_handle_nothing_carries_fails_the_test() {
    let mut tester = opened().await;
    tester.click(&ABSENT).await;
}

#[tokio::test]
#[should_panic(expected = "the form `order` shows no component that carries the handle made at")]
async fn a_field_of_no_form_fails_the_test() {
    let mut tester = opened().await;
    let _ = tester.form(&ORDER).fill(&SHOWN, "Ana");
}
