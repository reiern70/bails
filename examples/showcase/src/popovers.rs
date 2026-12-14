//! Popovers, `/popovers`: a bubble opened by the server at the button clicked, on each side of a target in the design
//! and the variant chosen; one whose facts the server renders as it opens; one holding a form that renames the
//! project; and help on the fields of a form.

use std::time::{SystemTime, UNIX_EPOCH};

use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, ButtonSize, ButtonVariant, Icon, Popover, PopoverDesign, PopoverOptions,
    PopoverPlacement, PopoverState, PopoverVariant,
};
use bails::{
    Args, Button, Component, ComponentExt, Container, DropDownChoice, Form, Label, ListView, Page, PageContext, Result,
    TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::icons;

#[template("popovers.html")]
struct PopoversView;

/// The buttons around the target, in the order of the compass, the one in the middle last.
const PLACEMENTS: [PopoverPlacement; 13] = [
    PopoverPlacement::TopLeft,
    PopoverPlacement::TopCenter,
    PopoverPlacement::TopRight,
    PopoverPlacement::RightTop,
    PopoverPlacement::RightCenter,
    PopoverPlacement::RightBottom,
    PopoverPlacement::BottomRight,
    PopoverPlacement::BottomCenter,
    PopoverPlacement::BottomLeft,
    PopoverPlacement::LeftBottom,
    PopoverPlacement::LeftCenter,
    PopoverPlacement::LeftTop,
    PopoverPlacement::Auto,
];

const DESIGNS: [(&str, PopoverDesign); 9] = [
    ("card", PopoverDesign::Card),
    ("solid", PopoverDesign::Solid),
    ("outline", PopoverDesign::Outline),
    ("glass", PopoverDesign::Glass),
    ("inverse", PopoverDesign::Inverse),
    ("callout", PopoverDesign::Callout),
    ("aurora", PopoverDesign::Aurora),
    ("comic", PopoverDesign::Comic),
    ("neon", PopoverDesign::Neon),
];

const VARIANTS: [(&str, PopoverVariant); 5] = [
    ("default", PopoverVariant::Default),
    ("info", PopoverVariant::Info),
    ("success", PopoverVariant::Success),
    ("warning", PopoverVariant::Warning),
    ("error", PopoverVariant::Error),
];

/// The fields of the form with help, by the key of their texts.
const FIELDS: [&str; 3] = ["username", "password", "code"];

/// The longest name of the project.
const NAME_LENGTH: usize = 60;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Popovers {
    pub frame: Frame,
    pub placed: PopoverState,
    pub placement: PopoverPlacement,
    pub design: String,
    pub variant: String,
    pub status: PopoverState,
    /// How many times the status opened.
    pub asked: u32,
    pub rename: PopoverState,
    pub project: String,
    pub name: String,
    pub name_missing: bool,
    pub help: PopoverState,
    pub field: String,
}

impl Framed for Popovers {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

fn design(key: &str) -> PopoverDesign {
    DESIGNS
        .into_iter()
        .find(|(own, _)| *own == key)
        .map_or(PopoverDesign::Card, |(_, design)| design)
}

fn variant(key: &str) -> PopoverVariant {
    VARIANTS
        .into_iter()
        .find(|(own, _)| *own == key)
        .map_or(PopoverVariant::Default, |(_, variant)| variant)
}

fn placement_name(placement: PopoverPlacement) -> String {
    text(&format!("popovers-placement-{}", placement.name()))
}

/// Opens the popover of `state` at `path` pointing at `trigger`, or closes it when it points there already.
fn toggle(state: &mut PopoverState, cx: &mut bails::EventContext<'_>, path: &str, trigger: String) {
    if state.trigger() == Some(trigger.as_str()) {
        state.close(cx, path);
    } else {
        state.open(cx, path, trigger);
    }
}

fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        % 86_400;
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// The popovers' page.
pub struct PopoversPage;

impl Page for PopoversPage {
    type Params = ();
    type State = Popovers;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Popovers> {
        Ok(Popovers {
            frame: Frame::of(cx),
            design: DESIGNS[0].0.to_owned(),
            variant: VARIANTS[0].0.to_owned(),
            project: "Bails".to_owned(),
            ..Popovers::default()
        })
    }

    fn build(popovers: &Popovers) -> Box<dyn Component<Popovers>> {
        Box::new(PopoversView {
            layout: demo(popovers.frame.notifications, Demo::shown_by("popovers.rs")),
            controls: Form::new(popovers_view::Controls {
                design: DropDownChoice::new(bails::lens!(Popovers => design), |_: &Popovers| {
                    DESIGNS.map(|(key, _)| key.to_owned()).to_vec()
                })
                .renderer((
                    |key: &String| key.clone(),
                    |key: &String| text(&format!("popovers-design-{key}")),
                ))
                .required()
                .on_update("change", |_: &mut Popovers, cx| cx.add("placed")),
                variant: DropDownChoice::new(bails::lens!(Popovers => variant), |_: &Popovers| {
                    VARIANTS.map(|(key, _)| key.to_owned()).to_vec()
                })
                .renderer((
                    |key: &String| key.clone(),
                    |key: &String| text(&format!("popovers-variant-{key}")),
                ))
                .required()
                .on_update("change", |_: &mut Popovers, cx| cx.add("placed")),
            }),
            placements: ListView::new(
                |_: &Popovers| PLACEMENTS.map(PopoverPlacement::name).to_vec(),
                |key: &'static str| {
                    let placement = PLACEMENTS
                        .into_iter()
                        .find(|placement| placement.name() == key)
                        .unwrap_or_default();
                    popovers_view::Placements {
                        button: WidgetButton::new(move |_: &Popovers| {
                            ButtonOptions::new(placement_name(placement))
                                .variant(ButtonVariant::Secondary)
                                .size(ButtonSize::Small)
                        })
                        .append_attribute(
                            "class",
                            move |_: &Popovers| format!("popovers-demo__place popovers-demo__place--{key}"),
                            " ",
                        )
                        .with_markup_id()
                        .on("click", move |popovers: &mut Popovers, cx| {
                            popovers.placement = placement;
                            let trigger = format!("bails-placements:{key}:button");
                            toggle(&mut popovers.placed, cx, "placed", trigger);
                        }),
                    }
                },
            ),
            placed: Popover::new(bails::lens!(Popovers => placed), |popovers: &Popovers| {
                PopoverOptions::new()
                    .title(placement_name(popovers.placement))
                    .text(text_with(
                        "popovers-placement-text",
                        &Args::new().with("placement", placement_name(popovers.placement).to_lowercase()),
                    ))
                    .placement(popovers.placement)
                    .design(design(&popovers.design))
                    .variant(variant(&popovers.variant))
            })
            .with_markup_id(),
            ask: WidgetButton::new(|_: &Popovers| {
                ButtonOptions::new(text("popovers-ask")).icon(Icon::svg(icons::INFO))
            })
            .with_markup_id()
            .on("click", |popovers: &mut Popovers, cx| {
                if !popovers.status.is_open() {
                    popovers.asked = popovers.asked.saturating_add(1);
                }
                toggle(&mut popovers.status, cx, "status", "bails-ask".to_owned());
            }),
            status: Popover::new(bails::lens!(Popovers => status), |_: &Popovers| {
                PopoverOptions::new()
                    .title(text("popovers-status-title"))
                    .placement(PopoverPlacement::BottomLeft)
                    .variant(PopoverVariant::Info)
            })
            .with_children(popovers_view::Status {
                time: Label::new(|_: &Popovers| now()),
                version: Label::new(|_: &Popovers| env!("CARGO_PKG_VERSION").to_owned()),
                language: Label::new(|_: &Popovers| {
                    bails::current::language()
                        .map(|language| language.to_string())
                        .unwrap_or_default()
                }),
                opened: Label::text("popovers-opened", |popovers: &Popovers| {
                    Args::new().with("count", popovers.asked)
                }),
            })
            .with_markup_id(),
            project: Label::new(|popovers: &Popovers| popovers.project.clone()).with_markup_id(),
            rename_open: WidgetButton::new(|_: &Popovers| {
                ButtonOptions::new(text("popovers-rename"))
                    .icon(Icon::svg(icons::GEAR))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Small)
                    .icon_only()
            })
            .with_markup_id()
            .on("click", |popovers: &mut Popovers, cx| {
                popovers.name = popovers.project.clone();
                popovers.name_missing = false;
                toggle(&mut popovers.rename, cx, "rename", "bails-rename_open".to_owned());
            }),
            rename: Popover::new(bails::lens!(Popovers => rename), |_: &Popovers| {
                PopoverOptions::new()
                    .title(text("popovers-rename"))
                    .placement(PopoverPlacement::BottomLeft)
            })
            .with_children(popovers_view::Rename {
                rename_form: Form::new(popovers_view::rename::RenameForm {
                    name: TextField::new(bails::lens!(Popovers => name)).max_length(NAME_LENGTH),
                    name_missing: Label::new(|popovers: &Popovers| {
                        if popovers.name_missing {
                            text("popovers-name-missing")
                        } else {
                            String::new()
                        }
                    }),
                    save: Button::new(|popovers: &mut Popovers, cx| {
                        let name = popovers.name.trim();
                        if name.is_empty() {
                            popovers.name_missing = true;
                            cx.add("rename");
                            return;
                        }
                        popovers.project = name.chars().take(NAME_LENGTH).collect();
                        popovers.rename.close(cx, "rename");
                        cx.add("project");
                    }),
                    cancel: Button::new(|popovers: &mut Popovers, cx| popovers.rename.close(cx, "rename"))
                        .skip_validation(),
                }),
            })
            .with_markup_id(),
            fields: ListView::new(
                |_: &Popovers| FIELDS.to_vec(),
                |field: &'static str| popovers_view::Fields {
                    label: Label::new(move |_: &Popovers| text(&format!("popovers-field-{field}")))
                        .set_attribute("for", move |_: &Popovers| format!("popovers-field-{field}")),
                    input: Container::empty()
                        .set_attribute("id", move |_: &Popovers| format!("popovers-field-{field}")),
                    help_button: WidgetButton::new(move |_: &Popovers| {
                        let label = text(&format!("popovers-field-{field}"));
                        ButtonOptions::new(text_with("popovers-help", &Args::new().with("field", label)))
                            .icon(Icon::svg(icons::QUESTION))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Small)
                            .icon_only()
                    })
                    .with_markup_id()
                    .on("click", move |popovers: &mut Popovers, cx| {
                        popovers.field = field.to_owned();
                        let trigger = format!("bails-fields:{field}:help_button");
                        toggle(&mut popovers.help, cx, "help", trigger);
                    }),
                },
            ),
            help: Popover::new(bails::lens!(Popovers => help), |popovers: &Popovers| {
                PopoverOptions::new()
                    .title(text(&format!("popovers-field-{}", popovers.field)))
                    .text(text(&format!("popovers-field-{}-help", popovers.field)))
                    .placement(PopoverPlacement::RightCenter)
                    .design(PopoverDesign::Inverse)
                    .max_width("18rem")
            })
            .with_markup_id(),
        })
    }
}
