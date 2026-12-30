//! The palette of Advanced Widgets (#403), rendered on the server (#229): a form field that chooses several values out
//! of many, the available ones in a list on the left, the chosen ones in a list on the right and buttons between them,
//! over a `<select multiple>` the form sends. Its value is the `Vec<T>` of a [`Binding`], in the order of the
//! choices, or, while [the order matters](Palette::ordered), in the order the user gave them. Its choices come from a
//! [`Model`], each shown by a [`ChoiceRenderer`], as a [`MultiDropdown`](crate::MultiDropdown)'s.
//!
//! # What the server writes
//!
//! The component's element is a wrapper, `<div class="antilia-palette" data-antilia-palette>`, in the markup of
//! Advanced Widgets' palette and with the classes of [the look around it](crate::Look::around), which holds:
//!
//! - the template's `<select multiple>`, the form control, with the field's `name`, its options, the chosen ones
//!   `selected` and, while the order matters, first and in their order, so the form sends them in that order;
//!   `disabled` while the component is;
//! - the list of the available ones, its title, a filter from [`PaletteOptions::filter_threshold`] choices on, 8
//!   unless it says another number, which has no name, so a form never sends it, and the first page of its rows;
//! - the buttons that add the highlighted ones, all of them, or take them away;
//! - the list of the chosen ones, its rows numbered while [`numbered`](Palette::numbered);
//! - while the order matters, the buttons that move the highlighted chosen ones up and down;
//! - a `<template>` of a row, of a matched part of a label, of the mark where a drag lands and of what follows the
//!   pointer.
//!
//! The texts are the widgets' (`antilia-palette-…`), in the page's language; [`configure`](Palette::configure)
//! changes them through the [`PaletteOptions`].
//!
//! # In the browser
//!
//! The module of Advanced Widgets' `@antilia/rendered`, `modules/palette.js` with Bails' adapter, moves the choices by
//! the buttons, a double click, Enter and the arrow keys, or a drag of the pointer; filters the available ones and
//! underlines what matched; draws the next page of a list as it is scrolled to its end; and writes the choice into the
//! `<select>`, which sends its `input` and `change` events, so a form and
//! [`on_update`](bails::ComponentExt::on_update) take it as from any `<select>`. Without scripts the `<select>` is the
//! field.

use std::borrow::Cow;
use std::collections::HashMap;
use std::future::ready;
use std::marker::PhantomData;

use bails::asset::Asset;
use bails::form::{
    ChoiceRenderer, DisplayChoices, Field, FormPart, SortedByLabel, TagAttributes, ValidationError, arranged,
};
use bails::markup::{Element, ElementKind};
use bails::{
    Binding, BoxFuture, Component, Error, ErrorKind, Head, HtmlWriter, Markup, Model, PageContext, Place,
    RenderContext, Result,
};
use serde::{Deserialize, Serialize};

use crate::input::{self, Configure, Control};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The wrapper the server writes around the palette's `<select>`: its class is the look's.
static WRAPPER: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the wrapper of antilia-widgets' palette",
);

/// The attribute of a palette's wrapper, by which its module finds it: `data-antilia-palette`.
const HOST: &str = "data-antilia-palette";

/// The class of the `<select>` kept out of sight, as Advanced Widgets' palette has it.
const NATIVE_CLASS: &str = "antilia-palette-native";

/// The number of choices from which on the available ones have a filter, unless the options say another.
const FILTER_THRESHOLD: u32 = 8;

/// The number of rows a list draws at first and adds at a time, unless the options say another.
const PAGE_SIZE: u32 = 30;

/// The most rows a list draws at a time, whatever the options say.
const MAX_PAGE_SIZE: u32 = 9999;

/// How the filter matches a label: the matched parts are underlined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaletteMatch {
    /// From its start.
    Start,
    /// Anywhere in it.
    #[default]
    Anywhere,
    /// At its end.
    End,
    /// Each word typed at the start of a word of the label, in their order: "s ge" matches "South Georgia".
    Words,
}

impl PaletteMatch {
    /// The matcher's name, as the module knows it.
    fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Anywhere => "anywhere",
            Self::End => "end",
            Self::Words => "words",
        }
    }
}

/// A matcher of one's own for a palette's filter: the module `module` puts a function `(label, text)`, which gives back
/// the ranges `[from, to]` of the label that match or `null`, into `window.antiliaPaletteMatchers`, a `Map` by `name`,
/// and dispatches `antilia-palette-matchers` on the document; the application serves it, as a template's asset or by
/// [`AppBuilder::asset`](bails::AppBuilder::asset).
#[derive(Clone)]
pub struct PaletteMatcher {
    name: Cow<'static, str>,
    module: &'static Asset,
}

