//! The wizard, `/wizard`.

use std::io::Read;

use antilia_widgets::upload::{FileType, Upload, UploadField, Uploads};
use antilia_widgets::wizard::{ButtonsPosition, OwnButton, TrailPosition, WizardState, title_id};
use antilia_widgets::{ButtonExt, ButtonOptions, Dialog, DialogSize, DialogState, Dropdown, Wizard, font_awesome};
use bails::form::{ChoiceRenderer, Level};
use bails::{
    Answer, Args, Component, ComponentExt, ComponentPath, Error, ErrorKind, EventContext, Form, Handle, Label, Link,
    Markup, Page, PageContext, RadioChoice, RenderContext, ResourceContext, Result, TextArea, TextField, template,
};
use http::HeaderValue;
use http::header::X_CONTENT_TYPE_OPTIONS;
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::date_picker::today;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo};

const PAGE_KEY: Handle = Handle::new();
const KEY_DIALOG: Handle = Handle::new();
const CARD_DIALOG: Handle = Handle::new();
const PAGE_CARD: Handle = Handle::new();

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
    pub key: Key,
    pub card: Card,
    pub key_dialog: DialogState,
    pub key_in_dialog: Key,
    pub card_dialog: DialogState,
    pub card_in_dialog: Card,
}

impl Framed for WizardDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Where a wizard of the page is: in the page, or in a dialog of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Page,
    Dialog,
}

impl Place {
    /// The dialog of the key or of the card, in a dialog.
    fn dialog(self, card: bool) -> Option<&'static Handle> {
        match (self, card) {
            (Place::Page, _) => None,
            (Place::Dialog, false) => Some(&KEY_DIALOG),
            (Place::Dialog, true) => Some(&CARD_DIALOG),
        }
    }
}

impl WizardDemo {
    fn key(&self, place: Place) -> &Key {
        match place {
            Place::Page => &self.key,
            Place::Dialog => &self.key_in_dialog,
        }
    }

    fn key_mut(&mut self, place: Place) -> &mut Key {
        match place {
            Place::Page => &mut self.key,
            Place::Dialog => &mut self.key_in_dialog,
        }
    }

    fn card(&self, place: Place) -> &Card {
        match place {
            Place::Page => &self.card,
            Place::Dialog => &self.card_in_dialog,
        }
    }

    fn card_mut(&mut self, place: Place) -> &mut Card {
        match place {
            Place::Page => &mut self.card,
            Place::Dialog => &mut self.card_in_dialog,
        }
    }

    fn dialog_mut(&mut self, card: bool) -> &mut DialogState {
        if card {
            &mut self.card_dialog
        } else {
            &mut self.key_dialog
        }
    }
}

/// The answers to the key of mosquitoes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Key {
    pub wizard: WizardState,
    pub couplet_1: String,
    pub couplet_2: String,
    pub couplet_3: String,
    pub couplet_4: String,
}

impl Key {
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
}

/// The image card.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Card {
    pub wizard: WizardState,
    pub image: Vec<Upload>,
    pub way: String,
    pub description: String,
    pub caption: String,
    pub position: String,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            wizard: WizardState::new(),
            image: Vec::new(),
            way: String::new(),
            description: String::new(),
            caption: String::new(),
            position: "top".to_owned(),
        }
    }
}

