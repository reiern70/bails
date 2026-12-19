//! The palettes, `/palette`.

use antilia_widgets::tabs::Design;
use antilia_widgets::{Palette, PaletteMatch, Tabs};
use bails::form::ChoiceRenderer;
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, Form, Label, Lens, Page, PageContext,
    RenderContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::dropdown::SKILLS;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::names::{self, COUNTRIES};

#[template("palette.html")]
pub struct PaletteView;

/// The columns of the report.
pub const COLUMNS: [&str; 7] = ["name", "email", "phone", "city", "country", "born", "company"];

#[derive(Serialize, Deserialize)]
pub struct Palettes {
    pub frame: Frame,
    pub case: String,
    pub skills: Vec<String>,
    pub filterable: bool,
    pub columns: Vec<String>,
    pub ordered: bool,
    pub numbered: bool,
    pub countries: Vec<String>,
    pub match_start: Vec<String>,
    pub match_anywhere: Vec<String>,
    pub match_end: Vec<String>,
    pub match_words: Vec<String>,
    pub disabled: Vec<String>,
}

impl Default for Palettes {
    fn default() -> Self {
        Palettes {
            frame: Frame::default(),
            case: String::new(),
            skills: vec!["rust".into(), "bails".into()],
            filterable: true,
            columns: vec!["name".into(), "country".into(), "email".into()],
            ordered: true,
            numbered: true,
            countries: vec!["DE".into(), "ES".into(), "UY".into()],
            match_start: Vec::new(),
            match_anywhere: Vec::new(),
            match_end: Vec::new(),
            match_words: Vec::new(),
            disabled: vec!["sql".into()],
        }
    }
}

impl Framed for Palettes {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Palettes {
    /// The skills and the columns in words.
    pub fn choices(&self) -> String {
        let args = Args::new()
            .with("skills", listed(self.skills.iter().map(|skill| skill_name(skill))))
            .with("columns", listed(self.columns.iter().map(|column| column_name(column))));
        text_with("palette-choices", &args)
    }

    /// The countries chosen, how many and which.
    pub fn countries_chosen(&self) -> String {
        let args = Args::new().with("count", self.countries.len()).with(
            "countries",
            listed(self.countries.iter().map(|code| names::country(code))),
        );
        text_with("palette-countries-chosen", &args)
    }
}

/// The names apart by commas, or nothing.
fn listed(names: impl Iterator<Item = String>) -> String {
    let names: Vec<String> = names.collect();
    if names.is_empty() {
        text("nothing")
    } else {
        names.join(", ")
    }
}

fn skill_name(skill: &str) -> String {
    text(&format!("skill-{skill}"))
}

fn column_name(column: &str) -> String {
    text(&format!("column-{column}"))
}

fn skills(_: &Palettes) -> Vec<String> {
    SKILLS.map(str::to_owned).to_vec()
}

/// The countries by name in the page's language.
fn countries(_: &Palettes) -> Vec<String> {
    names::by_name(COUNTRIES, names::country)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The choices of a palette of the page, by their values.
type Choices = fn(&Palettes) -> Vec<String>;

/// Shows a choice by its value and the name the function gives it.
#[derive(Clone, Copy)]
struct Named(fn(&str) -> String);

impl ChoiceRenderer<String> for Named {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, _cx: &RenderContext<'_>) -> String {
        (self.0)(choice)
    }
}

/// A palette of the skills.
fn skills_palette<L>(lens: L) -> Palette<L, Choices, Named>
where
    L: Lens<Palettes, Target = Vec<String>>,
{
    Palette::new(lens, skills as Choices).renderer(Named(skill_name))
}

/// A palette of the countries.
fn countries_palette<L>(lens: L) -> Palette<L, Choices, Named>
where
    L: Lens<Palettes, Target = Vec<String>>,
{
    Palette::new(lens, countries as Choices).renderer(Named(names::country))
}

/// A palette of the countries whose filter matches as `matches` says.
fn matching<L>(lens: L, matches: PaletteMatch) -> Palette<L, Choices, Named>
where
    L: Lens<Palettes, Target = Vec<String>>,
{
    countries_palette(lens).configure(move |options| options.matches = matches)
}

/// The palettes' page.
pub struct PalettePage;

impl Page for PalettePage {
    type Params = ();
    type State = Palettes;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Palettes> {
        Ok(Palettes {
            frame: Frame::of(cx),
            ..Palettes::default()
        })
    }