impl PaletteMatcher {
    /// The matcher named `name`, ASCII letters, digits, `_` and `-`, a letter first, at most 64, which `module` gives.
    pub fn new(name: impl Into<Cow<'static, str>>, module: &'static Asset) -> Self {
        Self {
            name: name.into(),
            module,
        }
    }

    fn checked(&self) -> Result<&str> {
        let name = self.name.as_ref();
        let valid = (1..=64).contains(&name.len())
            && name.starts_with(|first: char| first.is_ascii_alphabetic())
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
        if valid {
            Ok(name)
        } else {
            Err(Error::new(
                ErrorKind::Internal,
                format!("a palette's matcher has no name `{name}`: ASCII letters, digits, _ and -, a letter first"),
            ))
        }
    }
}

/// The options of a palette: its texts, in the page's language, its filter and how many rows its lists draw at a time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteOptions {
    /// The title of the list of the available ones: `antilia-palette-available-title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_title: Option<String>,
    /// The title of the list of the chosen ones: `antilia-palette-selected-title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_title: Option<String>,
    /// The label of the button that adds the highlighted ones: `antilia-palette-add`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<String>,
    /// The label of the button that adds all of them: `antilia-palette-add-all`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_all: Option<String>,
    /// The label of the button that takes the highlighted ones away: `antilia-palette-remove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove: Option<String>,
    /// The label of the button that takes all of them away: `antilia-palette-remove-all`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove_all: Option<String>,
    /// The label of the button that moves the highlighted chosen ones up: `antilia-palette-up`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<String>,
    /// The label of the button that moves them down: `antilia-palette-down`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<String>,
    /// The placeholder of the filter: `antilia-palette-filter`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// The text of an empty list: `antilia-palette-empty`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
    /// Whether the available ones have no filter, however many they are.
    #[serde(default)]
    pub unfiltered: bool,
    /// The number of choices from which on the available ones have a filter; 8 when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_threshold: Option<u32>,
    /// How the filter matches.
    #[serde(default, rename = "match")]
    pub matches: PaletteMatch,
    /// The number of rows a list draws at first and adds as it is scrolled to its end, 0 for all of them; 30 when
    /// `None`, 9999 at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<u32>,
}

impl PaletteOptions {
    /// The options with the texts of the widgets in the page's language.
    fn with_texts(cx: &RenderContext<'_>) -> Result<Self> {
        Ok(Self {
            available_title: Some(cx.text("antilia-palette-available-title")?),
            selected_title: Some(cx.text("antilia-palette-selected-title")?),
            add: Some(cx.text("antilia-palette-add")?),
            add_all: Some(cx.text("antilia-palette-add-all")?),
            remove: Some(cx.text("antilia-palette-remove")?),
            remove_all: Some(cx.text("antilia-palette-remove-all")?),
            up: Some(cx.text("antilia-palette-up")?),
            down: Some(cx.text("antilia-palette-down")?),
            filter: Some(cx.text("antilia-palette-filter")?),
            empty: Some(cx.text("antilia-palette-empty")?),
            ..Self::default()
        })
    }

    /// The number of rows a list draws at first.
    fn first_page(&self) -> usize {
        match self.page_size.unwrap_or(PAGE_SIZE).min(MAX_PAGE_SIZE) {
            0 => usize::MAX,
            size => size as usize,
        }
    }
}

/// Which choices of a palette the user can neither choose nor take away: a chosen one stays chosen.
///
/// A function is one: `|country: &Country| country.closed`.
pub trait DisabledChoices<T>: Send + Sync {
    /// Whether `choice` is disabled.
    fn is_disabled(&self, choice: &T) -> bool;
}

/// No choice disabled.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoneDisabled;

impl<T> DisabledChoices<T> for NoneDisabled {
    fn is_disabled(&self, _choice: &T) -> bool {
        false
    }
}

impl<T, F> DisabledChoices<T> for F
where
    F: Fn(&T) -> bool + Send + Sync,
{
    fn is_disabled(&self, choice: &T) -> bool {
        self(choice)
    }
}

