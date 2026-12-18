//! The fields bound to a getter and a setter (#964), as Bails's own are: each shows the value computed from the state,
//! and writes what a form sends through its setter.

use antilia_widgets::code_editor::CodeView;
use antilia_widgets::rich_text::RichTextState;
use antilia_widgets::upload::{Upload, UploadField};
use antilia_widgets::{
    Autocomplete, Chips, ChoiceProvider, CodeEditor, DatePicker, Dropdown, MultiAutocomplete, MultiDropdown, Palette,
    RichTextEditor, SearchAutocomplete, TimeField, WidgetTextsExt, WidgetsExt, ZonedDatePicker,
};
use bails::form::FeedbackPanel;
use bails::{
    App, BoxFuture, Button, Component, Form, Label, Mode, Page, PageContext, Result, Texts, binding, lens, template,
};
use bails_test::Tester;
use chrono::{DateTime, NaiveDate, NaiveTime, Timelike, Utc};
use serde::{Deserialize, Serialize};

#[template("templates/bindings.html")]
struct BindingsView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    /// At midnight of the day, in seconds.
    day: i64,
    starts: i64,
    minutes: u32,
    grams: u32,
    extras: u8,
    colors: String,
    tags: String,
    customer: u32,
    guests: Vec<u32>,
    words: Vec<String>,
    lines: Vec<String>,
    code_view: CodeView,
    body: String,
    article_state: RichTextState,
}

impl Order {
    fn summary(&self) -> String {
        format!(
            "{} {} {} {} {} {} {} {} {:?} {:?} {:?} {}",
            self.day,
            self.starts,
            self.minutes,
            self.grams,
            self.extras,
            self.colors,
            self.tags,
            self.customer,
            self.guests,
            self.words,
            self.lines,
            self.body
        )
    }
}

/// Found by their numbers.
struct Customers;

impl<S: Sync> ChoiceProvider<S> for Customers {
    type Choice = u32;

    fn search<'a>(
        &'a self,
        _term: &'a str,
        _max: usize,
        _state: &'a S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<u32>>> {
        Box::pin(async { Ok(vec![1, 2, 3]) })
    }

    fn key(&self, customer: &u32) -> String {
        customer.to_string()
    }

    fn label(&self, customer: &u32) -> String {
        format!("Customer {customer}")
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<u32>> {
        Box::pin(async move { key.parse().ok().filter(|id| (1..=3).contains(id)) })
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            day: 86_400,
            starts: 3600,
            minutes: 570,
            grams: 1000,
            extras: 0b01,
            colors: "red".to_owned(),
            tags: "new".to_owned(),
            customer: 1,
            guests: vec![2],
            words: vec!["two".to_owned(), "words".to_owned()],
            lines: vec!["one".to_owned(), "two".to_owned()],
            body: "Hello".to_owned(),
            ..Order::default()
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(BindingsView {
            order: Form::new(bindings_view::Order {
                feedback: FeedbackPanel::new(),
                day: DatePicker::new(binding(
                    |order: &Order| DateTime::from_timestamp(order.day, 0).map(|at| at.date_naive()),
                    |order: &mut Order, day: Option<NaiveDate>| {
                        order.day = day.map_or(0, |day| day.and_time(NaiveTime::MIN).and_utc().timestamp());
                    },
                )),
                starts: ZonedDatePicker::new(
                    binding(
                        |order: &Order| DateTime::from_timestamp(order.starts, 0),
                        |order: &mut Order, at: Option<DateTime<Utc>>| {
                            order.starts = at.map_or(0, |at| at.timestamp());
                        },
                    ),
                    |_: &Order| Utc,
                ),
                opens: TimeField::new(binding(
                    |order: &Order| NaiveTime::from_hms_opt(order.minutes / 60, order.minutes % 60, 0),
                    |order: &mut Order, at: Option<NaiveTime>| {
                        order.minutes = at.map_or(0, |at| at.hour() * 60 + at.minute());
                    },
                )),
                size: Dropdown::new(
                    binding(
                        |order: &Order| order.grams / 1000,
                        |order: &mut Order, kilos: u32| order.grams = kilos * 1000,
                    ),
                    |_: &Order| vec![1, 2],
                ),
                extras: MultiDropdown::new(
                    binding(
                        |order: &Order| {
                            (0..3_u8)
                                .filter(|extra| order.extras & (1 << extra) != 0)
                                .collect::<Vec<u8>>()
                        },
                        |order: &mut Order, extras: Vec<u8>| order.extras = extras.iter().map(|extra| 1 << extra).sum(),
                    ),
                    |_: &Order| vec![0, 1, 2],
                ),
                colors: Palette::new(
                    binding(
                        |order: &Order| words(&order.colors),
                        |order: &mut Order, colors: Vec<String>| order.colors = colors.join(" "),
                    ),
                    |_: &Order| words("red green blue"),
                ),
                tags: Chips::new(binding(
                    |order: &Order| words(&order.tags),
                    |order: &mut Order, tags: Vec<String>| order.tags = tags.join(" "),
                )),
                customer: Autocomplete::new(
                    binding(
                        |order: &Order| Some(order.customer).filter(|id| *id > 0),
                        |order: &mut Order, customer: Option<u32>| order.customer = customer.unwrap_or_default(),
                    ),
                    Customers,
                ),
                guests: MultiAutocomplete::new(
                    binding(
                        |order: &Order| order.guests.clone(),
                        |order: &mut Order, guests: Vec<u32>| order.guests = guests,
                    ),
                    Customers,
                ),
                query: SearchAutocomplete::new(
                    binding(
                        |order: &Order| order.words.join(" "),
                        |order: &mut Order, query: String| order.words = words(&query),
                    ),
                    Customers,
                ),
                source: CodeEditor::new(
                    binding(
                        |order: &Order| order.lines.join("\n"),
                        |order: &mut Order, text: String| order.lines = text.lines().map(str::to_owned).collect(),
                    ),
                    lens!(Order => code_view),
                ),
                article: RichTextEditor::new(
                    binding(
                        |order: &Order| format!("<p>{}</p>", order.body),
                        |order: &mut Order, html: String| {
                            order.body = html.trim_start_matches("<p>").trim_end_matches("</p>").to_owned();
                        },
                    ),
                    lens!(Order => article_state),
                ),
                save: Button::new(|_: &mut Order, _| {}),
            }),
            state: Label::new(Order::summary),
        })
    }
}