impl Card {
    /// The name of the card's image, empty before it has one.
    fn file(&self) -> &str {
        self.image.first().map(Upload::name).unwrap_or_default()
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
    ($key:ident, $step:ident, $field:ident, $number:literal, $place:expr) => {
        wizard_view::$step {
            answer: RadioChoice::new(bails::lens!(WizardDemo => $key.$field), |_: &WizardDemo| {
                ANSWERS.map(str::to_owned).to_vec()
            })
            .renderer(Labels(concat!("couplet-", $number)))
            .required(),
        }
        .visible_when(move |state: &WizardDemo| state.key($place).walk().0.contains(&$number))
    };
}

macro_rules! taxon {
    ($step:ident, $taxon:literal, $place:expr) => {
        wizard_view::$step { route: route($place) }
            .visible_when(move |state: &WizardDemo| state.key($place).walk().2.unwrap_or("anopheles") == $taxon)
    };
}

/// The key of mosquitoes at `$place`, its answers in `$key`, its steps in `$steps`.
macro_rules! key_wizard {
    ($state:expr, $key:ident, $place:expr, $($steps:ident)::+) => {
        placed(styled(Wizard::new(bails::lens!(WizardDemo => $key.wizard)), $state), $place)
            .on_cancel(move |state: &mut WizardDemo, cx| cancelled(state, cx, $place, false))
            .on_finish(move |state: &mut WizardDemo, cx| identified(state, cx, $place))
            .with_children($($steps)::+ {
                couplet_1: couplet!($key, Couplet1, couplet_1, 1, $place),
                couplet_2: couplet!($key, Couplet2, couplet_2, 2, $place),
                couplet_3: couplet!($key, Couplet3, couplet_3, 3, $place),
                couplet_4: couplet!($key, Couplet4, couplet_4, 4, $place),
                anopheles: taxon!(Anopheles, "anopheles", $place),
                aedes_aegypti: taxon!(AedesAegypti, "aedes_aegypti", $place),
                aedes_albopictus: taxon!(AedesAlbopictus, "aedes_albopictus", $place),
                culiseta: taxon!(Culiseta, "culiseta", $place),
                culex: taxon!(Culex, "culex", $place),
            })
    };
}

/// The image card at `$place`, filled in `$card`, its steps in `$steps`.
macro_rules! card_wizard {
    ($state:expr, $card:ident, $place:expr, $($steps:ident)::+) => {
        placed(styled(Wizard::new(bails::lens!(WizardDemo => $card.wizard)), $state), $place)
            .title_args(move |state: &WizardDemo| {
                let file = state.card($place).file();
                Args::new()
                    .with("file", file.to_owned())
                    .with("uploaded", u8::from(!file.is_empty()))
            })
            .last_when("upload", move |state: &WizardDemo| !state.card($place).way.is_empty())
            .button(
                "caption",
                OwnButton::new("suggest", move |state: &mut WizardDemo, cx| {
                    let caption = suggestion(state.card($place), cx);
                    state.card_mut($place).caption = caption;
                })
                .icon(font_awesome::WAND_MAGIC_SPARKLES),
            )
            .on_cancel(move |state: &mut WizardDemo, cx| cancelled(state, cx, $place, true))
            .on_finish(move |state: &mut WizardDemo, cx| ready(state, cx, $place))
            .with_children($($steps)::+ {
                upload: wizard_view::Upload {
                    image: UploadField::new(bails::lens!(WizardDemo => $card.image))
                        .required()
                        .max_size(IMAGE_MAX_SIZE)
                        .types(&IMAGES),
                    current: Label::text("upload-current", move |state: &WizardDemo| {
                        Args::new().with("file", state.card($place).file().to_owned())
                    })
                    .visible_when(move |state: &WizardDemo| !state.card($place).image.is_empty()),
                },
                way: wizard_view::Way {
                    thumbnail: picture($place),
                    choice: RadioChoice::new(bails::lens!(WizardDemo => $card.way), |_: &WizardDemo| {
                        WAYS.map(str::to_owned).to_vec()
                    })
                    .renderer(Labels("way-"))
                    .required(),
                },
                describe: wizard_view::Describe {
                    description: TextArea::new(bails::lens!(WizardDemo => $card.description))
                        .required()
                        .max_length(500),
                }
                .visible_when(move |state: &WizardDemo| state.card($place).way == "describe"),
                caption: wizard_view::Caption {
                    text: TextField::new(bails::lens!(WizardDemo => $card.caption))
                        .required()
                        .max_length(80),
                    position: RadioChoice::new(bails::lens!(WizardDemo => $card.position), |_: &WizardDemo| {
                        POSITIONS.map(str::to_owned).to_vec()
                    })
                    .renderer(Labels("position-"))
                    .required(),
                }
                .visible_when(move |state: &WizardDemo| state.card($place).way == "caption"),
                preview: wizard_view::Preview {
                    picture: picture($place).set_attribute("alt", move |state: &WizardDemo| {
                        let card = state.card($place);
                        if card.way == "caption" {
                            card.caption.clone()
                        } else {
                            card.description.clone()
                        }
                    }),
                    text: Label::new(move |state: &WizardDemo| state.card($place).caption.clone())
                        .append_attribute(
                            "class",
                            move |state: &WizardDemo| format!("wizard-demo__text--{}", state.card($place).position),
                            " ",
                        )
                        .visible_when(move |state: &WizardDemo| state.card($place).way == "caption"),
                    description: Label::new(move |state: &WizardDemo| state.card($place).description.clone())
                        .visible_when(move |state: &WizardDemo| state.card($place).way == "describe"),
                },
            })
    };
}

/// The wizard's page.
pub struct WizardPage;

impl Page for WizardPage {
    type Params = ();
    type State = WizardDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<WizardDemo> {
        Ok(WizardDemo {
            frame: Frame::of(cx),
            buttons: "bottom".to_owned(),
            trail: "above".to_owned(),
            ..WizardDemo::default()
        })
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
            key: key_wizard!(state, key, Place::Page, wizard_view::Key).handle(PAGE_KEY),
            open_key: Link::new(|state: &mut WizardDemo, cx| open(state, cx, false)).drawn_as_button(opener),
            key_dialog: in_dialog(bails::lens!(WizardDemo => key_dialog), false)
                .with_children(wizard_view::KeyDialog {
                    wizard: key_wizard!(state, key_in_dialog, Place::Dialog, wizard_view::key_dialog::Wizard),
                })
                .handle(KEY_DIALOG),
            card: card_wizard!(state, card, Place::Page, wizard_view::Card).handle(PAGE_CARD),
            open_card: Link::new(|state: &mut WizardDemo, cx| open(state, cx, true)).drawn_as_button(opener),
            card_dialog: in_dialog(bails::lens!(WizardDemo => card_dialog), true)
                .with_children(wizard_view::CardDialog {
                    wizard: card_wizard!(state, card_in_dialog, Place::Dialog, wizard_view::card_dialog::Wizard),
                })
                .handle(CARD_DIALOG),
        })
    }
}

