//! The panels, `/panels`.

use bails::{
    Args, Border, Button, Children, Component, ComponentExt, Container, Form, Handle, Label, Link, Page, PageContext,
    Result, Text, TextArea, WithChildren, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text};

/// The card of a contact: two are on the page, and a card's links mean their own, the nearest.
const CARD: Handle = Handle::new();
const ORDER: Handle = Handle::new();
const NOTES: Handle = Handle::new();
const BAG: Handle = Handle::new();

#[template("panels.html")]
struct PanelsView;

#[template("contact_card.html")]
struct ContactCard;

#[template("titled_box.html")]
struct TitledBox;

/// A contact a card shows.
pub struct Contact {
    pub name: &'static str,
    pub role: &'static str,
    pub email: &'static str,
}

pub const CONTACTS: [Contact; 2] = [
    Contact {
        name: "Ada Lovelace",
        role: "panels-role-analyst",
        email: "ada@example.com",
    },
    Contact {
        name: "Grace Hopper",
        role: "panels-role-admiral",
        email: "grace@example.com",
    },
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Panels {
    pub frame: Frame,
    pub favourites: [bool; 2],
    pub calls: [u32; 2],
    pub note: String,
    pub editing: bool,
    pub discount: bool,
    pub folded: bool,
    pub bag: u32,
}

impl Framed for Panels {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The panels' page.
pub struct PanelsPage;

impl Page for PanelsPage {
    type Params = ();
    type State = Panels;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Panels> {
        Ok(Panels {
            frame: Frame::of(cx),
            note: text("panels-note-sample"),
            ..Panels::default()
        })
    }

    fn build(panels: &Panels) -> Box<dyn Component<Panels>> {
        Box::new(PanelsView {
            layout: demo(panels.frame.notifications, Demo::shown_by("panels.rs")),
            ada: card(0),
            grace: card(1),
            notes: Container::new(panels_view::Notes {
                note: note(panels.editing),
            })
            .handle(NOTES),
            order: Container::new(panels_view::Order {
                total: Label::text("panels-total", |panels: &Panels| {
                    Args::new().with("amount", if panels.discount { 90 } else { 100 })
                }),
                discount: Label::text("panels-discount", |_: &Panels| Args::new().with("percent", 10))
                    .visible_when(|panels: &Panels| panels.discount),
                apply: Link::new(|panels: &mut Panels, cx| {
                    panels.discount = !panels.discount;
                    cx.add(&ORDER);
                })
                .with_children(panels_view::order::Apply {
                    apply_text: Label::new(|panels: &Panels| {
                        Text::new(if panels.discount {
                            "panels-discount-remove"
                        } else {
                            "panels-discount-apply"
                        })
                    }),
                }),
            })
            .handle(ORDER),
            bag: titled_box(
                "panels-bag-title",
                panels_view::Bag {
                    items: Label::text("panels-bag-items", |panels: &Panels| {
                        Args::new().with("count", panels.bag)
                    }),
                    put: Link::new(|panels: &mut Panels, cx| {
                        panels.bag = panels.bag.saturating_add(1);
                        cx.add(&BAG);
                    }),
                },
            ),
        })
    }
}

/// A box with a title around `children`, the components of the markup the page writes inside it, which the title folds.
fn titled_box<C: Children<Panels>>(
    title: &'static str,
    children: C,
) -> impl Component<Panels> + WithChildren<Children = C> {
    Border::new(TitledBox {
        fold: Link::new(|panels: &mut Panels, cx| {
            panels.folded = !panels.folded;
            cx.add(&BAG);
        })
        .with_children(titled_box::Fold {
            title: Label::new(move |_: &Panels| Text::new(title)),
        })
        .set_attribute(
            "aria-expanded",
            |panels: &Panels| if panels.folded { "false" } else { "true" },
        ),
    })
    .with_children(children)
    .body_visible_when(|panels: &Panels| !panels.folded)
    .handle(BAG)
}

/// The card of the contact at `index`, a panel of its own template, with its own state in the page's.
fn card(index: usize) -> impl Component<Panels> {
    let contact = &CONTACTS[index];
    ContactCard {
        name: Label::new(move |_: &Panels| contact.name),
        role: Label::new(move |_: &Panels| Text::new(contact.role)),
        email: Label::new(move |_: &Panels| contact.email),
        calls: Label::text("card-calls", move |panels: &Panels| {
            Args::new().with("count", panels.calls[index])
        }),
        call: Link::new(move |panels: &mut Panels, cx| {
            panels.calls[index] = panels.calls[index].saturating_add(1);
            cx.add(&CARD);
        }),
        favourite: Link::new(move |panels: &mut Panels, cx| {
            panels.favourites[index] = !panels.favourites[index];
            cx.add(&CARD);
        })
        .set_attribute(
            "aria-pressed",
            move |panels: &Panels| {
                if panels.favourites[index] { "true" } else { "false" }
            },
        ),
    }
    .handle(CARD)
}

/// The note, read or edited: one of two fragments of the page's template, chosen by the state.
fn note(editing: bool) -> Box<dyn Component<Panels>> {
    if editing {
        Box::new(panels_view::Editing {
            edit_form: Form::new(panels_view::editing::EditForm {
                text: TextArea::new(bails::lens!(Panels => note)).max_length(500),
                done: Button::new(|panels: &mut Panels, cx| {
                    panels.editing = false;
                    cx.add(&NOTES);
                }),
            }),
        })
    } else {
        Box::new(panels_view::Reading {
            shown: Label::new(|panels: &Panels| panels.note.clone()),
            edit: Link::new(|panels: &mut Panels, cx| {
                panels.editing = true;
                cx.add(&NOTES);
            }),
        })
    }
}