async fn started() -> Tester {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<OrderPage>("/")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<OrderPage>(()).await;
    tester
}

#[tokio::test]
async fn the_fields_show_and_keep_what_their_getters_compute() {
    let mut tester = started().await;
    tester
        .assert_contains(r#"value="1970-01-02""#)
        .assert_contains(r#"value="1970-01-01T01:00""#)
        .assert_contains(r#"value="09:30""#)
        .assert_contains("Customer 1")
        .assert_contains("Customer 2")
        .assert_contains("two words")
        .assert_contains("one\ntwo");

    tester.form("order").submit_with("save").await;

    tester.assert_feedback("order:feedback", &[]).assert_text(
        "state",
        r#"86400 3600 570 1000 1 red new 1 [2] ["two", "words"] ["one", "two"] Hello"#,
    );
}

#[tokio::test]
async fn a_submit_writes_through_the_setters() {
    let mut tester = started().await;

    tester
        .form("order")
        .fill("day", "1970-01-03")
        .fill("starts", "1970-01-01T02:00")
        .fill("opens", "10:15")
        .select("size", "2")
        .select_many("extras", &["1", "2"])
        .select_many("colors", &["green", "blue"])
        .fill("tags", r#"["a","b"]"#)
        .fill("customer", "3")
        .fill("guests", r#"["1","3"]"#)
        .fill("query", "other words here")
        .fill("source", "three")
        .fill("article", "<p>Bye<script>x()</script></p>")
        .submit_with("save")
        .await;

    tester.assert_feedback("order:feedback", &[]).assert_text(
        "state",
        r#"172800 7200 615 2000 6 green blue a b 3 [1, 3] ["other", "words", "here"] ["three"] Bye"#,
    );
}

#[test]
fn an_upload_field_is_bound_to_a_getter_and_a_setter_too() {
    fn component<C: Component<Vec<String>>>(_: C) {}
    component(UploadField::new(binding(
        |_: &Vec<String>| Vec::new(),
        |names: &mut Vec<String>, uploads: Vec<Upload>| {
            *names = uploads.iter().map(|upload| upload.name().to_owned()).collect();
        },
    )));
}
