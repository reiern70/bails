//! The drop-down of Advanced Widgets (#64): a form field drawn by `@antilia/core` (`dropdown.ts`) over a `<select>`,
//! with a button that shows the choice and a list to choose from, with a filter when it is long, the same in every
//! browser.
//!
//! A [`Dropdown`] chooses one value, a [`MultiDropdown`] several, shown as chips in its button. Their choices come from
//! a [`Model`]: a list in the page's state, or the data a [`DataPage`](bails::DataPage) loads for each request (#29).
//! Each is shown by a [`ChoiceRenderer`], its option's value and its label, as Bails' own
//! [`DropDownChoice`](bails::DropDownChoice), and choices next to each other in the same group, as
//! [`groups`](Dropdown::groups) gives it, go into one `<optgroup>`.
//!
//! The `<select>` stays in the page, hidden, and holds the choice: the form sends it as any `<select>`, and a page
//! without the widget's script shows the browser's own. Input that is none of the choices is the error
//! `not-a-choice`.
//!
//! Its texts are the widgets' (`antilia-dropdown-…`, #89); [`configure`](Dropdown::configure) changes its
//! [`DropdownOptions`].

use std::future::ready;

use bails::form::{ChoiceRenderer, DisplayChoices, Field, FormPart, ValidationError};
use bails::{BoxFuture, Component, Head, HtmlWriter, Lens, Markup, Model, PageContext, RenderContext, Result};
use serde::{Deserialize, Serialize};

use crate::input::{self, Configure, Control, wrapper};
use crate::{Widget, assets};

/// The wrapper the drop-down draws in.
static WRAPPER: Markup = wrapper!("antilia-dropdown");

/// The drop-down as a [`Widget`]: `data-antilia="dropdown"`.
struct DropdownWidget;

impl Widget for DropdownWidget {
    const NAME: &'static str = "dropdown";
    type Options = DropdownOptions;

    fn script() -> &'static bails::asset::Asset {
        &assets::DROPDOWN_JS
    }

    fn styles() -> Vec<&'static bails::asset::Asset> {
        vec![&assets::LOOK_CSS, &assets::DROPDOWN_CSS]
    }
}

/// The options of a drop-down, as `@antilia/core`'s `DropdownOptions`: its texts, in the page's language, and when it
/// shows a filter.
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
    /// `antilia-dropdown-more`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
    /// The label of the x of a chip, `{0}` standing for its text: `antilia-dropdown-remove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove: Option<String>,
    /// The number of choices from which on the list has a filter; 8 when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_threshold: Option<u32>,
}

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
/// A function is one: `|country: &Country| Some(country.continent.clone())`.
pub trait ChoiceGroups<T>: Send + Sync {
    /// The label of `choice`'s group; `None` when it is in none.
    fn group(&self, choice: &T) -> Option<String>;
}

/// No groups: every choice stands alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoGroups;

impl<T> ChoiceGroups<T> for NoGroups {
    fn group(&self, _choice: &T) -> Option<String> {
        None
    }
}

impl<T, F> ChoiceGroups<T> for F
where
    F: Fn(&T) -> Option<String> + Send + Sync,
{
    fn group(&self, choice: &T) -> Option<String> {
        self(choice)
    }
}

/// The choices of a drop-down, how they show and how they group, and what both kinds of drop-down share.
struct Choices<M, R, G> {
    choices: M,
    renderer: R,
    groups: G,
    required: bool,
    configure: Configure<DropdownOptions>,
}

impl<M, R, G> Choices<M, R, G> {
    /// The options of the widget: the texts, then what [`configure`](Dropdown::configure) changes.
    fn options(&self, cx: &RenderContext<'_>) -> Result<DropdownOptions> {
        let mut options = DropdownOptions::with_texts(cx)?;
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        Ok(options)
    }

