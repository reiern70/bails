//! Popovers, `/popovers`, its cases as pills: a bubble opened by the server at the button clicked, on each side of a
//! target in the design and the variant chosen; a gallery of the designs; one whose facts the server renders as it
//! opens and one holding a form that renames the project; help on the fields of a form; and more on the rows of a
//! table.

use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, ButtonSize, ButtonVariant, Dropdown, Look, Part, Popover, PopoverDesign,
    PopoverOptions, PopoverPlacement, PopoverState, PopoverVariant, Tabs, font_awesome,
};
use bails::format::{DateTime, TimeStyle};
use bails::{
    Args, Button, Component, ComponentExt, Container, EventContext, Form, Label, ListView, Markup, Page, PageContext,
    RenderContext, Result, TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::names;

#[template("popovers.html")]
struct PopoversView;

/// The widest popover the placements open, for a text of a few lines.
const PLACEMENT_WIDTH: &str = "16rem";

/// The widest popover the gallery opens, as wide as those it draws.
const GALLERY_WIDTH: &str = "14rem";

/// The fields of the form with help, by the key of their texts.
const FIELDS: [&str; 3] = ["username", "password", "code"];

/// The name the project starts with.
const PROJECT: &str = "Apollo";

/// The longest name of the project.
const NAME_LENGTH: usize = 60;

/// A country of the table.
struct Country {
    code: &'static str,
    /// Its code of three letters.
    long_code: &'static str,
    language: &'static str,
    /// Its name in its own language.
    own_name: &'static str,
    currency: &'static str,
    /// The sign of its currency there.
    sign: &'static str,
}

const COUNTRIES: [Country; 6] = [
    Country {
        code: "DE",
        long_code: "DEU",
        language: "de",
        own_name: "Deutschland",
        currency: "EUR",
        sign: "€",
    },
    Country {
        code: "ES",
        long_code: "ESP",
        language: "es",
        own_name: "España",
        currency: "EUR",
        sign: "€",
    },
    Country {
        code: "JP",
        long_code: "JPN",
        language: "ja",
        own_name: "日本",
        currency: "JPY",
        sign: "￥",
    },
    Country {
        code: "BR",
        long_code: "BRA",
        language: "pt",
        own_name: "Brasil",
        currency: "BRL",
        sign: "R$",
    },
    Country {
        code: "CA",
        long_code: "CAN",
        language: "en",
        own_name: "Canada",
        currency: "CAD",
        sign: "$",
    },
    Country {
        code: "AU",
        long_code: "AUS",
        language: "en",
        own_name: "Australia",
        currency: "AUD",
        sign: "$",
    },
];

/// What the popover the buttons share tells about.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub enum Told {
    /// Nothing yet.
    #[default]
    Nothing,
    /// A side of the target.
    Placement(PopoverPlacement),
    /// A design of the gallery.
    Design(PopoverDesign),
    /// A field of the form, by its place.
    Field(usize),
    /// A country of the table, by its place.
    Country(usize),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Popovers {
    pub frame: Frame,
    /// The case shown.
    pub case: String,
    pub design: PopoverDesign,
    pub variant: PopoverVariant,
    /// Where the gallery's popovers open.
    pub position: PopoverPlacement,
    pub popover: PopoverState,
    pub told: Told,
    pub status: PopoverState,
    pub rename: PopoverState,
    pub project: String,
    pub name: String,
    pub name_missing: bool,
}

impl Framed for Popovers {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Popovers {
    fn options(&self) -> PopoverOptions {
        let options = PopoverOptions::new();
        match &self.told {
            Told::Nothing => options,
            Told::Placement(placement) => options
                .title(placement_name(*placement))
                .text(text_with(
                    "popovers-placement-text",
                    &Args::new().with("placement", placement_name(*placement)),
                ))
                .placement(*placement)
                .design(self.design)
                .variant(self.variant)
                .max_width(PLACEMENT_WIDTH),
            Told::Design(design) => options
                .title(design_name(*design))
                .text(design_text(*design))
                .placement(self.position)
                .design(*design)
                .variant(self.variant)
                .max_width(GALLERY_WIDTH),
            Told::Field(field) => {
                let field = FIELDS.get(*field).copied().unwrap_or(FIELDS[0]);
                options
                    .title(text(&format!("popovers-field-{field}")))
                    .text(text(&format!("popovers-field-{field}-help")))
                    .placement(PopoverPlacement::RightCenter)
                    .design(PopoverDesign::Inverse)
            }
            Told::Country(country) => {
                let country = COUNTRIES.get(*country).unwrap_or(&COUNTRIES[0]);
                options
                    .title(names::country(country.code))
                    .text(text_with(
                        "popovers-country-info",
                        &Args::new()
                            .with("name", country.own_name)
                            .with("codes", format!("{} / {}", country.code, country.long_code))
                            .with("currency", format!("{} {}", country.sign, country.currency)),
                    ))
                    .placement(PopoverPlacement::LeftCenter)
                    .design(PopoverDesign::Callout)
            }
        }
    }
}

fn design_key(design: PopoverDesign) -> &'static str {
    match design {
        PopoverDesign::Card => "card",
        PopoverDesign::Solid => "solid",
        PopoverDesign::Outline => "outline",
        PopoverDesign::Glass => "glass",
        PopoverDesign::Inverse => "inverse",
        PopoverDesign::Callout => "callout",
        PopoverDesign::Aurora => "aurora",
        PopoverDesign::Comic => "comic",
        PopoverDesign::Neon => "neon",
    }
}

fn design_part(design: PopoverDesign) -> Part {
    match design {
        PopoverDesign::Card => Part::POPOVER_CARD,
        PopoverDesign::Solid => Part::POPOVER_SOLID,
        PopoverDesign::Outline => Part::POPOVER_OUTLINE,
        PopoverDesign::Glass => Part::POPOVER_GLASS,
        PopoverDesign::Inverse => Part::POPOVER_INVERSE,
        PopoverDesign::Callout => Part::POPOVER_CALLOUT,
        PopoverDesign::Aurora => Part::POPOVER_AURORA,
        PopoverDesign::Comic => Part::POPOVER_COMIC,
        PopoverDesign::Neon => Part::POPOVER_NEON,
    }
}

fn design_name(design: PopoverDesign) -> String {
    text(&format!("popovers-design-{}", design_key(design)))
}

fn design_text(design: PopoverDesign) -> String {
    text(&format!("popovers-design-{}-text", design_key(design)))
}

fn variant_key(variant: PopoverVariant) -> &'static str {
    match variant {
        PopoverVariant::Default => "default",
        PopoverVariant::Info => "info",
        PopoverVariant::Success => "success",
        PopoverVariant::Warning => "warning",
        PopoverVariant::Error => "error",
    }
}

