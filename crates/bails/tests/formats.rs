//! Numbers, amounts and dates in the request's locale (#244): a text's `NUMBER` and `DATETIME` and its decimal and date
//! arguments, a label of a number or a date, an attribute of a time, and a handler's own, each written in the request's
//! language with the region the browser asks for, or the user chose.
#![cfg(all(feature = "formats", feature = "chrono", feature = "decimal"))]

use bails::format::{DateStyle, DateTime, Number, TimeStyle};
use bails::{
    App, Args, Component, ComponentExt, Container, Handle, Label, Language, Link, Mode, Page, PageContext, Result,
    Texts,
};
use bails_test::{StatusCode, Tester};
use chrono::{NaiveDate, NaiveDateTime};
use http::header::ACCEPT_LANGUAGE;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

fn texts() -> Texts {
    Texts::builder()
        .add(
            "en",
            "summary = { NUMBER($count) } items, { $total } in all, due { $day }\n",
        )
        .add(
            "es",
            "summary = { NUMBER($count) } artículos, { $total } en total, vence el { DATETIME($day, dateStyle: \"long\") }\n",
        )
        .add("fr", "summary = { NUMBER($count) } articles, { $total } au total, échéance le { $day }\n")
        .add("de", "summary = { NUMBER($count) } Artikel, { $total } insgesamt, fällig am { $day }\n")
        .default_language("en")
        .build()
        .expect("the texts read")
}

#[bails::template("templates/formats.html")]
struct OrderView;

#[derive(Serialize, Deserialize)]
struct Order {
    count: u32,
    #[serde(with = "rust_decimal::serde::str")]
    total: Decimal,
    day: NaiveDate,
    pickup: NaiveDateTime,
    said: String,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        let day = NaiveDate::from_ymd_opt(2026, 12, 31).expect("a day");
        Ok(Order {
            count: 1234,
            total: Decimal::new(123_450, 2),
            day,
            pickup: day.and_hms_opt(14, 30, 0).expect("a time"),
            said: String::new(),
        })
    }

    fn build(_state: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            summary: Label::text("summary", |order: &Order| {
                Args::new()
                    .with("count", order.count)
                    .with("total", order.total)
                    .with("day", order.day)
            }),
            total: Label::new(|order: &Order| Number::from(order.total).currency("EUR")),
            day: Label::new(|order: &Order| bails::format::Date::from(order.day).style(DateStyle::Long)),
            pickup: Container::empty().set_attribute("title", |order: &Order| {
                DateTime::from(order.pickup).time_style(TimeStyle::Short)
            }),
            said: Label::new(|order: &Order| order.said.clone()).handle(SAID),
            say: Link::new(|order: &mut Order, cx| {
                let total = Number::from(order.total).format(cx.locale()).expect("a decimal writes");
                order.said = format!("{} {total}", cx.locale());
                cx.add(&SAID);
            }),
            panama: Link::new(|_: &mut Order, cx| cx.set_language(Language::parse("es-PA"))),
        })
    }
}

fn browser(languages: &str) -> Tester {
    let app = App::builder()
        .mount::<OrderPage>("/")
        .mode(Mode::Development)
        .texts(texts())
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, languages);
    tester
}

/// The text a tester shows of `text`: its spaces, the no-break ones the locales write too, as one plain space.
fn shown(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[tokio::test]
async fn a_page_writes_its_numbers_and_dates_in_the_request_s_language_and_region() {
    for (languages, summary, total, day, pickup) in [
        (
            "en",
            "1,234 items, 1,234.50 in all, due 12/31/2026",
            "€1,234.50",
            "December 31, 2026",
            "2:30\u{202f}PM",
        ),
        (
            "es",
            "1234 artículos, 1234,50 en total, vence el 31 de diciembre de 2026",
            "1234,50\u{a0}€",
            "31 de diciembre de 2026",
            "14:30",
        ),
        (
            "es-PA,es;q=0.9",
            "1,234 artículos, 1,234.50 en total, vence el 31 de diciembre de 2026",
            "€1,234.50",
            "31 de diciembre de 2026",
            "2:30\u{202f}p.\u{202f}m.",
        ),
        (
            "fr-FR,fr;q=0.9",
            "1\u{202f}234 articles, 1\u{202f}234,50 au total, échéance le 31/12/2026",
            "1\u{202f}234,50\u{a0}€",
            "31 décembre 2026",
            "14:30",
        ),
        (
            "de-CH",
            "1'234 Artikel, 1'234.50 insgesamt, fällig am 31.12.2026",
            "€\u{a0}1'234.50",
            "31. Dezember 2026",
            "14:30",
        ),
    ] {
        let mut tester = browser(languages);

        tester.start::<OrderPage>(()).await;

        tester
            .assert_status(StatusCode::OK)
            .assert_text("summary", &shown(summary))
            .assert_text("total", &shown(total))
            .assert_text("day", &shown(day))
            .assert_attribute("pickup", "title", pickup);
    }
}

#[tokio::test]
async fn a_handler_writes_in_the_request_s_locale_and_a_region_the_user_chose_wins() {
    let mut tester = browser("es-ES,es;q=0.9");
    tester.start::<OrderPage>(()).await;

    tester.click("say").await;
    tester.assert_text("said", "es-ES 1234,50");

    tester.click("panama").await;
    tester.assert_status(StatusCode::OK).assert_text("total", "€1,234.50");
    tester.click("say").await;
    tester.assert_text("said", "es-PA 1,234.50");
}