    /// Renders the drop-down of `markup`'s `<select>`, its options those of `choices`, those of `chosen` selected.
    fn render<S, T>(
        &self,
        markup: &Markup,
        state: &S,
        chosen: &[String],
        multiple: bool,
        cx: &mut RenderContext<'_>,
    ) -> Result<()>
    where
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
        G: ChoiceGroups<T>,
    {
        input::expect_element(
            markup,
            &["select"],
            if multiple { "a MultiDropdown" } else { "a Dropdown" },
        )?;
        let name = input::control_name(cx, markup)?;
        let options = self.options(cx)?;
        let mut out = HtmlWriter::new();
        let mut group: Option<String> = None;
        for choice in self.choices.get(state) {
            let value = self.renderer.value(&choice);
            let label = self.renderer.label(&choice, cx);
            let next = self.groups.group(&choice);
            if next != group {
                if group.is_some() {
                    out.markup("</optgroup>");
                }
                if let Some(label) = &next {
                    out.markup("<optgroup");
                    out.attribute("label", label);
                    out.markup(">");
                }
                group = next;
            }
            out.markup("<option");
            out.attribute("value", &value);
            if chosen.contains(&value) {
                out.markup(" selected");
            }
            out.markup(">");
            out.text(&label);
            out.markup("</option>");
        }
        if group.is_some() {
            out.markup("</optgroup>");
        }
        let content = out.into_string();

        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: None,
            attributes: &[],
            flags: if multiple { &["multiple"] } else { &[] },
            content: &content,
        };
        input::open::<DropdownWidget>(cx, markup, &WRAPPER, &options, &control)?;
        input::write(cx, &content);
        input::close(cx, markup, &WRAPPER);
        Ok(())
    }
}

/// A drop-down of one choice: a form field whose value is a `T` in the state, through a lens, chosen among those a
/// model gives; see the [module](self).
///
/// A choice that may be left empty is an `Option`, with `None` among the choices as the option of value `""`; with an
/// empty label, the drop-down shows its placeholder while it is chosen. [Required](Self::required), the field
/// refuses it.
///
/// ```
/// use bails::lens;
/// use bails_widgets::Dropdown;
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
pub struct Dropdown<L, M, R = DisplayChoices, G = NoGroups> {
    lens: L,
    list: Choices<M, R, G>,
}

impl<L, M> Dropdown<L, M> {
    /// A drop-down of the place `lens` points at, among the choices `choices` gives, each shown as it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            list: Choices {
                choices,
                renderer: DisplayChoices,
                groups: NoGroups,
                required: false,
                configure: None,
            },
        }
    }
}

