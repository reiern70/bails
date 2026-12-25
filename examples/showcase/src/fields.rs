//! More fields of a form, and the label edited in place, `/fields`.

use bails::form::{ChoiceGroup, Mask, OptionalChoice, Range, ValidationError};
use bails::{
    Args, Button, Check, CheckGroup, CheckGroupSelector, Component, ComponentExt, Container, DropDownChoice,
    EditableLabel, FieldPanel, Form, Handle, Label, ListChoice, ListMultipleChoice, ListView, Page, PageContext, Radio,
    RadioGroup, Result, Text, TextArea, TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text, text_with};
use crate::names;

const FORM: Handle = Handle::new();
const SAVED: Handle = Handle::new();
const HELD: Handle = Handle::new();

#[template("fields.html")]
struct FieldsView;

#[template("fields_budget.html")]
struct BudgetView;

/// The countries to go to, those of a continent together.
pub const DESTINATIONS: [(&str, &str); 8] = [
    ("ES", "europe"),
    ("IT", "europe"),
    ("PT", "europe"),
    ("CR", "america"),
    ("MX", "america"),
    ("PA", "america"),
    ("JP", "asia"),
    ("TH", "asia"),
];

pub const SEATS: [&str; 3] = ["window", "middle", "aisle"];

pub const MEALS: [&str; 4] = ["breakfast", "lunch", "dinner", "snack"];

pub const CURRENCIES: [&str; 3] = ["EUR", "USD", "GBP"];

/// The flights: their number, when they leave, and whether they have seats left.
pub const FLIGHTS: [(u32, &str, bool); 3] = [(101, "08:15", true), (202, "13:40", true), (303, "21:05", false)];

/// The extras and what each costs, in euros.
pub const EXTRAS: [(&str, u32); 3] = [("luggage", 35), ("insurance", 20), ("lounge", 45)];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Budget {
    pub amount: u32,
    pub currency: String,
}

/// What the fields of a budget write into.
#[derive(Clone, Default)]
struct BudgetParts {
    amount: Option<u32>,
    currency: String,
}

/// What the form edits.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Trip {
    pub destination: Option<String>,
    pub phone: String,
    pub budget: Budget,
    pub seat: String,
    pub meals: Vec<String>,
    pub flight: Option<u32>,
    pub extras: Vec<String>,
}

