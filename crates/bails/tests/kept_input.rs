//! A button that skips validation and keeps the input of its form (#1383).

use bails::form::{FeedbackPanel, FieldPanel, Length, Range};
use bails::{
    App, Button, CheckBox, Component, ComponentExt, EventContext, Form, Keyed, Label, ListView, Mode, Page,
    PageContext, PasswordField, Result, TextField, keys, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/kept_input.html")]
struct OrderView;

#[template("templates/kept_input_span.html")]
struct SpanView;

#[derive(Clone, Serialize, Deserialize)]
struct Line {
    key: u32,
    quantity: Option<u32>,
}

impl Line {
    fn new(key: u32) -> Self {
        Self { key, quantity: None }
    }
}

impl Keyed for Line {
    type Key = u32;

    fn key(&self) -> u32 {
        self.key
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Span {
    from: Option<u32>,
    to: Option<u32>,
}

#[derive(Default, Serialize, Deserialize)]
struct Order {
    name: String,
    secret: String,
    zip: String,
    city: String,
    gift: bool,
    locked: String,
    span: Span,
    lines: Vec<Line>,
    log: String,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            lines: (1..=3).map(Line::new).collect(),
            ..Order::default()
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            outside: Button::new(|order: &mut Order, cx| {
                order.log = format!("outside {} {:?}", order.zip, cx.input("name"));
            })
            .take_input("zip")
            .submits("form"),
            messages: FeedbackPanel::new(),
            log: Label::new(|order: &Order| {
                format!(
                    "{}|{}|{}|{:?}-{:?}",
                    order.log, order.name, order.zip, order.span.from, order.span.to
                )
            }),
            form: Form::new(order_view::Form {
                name: TextField::new(lens!(Order => name)).required().max_length(5),
                secret: PasswordField::new(lens!(Order => secret)),
                zip: TextField::new(lens!(Order => zip)).required().validator(Length::max(5)),
                city: TextField::new(lens!(Order => city)),
                gift: CheckBox::new(lens!(Order => gift)),
                locked: TextField::new(lens!(Order => locked)).enabled_when(|_: &Order| false),
                lines: ListView::new(keys(lens!(Order => lines)), |key: u32| order_view::form::Lines {
                    quantity: TextField::new(lens!(Order => lines[key].quantity)),
                    check: Button::new(|order: &mut Order, cx: &mut EventContext<'_>| {
                        order.log = format!("{:?} {:?}", cx.input("quantity"), cx.input("name"));
                    })
                    .keep_input(),
                    remove: Button::new(move |order: &mut Order, _| {
                        order.lines.retain(|line| line.key != key);
                    })
                    .keep_input(),
                }),
                span: FieldPanel::new(
                    lens!(Order => span),
                    SpanView {
                        from: TextField::new(lens!(Span => from)).validator(Range::min(1)),
                        to: TextField::new(lens!(Span => to)),
                    },
                    Span::clone,
                    Ok,
                ),
                add: Button::new(|order: &mut Order, cx: &mut EventContext<'_>| {
                    let key = order.lines.last().map_or(1, |line| line.key + 1);
                    order.lines.push(Line::new(key));
                    order.log = format!(
                        "{:?} {:?} {:?} {:?} {:?}",
                        cx.input("secret"),
                        cx.input("gift"),
                        cx.input("locked"),
                        cx.input("name"),
                        cx.input("lines:2:quantity"),
                    );
                })
                .keep_input(),
                look_up: Button::new(|order: &mut Order, cx: &mut EventContext<'_>| {
                    order.city = format!("City of {}", order.zip);
                    cx.clear_input("city");
                    assert_eq!(cx.input("city"), None);
                })
                .take_input("zip")
                .on_error(|_: &mut Order, cx| cx.warning("Nothing found.")),
                take_from: Button::new(|_: &mut Order, _| {}).take_input("span:from"),
                wrong: Button::new(|_: &mut Order, _| {}).take_input("locked"),
                cancel: Button::new(|order: &mut Order, cx: &mut EventContext<'_>| {
                    order.log = format!("{:?}", cx.input("name"));
                })
                .skip_validation(),
                save: Button::new(|order: &mut Order, _| order.log = "saved".into()),
            })
            .on_submit(|order: &mut Order, _| order.log += " by the form"),
        })
    }
}

async fn tester(javascript: bool) -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<OrderPage>("/order")
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<OrderPage>(()).await;
    tester
}