fn variant_part(variant: PopoverVariant) -> Part {
    match variant {
        PopoverVariant::Default => Part::POPOVER_DEFAULT,
        PopoverVariant::Info => Part::POPOVER_INFO,
        PopoverVariant::Success => Part::POPOVER_SUCCESS,
        PopoverVariant::Warning => Part::POPOVER_WARNING,
        PopoverVariant::Error => Part::POPOVER_ERROR,
    }
}

fn placement_name(placement: PopoverPlacement) -> String {
    text(&format!("popovers-placement-{}", placement.name()))
}

/// The side a popover of `placement` opens on, and where along it, as the markup of an open one tells them.
fn side_and_alignment(placement: PopoverPlacement) -> (&'static str, &'static str) {
    let (side, edge) = placement.name().split_once('-').unwrap_or(("bottom", "center"));
    let alignment = match edge {
        "left" | "top" => "start",
        "right" | "bottom" => "end",
        _ => "center",
    };
    (side, alignment)
}

/// Opens the popover of `state` at `path` pointing at `trigger`, or closes it when it points there already.
fn toggle(state: &mut PopoverState, cx: &mut EventContext<'_>, path: &str, trigger: String) {
    if state.trigger() == Some(trigger.as_str()) {
        state.close(cx, path);
    } else {
        state.open(cx, path, trigger);
    }
}

/// Opens the popover the buttons share at the button at `path`, telling `told`.
fn tell(popovers: &mut Popovers, cx: &mut EventContext<'_>, path: &str, told: Told) {
    popovers.told = told;
    toggle(&mut popovers.popover, cx, "popover", format!("bails-{path}"));
}

/// A small button of an icon alone, labelled `label`.
fn icon_button(label: String, icon: antilia_widgets::Icon) -> ButtonOptions {
    ButtonOptions::new(label)
        .icon(icon)
        .icon_only()
        .size(ButtonSize::Small)
        .variant(ButtonVariant::Ghost)
}

/// A popover of `design` drawn in the page, out of any button's reach, as it looks open where the gallery says.
struct Preview {
    design: PopoverDesign,
}

