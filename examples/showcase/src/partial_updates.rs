//! The partial updates, `/partial-updates`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::ajax::Timer;
use bails::{
    Args, Component, ComponentExt, Container, DropDownChoice, Form, Handle, Label, Link, ListView, Page, PageContext,
    Result, Text, TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

const VARIANT: Handle = Handle::new();
const PRICE: Handle = Handle::new();
const ECHO: Handle = Handle::new();
const CLOCK: Handle = Handle::new();
const CLOCK_SWITCH: Handle = Handle::new();
const CART: Handle = Handle::new();
const LAST_ADDED: Handle = Handle::new();
const DETAILS: Handle = Handle::new();
const DETAILS_SWITCH: Handle = Handle::new();

#[template("partial_updates.html")]
struct PartialUpdatesView;

/// A product, its variants and its price in euros.
pub struct Product {
    pub id: &'static str,
    pub variants: &'static [&'static str],
    pub price: u32,
}

pub const PRODUCTS: [Product; 3] = [
    Product {
        id: "shirt",
        variants: &["S", "M", "L", "XL"],
        price: 20,
    },
    Product {
        id: "shoes",
        variants: &["38", "39", "40", "41", "42", "43", "44", "45"],
        price: 60,
    },
    Product {
        id: "hat",
        variants: &["one-size"],
        price: 15,
    },
];

fn product(id: &str) -> &'static Product {
    PRODUCTS.iter().find(|product| product.id == id).unwrap_or(&PRODUCTS[0])
}

fn variant_name(variant: &str) -> String {
    if variant == "one-size" {
        text("updates-one-size")
    } else {
        variant.to_owned()
    }
}

/// The time of day in UTC, `14:30:05`.
fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        % 86_400;
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// What the add links announce: a product put into the cart.
pub struct Added(pub &'static str);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Updates {
    pub frame: Frame,
    pub product: String,
    pub variant: String,
    pub typed: String,
    pub running: bool,
    pub ticks: u32,
    pub in_cart: u32,
    pub last_added: Option<String>,
    pub details: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Updates {
            frame: Frame::default(),
            product: "shirt".into(),
            variant: "M".into(),
            typed: String::new(),
            running: true,
            ticks: 0,
            in_cart: 0,
            last_added: None,
            details: false,
        }
    }
}

impl Framed for Updates {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The partial updates' page.
pub struct PartialUpdatesPage;

impl Page for PartialUpdatesPage {
    type Params = ();
    type State = Updates;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Updates> {
        Ok(Updates {
            frame: Frame::of(cx),
            ..Updates::default()
        })
    }