impl Trip {
    fn sample() -> Trip {
        Trip {
            destination: None,
            phone: "5551234567".into(),
            budget: Budget {
                amount: 900,
                currency: "EUR".into(),
            },
            seat: "window".into(),
            meals: vec!["breakfast".into()],
            flight: Some(101),
            extras: vec!["luggage".into()],
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Fields {
    pub frame: Frame,
    pub title: String,
    pub title_open: bool,
    pub notes: String,
    pub notes_open: bool,
    pub trip: Trip,
    pub saved: Option<Trip>,
}

impl Framed for Fields {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Fields {
    fn told(&self, tell: impl Fn(&Trip) -> String) -> String {
        self.saved.as_ref().map(tell).unwrap_or_default()
    }
}

fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn or_none(value: String) -> String {
    if value.is_empty() { text("fields-none") } else { value }
}

/// The texts `<prefix>-<value>` of `values`, one after the other.
fn listed(prefix: &str, values: &[String]) -> String {
    let texts: Vec<String> = values.iter().map(|value| text(&format!("{prefix}-{value}"))).collect();
    or_none(texts.join(", "))
}

fn continent(country: &str) -> Option<ChoiceGroup> {
    DESTINATIONS
        .iter()
        .find(|(code, _)| *code == country)
        .map(|(_, continent)| ChoiceGroup::new(Text::new(format!("fields-continent-{continent}"))))
}

fn flight(number: u32) -> Option<&'static (u32, &'static str, bool)> {
    FLIGHTS.iter().find(|(known, ..)| *known == number)
}

fn extra_price(extra: &str) -> u32 {
    EXTRAS
        .iter()
        .find(|(known, _)| *known == extra)
        .map_or(0, |(_, price)| *price)
}

fn budget_text(amount: u32, currency: &str) -> String {
    text_with(
        "fields-budget-value",
        &Args::new().with("amount", amount).with("currency", currency),
    )
}

/// The page of the fields.
pub struct FieldsPage;

impl Page for FieldsPage {
    type Params = ();
    type State = Fields;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Fields> {
        Ok(Fields {
            frame: Frame::of(cx),
            title: text("fields-title-sample"),
            trip: Trip::sample(),
            ..Fields::default()
        })
    }

    fn build(fields: &Fields) -> Box<dyn Component<Fields>> {
        Box::new(FieldsView {
            layout: demo(fields.frame.notifications, Demo::shown_by("fields.rs")),
            title: EditableLabel::new(
                bails::lens!(Fields => title_open),
                |fields: &Fields| fields.title.clone(),
                TextField::new(bails::lens!(Fields => title)).max_length(60).required(),
            )
            .on_save(|_, cx| cx.add(&HELD))
            .on_error(|_, cx| cx.add(&NOTIFICATIONS)),
            notes: EditableLabel::new(
                bails::lens!(Fields => notes_open),
                |fields: &Fields| fields.notes.clone(),
                TextArea::new(bails::lens!(Fields => notes)).max_length(300),
            )
            .empty_text(|_: &Fields| Text::new("fields-notes-empty"))
            .on_save(|_, cx| cx.add(&HELD))
            .on_error(|_, cx| cx.add(&NOTIFICATIONS)),
            held: Container::new(fields_view::Held {
                held_title: Label::new(|fields: &Fields| fields.title.clone()),
                held_notes: Label::new(|fields: &Fields| or_none(fields.notes.clone())),
            })
            .handle(HELD),
            form: Form::new(fields_view::Form {
                destination: OptionalChoice::new(bails::lens!(Fields => trip.destination), |_: &Fields| {
                    DESTINATIONS.map(|(code, _)| code.to_owned()).to_vec()
                })
                .renderer((|code: &String| code.clone(), |code: &String| names::country(code)))
                .groups(|code: &String| continent(code)),
                phone: TextField::new(bails::lens!(Fields => trip.phone))
                    .converter(Mask::new("(###) ###-####").expect("the mask of phone numbers")),
                budget: FieldPanel::new(
                    bails::lens!(Fields => trip.budget),
                    BudgetView {
                        amount: TextField::new(bails::lens!(BudgetParts => amount))
                            .validator(Range::between(100, 9999)),
                        currency: DropDownChoice::new(bails::lens!(BudgetParts => currency), |_: &BudgetParts| {
                            owned(&CURRENCIES)
                        }),
                    },
                    |budget: &Budget| BudgetParts {
                        amount: Some(budget.amount),
                        currency: budget.currency.clone(),
                    },
                    |parts: BudgetParts| {
                        Ok(Budget {
                            amount: parts.amount.ok_or_else(|| ValidationError::new("required"))?,
                            currency: parts.currency,
                        })
                    },
                ),
                seat: ListChoice::new(bails::lens!(Fields => trip.seat), |_: &Fields| owned(&SEATS))
                    .renderer((
                        |seat: &String| seat.clone(),
                        |seat: &String| text(&format!("fields-seat-{seat}")),
                    ))
                    .rows(4)
                    .required(),
                meals: ListMultipleChoice::new(bails::lens!(Fields => trip.meals), |_: &Fields| owned(&MEALS))
                    .renderer((
                        |meal: &String| meal.clone(),
                        |meal: &String| text(&format!("fields-meal-{meal}")),
                    ))
                    .rows(4),
                flight: RadioGroup::new(
                    bails::lens!(Fields => trip.flight),
                    fields_view::form::Flight {
                        flights: ListView::new(
                            |_: &Fields| FLIGHTS.map(|(number, ..)| number).to_vec(),
                            |number: u32| fields_view::form::flight::Flights {
                                pick: Radio::new(Some(number))
                                    .enabled_when(move |_: &Fields| flight(number).is_some_and(|(.., free)| *free)),
                                number: Label::new(move |_: &Fields| format!("BW {number}")),
                                leaves: Label::new(move |_: &Fields| {
                                    flight(number).map_or("", |(_, leaves, _)| *leaves).to_owned()
                                }),
                                full: Container::empty()
                                    .visible_when(move |_: &Fields| flight(number).is_some_and(|(.., free)| !free)),
                            },
                        ),
                    },
                )
                .required(),
                extras: CheckGroup::new(
                    bails::lens!(Fields => trip.extras),
                    fields_view::form::Extras {
                        all: CheckGroupSelector::new(),
                        offers: ListView::new(
                            |_: &Fields| EXTRAS.map(|(extra, _)| extra.to_owned()).to_vec(),
                            |extra: String| {
                                let price = extra_price(&extra);
                                fields_view::form::extras::Offers {
                                    pick: Check::new(extra.clone()),
                                    extra: Label::new(move |_: &Fields| Text::new(format!("fields-extra-{extra}"))),
                                    price: Label::new(move |_: &Fields| budget_text(price, "EUR")),
                                }
                            },
                        ),
                    },
                ),
                save: Button::new(|fields: &mut Fields, cx| {
                    fields.saved = Some(fields.trip.clone());
                    cx.add(&FORM);
                    cx.add(&SAVED);
                }),
                reset: Button::new(|fields: &mut Fields, cx| {
                    fields.trip = Trip::sample();
                    fields.saved = None;
                    cx.add(&FORM);
                    cx.add(&SAVED);
                })
                .skip_validation(),
            })
            .on_error(|_: &mut Fields, cx| {
                cx.add(&FORM);
                cx.add(&NOTIFICATIONS);
            })
            .handle(FORM),
            saved: Container::new(fields_view::Saved {
                nothing: Container::empty().visible_when(|fields: &Fields| fields.saved.is_none()),
                values: Container::new(fields_view::saved::Values {
                    saved_destination: Label::new(|fields: &Fields| {
                        fields.told(|trip| or_none(trip.destination.as_deref().map(names::country).unwrap_or_default()))
                    }),
                    saved_phone: Label::new(|fields: &Fields| fields.told(|trip| or_none(trip.phone.clone()))),
                    saved_budget: Label::new(|fields: &Fields| {
                        fields.told(|trip| budget_text(trip.budget.amount, &trip.budget.currency))
                    }),
                    saved_seat: Label::new(|fields: &Fields| {
                        fields.told(|trip| text(&format!("fields-seat-{}", trip.seat)))
                    }),
                    saved_meals: Label::new(|fields: &Fields| fields.told(|trip| listed("fields-meal", &trip.meals))),
                    saved_flight: Label::new(|fields: &Fields| {
                        fields.told(|trip| trip.flight.map(|number| format!("BW {number}")).unwrap_or_default())
                    }),
                    saved_extras: Label::new(|fields: &Fields| {
                        fields.told(|trip| listed("fields-extra", &trip.extras))
                    }),
                })
                .visible_when(|fields: &Fields| fields.saved.is_some()),
            })
            .handle(SAVED),
        })
    }
}
