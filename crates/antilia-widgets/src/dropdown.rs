//! The drop-down of Advanced Widgets (#64), rendered on the server (#229): a form field, a `<select>` with a button
//! that shows the choice and a list to choose from, with a filter when it is long, the same in every browser.
//!
//! A [`Dropdown`] chooses one value, a [`MultiDropdown`] several, shown as chips in its button. Their choices come from
//! a [`Model`]: a list in the page's state, or the data a [`DataPage`](bails::DataPage) loads for each request (#29).
//! Each is shown by a [`ChoiceRenderer`], its option's value and its label, as Bails' own
//! [`DropDownChoice`](bails::DropDownChoice), and choices next to each other in the same group, as
//! [`groups`](Dropdown::groups) gives it, go into one `<optgroup>`.
//!
//! # What the server writes
//!
//! The component's element is a wrapper, `<div class="antilia-dropdown">`, in the markup of Advanced Widgets'
//! drop-down and with the classes of [the look around it](crate::Look::around), which holds:
//!
//! - the template's `<select>`, the form control, with the field's `name`, its options and the chosen ones
//!   `selected`, `disabled` while the component is, and `aria-required` and `aria-invalid` as a field's. The form sends
//!   it as any `<select>`;
//! - the button that shows the choice (`aria-haspopup="listbox"`, `aria-expanded`, `aria-controls`): the chosen
//!   option's label, the placeholder while it has none, or for a [`MultiDropdown`] a chip for each of the first three
//!   chosen options, with an x that leaves it out, and one that says how many more there are;
//! - the list, hidden while it is closed and a popover while it is open: a filter (`role="combobox"`) when the choices
//!   are as many as [`DropdownOptions::filter_threshold`], 8 unless it says another number, which has no name, so a
//!   form never sends it; a `listbox`, `aria-multiselectable` for several, of an `option` for each choice, `aria-selected`
//!   when chosen, in a `group` for each `<optgroup>`; and the text shown when the filter matches nothing.
//!
//! The texts are the widgets' (`antilia-dropdown-…`, #89), in the page's language; [`configure`](Dropdown::configure)
//! changes them through the [`DropdownOptions`].
//!
//! # In the browser
//!
//! The module of Advanced Widgets' `@antilia/rendered`, `modules/dropdown.js` with Bails' adapter, opens the list by
//! the button, its keys and the pointer, places it under the button or above it, filters it, and moves its active
//! option with the keys; a choice is written into the `<select>`, which sends its `input` and `change` events, so a
//! form and [`on_update`](bails::ComponentExt::on_update) take it as from any `<select>`. The `<select>` is then out of
//! sight and out of the keyboard's way, and a `<label>` that names it gives the button its name and the focus, never
//! the browser's own list of the `<select>`. The filter's own `input` and `change` events go no further than the
//! module: they are never the drop-down's. A change the server refuses leaves the drop-down as it was before.
//!
//! # Without the client
//!
//! A browser that runs no script shows the `<select>` itself, a plain one or one of several, and hides the button and
//! the list: `@antilia/rendered`'s style sheet `server/dropdown.css` does so where `@media (scripting: none)` holds.
//! The form sends the `<select>` as it would the drop-down.
//!
//! # What it takes
//!
//! Input that is none of the choices, or one [disabled](Dropdown::disabled_when) on its own that the state does not
//! hold, is the error `not-a-choice`, whatever the browser sent; [required](Dropdown::required)
//! fields refuse no choice at all with `required`.

use std::collections::HashSet;
use std::future::ready;
use std::marker::PhantomData;

use bails::form::{
    ChoiceKey, ChoiceRenderer, DisabledValues, DisabledWhen, DisplayChoices, Field, FormPart, NeverDisabled,
    SortedByLabel, TagAttributes, TextChoices, ValidationError, arranged,
};
use bails::markup::{Element, ElementKind};
use bails::{
    Binding, BoxFuture, Component, Error, ErrorKind, Head, HtmlWriter, Markup, Model, PageContext, Place,
    RenderContext, Result, TrustedHtml,
};
use serde::{Deserialize, Serialize};

use crate::input::{self, Configure, Control, ControlAttributes};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The wrapper the server writes around the drop-down's `<select>`: its class is the look's.
static WRAPPER: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the wrapper of antilia-widgets' drop-down",
);

/// The attribute of a drop-down's wrapper, by which its module finds it: `data-antilia-dropdown`.
const HOST: &str = "data-antilia-dropdown";

/// The class of the wrapper of a drop-down of several choices, as Advanced Widgets' drop-down has it.
const MULTIPLE_CLASS: &str = "antilia-dropdown-multiple";

/// The number of chosen options a [`MultiDropdown`]'s button shows a chip of, as Advanced Widgets' drop-down; one more
/// chip says how many others there are.
const CHIPS: usize = 3;