#[tokio::test]
async fn the_button_runs_and_the_fields_keep_what_they_were_sent_unchecked() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("form")
            .fill("secret", "hush")
            .fill("zip", "far too long")
            .check("gift", true)
            .fill("lines:2:quantity", "two")
            .submit_with("add")
            .await;

        for reloaded in [false, true] {
            if reloaded {
                tester.reload().await;
            }
            tester
                .assert_text(
                    "log",
                    r#"Some("hush") Some("on") None Some("") Some("two")|||None-None"#,
                )
                .assert_feedback("messages", &[])
                .assert_value("form:secret", "")
                .assert_value("form:zip", "far too long")
                .assert_attribute("form:gift", "checked", "")
                .assert_value("form:lines:2:quantity", "two")
                .assert_value("form:lines:4:quantity", "")
                .assert_no_attribute("form:zip", "aria-invalid");
        }
    }
}

#[tokio::test]
async fn a_field_is_taken_alone_and_one_the_handler_writes_shows_its_value() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("form")
            .fill("zip", " 1234 ")
            .fill("city", "old")
            .fill("lines:1:quantity", "one")
            .submit_with("look-up")
            .await;

        tester
            .assert_text("log", "||1234|None-None")
            .assert_feedback("messages", &[])
            .assert_value("form:zip", "1234")
            .assert_value("form:city", "City of 1234")
            .assert_value("form:lines:1:quantity", "one");
    }
}

#[tokio::test]
async fn a_field_refused_as_it_is_taken_leaves_the_state_and_the_input() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("form")
            .fill("zip", "123456")
            .fill("city", "old")
            .submit_with("look-up")
            .await;

        tester
            .assert_text("log", "|||None-None")
            .assert_feedback(
                "messages",
                &["zip must be at most 5 characters long.", "Nothing found."],
            )
            .assert_attribute("form:zip", "aria-invalid", "true")
            .assert_value("form:zip", "123456")
            .assert_value("form:city", "old");
    }
}

#[tokio::test]
async fn a_line_removed_drops_its_input_and_the_others_keep_theirs() {
    let mut tester = tester(true).await;
    tester
        .form("form")
        .fill("lines:1:quantity", "one")
        .fill("lines:2:quantity", "two")
        .fill("lines:3:quantity", "three")
        .submit_with("lines:2:remove")
        .await;

    tester
        .assert_value("form:lines:1:quantity", "one")
        .assert_value("form:lines:3:quantity", "three");
    assert!(tester.element("form:lines:2:quantity").is_none());
}

#[tokio::test]
async fn a_button_in_a_line_reads_the_field_beside_it_then_those_around() {
    let mut tester = tester(true).await;
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("lines:1:quantity", "one")
        .fill("lines:3:quantity", "three")
        .submit_with("lines:3:check")
        .await;

    tester.assert_text("log", r#"Some("three") Some("Ana")|||None-None"#);
}

#[tokio::test]
async fn input_longer_than_its_field_takes_is_dropped_with_a_message() {
    let mut tester = tester(true).await;
    tester
        .form("form")
        .fill("name", "Anastasia")
        .fill("city", "Lima")
        .submit_with("add")
        .await;

    tester
        .assert_text("log", r#"Some("") None None None Some("")|||None-None"#)
        .assert_feedback("messages", &["name must be at most 5 characters long."])
        .assert_value("form:name", "")
        .assert_value("form:city", "Lima");
}

#[tokio::test]
async fn a_field_of_a_panel_is_taken_with_its_panel() {
    let mut tester = tester(true).await;
    tester
        .form("form")
        .fill("span:from", "3")
        .fill("span:to", "7")
        .submit_with("take-from")
        .await;
    tester.assert_text("log", "|||Some(3)-Some(7)");

    tester
        .form("form")
        .fill("span:from", "x")
        .submit_with("take-from")
        .await;
    tester
        .assert_text("log", "|||Some(3)-Some(7)")
        .assert_attribute("form:span:from", "aria-invalid", "true")
        .assert_value("form:span:from", "x");
}

#[tokio::test]
async fn a_button_outside_the_form_keeps_its_input_too() {
    for javascript in [true, false] {
        let mut tester = tester(javascript).await;
        tester
            .form("form")
            .fill("name", "Ana")
            .fill("zip", "1234")
            .submit_from("outside")
            .await;

        tester
            .assert_text("log", r#"outside 1234 Some("Ana")||1234|None-None"#)
            .assert_value("form:name", "Ana");
    }
}

#[tokio::test]
async fn other_buttons_read_no_input_and_the_next_event_starts_without_it() {
    let mut tester = tester(true).await;
    tester.form("form").fill("name", "Ana").submit_with("add").await;
    tester.assert_value("form:name", "Ana");

    tester.form("form").submit_with("cancel").await;
    tester
        .assert_text("log", "None|||None-None")
        .assert_value("form:name", "");
}

#[tokio::test]
async fn taking_a_field_the_form_lacks_or_has_disabled_fails() {
    let mut tester = tester(true).await;
    tester.form("form").submit_with("wrong").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
