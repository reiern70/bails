//! The drop-downs, `/dropdown`.

use antilia_widgets::{
    Button as WidgetButton, ButtonExt, ButtonOptions, ButtonSize, ButtonVariant, Dialog, DialogSize, DialogState,
    Dropdown, MultiDropdown, font_awesome,
};
use bails::{
    Args, Button, Component, ComponentExt, EventContext, Form, Handle, Label, Page, PageContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::names::{self, COUNTRIES, LANGUAGES};
use crate::units;

const UNIT_DIALOG: Handle = Handle::new();
const UNIT: Handle = Handle::new();
const CHOICES: Handle = Handle::new();

#[template("dropdown.html")]
pub struct DropdownView;

pub const SIZES: [&str; 4] = ["S", "M", "L", "XL"];

/// The countries chosen most, listed first.
pub const COMMON_COUNTRIES: [&str; 5] = ["DE", "ES", "FR", "GB", "US"];

pub const SKILLS: [&str; 8] = ["rust", "bails", "javascript", "css", "sql", "react", "svelte", "docker"];

#[derive(Serialize, Deserialize)]
pub struct Dropdowns {
    pub frame: Frame,
    pub size: String,
    pub country: Option<String>,
    pub skills: Vec<String>,
    pub languages: Vec<String>,
    pub disabled: String,
    pub unit: String,
    pub unit_choice: String,
    pub unit_dialog: DialogState,
}

impl Default for Dropdowns {
    fn default() -> Self {
        Dropdowns {
            frame: Frame::default(),
            size: "M".into(),
            country: Some("DE".into()),
            skills: vec!["rust".into(), "bails".into()],
            languages: Vec::new(),
            disabled: "M".into(),
            unit: units::DEFAULT.into(),
            unit_choice: units::DEFAULT.into(),
            unit_dialog: DialogState::default(),
        }
    }
}

impl Framed for Dropdowns {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Dropdowns {
    /// The choices in words.
    pub fn choices(&self) -> String {
        let none = text("nothing");
        let listed = |names: Vec<String>| {
            if names.is_empty() {
                none.clone()
            } else {
                names.join(", ")
            }
        };
        let args = Args::new()
            .with("size", self.size.clone())
            .with(
                "country",
                self.country.as_deref().map_or_else(|| none.clone(), names::country),
            )
            .with(
                "skills",
                listed(self.skills.iter().map(|skill| skill_name(skill)).collect()),
            )
            .with(
                "languages",
                listed(self.languages.iter().map(|code| names::language(code)).collect()),
            );
        text_with("dropdown-choices", &args)
    }
}

pub(crate) fn skill_name(skill: &str) -> String {
    text(&format!("skill-{skill}"))
}

/// The common countries first, each part by name.
pub(crate) fn countries() -> Vec<Option<String>> {
    let common = names::by_name(COMMON_COUNTRIES, names::country);
    let others = names::by_name(
        COUNTRIES.into_iter().filter(|code| !COMMON_COUNTRIES.contains(code)),
        names::country,
    );
    common
        .into_iter()
        .chain(others)
        .map(|code| Some(code.to_owned()))
        .collect()
}

/// The drop-downs' page.
pub struct DropdownPage;

impl Page for DropdownPage {
    type Params = ();
    type State = Dropdowns;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Dropdowns> {
        Ok(Dropdowns {
            frame: Frame::of(cx),
            ..Dropdowns::default()
        })
    }

    fn build(state: &Dropdowns) -> Box<dyn Component<Dropdowns>> {
        let sizes = |_: &Dropdowns| SIZES.map(str::to_owned).to_vec();
        Box::new(DropdownView {
            layout: demo(state.frame.notifications, Demo::shown_by("dropdown.rs")),
            form: Form::new(dropdown_view::Form {
                size: Dropdown::new(bails::lens!(Dropdowns => size), sizes)
                    .required()
                    .on_update("change", told),
                country: Dropdown::new(bails::lens!(Dropdowns => country), |_: &Dropdowns| countries())
                    .renderer((
                        |code: &Option<String>| code.clone().unwrap_or_default(),
                        |code: &Option<String>| code.as_deref().map_or_else(String::new, names::country),
                    ))
                    .groups(|code: &Option<String>| {
                        code.as_deref().map(|code| {
                            text(if COMMON_COUNTRIES.contains(&code) {
                                "country-common"
                            } else {
                                "country-others"
                            })
                        })
                    })
                    .configure(|options| options.placeholder = Some(text("country-none")))
                    .on_update("change", told),
                skills: MultiDropdown::new(bails::lens!(Dropdowns => skills), |_: &Dropdowns| {
                    SKILLS.map(str::to_owned).to_vec()
                })
                .renderer((|skill: &String| skill.clone(), |skill: &String| skill_name(skill)))
                .on_update("change", told),
                languages: MultiDropdown::new(bails::lens!(Dropdowns => languages), |_: &Dropdowns| {
                    LANGUAGES.map(|(code, _)| code.to_owned()).to_vec()
                })
                .renderer((
                    |code: &String| code.clone(),
                    |code: &String| names::own_name(code).to_owned(),
                ))
                .configure(|options| {
                    options.placeholder = Some(text("languages-none"));
                    options.filter_threshold = Some(0);
                })
                .on_update("change", told),
                disabled: Dropdown::new(bails::lens!(Dropdowns => disabled), sizes).enabled_when(|_: &Dropdowns| false),
                send: Button::new(|state: &mut Dropdowns, cx| {
                    let sent = text_with("sent", &Args::new().with("choices", state.choices()));
                    cx.info(sent);
                }),
            }),
            choices: Label::new(Dropdowns::choices).handle(CHOICES),
            unit: Label::new(|state: &Dropdowns| {
                text_with("units-chosen", &Args::new().with("unit", units::name(&state.unit)))
            })
            .handle(UNIT),
            choose_unit: WidgetButton::new(|_: &Dropdowns| {
                ButtonOptions::new(text("units-choose")).icon(font_awesome::RULER_COMBINED)
            })
            .on("click", |state: &mut Dropdowns, cx| {
                state.unit_choice = state.unit.clone();
                state.unit_dialog.open(cx, &UNIT_DIALOG);
            }),
            unit_dialog: Dialog::new(bails::lens!(Dropdowns => unit_dialog))
                .size(DialogSize::Medium)
                .labelled_by("unit-dialog-title")
                .with_children(dropdown_view::UnitDialog {
                    unit_form: Form::new(dropdown_view::unit_dialog::UnitForm {
                        unit_choice: Dropdown::new(bails::lens!(Dropdowns => unit_choice), |_: &Dropdowns| {
                            units::codes()
                        })
                        .renderer((|code: &String| code.clone(), |code: &String| units::name(code)))
                        .groups(|code: &String| units::group(code))
                        .required(),
                        cancel: WidgetButton::new(|_: &Dropdowns| small("units-cancel").icon(font_awesome::XMARK)),
                        choose: Button::new(|state: &mut Dropdowns, cx| {
                            if units::is_unit(&state.unit_choice) {
                                state.unit = state.unit_choice.clone();
                            }
                            state.unit_dialog.close(cx, &UNIT_DIALOG);
                            cx.add(&UNIT);
                        })
                        .drawn_as_button(|_: &Dropdowns| {
                            small("units-ok")
                                .icon(font_awesome::CHECK)
                                .variant(ButtonVariant::Primary)
                        }),
                    }),
                })
                .handle(UNIT_DIALOG),
        })
    }
}

/// The small button of the dialog that the text `key` labels.
fn small(key: &str) -> ButtonOptions {
    ButtonOptions::new(text(key)).size(ButtonSize::Small)
}

/// Tells the choices by Ajax.
fn told(_state: &mut Dropdowns, cx: &mut EventContext<'_>) {
    cx.add(&CHOICES);
}