/// The class of the `<select>` kept out of sight, as Advanced Widgets' drop-down has it.
const NATIVE_CLASS: &str = "antilia-dropdown-native";

/// The options of a drop-down: its texts, in the page's language, and when it shows a filter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropdownOptions {
    /// The text while nothing is chosen: `antilia-dropdown-placeholder`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// The placeholder of the filter field: `antilia-dropdown-filter`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// The text when the filter matches nothing: `antilia-dropdown-no-match`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_match: Option<String>,
    /// The chip of the chosen options a [`MultiDropdown`]'s button has no room for, `{0}` standing for their number:
    /// `antilia-dropdown-more`. The module writes the number in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
    /// The label of the x of a chip, `{0}` standing for its text: `antilia-dropdown-remove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove: Option<String>,
    /// The number of choices from which on the list has a filter; 8 when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_threshold: Option<u32>,
}

/// The number of choices from which on the list has a filter, unless the options say another.
const FILTER_THRESHOLD: u32 = 8;

impl DropdownOptions {
    /// The options with the texts of the widgets in the page's language.
    fn with_texts(cx: &RenderContext<'_>) -> Result<Self> {
        Ok(Self {
            placeholder: Some(cx.text("antilia-dropdown-placeholder")?),
            filter: Some(cx.text("antilia-dropdown-filter")?),
            no_match: Some(cx.text("antilia-dropdown-no-match")?),
            more: Some(input::text_with_placeholder(cx, "antilia-dropdown-more", "count")?),
            remove: Some(input::text_with_placeholder(cx, "antilia-dropdown-remove", "choice")?),
            filter_threshold: None,
        })
    }
}

/// How a drop-down groups its choices: the label of the group of each, or `None` for one in no group. Choices next to
/// each other with the same group go into one `<optgroup>`.
///
/// A function is one: `|country: &Country| Some(country.continent.clone())`. [`TextGroups`] shows groups by their
/// texts.
pub trait ChoiceGroups<T>: Send + Sync {
    /// The label of `choice`'s group, as the user sees it; `None` when it is in none.
    fn group(&self, choice: &T, cx: &RenderContext<'_>) -> Option<String>;
}

/// No groups: every choice stands alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoGroups;

impl<T> ChoiceGroups<T> for NoGroups {
    fn group(&self, _choice: &T, _cx: &RenderContext<'_>) -> Option<String> {
        None
    }
}

impl<T, F> ChoiceGroups<T> for F
where
    F: Fn(&T) -> Option<String> + Send + Sync,
{
    fn group(&self, choice: &T, _cx: &RenderContext<'_>) -> Option<String> {
        self(choice)
    }
}

/// Groups shown by their texts (#264): a function gives the key of each choice's group, a [`ChoiceKey`], and
/// [`TextChoices`] its text.
///
/// ```standalone_crate
/// use antilia_widgets::TextGroups;
///
/// bails::choice_texts! {
///     static CONTINENTS: "continent" = ["america", "europe"];
/// }
///
/// let groups = TextGroups::new(CONTINENTS, |code: &String| match code.as_str() {
///     "PA" | "CR" => Some("america"),
///     "ES" => Some("europe"),
///     _ => None,
/// });
/// # fn of<G: antilia_widgets::ChoiceGroups<String>>(_: G) {}
/// # of(groups);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct TextGroups<F> {
    texts: TextChoices,
    key: F,
}

impl<F> TextGroups<F> {
    /// The groups whose keys `key` gives, shown by `texts`.
    pub fn new(texts: TextChoices, key: F) -> Self {
        Self { texts, key }
    }
}

impl<T, K, F> ChoiceGroups<T> for TextGroups<F>
where
    F: Fn(&T) -> Option<K> + Send + Sync,
    K: ChoiceKey,
{
    fn group(&self, choice: &T, cx: &RenderContext<'_>) -> Option<String> {
        (self.key)(choice).map(|key| self.texts.text(&key.key(), cx))
    }
}

/// The choices of a drop-down, how they show and how they group, and what both kinds of drop-down share.
struct Choices<M, R, G, D> {
    choices: M,
    renderer: R,
    groups: G,
    disabled: D,
    required: bool,
    configure: Configure<DropdownOptions>,
}

/// Asks for the drop-down's module, that of the scroll bars of its list, and its style sheets: Advanced Widgets', the
/// server's among them.
pub(crate) fn styles(head: &mut Head<'_>) {
    head.script(modules::DROPDOWN_JS.url());
    head.script(modules::SCROLLBAR_JS.url());
    for style in [
        &assets::THEMES_CSS,
        &assets::LOOK_CSS,
        &assets::DROPDOWN_CSS,
        &assets::SERVER_DROPDOWN_CSS,
    ] {
        head.style(style.url());
    }
}