impl Component<Popovers> for Preview {
    fn render(&self, markup: &Markup, popovers: &Popovers, cx: &mut RenderContext<'_>) -> Result<()> {
        let look = Look::around(cx);
        let (side, alignment) = side_and_alignment(popovers.position);
        cx.set_attribute(
            "class",
            &look.classes(&[Part::POPOVER, variant_part(popovers.variant), design_part(self.design)]),
        );
        cx.set_attribute("data-side", side);
        cx.set_attribute("data-align", alignment);
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<div");
        out.attribute("class", &look.classes(&[Part::POPOVER_ARROW]));
        out.markup("></div><div");
        out.attribute("class", &look.classes(&[Part::POPOVER_HEADER]));
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::POPOVER_TITLE]));
        out.markup(">");
        out.text(&design_name(self.design));
        out.markup("</div><span");
        out.attribute("class", &look.classes(&[Part::POPOVER_CLOSE]));
        out.markup(
            " aria-hidden=\"true\"><svg viewBox=\"0 0 24 24\" width=\"12\" height=\"12\" focusable=\"false\">\
             <path d=\"M6 6l12 12 M18 6L6 18\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.5\" \
             stroke-linecap=\"round\"/></svg></span></div><div",
        );
        out.attribute("class", &look.classes(&[Part::POPOVER_BODY]));
        out.markup(">");
        out.text(&design_text(self.design));
        out.markup("</div>");
        cx.close_tag(markup);
        Ok(())
    }
}

/// When the showcase started.
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Counts the time the showcase is up from now on.
pub fn started() {
    LazyLock::force(&STARTED);
}

/// The time, of the server's clock in UTC.
fn now() -> DateTime {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        % 86_400;
    let of = |value: u64| u8::try_from(value % 60).unwrap_or_default();
    let hour = u8::try_from(seconds / 3600).unwrap_or_default();
    DateTime::new(2000, 1, 1, hour, of(seconds / 60), of(seconds))
        .expect("a time of a day")
        .time_style(TimeStyle::Medium)
}

/// The number of `key`, in kB, of a file of `/proc`.
fn kilobytes(file: &str, key: &str) -> Option<u64> {
    std::fs::read_to_string(file)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .and_then(|rest| rest.trim_start_matches(':').split_whitespace().next()?.parse().ok())
}

/// What the server knows of itself, each by the key of its name: its memory only where Linux tells it.
fn facts() -> Vec<(&'static str, String)> {
    let minutes = Args::new().with("count", (STARTED.elapsed().as_secs() / 60).to_string());
    let mut facts = vec![
        ("version", env!("CARGO_PKG_VERSION").to_owned()),
        ("rust", env!("CARGO_PKG_RUST_VERSION").to_owned()),
        ("uptime", text_with("popovers-minutes", &minutes)),
    ];
    if let (Some(used), Some(total)) = (
        kilobytes("/proc/self/status", "VmRSS"),
        kilobytes("/proc/meminfo", "MemTotal"),
    ) {
        let megabytes = Args::new()
            .with("used", (used / 1024).to_string())
            .with("total", (total / 1024).to_string());
        facts.push(("memory", text_with("popovers-megabytes", &megabytes)));
    }
    facts
}

/// The popovers' page.
pub struct PopoversPage;

impl Page for PopoversPage {
    type Params = ();
    type State = Popovers;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Popovers> {
        Ok(Popovers {
            frame: Frame::of(cx),
            project: PROJECT.to_owned(),
            ..Popovers::default()
        })
    }