/// A form field of several choices out of many, moved between two lists; see [the module](self).
///
/// ```
/// use antilia_widgets::Palette;
/// use bails::lens;
/// # #[derive(Default, serde::Serialize, serde::Deserialize)]
/// struct Report {
///     columns: Vec<String>,
/// }
///
/// let columns = Palette::new(lens!(Report => columns), |_: &Report| {
///     vec!["Name".to_owned(), "Email".to_owned(), "Country".to_owned()]
/// })
/// .ordered()
/// .numbered();
/// # fn of<C: bails::Component<Report>>(_: C) {}
/// # of(columns);
/// ```
pub struct Palette<L, M, R = DisplayChoices, D = NoneDisabled, K = Place> {
    lens: L,
    choices: M,
    renderer: R,
    disabled: D,
    ordered: bool,
    numbered: bool,
    required: bool,
    matcher: Option<PaletteMatcher>,
    configure: Configure<PaletteOptions>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, M, K> Palette<L, M, DisplayChoices, NoneDisabled, K> {
    /// A palette of the choices of the place `lens` points at, among the choices `choices` gives, each shown as it
    /// displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            choices,
            renderer: DisplayChoices,
            disabled: NoneDisabled,
            ordered: false,
            numbered: false,
            required: false,
            matcher: None,
            configure: None,
        }
    }
}