impl<M, R, G, D> Choices<M, R, G, D> {
    /// The options of the widget: the texts, then what [`configure`](Dropdown::configure) changes.
    fn options(&self, cx: &RenderContext<'_>) -> Result<DropdownOptions> {
        let mut options = DropdownOptions::with_texts(cx)?;
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        Ok(options)
    }

    /// Renders the drop-down of `markup`'s `<select>`, its options those of `choices`, those of `held`, the state's,
    /// selected, or those of the input the form kept.
    fn render<S, T>(
        &self,
        markup: &Markup,
        state: &S,
        held: Vec<String>,
        multiple: bool,
        cx: &mut RenderContext<'_>,
    ) -> Result<()>
    where
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        G: ChoiceGroups<T>,
        D: DisabledWhen<S, T>,
    {
        input::expect_element(
            markup,
            &["select"],
            if multiple { "a MultiDropdown" } else { "a Dropdown" },
        )?;
        let name = input::control_name(cx, markup)?;
        let options = self.options(cx)?;
        let look = Look::around(cx);
        let id = cx
            .markup_id(markup)
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
        let choices = self.choices.get(state);
        let choices = arranged(choices, &self.renderer, |choice| self.groups.group(choice, cx), cx);
        let disabled = DisabledValues::of(&choices, state, &self.renderer, &self.disabled);
        let chosen = if multiple {
            disabled.shown_several(cx.input(), held)
        } else {
            HashSet::from_iter(disabled.shown_one(cx.input(), held.into_iter().next()))
        };
        let mut entries: Vec<Entry> = choices
            .iter()
            .map(|choice| Entry {
                value: self.renderer.value(choice),
                label: self.renderer.label(choice, cx),
                attributes: self.renderer.attributes(choice, cx),
                group: self.groups.group(choice, cx),
                disabled: self.disabled.is_disabled(state, choice),
                is_none: false,
            })
            .collect();
        // The browser takes the first option when none is selected, so a required field would send a choice nobody made:
        // an option of none goes before the others while there is nothing chosen (#1841).
        let required = self.required || cx.is_required();
        if !multiple
            && required
            && !entries
                .iter()
                .any(|entry| entry.value.is_empty() || chosen.contains(&entry.value))
        {
            entries.insert(0, Entry::none());
        }
        let selected: Vec<bool> = entries
            .iter()
            .map(|entry| chosen.contains(&entry.value) || entry.is_none)
            .collect();
        // What the button shows, and the list marks chosen: those selected, or for one choice the one the browser
        // takes, the last selected, else the first that is not disabled.
        let shown: Vec<bool> = if multiple {
            selected.clone()
        } else {
            let index = selected
                .iter()
                .rposition(|chosen| *chosen)
                .or_else(|| entries.iter().position(|entry| !entry.disabled));
            (0..entries.len()).map(|at| Some(at) == index).collect()
        };

        let described_by = ControlAttributes::take(markup, cx, &["aria-describedby"])?;
        let mut class = look.classes(&[Part::DROPDOWN]);
        if multiple {
            class.push(' ');
            class.push_str(MULTIPLE_CLASS);
        }
        cx.set_attribute("class", &class);
        cx.set_attribute("id", &id);
        cx.set_flag(HOST);
        cx.set_attribute("data-active-class", &look.classes(&[Part::DROPDOWN_OPTION_ACTIVE]));
        if multiple {
            cx.set_attribute("data-more", options.more.as_deref().unwrap_or_default());
            cx.set_attribute("data-remove", options.remove.as_deref().unwrap_or_default());
        }
        cx.open_tag(&WRAPPER);

        let content = select_options(&entries, &selected)?;
        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: None,
            flags: if multiple { &["multiple"] } else { &[] },
        };
        described_by.give(cx);
        input::open_control(cx, markup, &id, &control, Some(NATIVE_CLASS));
        input::write(cx, &content);
        cx.close_tag(markup);

        let drawn = Drawn {
            id: &format!("{id}-control"),
            look: &look,
            options: &options,
            entries: &entries,
            shown: &shown,
            multiple,
            required,
            enabled: cx.is_enabled(),
            invalid: cx.is_invalid(),
            described_by: described_by.into_ids(),
        };
        input::write(cx, &drawn.html());
        cx.close_tag(&WRAPPER);
        Ok(())
    }
}

