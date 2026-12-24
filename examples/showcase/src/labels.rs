//! The labels, `/labels`.

use bails::format::{CurrencyDisplay, Date, DateStyle, DateTime, Number, TimeStyle};
use bails::{
    Args, Button, Component, ComponentExt, Form, Handle, Label, Link, Page, PageContext, Result, Text, TextArea,
    template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};

const ECHOED: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();
const FEWER: Handle = Handle::new();
const STATUS: Handle = Handle::new();
const TOGGLE: Handle = Handle::new();

#[template("labels.html")]
struct LabelsView;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Labels {
    pub frame: Frame,
    pub typed: String,
    pub echoed: String,
    pub messages: u32,
    pub closed: bool,
}

impl Framed for Labels {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

fn new_years_eve() -> Date {
    Date::new(2026, 12, 31).expect("New Year's Eve")
}

const SAMPLE: &str = "<b>Bails</b> & \"friends\"";

/// The labels' page.
pub struct LabelsPage;

impl Page for LabelsPage {
    type Params = ();
    type State = Labels;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Labels> {
        Ok(Labels {
            frame: Frame::of(cx),
            typed: SAMPLE.into(),
            echoed: SAMPLE.into(),
            messages: 1,
            ..Labels::default()
        })
    }

    fn build(labels: &Labels) -> Box<dyn Component<Labels>> {
        Box::new(LabelsView {
            layout: demo(labels.frame.notifications, Demo::shown_by("labels.rs")),
            echo: Form::new(labels_view::Echo {
                typed: TextArea::new(bails::lens!(Labels => typed)).max_length(200),
                show: Button::new(|labels: &mut Labels, cx| {
                    labels.echoed = labels.typed.clone();
                    cx.add(&ECHOED);
                }),
            }),
            echoed: Label::new(|labels: &Labels| labels.echoed.clone())
                .multi_line()
                .handle(ECHOED),
            messages: Label::text("labels-messages", |labels: &Labels| {
                Args::new().with("count", labels.messages)
            })
            .handle(MESSAGES),
            more: Link::new(|labels: &mut Labels, cx| {
                labels.messages = labels.messages.saturating_add(1).min(99);
                cx.add(&MESSAGES);
                cx.add(&FEWER);
            }),
            fewer: Link::new(|labels: &mut Labels, cx| {
                labels.messages = labels.messages.saturating_sub(1);
                cx.add(&MESSAGES);
                cx.add(&FEWER);
            })
            .enabled_when(|labels: &Labels| labels.messages > 0)
            .handle(FEWER),
            number: Label::new(|_: &Labels| Number::from(1_234_567.891).fraction_digits(0, 3)),
            amount: Label::new(|_: &Labels| Number::from(1_234.5).currency("EUR")),
            amount_code: Label::new(|_: &Labels| {
                Number::from(1_234.5)
                    .currency("USD")
                    .currency_display(CurrencyDisplay::Code)
            }),
            share: Label::new(|_: &Labels| Number::from(0.256).percent().fraction_digits(0, 1)),
            date: Label::new(|_: &Labels| new_years_eve().style(DateStyle::Long)),
            short_date: Label::new(|_: &Labels| new_years_eve().style(DateStyle::Short)),
            date_time: Label::new(|_: &Labels| {
                DateTime::new(2026, 12, 31, 18, 30, 0)
                    .expect("a time of New Year's Eve")
                    .date_style(DateStyle::Medium)
                    .time_style(TimeStyle::Short)
            }),
            status: Label::new(|labels: &Labels| {
                Text::new(if labels.closed { "labels-closed" } else { "labels-open" })
            })
            .append_attribute(
                "class",
                |labels: &Labels| {
                    if labels.closed {
                        "labels-demo__status--closed"
                    } else {
                        "labels-demo__status--open"
                    }
                },
                " ",
            )
            .set_attribute("title", |labels: &Labels| {
                Text::new(if labels.closed {
                    "labels-closed-title"
                } else {
                    "labels-open-title"
                })
            })
            .handle(STATUS),
            toggle: Link::new(|labels: &mut Labels, cx| {
                labels.closed = !labels.closed;
                cx.add(&STATUS);
                cx.add(&TOGGLE);
            })
            .with_children(labels_view::Toggle {
                toggle_text: Label::new(|labels: &Labels| {
                    Text::new(if labels.closed { "labels-reopen" } else { "labels-close" })
                }),
            })
            .handle(TOGGLE),
        })
    }
}