/// A wizard of the page, its buttons and trail where the settings put them.
fn styled(wizard: Wizard<WizardDemo>, state: &WizardDemo) -> Wizard<WizardDemo> {
    wizard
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

/// The wizard at `place`: a title of level 4 in the page, in the parts of its dialog in one.
fn placed(wizard: Wizard<WizardDemo>, place: Place) -> Wizard<WizardDemo> {
    match place {
        Place::Page => wizard.title_level(4),
        Place::Dialog => wizard.in_dialog(),
    }
}

/// The dialog of the key or of the card, named by its wizard's title; closed by the user, it cancels it,
/// once the user discarded what was entered, if anything.
fn in_dialog<L>(state: L, card: bool) -> Dialog<WizardDemo, L>
where
    L: bails::Lens<WizardDemo, Target = DialogState> + 'static,
{
    let dialog = if card { "card_dialog" } else { "key_dialog" };
    Dialog::new(state)
        .size(if card { DialogSize::Large } else { DialogSize::Medium })
        .labelled_by(title_id(&format!("{dialog}:wizard")))
        .confirm_discard()
        .discard_title(bails::Constant(bails::Text::new("discard-entered")))
        .on_close(move |state: &mut WizardDemo, cx| cancelled(state, cx, Place::Dialog, card))
}

/// The button opening a wizard in its dialog, whose words the template has.
fn opener(_: &WizardDemo) -> ButtonOptions {
    ButtonOptions::default().icon(font_awesome::WINDOW_RESTORE)
}

/// Opens the key or the card in its dialog, in a wizard of its own, where the settings put its buttons and trail.
fn open(state: &mut WizardDemo, cx: &mut EventContext<'_>, card: bool) {
    if card {
        state.card_in_dialog = Card::default();
    } else {
        state.key_in_dialog = Key::default();
    }
    let dialog = if card { &CARD_DIALOG } else { &KEY_DIALOG };
    state.dialog_mut(card).open(cx, dialog);
}

fn restyled(_state: &mut WizardDemo, cx: &mut EventContext<'_>) {
    cx.add(&PAGE_KEY);
    cx.add(&PAGE_CARD);
}

fn route(place: Place) -> impl Component<WizardDemo> {
    Label::text("route", move |state: &WizardDemo| {
        Args::new().with("leads", state.key(place).walk().1.join(" → "))
    })
}

/// Tells the key or the card at `place` was cancelled, and starts it again; in a dialog, closes it.
fn cancelled(state: &mut WizardDemo, cx: &mut EventContext<'_>, place: Place, card: bool) {
    let said = cx.text(if card { "card-cancelled" } else { "key-cancelled" });
    cx.message_for(ComponentPath::root(), Level::Info, said.unwrap_or_default());
    if card {
        start_card_again(state, cx, place);
    } else {
        *state.key_mut(place) = Key::default();
    }
    done(state, cx, place, card);
}

fn identified(state: &mut WizardDemo, cx: &mut EventContext<'_>, place: Place) {
    if let Some(taxon) = state.key(place).walk().2 {
        let name = cx.text(taxon).unwrap_or_else(|_| taxon.to_owned());
        let said = cx.text_with("identified", &Args::new().with("taxon", name));
        cx.message_for(ComponentPath::root(), Level::Success, said.unwrap_or_default());
    }
    *state.key_mut(place) = Key::default();
    done(state, cx, place, false);
}

fn ready(state: &mut WizardDemo, cx: &mut EventContext<'_>, place: Place) {
    let file = state.card(place).file().to_owned();
    let said = cx.text_with("ready", &Args::new().with("file", file));
    cx.message_for(ComponentPath::root(), Level::Success, said.unwrap_or_default());
    start_card_again(state, cx, place);
    done(state, cx, place, true);
}

/// Shows the key or the card at `place` started again, and the notifications: in its dialog, closed.
fn done(state: &mut WizardDemo, cx: &mut EventContext<'_>, place: Place, card: bool) {
    match place.dialog(card) {
        Some(dialog) if state.dialog_mut(card).is_open() => state.dialog_mut(card).close(cx, dialog),
        Some(_) => {}
        None => cx.add(if card { &PAGE_CARD } else { &PAGE_KEY }),
    }
    cx.add(&NOTIFICATIONS);
}

/// Starts the card at `place` again, its image deleted from the uploads.
fn start_card_again(state: &mut WizardDemo, cx: &EventContext<'_>, place: Place) {
    let card = std::mem::take(state.card_mut(place));
    if let Some(uploads) = cx.extension::<Uploads>() {
        for image in &card.image {
            let _ = uploads.delete(image);
        }
    }
}

/// A text from what is known of the card's image: its name, its size in pixels and the day.
fn suggestion(card: &Card, cx: &EventContext<'_>) -> String {
    let Some(image) = card.image.first() else {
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

/// The image of the card at `place`, which its resource [`IMAGE`] gives.
fn picture(place: Place) -> impl ComponentExt<WizardDemo> {
    Picture.with_resource(IMAGE, move |_, state: &mut WizardDemo, cx| image(state.card(place), cx))
}

/// The card's image, from the uploads, of a type it takes.
fn image(card: &Card, cx: &ResourceContext<'_>) -> Result<Answer> {
    let missing = || Error::new(ErrorKind::NotFound, "the card has no image");
    let image = card.image.first().ok_or_else(missing)?;
    let kind = IMAGES
        .into_iter()
        .find(|kind| kind.mime() == image.content_type())
        .ok_or_else(missing)?;
    let uploads = cx.extension::<Uploads>().ok_or_else(missing)?;
    let bytes = bytes(uploads, image).map_err(|_| missing())?;
    Ok(Answer::bytes(kind.mime(), bytes).header(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
}