/// Writes a drop-down of one choice that no field holds, in the markup of a widget of its own, as the rows a table's
/// page shows (#411): its wrapper of the id `id`, its `<select>` of the attributes `attributes` with the choices,
/// each a value and its label, the one at `chosen` shown, and what the module draws of it.
pub(crate) fn write_choice(
    out: &mut HtmlWriter,
    cx: &RenderContext<'_>,
    look: &Look,
    id: &str,
    choices: &[(String, String)],
    chosen: usize,
    attributes: &[(&str, &str)],
) -> Result<()> {
    let options = DropdownOptions::with_texts(cx)?;
    let entries: Vec<Entry> = choices
        .iter()
        .map(|(value, label)| Entry {
            value: value.clone(),
            label: label.clone(),
            attributes: TagAttributes::new(),
            group: None,
            disabled: false,
            is_none: false,
        })
        .collect();
    let shown: Vec<bool> = (0..entries.len()).map(|at| at == chosen).collect();
    let enabled = cx.is_enabled();
    out.markup("<div");
    out.attribute("class", &look.classes(&[Part::DROPDOWN]));
    out.attribute("id", id);
    out.attribute(HOST, "");
    out.attribute("data-active-class", &look.classes(&[Part::DROPDOWN_OPTION_ACTIVE]));
    out.markup("><select");
    let control = format!("{id}-control");
    out.attribute("id", &control);
    out.attribute("class", NATIVE_CLASS);
    for (name, value) in attributes {
        out.attribute(name, value);
    }
    if !enabled {
        out.markup(" disabled");
    }
    out.markup(">");
    out.trusted(&TrustedHtml::trust(select_options(&entries, &shown)?));
    out.markup("</select>");
    let drawn = Drawn {
        id: &control,
        look,
        options: &options,
        entries: &entries,
        shown: &shown,
        multiple: false,
        required: true,
        enabled,
        invalid: false,
        described_by: None,
    };
    out.trusted(&TrustedHtml::trust(drawn.html()));
    out.markup("</div>");
    Ok(())
}

/// A choice as the drop-down writes it: its option's value, its label, its attributes, its group, and whether it is
/// disabled.
struct Entry {
    value: String,
    label: String,
    attributes: TagAttributes,
    group: Option<String>,
    disabled: bool,
    /// Whether it is the option of none the drop-down writes itself.
    is_none: bool,
}

impl Entry {
    /// The option of none a required drop-down writes while nothing is chosen, shown as the placeholder.
    fn none() -> Self {
        Self {
            value: String::new(),
            label: String::new(),
            attributes: TagAttributes::new(),
            group: None,
            disabled: false,
            is_none: true,
        }
    }
}

/// The `<option>`s of the `<select>`, in `<optgroup>`s by their groups, those `selected` so.
fn select_options(entries: &[Entry], selected: &[bool]) -> Result<String> {
    let mut out = HtmlWriter::new();
    let mut group: Option<&str> = None;
    for (entry, selected) in entries.iter().zip(selected) {
        let next = entry.group.as_deref();
        if next != group {
            if group.is_some() {
                out.markup("</optgroup>");
            }
            if let Some(label) = next {
                out.markup("<optgroup");
                out.attribute("label", label);
                out.markup(">");
            }
            group = next;
        }
        out.markup("<option");
        out.attribute("value", &entry.value);
        if *selected {
            out.markup(" selected");
        }
        if entry.disabled {
            out.markup(" disabled");
        }
        entry.attributes.write_option(&mut out)?;
        out.markup(">");
        out.text(&entry.label);
        out.markup("</option>");
    }
    if group.is_some() {
        out.markup("</optgroup>");
    }
    Ok(out.into_string())
}

/// What the server draws of the drop-down after its `<select>`: the button, the list, and the parts the module copies.
struct Drawn<'a> {
    /// The id of the `<select>`, which the ids of the other parts start with.
    id: &'a str,
    look: &'a Look,
    options: &'a DropdownOptions,
    entries: &'a [Entry],
    /// Whether each choice is shown as chosen.
    shown: &'a [bool],
    multiple: bool,
    required: bool,
    enabled: bool,
    invalid: bool,
    /// The ids of what describes the `<select>`, which the button tells for it.
    described_by: Option<String>,
}