    fn build(popovers: &Popovers) -> Box<dyn Component<Popovers>> {
        Box::new(PopoversView {
            layout: demo(popovers.frame.notifications, Demo::shown_by("popovers.rs")),
            cases: Tabs::new("case", bails::lens!(Popovers => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(popovers_view::Cases {
                    placements_case: Container::new(popovers_view::cases::PlacementsCase {
                        controls: Form::new(popovers_view::cases::placements_case::Controls {
                            design: Dropdown::new(bails::lens!(Popovers => design), |_: &Popovers| {
                                PopoverDesign::ALL.to_vec()
                            })
                            .renderer((
                                |design: &PopoverDesign| design_key(*design).to_owned(),
                                |design: &PopoverDesign| design_name(*design),
                            ))
                            .required()
                            .on_update("change", gallery_changed),
                            variant: Dropdown::new(bails::lens!(Popovers => variant), |_: &Popovers| {
                                PopoverVariant::ALL.to_vec()
                            })
                            .renderer((
                                |variant: &PopoverVariant| variant_key(*variant).to_owned(),
                                |variant: &PopoverVariant| text(&format!("popovers-variant-{}", variant_key(*variant))),
                            ))
                            .required()
                            .on_update("change", gallery_changed),
                        }),
                        placements: ListView::new(
                            |_: &Popovers| PopoverPlacement::ALL.map(PopoverPlacement::name).to_vec(),
                            |key: &'static str| {
                                let placement = PopoverPlacement::ALL
                                    .into_iter()
                                    .find(|placement| placement.name() == key)
                                    .unwrap_or_default();
                                popovers_view::cases::placements_case::Placements {
                                    button: WidgetButton::new(move |_: &Popovers| {
                                        let options =
                                            ButtonOptions::new(placement_name(placement)).size(ButtonSize::Small);
                                        if placement == PopoverPlacement::Auto {
                                            options.icon(font_awesome::BULLSEYE).variant(ButtonVariant::Primary)
                                        } else {
                                            options.variant(ButtonVariant::Secondary)
                                        }
                                    })
                                    .append_attribute(
                                        "class",
                                        move |_: &Popovers| format!("popovers-demo__place popovers-demo__place--{key}"),
                                        " ",
                                    )
                                    .with_markup_id()
                                    .on(
                                        "click",
                                        move |popovers: &mut Popovers, cx| {
                                            let path = format!("cases:placements_case:placements:{key}:button");
                                            tell(popovers, cx, &path, Told::Placement(placement));
                                        },
                                    ),
                                }
                            },
                        ),
                    }),
                    gallery_case: Container::new(popovers_view::cases::GalleryCase {
                        gallery_controls: Form::new(popovers_view::cases::gallery_case::GalleryControls {
                            position: Dropdown::new(bails::lens!(Popovers => position), |_: &Popovers| {
                                PopoverPlacement::ALL
                                    .into_iter()
                                    .filter(|placement| *placement != PopoverPlacement::Auto)
                                    .collect::<Vec<_>>()
                            })
                            .renderer((
                                |placement: &PopoverPlacement| placement.name().to_owned(),
                                |placement: &PopoverPlacement| placement_name(*placement),
                            ))
                            .required()
                            .on_update("change", gallery_changed),
                        }),
                        gallery: Container::new(popovers_view::cases::gallery_case::Gallery {
                            designs: ListView::new(
                                |_: &Popovers| PopoverDesign::ALL.map(design_key).to_vec(),
                                |key: &'static str| {
                                    let design = PopoverDesign::ALL
                                        .into_iter()
                                        .find(|design| design_key(*design) == key)
                                        .unwrap_or_default();
                                    popovers_view::cases::gallery_case::gallery::Designs {
                                        preview: Preview { design },
                                        open_it: WidgetButton::new(|_: &Popovers| {
                                            ButtonOptions::new(text("popovers-try")).size(ButtonSize::Small)
                                        })
                                        .with_markup_id()
                                        .on(
                                            "click",
                                            move |popovers: &mut Popovers, cx| {
                                                let path = format!("cases:gallery_case:gallery:designs:{key}:open_it");
                                                tell(popovers, cx, &path, Told::Design(design));
                                            },
                                        ),
                                    }
                                },
                            ),
                        })
                        .with_markup_id(),
                    }),
                    rich_case: Container::new(popovers_view::cases::RichCase {
                        ask: WidgetButton::new(|_: &Popovers| {
                            ButtonOptions::new(text("popovers-ask")).icon(font_awesome::SERVER)
                        })
                        .with_markup_id()
                        .on("click", |popovers: &mut Popovers, cx| {
                            toggle(
                                &mut popovers.status,
                                cx,
                                "status",
                                "bails-cases:rich_case:ask".to_owned(),
                            );
                        }),
                        project: Label::new(|popovers: &Popovers| popovers.project.clone()).with_markup_id(),
                        rename_open: WidgetButton::new(|_: &Popovers| {
                            icon_button(text("popovers-rename"), font_awesome::PEN_TO_SQUARE)
                        })
                        .with_markup_id()
                        .on("click", |popovers: &mut Popovers, cx| {
                            popovers.name = popovers.project.clone();
                            popovers.name_missing = false;
                            toggle(
                                &mut popovers.rename,
                                cx,
                                "rename",
                                "bails-cases:rich_case:rename_open".to_owned(),
                            );
                        }),
                    }),
                    fields_case: Container::new(popovers_view::cases::FieldsCase {
                        fields: ListView::new(
                            |_: &Popovers| FIELDS.to_vec(),
                            |field: &'static str| popovers_view::cases::fields_case::Fields {
                                label: Label::new(move |_: &Popovers| text(&format!("popovers-field-{field}")))
                                    .set_attribute("for", move |_: &Popovers| format!("popovers-field-{field}")),
                                input: Container::empty()
                                    .set_attribute("id", move |_: &Popovers| format!("popovers-field-{field}"))
                                    .set_attribute("placeholder", move |_: &Popovers| {
                                        text(&format!("popovers-field-{field}"))
                                    })
                                    .set_attribute("type", move |_: &Popovers| {
                                        if field == "password" { "password" } else { "text" }.to_owned()
                                    }),
                                help: WidgetButton::new(move |_: &Popovers| {
                                    let label = text(&format!("popovers-field-{field}"));
                                    icon_button(
                                        text_with("popovers-help", &Args::new().with("field", label)),
                                        font_awesome::CIRCLE_QUESTION,
                                    )
                                })
                                .with_markup_id()
                                .on("click", move |popovers: &mut Popovers, cx| {
                                    let place = FIELDS.iter().position(|each| *each == field).unwrap_or_default();
                                    let path = format!("cases:fields_case:fields:{field}:help");
                                    tell(popovers, cx, &path, Told::Field(place));
                                }),
                            },
                        ),
                    }),
                    table_case: Container::new(popovers_view::cases::TableCase {
                        countries: ListView::new(
                            |_: &Popovers| (0..COUNTRIES.len()).collect::<Vec<_>>(),
                            |place: usize| {
                                let country = &COUNTRIES[place.min(COUNTRIES.len() - 1)];
                                popovers_view::cases::table_case::Countries {
                                    name: Label::new(|_: &Popovers| names::country(country.code)),
                                    language: Label::new(|_: &Popovers| names::language(country.language)),
                                    currency: Label::new(|_: &Popovers| {
                                        text(&format!("popovers-currency-{}", country.currency))
                                    }),
                                    about: WidgetButton::new(|_: &Popovers| {
                                        let name = names::country(country.code);
                                        icon_button(
                                            text_with("popovers-about-country", &Args::new().with("country", name)),
                                            font_awesome::CIRCLE_INFO,
                                        )
                                    })
                                    .with_markup_id()
                                    .on(
                                        "click",
                                        move |popovers: &mut Popovers, cx| {
                                            let path = format!("cases:table_case:countries:{place}:about");
                                            tell(popovers, cx, &path, Told::Country(place));
                                        },
                                    ),
                                }
                            },
                        ),
                    }),
                }),
            popover: Popover::new(bails::lens!(Popovers => popover), Popovers::options).with_markup_id(),
            status: Popover::new(bails::lens!(Popovers => status), |_: &Popovers| {
                PopoverOptions::new()
                    .title(text("popovers-status-title"))
                    .text(text("popovers-status-text"))
                    .placement(PopoverPlacement::BottomLeft)
                    .max_width("24rem")
            })
            .with_children(popovers_view::Status {
                time: Label::new(|_: &Popovers| now()),
                facts: ListView::new(
                    |_: &Popovers| facts().into_iter().map(|(key, _)| key).collect::<Vec<_>>(),
                    |key: &'static str| popovers_view::status::Facts {
                        name: Label::new(move |_: &Popovers| text(&format!("popovers-fact-{key}"))),
                        value: Label::new(move |_: &Popovers| {
                            facts()
                                .into_iter()
                                .find(|(fact, _)| *fact == key)
                                .map(|(_, value)| value)
                                .unwrap_or_default()
                        }),
                    },
                ),
            })
            .with_markup_id(),
            rename: Popover::new(bails::lens!(Popovers => rename), |_: &Popovers| {
                PopoverOptions::new()
                    .title(text("popovers-rename"))
                    .placement(PopoverPlacement::RightTop)
                    .design(PopoverDesign::Aurora)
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
                    })
                    .set_attribute("hidden", |popovers: &Popovers| (!popovers.name_missing).then_some("")),
                    save: Button::new(|popovers: &mut Popovers, cx| {
                        let name = popovers.name.trim();
                        if name.is_empty() {
                            popovers.name_missing = true;
                            cx.add("rename");
                            return;
                        }
                        popovers.project = name.chars().take(NAME_LENGTH).collect();
                        popovers.name_missing = false;
                        popovers.rename.close(cx, "rename");
                        cx.add("cases:rich_case:project");
                    }),
                    cancel: Button::new(|popovers: &mut Popovers, cx| popovers.rename.close(cx, "rename"))
                        .skip_validation(),
                }),
            })
            .with_markup_id(),
        })
    }
}

/// Draws the gallery again in what was chosen.
fn gallery_changed(_: &mut Popovers, cx: &mut EventContext<'_>) {
    cx.add("cases:gallery_case:gallery");
}