    fn build(updates: &Updates) -> Box<dyn Component<Updates>> {
        Box::new(PartialUpdatesView {
            layout: demo(updates.frame.notifications, Demo::shown_by("partial_updates.rs")),
            choice: Form::new(partial_updates_view::Choice {
                product: DropDownChoice::new(bails::lens!(Updates => product), |_: &Updates| {
                    PRODUCTS.iter().map(|product| product.id.to_owned()).collect::<Vec<_>>()
                })
                .renderer((
                    |id: &String| id.clone(),
                    |id: &String| text(&format!("updates-product-{id}")),
                ))
                .required()
                .on_update("change", |updates: &mut Updates, cx| {
                    let variants = product(&updates.product).variants;
                    if !variants.contains(&updates.variant.as_str()) {
                        updates.variant = variants[0].to_owned();
                    }
                    cx.add(&VARIANT);
                    cx.add(&PRICE);
                }),
                variant: DropDownChoice::new(bails::lens!(Updates => variant), |updates: &Updates| {
                    product(&updates.product)
                        .variants
                        .iter()
                        .map(|variant| (*variant).to_owned())
                        .collect::<Vec<_>>()
                })
                .renderer((
                    |variant: &String| variant.clone(),
                    |variant: &String| variant_name(variant),
                ))
                .required()
                .handle(VARIANT)
                .on_update("change", |_: &mut Updates, cx| cx.add(&PRICE)),
            }),
            price: Label::text("updates-price", |updates: &Updates| {
                Args::new()
                    .with("product", text(&format!("updates-product-{}", updates.product)))
                    .with("variant", variant_name(&updates.variant))
                    .with("price", product(&updates.product).price)
            })
            .handle(PRICE),
            echo_form: Form::new(partial_updates_view::EchoForm {
                typed: TextField::new(bails::lens!(Updates => typed))
                    .max_length(200)
                    .on_change(|_: &mut Updates, cx| cx.add(&ECHO)),
            }),
            echo: Container::new(partial_updates_view::Echo {
                shouted: Label::new(|updates: &Updates| updates.typed.to_uppercase()),
                letters: Label::text("updates-letters", |updates: &Updates| {
                    Args::new().with("count", updates.typed.chars().count())
                }),
            })
            .handle(ECHO),
            clock: Container::new(partial_updates_view::Clock {
                time: Label::new(|_: &Updates| now()),
                ticks: Label::text("updates-ticks", |updates: &Updates| {
                    Args::new().with("count", updates.ticks)
                }),
            })
            .handle(CLOCK)
            .on_timer(
                Timer::every(Duration::from_secs(1)).when(|updates: &Updates| updates.running),
                |updates: &mut Updates, cx| {
                    updates.ticks = updates.ticks.saturating_add(1);
                    cx.add(&CLOCK);
                },
            ),
            clock_switch: Link::new(|updates: &mut Updates, cx| {
                updates.running = !updates.running;
                cx.add(&CLOCK);
                cx.add(&CLOCK_SWITCH);
            })
            .with_children(partial_updates_view::ClockSwitch {
                clock_switch_text: Label::new(|updates: &Updates| {
                    Text::new(if updates.running {
                        "updates-stop"
                    } else {
                        "updates-start"
                    })
                }),
            })
            .handle(CLOCK_SWITCH),
            shop: ListView::new(
                |_: &Updates| PRODUCTS.iter().map(|product| product.id).collect::<Vec<_>>(),
                |id: &'static str| partial_updates_view::Shop {
                    shop_name: Label::new(move |_: &Updates| text(&format!("updates-product-{id}"))),
                    add: Link::new(move |_: &mut Updates, cx| cx.announce(Added(id))),
                },
            ),
            cart: Label::text("updates-cart", |updates: &Updates| {
                Args::new().with("count", updates.in_cart)
            })
            .handle(CART)
            .on_announce(|_: &Added, updates: &mut Updates, cx| {
                updates.in_cart = updates.in_cart.saturating_add(1);
                cx.add(&CART);
            }),
            last_added: Label::new(|updates: &Updates| {
                updates
                    .last_added
                    .as_deref()
                    .map(|id| {
                        text_with(
                            "updates-last-added",
                            &Args::new().with("product", text(&format!("updates-product-{id}"))),
                        )
                    })
                    .unwrap_or_default()
            })
            .handle(LAST_ADDED)
            .on_announce(|added: &Added, updates: &mut Updates, cx| {
                updates.last_added = Some(added.0.to_owned());
                cx.add(&LAST_ADDED);
            }),
            details_switch: Link::new(|updates: &mut Updates, cx| {
                updates.details = !updates.details;
                cx.add(&DETAILS);
                cx.add(&DETAILS_SWITCH);
            })
            .with_children(partial_updates_view::DetailsSwitch {
                details_switch_text: Label::new(|updates: &Updates| {
                    Text::new(if updates.details {
                        "updates-details-hide"
                    } else {
                        "updates-details-show"
                    })
                }),
            })
            .handle(DETAILS_SWITCH),
            details: Container::empty()
                .visible_when(|updates: &Updates| updates.details)
                .with_placeholder()
                .handle(DETAILS),
        })
    }
}