impl Drawn<'_> {
    /// The HTML of the button, the list and the parts.
    fn html(&self) -> String {
        let mut out = HtmlWriter::new();
        self.button(&mut out);
        self.menu(&mut out);
        self.parts(&mut out);
        out.into_string()
    }

    /// The classes of the element of the parts `parts` in the look.
    fn classes(&self, parts: &[Part]) -> String {
        self.look.classes(parts)
    }

    /// The labels of the choices shown as chosen, in their order.
    fn chosen(&self) -> Vec<(usize, &str)> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(at, _)| self.shown[*at])
            .map(|(at, entry)| (at, entry.label.as_str()))
            .collect()
    }

    /// The placeholder's text: the label of the choice of none, if it has one.
    fn placeholder(&self) -> &str {
        self.entries
            .iter()
            .find(|entry| entry.value.is_empty() && !entry.label.is_empty())
            .map(|entry| entry.label.as_str())
            .or(self.options.placeholder.as_deref())
            .unwrap_or_default()
    }

    /// The button that shows the choice and opens the list.
    fn button(&self, out: &mut HtmlWriter) {
        let chosen: Vec<(usize, &str)> = self
            .chosen()
            .into_iter()
            .filter(|(at, label)| !label.is_empty() && !self.entries[*at].value.is_empty())
            .collect();
        out.markup("<button type=\"button\"");
        out.attribute("class", &self.classes(&[Part::DROPDOWN_TOGGLE]));
        out.attribute("id", &format!("{}-toggle", self.id));
        out.markup(" aria-haspopup=\"listbox\" aria-expanded=\"false\"");
        out.attribute("aria-controls", &format!("{}-list", self.id));
        if self.required {
            out.markup(" aria-required=\"true\"");
        }
        if self.invalid {
            out.markup(" aria-invalid=\"true\"");
        }
        if let Some(ids) = &self.described_by {
            out.attribute("aria-describedby", ids);
        }
        if !self.enabled {
            out.markup(" disabled");
        }
        if !chosen.is_empty() {
            let labels: Vec<&str> = chosen.iter().map(|(_, label)| *label).collect();
            out.attribute("title", &labels.join(", "));
        }
        out.markup(">");
        if chosen.is_empty() {
            out.markup("<span");
            out.attribute(
                "class",
                &self.classes(&[Part::DROPDOWN_VALUE, Part::DROPDOWN_PLACEHOLDER]),
            );
            out.markup(">");
            out.text(self.placeholder());
            out.markup("</span>");
        } else {
            out.markup("<span");
            out.attribute("class", &self.classes(&[Part::DROPDOWN_VALUE]));
            out.markup(">");
            if self.multiple {
                for (at, label) in chosen.iter().take(CHIPS) {
                    self.chip(out, Some((*at, label)));
                }
                if chosen.len() > CHIPS {
                    let more = self.more(chosen.len() - CHIPS);
                    self.more_chip(out, Some(&more));
                }
            } else {
                out.text(chosen[0].1);
            }
            out.markup("</span>");
        }
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::DROPDOWN_ARROW]));
        out.markup("></span></button>");
    }

    /// A chip of a chosen option, at its index with its label, without the x when it or the component is disabled; an
    /// empty one for the module to copy without them.
    fn chip(&self, out: &mut HtmlWriter, choice: Option<(usize, &str)>) {
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::CHIP]));
        out.attribute("data-index", &choice.map(|(at, _)| at.to_string()).unwrap_or_default());
        out.markup("><span");
        out.attribute("class", &self.classes(&[Part::CHIP_TEXT]));
        out.markup(">");
        if let Some((_, label)) = choice {
            out.text(label);
        }
        out.markup("</span>");
        if !self.enabled || choice.is_some_and(|(at, _)| self.entries[at].disabled) {
            out.markup("</span>");
            return;
        }
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::CHIP_REMOVE]));
        out.markup(" role=\"button\"");
        if let Some((_, label)) = choice {
            let remove = self.options.remove.as_deref().unwrap_or_default().replace("{0}", label);
            out.attribute("aria-label", &remove);
            out.attribute("title", &remove);
        }
        out.markup("></span></span>");
    }

    /// The text of the chip of `count` chosen options the button shows no chip of.
    fn more(&self, count: usize) -> String {
        self.options
            .more
            .as_deref()
            .unwrap_or_default()
            .replace("{0}", &count.to_string())
    }

    /// The chip of the chosen options the button shows no chip of, with its `text`; an empty one for the module.
    fn more_chip(&self, out: &mut HtmlWriter, text: Option<&str>) {
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::CHIP, Part::CHIP_MORE]));
        out.markup("><span");
        out.attribute("class", &self.classes(&[Part::CHIP_TEXT]));
        out.markup(">");
        out.text(text.unwrap_or_default());
        out.markup("</span></span>");
    }

    /// The list, closed: its filter when it is long, its options, and the text when the filter matches none.
    fn menu(&self, out: &mut HtmlWriter) {
        let list = format!("{}-list", self.id);
        out.markup("<div");
        out.attribute("class", &self.classes(&[Part::DROPDOWN_MENU]));
        out.markup(" hidden popover=\"manual\">");
        let threshold = self.options.filter_threshold.unwrap_or(FILTER_THRESHOLD);
        if u32::try_from(self.entries.len()).unwrap_or(u32::MAX) >= threshold {
            out.markup("<input");
            out.attribute("class", &self.classes(&[Part::DROPDOWN_FILTER]));
            out.markup(
                " type=\"search\" autocomplete=\"off\" role=\"combobox\" aria-autocomplete=\"list\" \
                 aria-expanded=\"true\"",
            );
            out.attribute("aria-controls", &list);
            out.attribute("placeholder", self.options.filter.as_deref().unwrap_or_default());
            out.markup(">");
        }
        out.markup("<div class=\"antilia-scrollbar\"><ul");
        out.attribute("class", &self.classes(&[Part::DROPDOWN_LIST]));
        out.attribute("id", &list);
        out.markup(" tabindex=\"-1\" role=\"listbox\"");
        if self.multiple {
            out.markup(" aria-multiselectable=\"true\"");
        }
        out.markup(">");
        let mut group: Option<&str> = None;
        let mut groups = 0;
        for (at, entry) in self.entries.iter().enumerate() {
            let next = entry.group.as_deref();
            if next != group {
                if group.is_some() {
                    out.markup("</ul></li>");
                }
                if let Some(label) = next {
                    let id = format!("{}-group-{groups}", self.id);
                    groups += 1;
                    out.markup("<li");
                    out.attribute("class", &self.classes(&[Part::DROPDOWN_GROUP]));
                    out.markup(" role=\"group\"");
                    out.attribute("aria-labelledby", &id);
                    out.markup("><div");
                    out.attribute("class", &self.classes(&[Part::DROPDOWN_GROUP_LABEL]));
                    out.attribute("id", &id);
                    out.markup(" role=\"presentation\">");
                    out.text(label);
                    out.markup("</div><ul");
                    out.attribute("class", &self.classes(&[Part::DROPDOWN_GROUP_LIST]));
                    out.markup(" role=\"none\">");
                }
                group = next;
            }
            self.option(out, at, entry);
        }
        if group.is_some() {
            out.markup("</ul></li>");
        }
        out.markup("</ul></div><div");
        out.attribute("class", &self.classes(&[Part::DROPDOWN_EMPTY]));
        out.markup(" hidden>");
        out.text(self.options.no_match.as_deref().unwrap_or_default());
        out.markup("</div></div>");
    }

    /// The list's option of the choice at `at`.
    fn option(&self, out: &mut HtmlWriter, at: usize, entry: &Entry) {
        out.markup("<li");
        let class = if entry.value.is_empty() {
            self.classes(&[Part::DROPDOWN_OPTION, Part::DROPDOWN_OPTION_NONE])
        } else {
            self.classes(&[Part::DROPDOWN_OPTION])
        };
        entry.attributes.write_shown(&class, out);
        out.attribute("id", &format!("{}-option-{at}", self.id));
        out.markup(" role=\"option\"");
        out.attribute("data-index", &at.to_string());
        out.markup(if self.shown[at] {
            " aria-selected=\"true\""
        } else {
            " aria-selected=\"false\""
        });
        if entry.disabled {
            out.markup(" aria-disabled=\"true\"");
        }
        out.markup(">");
        if self.multiple {
            out.markup("<span");
            out.attribute("class", &self.classes(&[Part::DROPDOWN_CHECK]));
            out.markup("></span>");
        }
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::DROPDOWN_TEXT]));
        out.markup(">");
        out.text(&entry.label);
        out.markup("</span></li>");
    }

    /// The parts the module copies as the choice changes in the browser, in a `<template>`: the value, the
    /// placeholder, and for several choices a chip and the chip of those the button has no room for.
    fn parts(&self, out: &mut HtmlWriter) {
        out.markup("<template><span");
        out.attribute("class", &self.classes(&[Part::DROPDOWN_VALUE]));
        out.markup("></span><span");
        out.attribute(
            "class",
            &self.classes(&[Part::DROPDOWN_VALUE, Part::DROPDOWN_PLACEHOLDER]),
        );
        out.markup(">");
        out.text(self.placeholder());
        out.markup("</span>");
        if self.multiple {
            self.chip(out, None);
            self.more_chip(out, None);
        }
        out.markup("</template>");
    }
}

