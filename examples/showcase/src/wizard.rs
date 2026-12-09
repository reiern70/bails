//! The wizard, `/wizard`.

use antilia_widgets::wizard::{ButtonsPosition, OwnButton, TrailPosition, WizardButton, WizardState};
use antilia_widgets::{Dropdown, Wizard, font_awesome};
use bails::form::ChoiceRenderer;
use bails::{
    Args, Component, ComponentExt, Container, EventContext, Form, Label, Page, PageContext, RadioChoice, RenderContext,
    Result, TextArea, TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};

#[template("wizard.html")]
struct WizardView;

const ANSWERS: [&str; 2] = ["a", "b"];

const WAYS: [&str; 2] = ["describe", "caption"];

const POSITIONS: [&str; 2] = ["top", "bottom"];

const BUTTONS: [&str; 2] = ["top", "bottom"];

const TRAILS: [&str; 4] = ["none", "above", "in", "below"];

#[derive(Clone, Copy)]
enum Lead {
    Couplet(usize),
    Taxon(&'static str),
}

const KEY: [[Lead; 2]; 4] = [
    [Lead::Taxon("anopheles"), Lead::Couplet(2)],
    [Lead::Couplet(3), Lead::Couplet(4)],
    [Lead::Taxon("aedes_aegypti"), Lead::Taxon("aedes_albopictus")],
    [Lead::Taxon("culiseta"), Lead::Taxon("culex")],
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WizardDemo {
    pub frame: Frame,
    pub buttons: String,
    pub trail: String,
    pub key: WizardState,
    pub couplet_1: String,
    pub couplet_2: String,
    pub couplet_3: String,
    pub couplet_4: String,
    pub card: WizardState,
    pub way: String,
    pub description: String,
    pub caption: String,
    pub position: String,
}

impl Framed for WizardDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl WizardDemo {
    fn answers(&self) -> [&str; 4] {
        [&self.couplet_1, &self.couplet_2, &self.couplet_3, &self.couplet_4]
    }

    /// The couplets reached, the leads taken and the mosquito they lead to.
    fn walk(&self) -> (Vec<usize>, Vec<String>, Option<&'static str>) {
        let answers = self.answers();
        let (mut reached, mut leads) = (Vec::new(), Vec::new());
        let mut number = 1;
        loop {
            reached.push(number);
            let answer = answers[number - 1];
            let Some(index) = ANSWERS.iter().position(|each| *each == answer) else {
                return (reached, leads, None);
            };
            leads.push(format!("{number}{answer}"));
            match KEY[number - 1][index] {
                Lead::Couplet(next) => number = next,
                Lead::Taxon(taxon) => return (reached, leads, Some(taxon)),
            }
        }
    }

    fn start_key(&mut self) {
        self.key = WizardState::new();
        self.couplet_1.clear();
        self.couplet_2.clear();
        self.couplet_3.clear();
        self.couplet_4.clear();
    }

    fn start_card(&mut self) {
        self.card = WizardState::new();
        self.way.clear();
        self.description.clear();
        self.caption.clear();
        "top".clone_into(&mut self.position);
    }
}

/// The choices' labels, the texts of their values after `prefix`.
struct Labels(&'static str);

impl ChoiceRenderer<String> for Labels {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, cx: &RenderContext<'_>) -> String {
        cx.text(&format!("{}{choice}", self.0))
            .unwrap_or_else(|_| choice.clone())
    }
}

macro_rules! couplet {
    ($step:ident, $field:ident, $number:literal) => {
        Container::new(wizard_view::key::$step {
            answer: RadioChoice::new(bails::lens!(WizardDemo => $field), |_: &WizardDemo| {
                ANSWERS.map(str::to_owned).to_vec()
            })
            .renderer(Labels(concat!("couplet-", $number)))
            .required(),
        })
        .visible_when(|state: &WizardDemo| state.walk().0.contains(&$number))
    };
}

macro_rules! taxon {
    ($step:ident, $taxon:literal) => {
        Container::new(wizard_view::key::$step { route: route() })
            .visible_when(|state: &WizardDemo| state.walk().2.unwrap_or("anopheles") == $taxon)
    };
}

/// The wizard's page.
pub struct WizardPage;

impl Page for WizardPage {
    type Params = ();
    type State = WizardDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<WizardDemo> {
        let mut state = WizardDemo {
            frame: Frame::of(cx),
            buttons: "bottom".to_owned(),
            trail: "above".to_owned(),
            ..WizardDemo::default()
        };
        state.start_card();
        Ok(state)
    }

    fn build(state: &WizardDemo) -> Box<dyn Component<WizardDemo>> {
        Box::new(WizardView {
            layout: demo(state.frame.notifications, Demo::shown_by("wizard.rs")),
            settings: Form::new(wizard_view::Settings {
                buttons: Dropdown::new(bails::lens!(WizardDemo => buttons), |_: &WizardDemo| {
                    BUTTONS.map(str::to_owned).to_vec()
                })
                .renderer(Labels("buttons-"))
                .required()
                .on_update("change", restyled),
                trail: Dropdown::new(bails::lens!(WizardDemo => trail), |_: &WizardDemo| {
                    TRAILS.map(str::to_owned).to_vec()
                })
                .renderer(Labels("trail-"))
                .required()
                .on_update("change", restyled),
            }),
            key: styled(Wizard::new(bails::lens!(WizardDemo => key)), state)
                .on_cancel(|state: &mut WizardDemo, cx| {
                    cx.info(cx.text("key-cancelled").unwrap_or_default());
                    state.start_key();
                    cx.add("notifications");
                })
                .on_finish(identified)
                .with_children(wizard_view::Key {
                    couplet_1: couplet!(Couplet1, couplet_1, 1),
                    couplet_2: couplet!(Couplet2, couplet_2, 2),
                    couplet_3: couplet!(Couplet3, couplet_3, 3),
                    couplet_4: couplet!(Couplet4, couplet_4, 4),
                    anopheles: taxon!(Anopheles, "anopheles"),
                    aedes_aegypti: taxon!(AedesAegypti, "aedes_aegypti"),
                    aedes_albopictus: taxon!(AedesAlbopictus, "aedes_albopictus"),
                    culiseta: taxon!(Culiseta, "culiseta"),
                    culex: taxon!(Culex, "culex"),
                }),
            card: styled(Wizard::new(bails::lens!(WizardDemo => card)), state)
                .button(
                    "caption",
                    OwnButton::new("suggest", |state: &mut WizardDemo, cx| {
                        state.caption = cx.text("suggestion").unwrap_or_default();
                    })
                    .icon(font_awesome::WAND_MAGIC_SPARKLES),
                )
                .on_cancel(|state: &mut WizardDemo, cx| {
                    cx.info(cx.text("card-cancelled").unwrap_or_default());
                    state.start_card();
                    cx.add("notifications");
                })
                .on_finish(ready)
                .with_children(wizard_view::Card {
                    way: Container::new(wizard_view::card::Way {
                        choice: RadioChoice::new(bails::lens!(WizardDemo => way), |_: &WizardDemo| {
                            WAYS.map(str::to_owned).to_vec()
                        })
                        .renderer(Labels("way-"))
                        .required(),
                    }),
                    describe: Container::new(wizard_view::card::Describe {
                        description: TextArea::new(bails::lens!(WizardDemo => description))
                            .required()
                            .max_length(500),
                    })
                    .visible_when(|state: &WizardDemo| state.way == "describe"),
                    caption: Container::new(wizard_view::card::Caption {
                        text: TextField::new(bails::lens!(WizardDemo => caption))
                            .required()
                            .max_length(80),
                        position: RadioChoice::new(bails::lens!(WizardDemo => position), |_: &WizardDemo| {
                            POSITIONS.map(str::to_owned).to_vec()
                        })
                        .renderer(Labels("position-"))
                        .required(),
                    })
                    .visible_when(|state: &WizardDemo| state.way == "caption"),
                    preview: Container::new(wizard_view::card::Preview {
                        text: Label::new(|state: &WizardDemo| state.caption.clone())
                            .append_attribute(
                                "class",
                                |state: &WizardDemo| format!("wizard-demo__text--{}", state.position),
                                " ",
                            )
                            .visible_when(|state: &WizardDemo| state.way == "caption"),
                        description: Label::new(|state: &WizardDemo| state.description.clone())
                            .visible_when(|state: &WizardDemo| state.way == "describe"),
                    }),
                }),
        })
    }
}

/// A wizard of the page, with all its buttons, where the settings put them and the trail.
fn styled(wizard: Wizard<WizardDemo>, state: &WizardDemo) -> Wizard<WizardDemo> {
    wizard
        .buttons(&WizardButton::ALL)
        .title_level(4)
        .buttons_position(if state.buttons == "top" {
            ButtonsPosition::Top
        } else {
            ButtonsPosition::Bottom
        })
        .trail(match state.trail.as_str() {
            "none" => TrailPosition::None,
            "in" => TrailPosition::InTitle,
            "below" => TrailPosition::BelowTitle,
            _ => TrailPosition::AboveTitle,
        })
}

fn restyled(_state: &mut WizardDemo, cx: &mut EventContext<'_>) {
    cx.add("key");
    cx.add("card");
}

fn route() -> impl Component<WizardDemo> {
    Label::text("route", |state: &WizardDemo| {
        Args::new().with("leads", state.walk().1.join(" → "))
    })
}

fn identified(state: &mut WizardDemo, cx: &mut EventContext<'_>) {
    if let Some(taxon) = state.walk().2 {
        let name = cx.text(taxon).unwrap_or_else(|_| taxon.to_owned());
        let said = cx.text_with("identified", &Args::new().with("taxon", name));
        cx.success(said.unwrap_or_default());
    }
    state.start_key();
    cx.add("key");
    cx.add("notifications");
}

fn ready(state: &mut WizardDemo, cx: &mut EventContext<'_>) {
    let said = cx.text("ready");
    cx.success(said.unwrap_or_default());
    state.start_card();
    cx.add("card");
    cx.add("notifications");
}