impl<L, M, R, G> Dropdown<L, M, R, G> {
    /// The same drop-down, its choices shown by `renderer`: their options' values and labels.
    pub fn renderer<R2>(self, renderer: R2) -> Dropdown<L, M, R2, G> {
        let Choices {
            choices,
            groups,
            required,
            configure,
            ..
        } = self.list;
        Dropdown {
            lens: self.lens,
            list: Choices {
                choices,
                renderer,
                groups,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, its choices in the groups `groups` gives them.
    pub fn groups<G2>(self, groups: G2) -> Dropdown<L, M, R, G2> {
        let Choices {
            choices,
            renderer,
            required,
            configure,
            ..
        } = self.list;
        Dropdown {
            lens: self.lens,
            list: Choices {
                choices,
                renderer,
                groups,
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

impl<S, L, M, R, G, T> Component<S> for Dropdown<L, M, R, G>
where
    L: Lens<S, Target = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let chosen: Vec<String> = match cx.input() {
            Some(input) => input.iter().take(1).cloned().collect(),
            None => self
                .lens
                .get(state)
                .map(|value| self.list.renderer.value(value))
                .into_iter()
                .collect(),
        };
        self.list.render(markup, state, &chosen, false, cx)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<DropdownWidget>(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, M, R, G, T> Field<S> for Dropdown<L, M, R, G>
where
    L: Lens<S, Target = T>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state)))
    }
}

impl<L, M, R, G> Dropdown<L, M, R, G> {
    /// Writes the choice whose option's value is the first of `input` into `state`.
    fn choose<S, T>(&self, input: &[String], state: &mut S) -> std::result::Result<(), ValidationError>
    where
        L: Lens<S, Target = T>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
    {
        let Some(sent) = input.first() else {
            return if self.list.required {
                Err(input::required())
            } else {
                Ok(())
            };
        };
        if sent.is_empty() && self.list.required {
            return Err(input::required());
        }
        let choice = self
            .list
            .choices
            .get(state)
            .into_iter()
            .find(|choice| self.list.renderer.value(choice) == *sent)
            .ok_or_else(|| ValidationError::new("not-a-choice"))?;
        self.lens.set(state, choice);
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
/// use bails_widgets::MultiDropdown;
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
pub struct MultiDropdown<L, M, R = DisplayChoices, G = NoGroups> {
    lens: L,
    list: Choices<M, R, G>,
}

impl<L, M> MultiDropdown<L, M> {
    /// A drop-down of several choices of the place `lens` points at, among the choices `choices` gives, each shown as
    /// it displays.
    pub fn new(lens: L, choices: M) -> Self {
        Self {
            lens,
            list: Choices {
                choices,
                renderer: DisplayChoices,
                groups: NoGroups,
                required: false,
                configure: None,
            },
        }
    }
}

impl<L, M, R, G> MultiDropdown<L, M, R, G> {
    /// The same drop-down, its choices shown by `renderer`: their options' values and labels.
    pub fn renderer<R2>(self, renderer: R2) -> MultiDropdown<L, M, R2, G> {
        let Choices {
            choices,
            groups,
            required,
            configure,
            ..
        } = self.list;
        MultiDropdown {
            lens: self.lens,
            list: Choices {
                choices,
                renderer,
                groups,
                required,
                configure,
            },
        }
    }

    /// The same drop-down, its choices in the groups `groups` gives them.
    pub fn groups<G2>(self, groups: G2) -> MultiDropdown<L, M, R, G2> {
        let Choices {
            choices,
            renderer,
            required,
            configure,
            ..
        } = self.list;
        MultiDropdown {
            lens: self.lens,
            list: Choices {
                choices,
                renderer,
                groups,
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

impl<S, L, M, R, G, T> Component<S> for MultiDropdown<L, M, R, G>
where
    L: Lens<S, Target = Vec<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let chosen: Vec<String> = match cx.input() {
            Some(input) => input.to_vec(),
            None => self
                .lens
                .get(state)
                .map(|values| values.iter().map(|value| self.list.renderer.value(value)).collect())
                .unwrap_or_default(),
        };
        self.list.render(markup, state, &chosen, true, cx)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<DropdownWidget>(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, M, R, G, T> Field<S> for MultiDropdown<L, M, R, G>
where
    L: Lens<S, Target = Vec<T>>,
    M: Model<S, Value = Vec<T>>,
    R: ChoiceRenderer<T>,
    G: ChoiceGroups<T>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state)))
    }
}

impl<L, M, R, G> MultiDropdown<L, M, R, G> {
    /// Writes the choices whose options' values `input` holds into `state`, in the order of the choices.
    fn choose<S, T>(&self, input: &[String], state: &mut S) -> std::result::Result<(), ValidationError>
    where
        L: Lens<S, Target = Vec<T>>,
        M: Model<S, Value = Vec<T>>,
        R: ChoiceRenderer<T>,
    {
        let sent: Vec<&str> = input
            .iter()
            .map(String::as_str)
            .filter(|value| !value.is_empty())
            .collect();
        if sent.is_empty() && self.list.required {
            return Err(input::required());
        }
        let choices = self.list.choices.get(state);
        let values: Vec<String> = choices.iter().map(|choice| self.list.renderer.value(choice)).collect();
        if sent.iter().any(|value| !values.iter().any(|known| known == value)) {
            return Err(ValidationError::new("not-a-choice"));
        }
        let chosen = choices
            .into_iter()
            .zip(values)
            .filter(|(_, value)| sent.contains(&value.as_str()))
            .map(|(choice, _)| choice)
            .collect();
        self.lens.set(state, chosen);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_are_written_as_the_browser_side_reads_them() {
        let options = DropdownOptions {
            placeholder: Some("Choose…".into()),
            no_match: Some("No matches".into()),
            more: Some("+{0} more".into()),
            filter_threshold: Some(5),
            ..DropdownOptions::default()
        };

        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"placeholder":"Choose…","noMatch":"No matches","more":"+{0} more","filterThreshold":5}"#
        );
    }
}