impl<L, M, R, D, K> Palette<L, M, R, D, K> {
    /// The same palette, its choices shown by `renderer`: their options' values, labels and attributes, whose classes,
    /// `title`, `lang` and `dir` the rows of the lists have too.
    pub fn renderer<R2>(self, renderer: R2) -> Palette<L, M, R2, D, K> {
        Palette {
            lens: self.lens,
            _kind: PhantomData,
            choices: self.choices,
            renderer,
            disabled: self.disabled,
            ordered: self.ordered,
            numbered: self.numbered,
            required: self.required,
            matcher: self.matcher,
            configure: self.configure,
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first. What the field takes does not change.
    pub fn sorted_by_label(self) -> Palette<L, M, SortedByLabel<R>, D, K> {
        Palette {
            lens: self.lens,
            _kind: PhantomData,
            choices: self.choices,
            renderer: SortedByLabel(self.renderer),
            disabled: self.disabled,
            ordered: self.ordered,
            numbered: self.numbered,
            required: self.required,
            matcher: self.matcher,
            configure: self.configure,
        }
    }

    /// The same palette, the choices `disabled` says disabled.
    pub fn disabled_choices<D2>(self, disabled: D2) -> Palette<L, M, R, D2, K> {
        Palette {
            lens: self.lens,
            _kind: PhantomData,
            choices: self.choices,
            renderer: self.renderer,
            disabled,
            ordered: self.ordered,
            numbered: self.numbered,
            required: self.required,
            matcher: self.matcher,
            configure: self.configure,
        }
    }

    /// The same palette, whose chosen ones keep the order the user gives them, which the value keeps.
    pub fn ordered(mut self) -> Self {
        self.ordered = true;
        self
    }

    /// The same palette, the rows of both lists numbered from 1.
    pub fn numbered(mut self) -> Self {
        self.numbered = true;
        self
    }

    /// The same palette, which refuses no choice at all.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same palette, whose filter matches by `matcher`, whichever [`PaletteMatch`] the options say.
    pub fn matcher(mut self, matcher: PaletteMatcher) -> Self {
        self.matcher = Some(matcher);
        self
    }

    /// The same palette, whose options `configure` changes once they hold the texts.
    pub fn configure(mut self, configure: impl Fn(&mut PaletteOptions) + Send + Sync + 'static) -> Self {
        self.configure = Some(Box::new(configure));
        self
    }

    /// The options of the widget: the texts, then what [`configure`](Palette::configure) changes.
    fn options(&self, cx: &RenderContext<'_>) -> Result<PaletteOptions> {
        let mut options = PaletteOptions::with_texts(cx)?;
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        Ok(options)
    }
}

/// A choice as the palette writes it: its option's value, its label, its attributes, and whether it is disabled.
struct Entry {
    value: String,
    label: String,
    attributes: TagAttributes,
    disabled: bool,
}

impl<S, L, M, R, D, T, K> Component<S> for Palette<L, M, R, D, K>
where
    L: Binding<S, K, Value = Vec<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledChoices<T>,
{
    fn deaf() -> bool {
        true
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-control")
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["select"], "a Palette")?;
        let name = input::control_name(cx, markup)?;
        let options = self.options(cx)?;
        let look = Look::around(cx);
        let id = cx
            .markup_id(markup)
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
        let entries: Vec<Entry> = arranged(self.choices.get(state), &self.renderer, |_| (), cx)
            .iter()
            .map(|choice| Entry {
                value: self.renderer.value(choice),
                label: self.renderer.label(choice, cx),
                attributes: self.renderer.attributes(choice, cx),
                disabled: self.disabled.is_disabled(choice),
            })
            .collect();
        let values: Vec<String> = match cx.input() {
            Some(input) => input.to_vec(),
            None => self
                .lens
                .read(state, |chosen| {
                    chosen.iter().map(|value| self.renderer.value(value)).collect()
                })
                .unwrap_or_default(),
        };
        // The chosen ones in the order of the value while the order matters, else in that of the choices.
        let index = places(entries.iter().map(|entry| entry.value.as_str()));
        let mut taken = vec![false; entries.len()];
        let mut chosen: Vec<usize> = Vec::new();
        for value in &values {
            if let Some(&at) = index.get(value.as_str())
                && !taken[at]
            {
                taken[at] = true;
                chosen.push(at);
            }
        }
        if !self.ordered {
            chosen.sort_unstable();
        }
        let available: Vec<usize> = (0..entries.len()).filter(|at| !taken[*at]).collect();
        let enabled = cx.is_enabled();

        let mut class = look.classes(&[Part::PALETTE]);
        for (on, flag) in [
            (self.ordered, "antilia-palette-ordered"),
            (self.numbered, "antilia-palette-numbered"),
            (!enabled, "antilia-palette-disabled"),
        ] {
            if on {
                class.push(' ');
                class.push_str(flag);
            }
        }
        cx.set_attribute("class", &class);
        cx.set_attribute("id", &id);
        cx.set_flag(HOST);
        let matches = match &self.matcher {
            Some(matcher) => matcher.checked()?,
            None => options.matches.name(),
        };
        cx.set_attribute("data-match", matches);
        cx.set_attribute(
            "data-page-size",
            &options.page_size.unwrap_or(PAGE_SIZE).min(MAX_PAGE_SIZE).to_string(),
        );
        cx.set_attribute("data-active-class", &look.classes(&[Part::PALETTE_ITEM_ACTIVE]));
        cx.open_tag(&WRAPPER);

        // The form sends the selected options in their order in the select: the chosen ones first while it matters.
        let order: Vec<usize> = if self.ordered {
            chosen.iter().chain(&available).copied().collect()
        } else {
            (0..entries.len()).collect()
        };
        let mut content = HtmlWriter::new();
        for at in order {
            let entry = &entries[at];
            content.markup("<option");
            content.attribute("value", &entry.value);
            if taken[at] {
                content.markup(" selected");
            }
            if entry.disabled {
                content.markup(" disabled");
            }
            entry.attributes.write_option(&mut content)?;
            content.markup(">");
            content.text(&entry.label);
            content.markup("</option>");
        }
        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: None,
            flags: &["multiple"],
        };
        input::open_control(cx, markup, &id, &control, Some(NATIVE_CLASS));
        input::write(cx, &content.into_string());
        cx.close_tag(markup);

        let drawn = Drawn {
            id: &format!("{id}-control"),
            look: &look,
            options: &options,
            entries: &entries,
            numbered: self.numbered,
            enabled,
        };
        let mut out = HtmlWriter::new();
        let filtered =
            !options.unfiltered && entries.len() >= options.filter_threshold.unwrap_or(FILTER_THRESHOLD) as usize;
        drawn.side(&mut out, "available", &available, filtered);
        let movable = |list: &[usize]| list.iter().any(|at| !entries[*at].disabled);
        drawn.buttons(
            &mut out,
            &[Part::PALETTE_BUTTONS],
            &[
                ("add", false),
                ("add-all", movable(&available)),
                ("remove", false),
                ("remove-all", movable(&chosen)),
            ],
        );
        drawn.side(&mut out, "selected", &chosen, false);
        if self.ordered {
            drawn.buttons(
                &mut out,
                &[Part::PALETTE_BUTTONS, Part::PALETTE_ORDER],
                &[("up", false), ("down", false)],
            );
        }
        drawn.template(&mut out);
        input::write(cx, &out.into_string());
        cx.close_tag(&WRAPPER);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::PALETTE_JS.url());
        head.script(modules::SCROLLBAR_JS.url());
        if let Some(matcher) = &self.matcher {
            head.script(matcher.module.url());
        }
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::PALETTE_CSS,
            &assets::SERVER_PALETTE_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

/// The place of each value among `values`, the first where one is twice.
fn places<'a>(values: impl Iterator<Item = &'a str>) -> HashMap<&'a str, usize> {
    let mut places = HashMap::new();
    for (at, value) in values.enumerate() {
        places.entry(value).or_insert(at);
    }
    places
}

