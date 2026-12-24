//! The double submits, `/double-submit`.

use std::thread;
use std::time::Duration;

use antilia_widgets::{ButtonExt, ButtonOptions, ButtonVariant};
use bails::ajax::Veil;
use bails::form::{Level, Range, SentTwice};
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, FeedbackPanel, Form, Handle, Label, ListView, Markup,
    Page, PageContext, RenderContext, Result, TextField, template,
};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text, text_with};

const TOTAL: Handle = Handle::new();
const ERRORS: Handle = Handle::new();
const AMOUNT: Handle = Handle::new();
const ISSUED: Handle = Handle::new();
const FORM: Handle = Handle::new();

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
    /// Whether a veil covers the page while a request runs (#462).
    pub veiled: bool,
    /// Whether the form refuses a submit sent twice (#1043).
    pub refusing: bool,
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
    /// The address of the page with its switches as they are.
    fn protections(&self) -> Protections {
        let off = |on: bool| (!on).then(|| "off".to_owned());
        Protections {
            veil: off(self.veiled),
            version: off(self.refusing),
        }
    }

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

    /// The numbers of the invoices, the last issued first.
    fn numbers(&self) -> Vec<usize> {
        self.issued.iter().map(|invoice| invoice.number).collect()
    }

    fn invoice(&self, number: usize) -> Option<&Invoice> {
        self.issued.iter().find(|invoice| invoice.number == number)
    }
}

/// What the page's address says: `?veil=off` for the page without its veil, `?version=off` for a form that runs each
/// submit.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Protections {
    /// `off` for the page without its veil.
    pub veil: Option<String>,
    /// `off` for a form that runs each submit, sent twice or not.
    pub version: Option<String>,
}

/// The veil taken off the page whose address says so.
struct Unveiled;

impl Component<Invoices> for Unveiled {
    fn render(&self, _markup: &Markup, invoices: &Invoices, cx: &mut RenderContext<'_>) -> Result<()> {
        if !invoices.veiled {
            cx.page_veil(Veil::Off);
        }
        Ok(())
    }
}

/// A check box that turns a protection on or off and shows the page anew with it.
fn switch<L: bails::Lens<Invoices, Target = bool>>(lens: L) -> impl Component<Invoices> {
    CheckBox::new(lens).on_update("change", |invoices: &mut Invoices, cx| {
        if cx.redirect::<DoubleSubmitPage>(invoices.protections()).is_err() {
            cx.keep_page();
        }
    })
}

/// The double submits' page.
pub struct DoubleSubmitPage;

impl Page for DoubleSubmitPage {
    type Params = Protections;
    type State = Invoices;

    async fn init(params: Protections, cx: &PageContext<'_>) -> Result<Invoices> {
        Ok(Invoices {
            frame: Frame::of(cx),
            customer: text("double-customer-sample"),
            amount: Some(Decimal::new(12_000, 2)),
            veiled: params.veil.as_deref() != Some("off"),
            refusing: params.version.as_deref() != Some("off"),
            ..Invoices::default()
        })
    }

    fn build(invoices: &Invoices) -> Box<dyn Component<Invoices>> {
        Box::new(DoubleSubmitView {
            layout: demo(invoices.frame.notifications, Demo::shown_by("double_submit.rs")),
            unveiled: Unveiled,
            switches: Form::new(double_submit_view::Switches {
                veil: switch(bails::lens!(Invoices => veiled)),
                version: switch(bails::lens!(Invoices => refusing)),
            }),
            form: Form::new(double_submit_view::Form {
                errors: FeedbackPanel::within_parent().at_least(Level::Error).handle(ERRORS),
                customer: TextField::new(bails::lens!(Invoices => customer))
                    .max_length(100)
                    .required(),
                amount: TextField::new(bails::lens!(Invoices => amount))
                    .required()
                    .validator(Range::min(Decimal::new(1, 2)))
                    .validator(Range::max(Decimal::new(99_999_999, 2)))
                    .on_update("change", |_: &mut Invoices, cx| {
                        thread::sleep(CHECKING);
                        cx.add(&TOTAL);
                    })
                    .on_update_error(|_: &mut Invoices, cx| {
                        cx.add(&ERRORS);
                        cx.add(&AMOUNT);
                        cx.add(&NOTIFICATIONS);
                    })
                    .handle(AMOUNT),
                total: Label::new(Invoices::total).handle(TOTAL),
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
                    cx.add(&ISSUED);
                    cx.add(&ERRORS);
                })
                .drawn_as_button(|_: &Invoices| ButtonOptions::default().variant(ButtonVariant::Primary)),
            })
            .sent_twice(if invoices.refusing {
                SentTwice::Refused
            } else {
                SentTwice::Runs
            })
            // the form lists them, so no notification tells them again
            .on_error(|_: &mut Invoices, cx| cx.add(&FORM))
            .handle(FORM),
            issued: Container::new(double_submit_view::Issued {
                none: Container::empty().visible_when(|invoices: &Invoices| invoices.issued.is_empty()),
                table: Container::new(double_submit_view::issued::Table {
                    invoices: ListView::new(Invoices::numbers, |number: usize| {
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
            .handle(ISSUED),
        })
    }
}