/// A drop-down of one choice: a form field whose value is a `T` in the state, through a lens, chosen among those a
/// model gives; see the [module](self).
///
/// A choice that may be left empty is an `Option`, with `None` among the choices as the option of value `""`; while it
/// is chosen, the drop-down shows its label dimmed, or its placeholder if the label is empty.
/// [Required](Self::required), the field refuses it, and needs no `None` among the choices: while the state's value is
/// none of them, the drop-down writes an empty option itself, so the form never sends a choice nobody made.
///
/// ```
/// use bails::lens;
/// use antilia_widgets::Dropdown;
///
/// #[derive(Clone, PartialEq)]
/// struct Country {
///     code: &'static str,
///     name: &'static str,
///     continent: &'static str,
/// }
///
/// struct Address {
///     country: Option<Country>,
/// }
///
/// fn countries(_: &Address) -> Vec<Option<Country>> {
///     vec![
///         None,
///         Some(Country { code: "PA", name: "Panamá", continent: "America" }),
///         Some(Country { code: "ES", name: "España", continent: "Europe" }),
///     ]
/// }
///
/// let country = Dropdown::new(lens!(Address => country), countries)
///     .renderer((
///         |c: &Option<Country>| c.as_ref().map_or("", |c| c.code).to_owned(),
///         |c: &Option<Country>| c.as_ref().map_or("", |c| c.name).to_owned(),
///     ))
///     .groups(|c: &Option<Country>| c.as_ref().map(|c| c.continent.to_owned()))
///     .required();
/// # fn of<C: bails::Component<Address>>(_: C) {}
/// # of(country);
/// ```
pub struct Dropdown<L, M, R = DisplayChoices, G = NoGroups, D = NeverDisabled, K = Place> {
    lens: L,
    list: Choices<M, R, G, D>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, M, K> Dropdown<L, M, DisplayChoices, NoGroups, NeverDisabled, K> {
    /// A drop-down of the place `lens` points at, among the choices `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer: DisplayChoices,
                groups: NoGroups,
                disabled: NeverDisabled,
                required: false,
                configure: None,
            },
        }
    }
}