/// What the server draws of the palette after its `<select>`.
struct Drawn<'a> {
    /// The id of the `<select>`, which the ids of the other parts start with.
    id: &'a str,
    look: &'a Look,
    options: &'a PaletteOptions,
    entries: &'a [Entry],
    numbered: bool,
    enabled: bool,
}

impl Drawn<'_> {
    /// The classes of the element of the parts `parts` in the look.
    fn classes(&self, parts: &[Part]) -> String {
        self.look.classes(parts)
    }

    /// A side, `available` or `selected`, with its title, its filter if `filtered`, and the first page of the rows of
    /// the choices at `rows`.
    fn side(&self, out: &mut HtmlWriter, side: &str, rows: &[usize], filtered: bool) {
        let list = format!("{}-{side}", self.id);
        let (part, title) = if side == "available" {
            (Part::PALETTE_AVAILABLE, &self.options.available_title)
        } else {
            (Part::PALETTE_SELECTED, &self.options.selected_title)
        };
        out.markup("<div");
        out.attribute("class", &self.classes(&[Part::PALETTE_SIDE, part]));
        out.markup("><div");
        out.attribute("class", &self.classes(&[Part::PALETTE_TITLE]));
        out.attribute("id", &format!("{list}-title"));
        out.markup(">");
        out.text(title.as_deref().unwrap_or_default());
        out.markup("</div>");
        if filtered {
            let placeholder = self.options.filter.as_deref().unwrap_or_default();
            out.markup("<input");
            out.attribute("class", &self.classes(&[Part::PALETTE_FILTER]));
            out.markup(" type=\"search\" autocomplete=\"off\"");
            out.attribute("aria-controls", &list);
            out.attribute("placeholder", placeholder);
            out.attribute("aria-label", placeholder);
            if !self.enabled {
                out.markup(" disabled");
            }
            out.markup(">");
        }
        out.markup("<div");
        out.attribute("class", &self.classes(&[Part::SCROLLBAR]));
        out.markup("><ul");
        out.attribute("class", &self.classes(&[Part::PALETTE_LIST]));
        out.attribute("id", &list);
        out.attribute("tabindex", if self.enabled { "0" } else { "-1" });
        out.markup(" role=\"listbox\" aria-multiselectable=\"true\"");
        out.attribute("aria-labelledby", &format!("{list}-title"));
        if !self.enabled {
            out.markup(" aria-disabled=\"true\"");
        }
        out.markup(">");
        for (index, at) in rows.iter().take(self.options.first_page()).enumerate() {
            self.item(out, Some((&list, index, &self.entries[*at])));
        }
        out.markup("</ul><div");
        out.attribute("class", &self.classes(&[Part::PALETTE_EMPTY]));
        if !rows.is_empty() {
            out.markup(" hidden");
        }
        out.markup(">");
        out.text(self.options.empty.as_deref().unwrap_or_default());
        out.markup("</div></div></div>");
    }

    /// A row of a list, the `index`th of the list `list`, of a choice; the template's without one.
    fn item(&self, out: &mut HtmlWriter, row: Option<(&str, usize, &Entry)>) {
        out.markup("<li");
        let class = self.classes(&[Part::PALETTE_ITEM]);
        match row {
            Some((_, _, entry)) => entry.attributes.write_shown(&class, out),
            None => out.attribute("class", &class),
        }
        if let Some((list, index, _)) = row {
            out.attribute("id", &format!("{list}-{index}"));
        }
        out.markup(" role=\"option\"");
        if let Some((_, _, entry)) = row {
            out.attribute("data-value", &entry.value);
        }
        out.markup(" aria-selected=\"false\"");
        if row.is_some_and(|(_, _, entry)| entry.disabled) {
            out.markup(" aria-disabled=\"true\"");
        }
        out.markup(">");
        if self.numbered {
            out.markup("<span");
            out.attribute("class", &self.classes(&[Part::PALETTE_NUMBER]));
            out.markup(" aria-hidden=\"true\">");
            if let Some((_, index, _)) = row {
                out.text(&format!("{}.", index + 1));
            }
            out.markup("</span>");
        }
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::PALETTE_TEXT]));
        out.markup(">");
        if let Some((_, _, entry)) = row {
            out.text(&entry.label);
        }
        out.markup("</span></li>");
    }

    /// A group of buttons in the look's `parts`, each by its name with whether it can move anything yet.
    fn buttons(&self, out: &mut HtmlWriter, parts: &[Part], buttons: &[(&str, bool)]) {
        out.markup("<div");
        out.attribute("class", &self.classes(parts));
        out.markup(" role=\"group\">");
        for (name, on) in buttons {
            let (label, arrow) = match *name {
                "add" => (&self.options.add, "›"),
                "add-all" => (&self.options.add_all, "»"),
                "remove" => (&self.options.remove, "‹"),
                "remove-all" => (&self.options.remove_all, "«"),
                "up" => (&self.options.up, "↑"),
                _ => (&self.options.down, "↓"),
            };
            let label = label.as_deref().unwrap_or_default();
            out.markup("<button type=\"button\"");
            out.attribute(
                "class",
                &format!("{} antilia-palette-{name}", self.classes(&[Part::PALETTE_BUTTON])),
            );
            out.attribute("title", label);
            out.attribute("aria-label", label);
            if !self.enabled || !on {
                out.markup(" disabled");
            }
            out.markup("><span");
            out.attribute("class", &self.classes(&[Part::PALETTE_ARROW]));
            out.markup(" aria-hidden=\"true\">");
            out.text(arrow);
            out.markup("</span></button>");
        }
        out.markup("</div>");
    }

    /// The parts the module copies: a row, a matched part of a label, the mark where a drag lands, and what follows
    /// the pointer.
    fn template(&self, out: &mut HtmlWriter) {
        out.markup("<template>");
        self.item(out, None);
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::PALETTE_MATCH]));
        out.markup("></span><div");
        out.attribute("class", &self.classes(&[Part::PALETTE_MARKER]));
        out.markup(" aria-hidden=\"true\"></div><div");
        out.attribute("class", &self.classes(&[Part::PALETTE_GHOST]));
        out.markup(" aria-hidden=\"true\"></div></template>");
    }
}

