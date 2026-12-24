//! Buttons, `/buttons`: antilia-widgets' Button in its four variants and three sizes, with a text, an icon and a text,
//! or an icon alone, each telling via Ajax that it was clicked; the icons inline SVG or Font Awesome's font; disabled
//! buttons; and a link drawn as a button.

use antilia_widgets::{
    Button, ButtonOptions, ButtonSize, ButtonVariant, Dropdown, Icon, Scrollbar, ScrollbarAxis, font_awesome,
};
use bails::{
    Args, Component, ComponentExt, Container, Form, Handle, Label, ListView, Page, PageContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::tree_grid::FontAwesomeStyle;

const CLICKED: Handle = Handle::new();
const MATRIX: Handle = Handle::new();
const DISABLED: Handle = Handle::new();

#[template("buttons.html")]
struct ButtonsView;

/// The variants, each with its icon in both sets and the key of its buttons' text.
const VARIANTS: [(&str, ButtonVariant, Icon, &str, &str); 4] = [
    (
        "primary",
        ButtonVariant::Primary,
        font_awesome::FLOPPY_DISK,
        "fa-solid fa-floppy-disk",
        "save",
    ),
    (
        "secondary",
        ButtonVariant::Secondary,
        font_awesome::ARROWS_ROTATE,
        "fa-solid fa-arrows-rotate",
        "refresh",
    ),
    (
        "ghost",
        ButtonVariant::Ghost,
        font_awesome::GEAR,
        "fa-solid fa-gear",
        "settings",
    ),
    (
        "danger",
        ButtonVariant::Danger,
        font_awesome::TRASH_CAN,
        "fa-solid fa-trash-can",
        "delete",
    ),
];

const SIZES: [(&str, ButtonSize); 3] = [
    ("small", ButtonSize::Small),
    ("medium", ButtonSize::Medium),
    ("large", ButtonSize::Large),
];

/// The sets of icons the drop-down chooses among.
const ICON_SETS: [&str; 2] = ["svg", "font"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Buttons {
    pub frame: Frame,
    /// The set of the buttons' icons, `svg` or `font`.
    pub icons: String,
    /// The variant, the size and the text of the button clicked last.
    pub clicked: Option<(String, String, String)>,
}

impl Framed for Buttons {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

fn variant(key: &str) -> (&'static str, ButtonVariant, Icon, &'static str, &'static str) {
    VARIANTS
        .into_iter()
        .find(|(own, ..)| *own == key)
        .unwrap_or(VARIANTS[0])
}

fn size(key: &str) -> ButtonSize {
    SIZES
        .into_iter()
        .find(|(own, _)| *own == key)
        .map_or(ButtonSize::Medium, |(_, size)| size)
}

/// How a button of the matrix shows.
#[derive(Clone, Copy)]
enum Shows {
    Text,
    IconAndText,
    Icon,
}

/// A button of `variant` in `size`, telling via Ajax that it was clicked; disabled when `enabled` is not.
fn button(variant_key: &'static str, size_key: &'static str, shows: Shows, enabled: bool) -> impl Component<Buttons> {
    Button::new(move |buttons: &Buttons| {
        let (_, variant, svg, font, label) = variant(variant_key);
        let mut options = ButtonOptions::new(text(&format!("buttons-{label}")))
            .variant(variant)
            .size(size(size_key));
        if !matches!(shows, Shows::Text) {
            options = options.icon(if buttons.icons == "font" { Icon::font(font) } else { svg });
        }
        if matches!(shows, Shows::Icon) {
            options = options.icon_only();
        }
        options
    })
    .on("click", move |buttons: &mut Buttons, cx| {
        buttons.clicked = Some((
            variant_key.to_owned(),
            size_key.to_owned(),
            variant(variant_key).4.to_owned(),
        ));
        cx.add(&CLICKED);
    })
    .enabled_when(move |_: &Buttons| enabled)
}

/// The buttons' page.
pub struct ButtonsPage;

impl Page for ButtonsPage {
    type Params = ();
    type State = Buttons;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Buttons> {
        Ok(Buttons {
            frame: Frame::of(cx),
            icons: ICON_SETS[0].to_owned(),
            ..Buttons::default()
        })
    }

    fn build(buttons: &Buttons) -> Box<dyn Component<Buttons>> {
        Box::new(ButtonsView {
            layout: demo(buttons.frame.notifications, Demo::shown_by("buttons.rs")),
            font_awesome: FontAwesomeStyle,
            options: Form::new(buttons_view::Options {
                icons: Dropdown::new(bails::lens!(Buttons => icons), |_: &Buttons| {
                    ICON_SETS.map(str::to_owned).to_vec()
                })
                .renderer((
                    |set: &String| set.clone(),
                    |set: &String| text(&format!("buttons-icons-{set}")),
                ))
                .required()
                .on_update("change", |_: &mut Buttons, cx| {
                    cx.add(&MATRIX);
                    cx.add(&DISABLED);
                }),
            }),
            clicked: Label::new(|buttons: &Buttons| match &buttons.clicked {
                Some((variant, size, label)) => text_with(
                    "buttons-clicked",
                    &Args::new()
                        .with("variant", text(&format!("buttons-variant-{variant}")))
                        .with("size", text(&format!("buttons-size-{size}")))
                        .with("text", text(&format!("buttons-{label}"))),
                ),
                None => text("buttons-clicked-none"),
            })
            .handle(CLICKED),
            matrix: Scrollbar::new(Container::new(buttons_view::Matrix {
                sizes: ListView::new(
                    |_: &Buttons| SIZES.map(|(key, _)| key).to_vec(),
                    |key: &'static str| buttons_view::matrix::Sizes {
                        size: Label::new(move |_: &Buttons| text(&format!("buttons-size-{key}"))),
                    },
                ),
                variants: ListView::new(
                    |_: &Buttons| VARIANTS.map(|(key, ..)| key).to_vec(),
                    |variant_key: &'static str| buttons_view::matrix::Variants {
                        variant: Label::new(move |_: &Buttons| text(&format!("buttons-variant-{variant_key}"))),
                        cells: ListView::new(
                            |_: &Buttons| SIZES.map(|(key, _)| key).to_vec(),
                            move |size_key: &'static str| buttons_view::matrix::variants::Cells {
                                text: button(variant_key, size_key, Shows::Text, true),
                                icon_text: button(variant_key, size_key, Shows::IconAndText, true),
                                icon: button(variant_key, size_key, Shows::Icon, true),
                            },
                        ),
                    },
                ),
            }))
            .axis(ScrollbarAxis::X)
            .handle(MATRIX),
            disabled: Container::new(buttons_view::Disabled {
                each: ListView::new(
                    |_: &Buttons| VARIANTS.map(|(key, ..)| key).to_vec(),
                    |variant_key: &'static str| buttons_view::disabled::Each {
                        button: button(variant_key, "medium", Shows::IconAndText, false),
                    },
                ),
            })
            .handle(DISABLED),
            link: Button::new(|_: &Buttons| {
                ButtonOptions::new(text("buttons-as-link-text"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Small)
            }),
        })
    }
}