impl<L, M, R, G, D, K> Dropdown<L, M, R, G, D, K> {
    /// The same drop-down, its choices shown by `renderer`: their options' values, labels and attributes, whose classes,
    /// `title`, `lang` and `dir` the options of the list have too.
    pub fn renderer<R2>(self, renderer: R2) -> Dropdown<L, M, R2, G, D, K> {
        let Choices {
            choices,
            groups,
            disabled,
            required,
            configure,
            ..
        } = self.list;
        Dropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer,
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first, and the choices of a group in it. What the field takes does not change.
    pub fn sorted_by_label(self) -> Dropdown<L, M, SortedByLabel<R>, G, D, K> {
        let Choices {
            choices,
            renderer,
            groups,
            disabled,
            required,
            configure,
            ..
        } = self.list;
        Dropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer: SortedByLabel(renderer),
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, its choices in the groups `groups` gives them.
    pub fn groups<G2>(self, groups: G2) -> Dropdown<L, M, R, G2, D, K> {
        let Choices {
            choices,
            renderer,
            disabled,
            required,
            configure,
            ..
        } = self.list;
        Dropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer,
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> Dropdown<L, M, R, G, D2, K> {
        let Choices {
            choices,
            renderer,
            groups,
            required,
            configure,
            ..
        } = self.list;
        Dropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer,
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, which refuses the option of value `""`, and no choice at all.
    pub fn required(mut self) -> Self {
        self.list.required = true;
        self
    }

    /// The same drop-down, whose options `configure` changes once they hold the texts: a filter from more or fewer
    /// choices, another placeholder.
    pub fn configure(mut self, configure: impl Fn(&mut DropdownOptions) + Send + Sync + 'static) -> Self {
        self.list.configure = Some(Box::new(configure));
        self
    }
}

impl<S, L, M, R, G, D, T, K> Component<S> for Dropdown<L, M, R, G, D, K>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
    D: DisabledWhen<S, T>,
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
        let held = self.lens.read(state, |value| self.list.renderer.value(value));
        self.list.render(markup, state, held.into_iter().collect(), false, cx)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        styles(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, M, R, G, D, T, K> Field<S> for Dropdown<L, M, R, G, D, K>
where
    L: Binding<S, K, Value = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
    D: DisabledWhen<S, T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.list.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state, cx.is_required())))
    }
}

impl<L, M, R, G, D, K> Dropdown<L, M, R, G, D, K> {
    /// Writes the choice whose option's value is the first of `input` into `state`.
    /// `required` as a rule of the state says, besides the field's own.
    fn choose<S, T>(&self, input: &[String], state: &mut S, required: bool) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = T>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        D: DisabledWhen<S, T>,
    {
        let choices = self.list.choices.get(state);
        let disabled = DisabledValues::of(&choices, state, &self.list.renderer, &self.list.disabled);
        let held = self.lens.read(state, |value| self.list.renderer.value(value));
        let Some(sent) = disabled.take_one(input, held.as_deref(), required || self.list.required)? else {
            return Ok(());
        };
        let choice = choices
            .into_iter()
            .find(|choice| self.list.renderer.value(choice) == sent)
            .ok_or_else(|| ValidationError::new("not-a-choice"))?;
        self.lens.write(state, choice);
        Ok(())
    }
}

/// A drop-down of several choices: a form field whose value is a `Vec<T>` in the state, through a lens, the choices
/// a model gives that are chosen, in their order; see the [module](self). Its button shows them as chips, each with an
/// x that leaves it out.
///
/// [Required](Self::required), at least one must be chosen.
///
/// ```
/// use bails::lens;
/// use antilia_widgets::MultiDropdown;
///
/// struct Pizza {
///     toppings: Vec<String>,
/// }
///
/// let toppings = MultiDropdown::new(lens!(Pizza => toppings), |_: &Pizza| {
///     vec!["Ham".to_owned(), "Olives".to_owned(), "Pineapple".to_owned()]
/// })
/// .required();
/// # fn of<C: bails::Component<Pizza>>(_: C) {}
/// # of(toppings);
/// ```
pub struct MultiDropdown<L, M, R = DisplayChoices, G = NoGroups, D = NeverDisabled, K = Place> {
    lens: L,
    list: Choices<M, R, G, D>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, M, K> MultiDropdown<L, M, DisplayChoices, NoGroups, NeverDisabled, K> {
    /// A drop-down of several choices of the place `lens` points at, among the choices `choices` gives, each shown as
    /// it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer: DisplayChoices,
                groups: NoGroups,
                disabled: NeverDisabled,
                required: false,
                configure: None,
            },
        }
    }
}