impl<S, L, M, R, D, T, K> Field<S> for Palette<L, M, R, D, K>
where
    L: Binding<S, K, Value = Vec<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    D: DisabledChoices<T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state, cx)))
    }
}

impl<L, M, R, D, K> Palette<L, M, R, D, K> {
    /// Writes the choices whose options' values `input` holds into `state`: in the order sent while the order matters,
    /// else in that of the choices. The disabled ones chosen before stay chosen, as the browser sends no disabled
    /// option; one not chosen before is refused, as one that is not a choice.
    fn choose<S, T>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = Vec<T>>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        D: DisabledChoices<T>,
    {
        let choices = self.choices.get(state);
        let values: Vec<String> = choices.iter().map(|choice| self.renderer.value(choice)).collect();
        let index = places(values.iter().map(String::as_str));
        let disabled: Vec<bool> = choices.iter().map(|choice| self.disabled.is_disabled(choice)).collect();
        let before: Vec<usize> = self
            .lens
            .read(state, |chosen| {
                chosen
                    .iter()
                    .filter_map(|value| index.get(self.renderer.value(value).as_str()).copied())
                    .collect()
            })
            .unwrap_or_default();
        let mut was = vec![false; values.len()];
        for at in &before {
            was[*at] = true;
        }
        // Each value sent once at most, so what is kept never outgrows the choices: the first that is none ends it.
        let mut taken = vec![false; values.len()];
        let mut order: Vec<usize> = Vec::new();
        for value in input.iter().filter(|value| !value.is_empty()) {
            match index.get(value.as_str()) {
                Some(&at) if !disabled[at] || was[at] => {
                    if !taken[at] {
                        taken[at] = true;
                        order.push(at);
                    }
                }
                _ => return Err(ValidationError::new("not-a-choice")),
            }
        }
        for at in before {
            if disabled[at] && !taken[at] {
                taken[at] = true;
                order.push(at);
            }
        }
        if order.is_empty() && (self.required || cx.is_required()) {
            return Err(input::required());
        }
        if !self.ordered {
            order.sort_unstable();
        }
        let mut choices: Vec<Option<T>> = choices.into_iter().map(Some).collect();
        let chosen = order.into_iter().filter_map(|at| choices[at].take()).collect();
        self.lens.write(state, chosen);
        Ok(())
    }
}
