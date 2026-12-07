//! Fields in the request's locale (#244): a localized text field shows its number, date or time as people type them
//! in the request's language and region, reads them back strictly in that convention, and refuses what is ambiguous or
//! too long; a range's bounds show in the locale too, and a localized field on an input the browser sends in a format
//! of its own fails the render.
#![cfg(all(feature = "formats", feature = "chrono", feature = "decimal"))]

use bails::form::{FeedbackPanel, Range};
use bails::{App, Button, Component, Form, Label, Mode, Page, PageContext, Result, TextField, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use chrono::{NaiveDate, NaiveTime};
use http::header::ACCEPT_LANGUAGE;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

fn texts() -> Texts {
    Texts::builder()
        .add(
            "en",
            "not-a-number = Write a number, such as { $example }.\n\
             not-a-date = Write a date, such as { $example }.\n\
             not-a-time = Write a time, such as { $example }.\n\
             out-of-range = Write a price between { $min } and { $max }.\n",
        )
        .add(
            "es",
            "not-a-number = Escriba un número, como { $example }.\n\
             not-a-date = Escriba una fecha, como { $example }.\n\
             not-a-time = Escriba una hora, como { $example }.\n\
             out-of-range = Escriba un precio entre { $min } y { $max }.\n",
        )
        .default_language("en")
        .build()
        .expect("the texts read")
}

#[template("templates/localized_fields.html")]
struct OrderView;

#[derive(Serialize, Deserialize)]
struct Order {
    #[serde(with = "rust_decimal::serde::str")]
    price: Decimal,
    day: NaiveDate,
    pickup: NaiveTime,
    saved: u32,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            price: Decimal::new(123_450, 2),
            day: NaiveDate::from_ymd_opt(2026, 12, 31).expect("a day"),
            pickup: NaiveTime::from_hms_opt(14, 30, 0).expect("a time"),
            saved: 0,
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            order: Form::new(order_view::Order {
                feedback: FeedbackPanel::new(),
                price: TextField::new(lens!(Order => price))
                    .localized()
                    .validator(Range::between(Decimal::new(1, 2), Decimal::new(9_999_999, 2))),
                day: TextField::new(lens!(Order => day)).localized(),
                pickup: TextField::new(lens!(Order => pickup)).localized(),
                save: Button::new(|order: &mut Order, _| order.saved += 1),
            }),
            saved: Label::new(|order: &Order| order.saved),
        })
    }
}

#[template("templates/localized_number.html")]
struct NumberView;

struct NumberPage;

impl Page for NumberPage {
    type Params = ();
    type State = Order;

    async fn init(params: (), cx: &PageContext<'_>) -> Result<Order> {
        OrderPage::init(params, cx).await
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(NumberView {
            order: Form::new(number_view::Order {
                price: TextField::new(lens!(Order => price)).localized(),
            }),
        })
    }
}

async fn started(languages: &str) -> Tester {
    let app = App::builder()
        .mount::<OrderPage>("/")
        .mount::<NumberPage>("/number")
        .mode(Mode::Development)
        .texts(texts())
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, languages);
    tester.start::<OrderPage>(()).await;
    tester
}

#[tokio::test]
async fn a_localized_field_shows_its_value_as_the_locale_writes_it_without_groups() {
    for (languages, price, day, pickup) in [
        ("en", "1234.50", "12/31/2026", "2:30\u{202f}PM"),
        ("es", "1234,50", "31/12/2026", "14:30"),
        ("es-PA,es;q=0.9", "1234.50", "12/31/2026", "2:30\u{202f}p.\u{202f}m."),
    ] {
        let tester = started(languages).await;

        tester
            .assert_value("order:price", price)
            .assert_value("order:day", day)
            .assert_value("order:pickup", pickup);
    }
}

#[tokio::test]
async fn it_reads_what_people_type_in_the_locale_and_shows_it_back() {
    let mut tester = started("es").await;

    tester
        .form("order")
        .fill("price", "1.234,75")
        .fill("day", "1/2/2027")
        .fill("pickup", "9:05")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("order:feedback", &[])
        .assert_text("saved", "1")
        .assert_value("order:price", "1234,75")
        .assert_value("order:day", "1/2/2027")
        .assert_value("order:pickup", "09:05");
}

#[tokio::test]
async fn it_refuses_the_other_convention_what_is_ambiguous_and_what_is_too_long() {
    let mut tester = started("es").await;

    for (price, day, pickup) in [
        ("1234.75", "12/31/2026", "2:30 p. m."),
        ("1.234", "2026/12/31", "25:00"),
        // More than a reader reads, 256 bytes, but less than the field takes, 4 096 characters.
        (&*"9".repeat(1_000), &*"1".repeat(1_000), "14:30"),
    ] {
        tester
            .form("order")
            .fill("price", price)
            .fill("day", day)
            .fill("pickup", pickup)
            .submit_with("save")
            .await;

        tester.assert_status(StatusCode::OK).assert_text("saved", "0");
        let expected: Vec<&str> = [
            "Escriba un número, como 1234,56.",
            "Escriba una fecha, como 31/12/2026.",
            "Escriba una hora, como 14:30.",
        ]
        .into_iter()
        .take(if pickup == "14:30" { 2 } else { 3 })
        .collect();
        tester.assert_feedback("order:feedback", &expected);
        // The field keeps what it was sent, to be corrected.
        tester.assert_value("order:price", price);
    }

    // More than the field takes is refused before it is read, and not kept (#379).
    tester
        .form("order")
        .fill("price", &"9".repeat(100_000))
        .fill("day", &"1".repeat(100_000))
        .fill("pickup", "14:30")
        .submit_with("save")
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("saved", "0")
        .assert_feedback(
            "order:feedback",
            &[
                "price must be at most 4096 characters long.",
                "day must be at most 4096 characters long.",
            ],
        )
        .assert_value("order:price", "")
        .assert_value("order:pickup", "14:30");
}

#[tokio::test]
async fn a_range_s_bounds_are_written_in_the_locale() {
    for (languages, message) in [
        ("en", "Write a price between 0.01 and 99,999.99."),
        ("es", "Escriba un precio entre 0,01 y 99.999,99."),
    ] {
        let mut tester = started(languages).await;

        tester.form("order").fill("price", "0").submit_with("save").await;

        tester.assert_feedback("order:feedback", &[message]);
    }
}

#[tokio::test]
async fn a_localized_field_on_an_input_of_a_format_of_its_own_fails_the_render() {
    let mut tester = started("es").await;

    tester.start::<NumberPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("a localized TextField reads the text people type in the request");
}