impl<L, M, R, G, D, K> MultiDropdown<L, M, R, G, D, K> {
    /// The same drop-down, its choices shown by `renderer`: their options' values, labels and attributes, whose classes,
    /// `title`, `lang` and `dir` the options of the list have too.
    pub fn renderer<R2>(self, renderer: R2) -> MultiDropdown<L, M, R2, G, D, K> {
        let Choices {
            choices,
            groups,
            disabled,
            required,
            configure,
            ..
        } = self.list;
        MultiDropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer,
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same field, which shows its choices in the order of their labels, those of the [renderer](Self::renderer) it
    /// has by now, as a dictionary of the component's language orders them (#1847), and not in the one they are given
    /// in. The empty choice stays first, and the choices of a group in it. What the field takes does not change.
    pub fn sorted_by_label(self) -> MultiDropdown<L, M, SortedByLabel<R>, G, D, K> {
        let Choices {
            choices,
            renderer,
            groups,
            disabled,
            required,
            configure,
            ..
        } = self.list;
        MultiDropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer: SortedByLabel(renderer),
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, its choices in the groups `groups` gives them.
    pub fn groups<G2>(self, groups: G2) -> MultiDropdown<L, M, R, G2, D, K> {
        let Choices {
            choices,
            renderer,
            disabled,
            required,
            configure,
            ..
        } = self.list;
        MultiDropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer,
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, the choices `disabled` says, from the state, disabled (#335): see [`DisabledWhen`].
    pub fn disabled_when<D2>(self, disabled: D2) -> MultiDropdown<L, M, R, G, D2, K> {
        let Choices {
            choices,
            renderer,
            groups,
            required,
            configure,
            ..
        } = self.list;
        MultiDropdown {
            lens: self.lens,
            _kind: PhantomData,
            list: Choices {
                choices,
                renderer,
                groups,
                disabled,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, which refuses no choice at all.
    pub fn required(mut self) -> Self {
        self.list.required = true;
        self
    }

    /// The same drop-down, whose options `configure` changes once they hold the texts.
    pub fn configure(mut self, configure: impl Fn(&mut DropdownOptions) + Send + Sync + 'static) -> Self {
        self.list.configure = Some(Box::new(configure));
        self
    }
}

impl<S, L, M, R, G, D, T, K> Component<S> for MultiDropdown<L, M, R, G, D, K>
where
    L: Binding<S, K, Value = Vec<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
    D: DisabledWhen<S, T>,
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
        self.list.render(markup, state, self.held(state), true, cx)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        styles(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, M, R, G, D, T, K> Field<S> for MultiDropdown<L, M, R, G, D, K>
where
    L: Binding<S, K, Value = Vec<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
    D: DisabledWhen<S, T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.list.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state, cx.is_required())))
    }
}

impl<L, M, R, G, D, K> MultiDropdown<L, M, R, G, D, K> {
    /// The values of the choices `state` holds.
    fn held<S, T>(&self, state: &S) -> Vec<String>
    where
        L: Binding<S, K, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
    {
        self.lens
            .read(state, |values| {
                values.iter().map(|value| self.list.renderer.value(value)).collect()
            })
            .unwrap_or_default()
    }

    /// Writes the choices whose options' values `input` holds into `state`, in the order of the choices.
    /// `required` as a rule of the state says, besides the field's own.
    fn choose<S, T>(&self, input: &[String], state: &mut S, required: bool) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = Vec<T>>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        D: DisabledWhen<S, T>,
    {
        let choices = self.list.choices.get(state);
        let disabled = DisabledValues::of(&choices, state, &self.list.renderer, &self.list.disabled);
        let held = self.held(state);
        let sent = input.iter().map(String::as_str).filter(|value| !value.is_empty());
        let taken = disabled.take_several(sent, &held)?;
        if taken.is_empty() && (required || self.list.required) {
            return Err(input::required());
        }
        let values: Vec<String> = choices.iter().map(|choice| self.list.renderer.value(choice)).collect();
        let known: HashSet<&str> = values.iter().map(String::as_str).collect();
        if !taken.is_subset(&known) {
            return Err(ValidationError::new("not-a-choice"));
        }
        let chosen = choices
            .into_iter()
            .zip(values)
            .filter(|(_, value)| taken.contains(value.as_str()))
            .map(|(choice, _)| choice)
            .collect();
        self.lens.write(state, chosen);
        Ok(())
    }
}
