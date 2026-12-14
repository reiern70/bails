//! The double submits, `/double-submit`.

use std::thread;
use std::time::Duration;

use bails::ajax::{Filter, Veil};
use bails::form::Range;
use bails::{
    Args, Button, Component, ComponentExt, Container, Form, Label, Link, ListView, Markup, Page, PageContext,
    RenderContext, Result, TextField, template,
};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("double_submit.html")]
struct DoubleSubmitView;

const ISSUING: Duration = Duration::from_secs(1);

const CHECKING: Duration = Duration::from_millis(600);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Invoice {
    pub number: usize,
    pub customer: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Invoices {
    pub frame: Frame,
    pub customer: String,
    #[serde(with = "rust_decimal::serde::str_option")]
    pub amount: Option<Decimal>,
    pub issued: Vec<Invoice>,
    /// Whether the page shows no veil while a request runs (#462).
    #[serde(default)]
    pub unveiled: bool,
    /// What the customers of the invoices shown hold (#784).
    #[serde(default)]
    pub filter: String,
}

impl Framed for Invoices {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Invoices {
    fn total(&self) -> String {
        match self.amount {
            Some(amount) => {
                let total =
                    (amount * Decimal::new(121, 2)).round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
                text_with("double-total", &Args::new().with("total", total))
            }
            None => String::new(),
        }
    }

    /// The numbers of the invoices whose customer holds the filter.
    fn shown(&self) -> Vec<usize> {
        let filter = self.filter.trim().to_lowercase();
        self.issued
            .iter()
            .filter(|invoice| invoice.customer.to_lowercase().contains(&filter))
            .map(|invoice| invoice.number)
            .collect()
    }

    fn invoice(&self, number: usize) -> Option<&Invoice> {
        self.issued.iter().find(|invoice| invoice.number == number)
    }
}

/// The switch of the page's veil (#462): it says whether the veil is on, and takes it off the page's render when not.
struct VeilSwitch(Box<dyn Component<Invoices>>);

impl Component<Invoices> for VeilSwitch {
    fn render(&self, markup: &Markup, invoices: &Invoices, cx: &mut RenderContext<'_>) -> Result<()> {
        if invoices.unveiled {
            cx.page_veil(Veil::Off);
        }
        self.0.render(markup, invoices, cx)
    }
}

/// The double submits' page.
pub struct DoubleSubmitPage;

impl Page for DoubleSubmitPage {
    type Params = ();
    type State = Invoices;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Invoices> {
        Ok(Invoices {
            frame: Frame::of(cx),
            customer: text("double-customer-sample"),
            amount: Some(Decimal::new(12_000, 2)),
            ..Invoices::default()
        })
    }

    fn build(invoices: &Invoices) -> Box<dyn Component<Invoices>> {
        Box::new(DoubleSubmitView {
            layout: demo(invoices.frame.notifications, Demo::shown_by("double_submit.rs")),
            // The page loaded anew, with its veil or without: the spent render still refuses the second click.
            veiling: Link::new(|invoices: &mut Invoices, cx| {
                invoices.unveiled = !invoices.unveiled;
                cx.add("");
            })
            .with_children(double_submit_view::Veiling {
                switch: VeilSwitch(Box::new(Label::new(|invoices: &Invoices| {
                    text(if invoices.unveiled {
                        "double-veil-off"
                    } else {
                        "double-veil-on"
                    })
                }))),
            }),
            form: Form::new(double_submit_view::Form {
                customer: TextField::new(bails::lens!(Invoices => customer))
                    .max_length(100)
                    .required(),
                amount: TextField::new(bails::lens!(Invoices => amount))
                    .localized()
                    .required()
                    .validator(Range::between(Decimal::new(1, 2), Decimal::new(99_999_999, 2)))
                    .on_update("change", |_: &mut Invoices, cx| {
                        thread::sleep(CHECKING);
                        cx.add("form:total");
                    })
                    .on_update_error(|_: &mut Invoices, cx| {
                        cx.add("form:amount");
                        cx.add("notifications");
                    }),
                total: Label::new(Invoices::total).with_markup_id(),
                issue: Button::new(|invoices: &mut Invoices, cx| {
                    thread::sleep(ISSUING);
                    if let Some(mut amount) = invoices.amount {
                        amount.rescale(2);
                        let number = invoices.issued.len() + 1;
                        invoices.issued.insert(
                            0,
                            Invoice {
                                number,
                                customer: invoices.customer.trim().to_owned(),
                                amount,
                            },
                        );
                    }
                    cx.add("issued");
                }),
            })
            .on_error(|_: &mut Invoices, cx| {
                cx.add("form");
                cx.add("notifications");
            }),
            issued: Container::new(double_submit_view::Issued {
                // Asks once the user paused, and veils the table it fills, not the page, nor the field (#784).
                search: Form::new(double_submit_view::issued::Search {
                    filter: TextField::new(bails::lens!(Invoices => filter))
                        .max_length(100)
                        .on_filter(&Filter::new().veil("issued:table"), |_: &mut Invoices, cx| {
                            thread::sleep(CHECKING);
                            cx.add("issued:table");
                        }),
                }),
                none: Container::empty().visible_when(|invoices: &Invoices| invoices.issued.is_empty()),
                table: Container::new(double_submit_view::issued::Table {
                    invoices: ListView::new(Invoices::shown, |number: usize| {
                        double_submit_view::issued::table::Invoices {
                            number: Label::new(move |_: &Invoices| number.to_string()),
                            customer: Label::new(move |invoices: &Invoices| {
                                invoices
                                    .invoice(number)
                                    .map(|invoice| invoice.customer.clone())
                                    .unwrap_or_default()
                            }),
                            amount: Label::new(move |invoices: &Invoices| {
                                invoices
                                    .invoice(number)
                                    .map(|invoice| {
                                        text_with("double-money", &Args::new().with("amount", invoice.amount))
                                    })
                                    .unwrap_or_default()
                            }),
                        }
                    }),
                })
                .visible_when(|invoices: &Invoices| !invoices.issued.is_empty())
                .with_markup_id(),
            })
            .with_markup_id(),
        })
    }
}