    fn build(state: &Palettes) -> Box<dyn Component<Palettes>> {
        let unfiltered = !state.filterable;
        let mut columns = Palette::new(bails::lens!(Palettes => columns), |_: &Palettes| {
            COLUMNS.map(str::to_owned).to_vec()
        })
        .renderer(Named(column_name))
        .configure(|options| {
            options.available_title = Some(text("palette-columns-available"));
            options.selected_title = Some(text("palette-columns-selected"));
        });
        if state.ordered {
            columns = columns.ordered();
        }
        if state.numbered {
            columns = columns.numbered();
        }
        Box::new(PaletteView {
            layout: demo(state.frame.notifications, Demo::shown_by("palette.rs")),
            form: Form::new(palette_view::Form {
                cases: Tabs::new("case", bails::lens!(Palettes => case))
                    .design(Design::Pills)
                    .label("cases")
                    .with_children(palette_view::form::Cases {
                        unordered_case: Container::new(palette_view::form::cases::UnorderedCase {
                            filterable: CheckBox::new(bails::lens!(Palettes => filterable))
                                .on_update("change", |_: &mut Palettes, cx| {
                                    cx.add("form:cases:unordered_case:skills")
                                }),
                            skills: skills_palette(bails::lens!(Palettes => skills))
                                .configure(move |options| options.unfiltered = unfiltered)
                                .on_update("change", told),
                        }),
                        ordered_case: Container::new(palette_view::form::cases::OrderedCase {
                            ordered: CheckBox::new(bails::lens!(Palettes => ordered)).on_update(
                                "change",
                                |state: &mut Palettes, cx| {
                                    if !state.ordered {
                                        // the columns take the order of the choices again
                                        state
                                            .columns
                                            .sort_by_key(|column| COLUMNS.iter().position(|known| known == column));
                                    }
                                    cx.add("form:cases:ordered_case:columns");
                                    cx.add("choices");
                                },
                            ),
                            numbered: CheckBox::new(bails::lens!(Palettes => numbered))
                                .on_update("change", |_: &mut Palettes, cx| {
                                    cx.add("form:cases:ordered_case:columns")
                                }),
                            columns: columns.on_update("change", told),
                        }),
                        many_case: Container::new(palette_view::form::cases::ManyCase {
                            countries: countries_palette(bails::lens!(Palettes => countries))
                                .on_update("change", |_: &mut Palettes, cx| {
                                    cx.add("form:cases:many_case:countries_chosen")
                                }),
                            countries_chosen: Label::new(Palettes::countries_chosen).with_markup_id(),
                        }),
                        match_case: Container::new(palette_view::form::cases::MatchCase {
                            match_start: matching(bails::lens!(Palettes => match_start), PaletteMatch::Start),
                            match_anywhere: matching(bails::lens!(Palettes => match_anywhere), PaletteMatch::Anywhere),
                            match_end: matching(bails::lens!(Palettes => match_end), PaletteMatch::End),
                            match_words: matching(bails::lens!(Palettes => match_words), PaletteMatch::Words),
                        }),
                        disabled_case: Container::new(palette_view::form::cases::DisabledCase {
                            disabled: skills_palette(bails::lens!(Palettes => disabled))
                                .enabled_when(|_: &Palettes| false),
                        }),
                    }),
                send: Button::new(|state: &mut Palettes, cx| {
                    let sent = text_with("sent", &Args::new().with("choices", state.choices()));
                    cx.info(sent);
                }),
            }),
            choices: Label::new(Palettes::choices).with_markup_id(),
        })
    }
}

/// Tells the choices by Ajax.
fn told(_state: &mut Palettes, cx: &mut EventContext<'_>) {
    cx.add("choices");
}
