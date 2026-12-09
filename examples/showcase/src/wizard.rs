//! The wizard, `/wizard`.

use std::io::Read;

use antilia_widgets::upload::{FileType, Upload, UploadField, Uploads};
use antilia_widgets::wizard::{ButtonsPosition, OwnButton, TrailPosition, WizardButton, WizardState};
use antilia_widgets::{Dropdown, Wizard, font_awesome};
use bails::form::ChoiceRenderer;
use bails::{
    Answer, Args, Component, ComponentExt, Container, Error, ErrorKind, EventContext, Form, Label, Markup, Page,
    PageContext, Params, RadioChoice, RenderContext, ResourceContext, Result, TextArea, TextField, template,
};
use http::HeaderValue;
use http::header::X_CONTENT_TYPE_OPTIONS;
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::date_picker::today;
use crate::frame::{Frame, Framed, demo};

#[template("wizard.html")]
struct WizardView;

const ANSWERS: [&str; 2] = ["a", "b"];

const WAYS: [&str; 2] = ["describe", "caption"];

const POSITIONS: [&str; 2] = ["top", "bottom"];

const BUTTONS: [&str; 2] = ["top", "bottom"];

const TRAILS: [&str; 4] = ["none", "above", "in", "below"];

/// The most an image of the card weighs.
const IMAGE_MAX_SIZE: u64 = 2 * 1024 * 1024;

/// The kinds of images the card takes.
const IMAGES: [FileType; 4] = [FileType::Png, FileType::Jpeg, FileType::Gif, FileType::Webp];

/// The resource of the card's image.
const IMAGE: &str = "image";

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
    pub image: Vec<Upload>,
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
        self.image.clear();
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
                .title_args(|state: &WizardDemo| {
                    let file = state.image.first().map(Upload::name).unwrap_or_default();
                    Args::new()
                        .with("file", file.to_owned())
                        .with("uploaded", u8::from(!file.is_empty()))
                })
                .last_when("upload", |state: &WizardDemo| !state.way.is_empty())
                .button(
                    "caption",
                    OwnButton::new("suggest", |state: &mut WizardDemo, cx| {
                        state.caption = suggestion(state, cx);
                    })
                    .icon(font_awesome::WAND_MAGIC_SPARKLES),
                )
                .on_cancel(|state: &mut WizardDemo, cx| {
                    cx.info(cx.text("card-cancelled").unwrap_or_default());
                    start_card_again(state, cx);
                    cx.add("notifications");
                })
                .on_finish(ready)
                .with_children(wizard_view::Card {
                    upload: Container::new(wizard_view::card::Upload {
                        image: UploadField::new(bails::lens!(WizardDemo => image))
                            .required()
                            .max_size(IMAGE_MAX_SIZE)
                            .types(&IMAGES),
                    }),
                    way: Container::new(wizard_view::card::Way {
                        thumbnail: Picture.with_resource(IMAGE, image),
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
                        picture: Picture
                            .with_resource(IMAGE, image)
                            .set_attribute("alt", |state: &WizardDemo| {
                                if state.way == "caption" {
                                    state.caption.clone()
                                } else {
                                    state.description.clone()
                                }
                            }),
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
    let file = state.image.first().map(Upload::name).unwrap_or_default();
    let said = cx.text_with("ready", &Args::new().with("file", file.to_owned()));
    cx.success(said.unwrap_or_default());
    start_card_again(state, cx);
    cx.add("card");
    cx.add("notifications");
}

/// Starts the card again, its image deleted from the uploads.
fn start_card_again(state: &mut WizardDemo, cx: &EventContext<'_>) {
    if let Some(uploads) = cx.extension::<Uploads>() {
        for image in &state.image {
            let _ = uploads.delete(image);
        }
    }
    state.start_card();
}

/// A text from what is known of the card's image: its name, its size in pixels and the day.
fn suggestion(state: &WizardDemo, cx: &EventContext<'_>) -> String {
    let Some(image) = state.image.first() else {
        return String::new();
    };
    let name = image.name();
    let name = name
        .rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
        .replace(['_', '-'], " ");
    let args = Args::new().with("name", name.trim().to_owned()).with("day", today());
    let size = cx
        .extension::<Uploads>()
        .and_then(|uploads| bytes(uploads, image).ok())
        .and_then(|bytes| pixels(&bytes));
    match size {
        Some((width, height)) => cx.text_with("suggestion", &args.with("width", width).with("height", height)),
        None => cx.text_with("suggestion-no-size", &args),
    }
    .unwrap_or_default()
}

/// The bytes of `image`, as many as an image of the card weighs at most.
fn bytes(uploads: &Uploads, image: &Upload) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    uploads.open(image)?.take(IMAGE_MAX_SIZE).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The width and height of the image `bytes`, from its header: a PNG, a GIF, a WebP or a JPEG.
fn pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    let at = |from: usize, to: usize| bytes.get(from..to);
    let le = |from: usize| at(from, from + 2).map(|two| u32::from(u16::from_le_bytes([two[0], two[1]])));
    let be = |from: usize| at(from, from + 2).map(|two| u32::from(u16::from_be_bytes([two[0], two[1]])));
    match FileType::detect(bytes, true)? {
        FileType::Png => {
            let word =
                |from: usize| at(from, from + 4).map(|four| u32::from_be_bytes([four[0], four[1], four[2], four[3]]));
            Some((word(16)?, word(20)?))
        }
        FileType::Gif => Some((le(6)?, le(8)?)),
        FileType::Webp => match at(12, 16)? {
            b"VP8 " => Some((le(26)? & 0x3fff, le(28)? & 0x3fff)),
            b"VP8L" => {
                let bits = at(21, 25)?;
                let bits = u32::from_le_bytes([bits[0], bits[1], bits[2], bits[3]]);
                Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
            }
            b"VP8X" => {
                let three =
                    |from: usize| at(from, from + 3).map(|three| u32::from_le_bytes([three[0], three[1], three[2], 0]));
                Some((three(24)? + 1, three(27)? + 1))
            }
            _ => None,
        },
        FileType::Jpeg => {
            let mut index = 2;
            loop {
                while *bytes.get(index)? != 0xff {
                    index += 1;
                }
                while *bytes.get(index)? == 0xff {
                    index += 1;
                }
                let marker = *bytes.get(index)?;
                index += 1;
                if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                    return Some((be(index + 5)?, be(index + 3)?));
                }
                if !matches!(marker, 0x01 | 0xd0..=0xd9) {
                    index += usize::try_from(be(index)?).ok()?;
                }
            }
        }
        _ => None,
    }
}

/// The card's image, which its resource [`IMAGE`] gives.
struct Picture;

impl Component<WizardDemo> for Picture {
    fn render(&self, markup: &Markup, state: &WizardDemo, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url(IMAGE);
        cx.set_attribute("src", &url);
        cx.render_element(markup, &(), state)
    }
}

/// The card's image, from the uploads, of a type it takes.
fn image(_params: &Params, state: &mut WizardDemo, cx: &ResourceContext<'_>) -> Result<Answer> {
    let missing = || Error::new(ErrorKind::NotFound, "the card has no image");
    let image = state.image.first().ok_or_else(missing)?;
    let kind = IMAGES
        .into_iter()
        .find(|kind| kind.mime() == image.content_type())
        .ok_or_else(missing)?;
    let uploads = cx.extension::<Uploads>().ok_or_else(missing)?;
    let bytes = bytes(uploads, image).map_err(|_| missing())?;
    Ok(Answer::bytes(kind.mime(), bytes).header(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
}
