//! The auto-complete of Advanced Widgets (#64), rendered on the server (#229): a form field whose choices the server
//! finds as the user types, an `<input>` the form sends, with a box to type in and the list of what was found.
//!
//! A [`ChoiceProvider`] finds them: the choices whose labels match what was typed, from the database or anywhere, the
//! key of each, which the form sends, its label, which the user sees, and the choice of a key, which is what the field
//! writes into the state.
//!
//! An [`Autocomplete`] chooses one, an `Option` in the state, and a [`MultiAutocomplete`] several, a `Vec`; both show
//! what is chosen as chips. A key the provider has no choice of is the error `not-a-choice`.
//!
//! # What the server writes
//!
//! The component's element is a wrapper, `<div class="antilia-autocomplete">`, in the markup of Advanced Widgets'
//! auto-complete and with the classes of [the look around it](crate::Look::around), which holds:
//!
//! - the template's `<input>`, the form control, with the field's `name`, the keys chosen as its value, apart by
//!   commas, `disabled` while the component is, and `aria-required` and `aria-invalid` as a field's;
//! - the field: a chip for each choice, with an x that takes it out, and the box to type in (`role="combobox"`), which
//!   has no name, so a form never sends it, and is hidden while an [`Autocomplete`] has its choice;
//! - the list, empty, hidden while it is closed and a popover while it is open, and its status, which says that it
//!   searches or found nothing;
//! - in a `<template>`, the parts the module copies: an option, the mark of a match and a chip.
//!
//! The texts are the widgets' (`antilia-autocomplete-…`, #89); [`configure`](Autocomplete::configure) changes them,
//! and from how many characters on it asks for choices, through the [`AutocompleteOptions`].
//!
//! # In the browser
//!
//! Bails' own module, `modules/autocomplete.js`, asks for the choices at the component's resource `choices` (#27), the
//! page's URL with `?r=<path>.choices&term=<text>` and the token of the page's state, once the user stops typing for
//! 200 ms; the answer is JSON, `[{"id":"7","label":"Ana"}]`, and an answer to what the user has typed past is dropped.
//! The module shows the choices in the list, the parts of their labels that match the words typed marked, regardless of
//! case and accents, and moves the active one by the keys and the pointer. A choice becomes a chip, and the `<input>`
//! holds the choices as a JSON array with their labels, `[{"id":"7","label":"Ana"}]`, so a page that refuses the form
//! shows the chips it keeps with them; it sends its `input` and `change` events, so a form and
//! [`on_update`](bails::ComponentExt::on_update) take it. The box's own `input` and `change` events go no further than
//! the module. The `<input>` is out of sight and out of the keyboard's way, and a `<label>` that names it gives the box
//! its name and the focus. A change the server refuses leaves the auto-complete as it was before.
//!
//! # Without the client
//!
//! A browser that runs no script shows the `<input>` itself, with the keys chosen, apart by commas, and hides the field
//! and the list: Bails' own style sheet `styles/autocomplete.css` does so where `@media (scripting: none)` holds.
//!
//! # What the resource answers
//!
//! What was typed, without its control characters and trimmed, is what the provider searches. Shorter than the
//! auto-complete's minimum, one character unless [`AutocompleteOptions::min_length`] says another, it finds nothing,
//! and the provider is not asked; longer than [`MAX_TERM`] characters, it is refused as a bad request. The answer is
//! JSON (`application/json`, `nosniff`), which no cache keeps (`no-store`), of at most
//! [`max_choices`](Autocomplete::max_choices) choices, whatever the provider found.

use bails::form::{Field, FormPart, ValidationError};
use bails::resource::Answer;
use bails::{
    BoxFuture, Component, Error, ErrorKind, Head, HtmlWriter, Lens, Markup, PageContext, Params, RenderContext,
    ResourceContext, Result,
};
use http::{HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};

use crate::input::{self, Configure, Control};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The name of the auto-complete's resource: `?r=<path>.choices`.
pub const CHOICES: &str = "choices";

/// The parameter of the resource that holds what was typed: `&term=<text>`.
pub const TERM: &str = "term";

/// The most characters of what was typed the resource takes, and the box to type in: a longer text is refused.
pub const MAX_TERM: usize = 200;

/// The wrapper the server writes around the auto-complete's `<input>`: its class is the look's.
static WRAPPER: Markup = Markup::new(
    "",
    bails::markup::Element::new("div", &[], bails::markup::ElementKind::Normal),
    &[],
    "the wrapper of antilia-widgets' auto-complete",
);

/// The attribute of an auto-complete's wrapper, by which its module finds it: `data-antilia-autocomplete`.
const HOST: &str = "data-antilia-autocomplete";

/// The class of the `<input>` kept out of sight.
const NATIVE_CLASS: &str = "antilia-autocomplete-native";

/// The class of the wrapper of an auto-complete of several choices, as Advanced Widgets' auto-complete has it.
const MULTIPLE_CLASS: &str = "antilia-autocomplete-multiple";

/// The class of the wrapper of a disabled auto-complete, as Advanced Widgets' auto-complete has it.
const DISABLED_CLASS: &str = "antilia-autocomplete-disabled";

/// The class of the mark around a part of a label that matches what was typed, as Advanced Widgets' has it.
const MATCH_CLASS: &str = "antilia-autocomplete-match";

/// Asks for the auto-complete's module and style sheets: Advanced Widgets', then Bails' own, which keeps the `<input>`
/// out of sight, and shows it in a browser without script.
fn styles(head: &mut Head<'_>) {
    head.script(modules::AUTOCOMPLETE_JS.url());
    for style in [
        &assets::THEMES_CSS,
        &assets::LOOK_CSS,
        &assets::AUTOCOMPLETE_CSS,
        &modules::AUTOCOMPLETE_CSS,
    ] {
        head.style(style.url());
    }
}

/// The fewest characters of what was typed `options` ask for choices from: their minimum, at least one.
fn min_length(options: &AutocompleteOptions) -> u32 {
    options.min_length.unwrap_or(1).max(1)
}

/// What was typed, `sent`, as the provider searches it: without its control characters, and trimmed; refused as a bad
/// request when it is longer than [`MAX_TERM`] characters.
fn term(sent: &str) -> Result<String> {
    let term: String = sent.chars().filter(|c| !c.is_control()).collect();
    let term = term.trim();
    if term.chars().count() > MAX_TERM {
        return Err(Error::new(
            ErrorKind::BadRequest,
            format!("an auto-complete searches at most {MAX_TERM} characters"),
        ));
    }
    Ok(term.to_owned())
}

/// A choice as the browser side reads it: its key and its label.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceItem {
    /// The key, which the form sends.
    pub id: String,
    /// The label, which the user sees.
    pub label: String,
}

/// The options of an auto-complete: where its choices come from, the ones chosen, from how many characters on it asks
/// for choices, and its texts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutocompleteOptions {
    /// The URL of the component's resource that answers `term` with the choices, without the token of the page's
    /// state, which the module adds as the page has it when it asks.
    pub url: String,
    /// Whether it chooses several.
    #[serde(default)]
    pub multiple: bool,
    /// The choices chosen, with their labels.
    #[serde(default)]
    pub chosen: Vec<ChoiceItem>,
    /// The number of characters typed from which on the choices are asked for; 1 when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u32>,
    /// Whether the parts of the labels that match what was typed are marked.
    #[serde(default)]
    pub highlight_match: bool,
    /// The text of the empty field: `antilia-autocomplete-placeholder`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// The text when nothing matches: `antilia-autocomplete-no-match`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_match: Option<String>,
    /// The text while it searches: `antilia-autocomplete-searching`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searching: Option<String>,
    /// The label of the x of a chip, `{0}` standing for its text: `antilia-autocomplete-remove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove: Option<String>,
}

/// Where an auto-complete's choices come from: those that match what was typed, the key and the label of each, and
/// the choice of a key. Its functions get the page's state and what the request lets them see, as a database's pool
/// among its extensions ([`PageContext::extension`]).
///
/// ```
/// use bails::{BoxFuture, PageContext, Result};
/// use antilia_widgets::ChoiceProvider;
///
/// #[derive(Clone)]
/// struct Customer {
///     id: u32,
///     name: String,
/// }
///
/// struct Customers(Vec<Customer>);
///
/// impl<S: Sync> ChoiceProvider<S> for Customers {
///     type Choice = Customer;
///
///     fn search<'a>(
///         &'a self,
///         term: &'a str,
///         max: usize,
///         _state: &'a S,
///         _cx: &'a PageContext<'_>,
///     ) -> BoxFuture<'a, Result<Vec<Customer>>> {
///         let term = term.to_lowercase();
///         let found = self.0.iter().filter(|c| c.name.to_lowercase().contains(&term)).take(max).cloned().collect();
///         Box::pin(async move { Ok(found) })
///     }
///
///     fn key(&self, customer: &Customer) -> String {
///         customer.id.to_string()
///     }
///
///     fn label(&self, customer: &Customer) -> String {
///         customer.name.clone()
///     }
///
///     fn choice<'a>(&'a self, key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Customer>> {
///         let found = self.0.iter().find(|c| c.id.to_string() == key).cloned();
///         Box::pin(async move { found })
///     }
/// }
/// ```
pub trait ChoiceProvider<S: ?Sized>: Send + Sync {
    /// A choice: what the field writes into the state.
    type Choice: Send + Sync;

    /// The choices that match `term`, what the user typed, trimmed: at most `max`, the best first. An error answers
    /// the browser's request with it; the field shows no choices.
    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        state: &'a S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Self::Choice>>>;

    /// The key of `choice`, which the form sends: unique among the choices.
    fn key(&self, choice: &Self::Choice) -> String;

    /// The label of `choice`, as the user sees it.
    fn label(&self, choice: &Self::Choice) -> String;

    /// The choice whose key is `key`; `None` when there is none, which the field refuses with `not-a-choice`.
    fn choice<'a>(&'a self, key: &'a str, state: &'a S, cx: &'a PageContext<'_>)
    -> BoxFuture<'a, Option<Self::Choice>>;
}

/// What both kinds of auto-complete share: their provider, how many choices they show, and their options.
struct Choices<P> {
    provider: P,
    max: usize,
    required: bool,
    configure: Configure<AutocompleteOptions>,
}

impl<P> Choices<P> {
    fn new(provider: P) -> Self {
        Self {
            provider,
            max: 20,
            required: false,
            configure: None,
        }
    }

    /// Renders the auto-complete of `markup`'s `<input>`, with `chosen` chosen: the keys and labels of the state's
    /// choices, or those of the input a refused form kept.
    fn render<S>(
        &self,
        markup: &Markup,
        chosen: Vec<ChoiceItem>,
        multiple: bool,
        cx: &mut RenderContext<'_>,
    ) -> Result<()>
    where
        P: ChoiceProvider<S>,
    {
        let what = if multiple {
            "a MultiAutocomplete"
        } else {
            "an Autocomplete"
        };
        input::expect_element(markup, &["input"], what)?;
        let name = input::control_name(cx, markup)?;
        let value = chosen
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut options = AutocompleteOptions {
            url: input::without_state(&cx.resource_url(CHOICES)),
            multiple,
            chosen,
            min_length: None,
            highlight_match: true,
            placeholder: Some(cx.text("antilia-autocomplete-placeholder")?),
            no_match: Some(cx.text("antilia-autocomplete-no-match")?),
            searching: Some(cx.text("antilia-autocomplete-searching")?),
            remove: Some(input::text_with_placeholder(
                cx,
                "antilia-autocomplete-remove",
                "choice",
            )?),
        };
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        let look = Look::around(cx);
        let id = cx
            .markup_id(markup)
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
        let enabled = cx.is_enabled();

        let mut class = look.classes(&[Part::AUTOCOMPLETE]);
        if multiple {
            class.push(' ');
            class.push_str(MULTIPLE_CLASS);
        }
        if !enabled {
            class.push(' ');
            class.push_str(DISABLED_CLASS);
        }
        cx.set_attribute("class", &class);
        cx.set_attribute("id", &id);
        cx.set_flag(HOST);
        cx.set_attribute("data-active-class", &look.classes(&[Part::AUTOCOMPLETE_OPTION_ACTIVE]));
        cx.set_attribute("data-url", &options.url);
        cx.set_attribute("data-min-length", &min_length(&options).to_string());
        cx.set_attribute("data-max", &self.max.to_string());
        cx.set_attribute("data-placeholder", options.placeholder.as_deref().unwrap_or_default());
        cx.set_attribute("data-searching", options.searching.as_deref().unwrap_or_default());
        cx.set_attribute("data-no-match", options.no_match.as_deref().unwrap_or_default());
        cx.set_attribute("data-remove", options.remove.as_deref().unwrap_or_default());
        if multiple {
            cx.set_flag("data-multiple");
        }
        if options.highlight_match {
            cx.set_flag("data-highlight");
        }
        cx.open_tag(&WRAPPER);

        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: Some(&value),
            flags: &[],
            content: "",
        };
        input::open_control(cx, markup, &id, &control, Some(NATIVE_CLASS));
        cx.close_tag(markup);

        let drawn = Drawn {
            id: &format!("{id}-control"),
            look: &look,
            options: &options,
            multiple,
            required: self.required,
            enabled,
            invalid: cx.is_invalid(),
        };
        input::write(cx, &drawn.html());
        cx.close_tag(&WRAPPER);
        Ok(())
    }

    /// The input a refused form kept, each key with its label: the one the form sent, else that of the state's choice
    /// of that key, else the key.
    fn kept<S>(&self, input: &[String], known: &[&P::Choice], several: bool) -> Vec<ChoiceItem>
    where
        P: ChoiceProvider<S>,
    {
        let sent =
            input::sent(input, several).unwrap_or_else(|_| input.iter().map(|key| (key.clone(), None)).collect());
        sent.into_iter()
            .map(|(id, label)| {
                let label = label
                    .or_else(|| {
                        known
                            .iter()
                            .find(|choice| self.provider.key(choice) == id)
                            .map(|choice| self.provider.label(choice))
                    })
                    .unwrap_or_else(|| id.clone());
                ChoiceItem { id, label }
            })
            .collect()
    }

    /// The item of `choice`.
    fn item<S>(&self, choice: &P::Choice) -> ChoiceItem
    where
        P: ChoiceProvider<S>,
    {
        ChoiceItem {
            id: self.provider.key(choice),
            label: self.provider.label(choice),
        }
    }

    /// Answers the resource [`CHOICES`]: the choices that match `term`, as JSON; see the [module](self).
    fn answer<'a, S>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>>
    where
        S: Sync,
        P: ChoiceProvider<S>,
    {
        Box::pin(async move {
            if name != CHOICES {
                return Err(Error::new(
                    ErrorKind::NotFound,
                    format!("an auto-complete has no resource `{name}`, only `{CHOICES}`"),
                ));
            }
            let term = term(params.get(TERM).unwrap_or_default())?;
            let items: Vec<ChoiceItem> = if term.chars().count() < self.min_length() {
                Vec::new()
            } else {
                let page = cx.page_context();
                let found = self.provider.search(&term, self.max, state, &page).await?;
                found.iter().take(self.max).map(|choice| self.item(choice)).collect()
            };
            Ok(Answer::json(&items)?.cache_control("no-store").header(
                HeaderName::from_static("x-content-type-options"),
                HeaderValue::from_static("nosniff"),
            ))
        })
    }

    /// The fewest characters of what was typed the provider searches: the options' minimum, at least one.
    fn min_length(&self) -> usize {
        let mut options = AutocompleteOptions::default();
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        min_length(&options) as usize
    }

    /// The choices of the keys `input` sends, each looked up by the provider; `not-a-choice` for a key of none.
    async fn choose<S>(
        &self,
        input: &[String],
        several: bool,
        state: &S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<Vec<P::Choice>, ValidationError>
    where
        P: ChoiceProvider<S>,
    {
        let keys = input::values_of(input, several)?;
        if keys.is_empty() && self.required {
            return Err(input::required());
        }
        if !several && keys.len() > 1 {
            return Err(ValidationError::new("not-a-choice"));
        }
        let mut choices = Vec::with_capacity(keys.len());
        for key in &keys {
            let choice = self
                .provider
                .choice(key, state, cx)
                .await
                .ok_or_else(|| ValidationError::new("not-a-choice"))?;
            choices.push(choice);
        }
        Ok(choices)
    }
}

/// What the server draws of the auto-complete after its `<input>`: the field, with the chips and the box to type in,
/// the list, closed and empty, and the parts the module copies.
struct Drawn<'a> {
    /// The id of the `<input>`, which the ids of the other parts start with.
    id: &'a str,
    look: &'a Look,
    options: &'a AutocompleteOptions,
    multiple: bool,
    required: bool,
    enabled: bool,
    invalid: bool,
}

impl Drawn<'_> {
    /// The HTML of the field, the list and the parts.
    fn html(&self) -> String {
        let mut out = HtmlWriter::new();
        self.field(&mut out);
        self.menu(&mut out);
        self.parts(&mut out);
        out.into_string()
    }

    /// The classes of the element of the parts `parts` in the look.
    fn classes(&self, parts: &[Part]) -> String {
        self.look.classes(parts)
    }

    /// The field: the chips of the choices, and the box to type in, with no name, hidden while an auto-complete of
    /// one choice has it.
    fn field(&self, out: &mut HtmlWriter) {
        let chosen = &self.options.chosen;
        out.markup("<div");
        out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_FIELD]));
        out.markup("><span");
        out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_CHIPS]));
        out.markup(">");
        for item in chosen {
            self.chip(out, Some(item));
        }
        out.markup("</span><input");
        out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_TEXT]));
        out.attribute("id", &format!("{}-text", self.id));
        out.markup(
            " type=\"text\" autocomplete=\"off\" spellcheck=\"false\" role=\"combobox\" \
             aria-autocomplete=\"list\" aria-expanded=\"false\"",
        );
        out.attribute("aria-controls", &format!("{}-list", self.id));
        out.attribute("maxlength", &MAX_TERM.to_string());
        if self.required {
            out.markup(" aria-required=\"true\"");
        }
        if self.invalid {
            out.markup(" aria-invalid=\"true\"");
        }
        let placeholder = if chosen.is_empty() {
            self.options.placeholder.as_deref().unwrap_or_default()
        } else {
            ""
        };
        out.attribute("placeholder", placeholder);
        if !self.multiple && !chosen.is_empty() {
            out.markup(" hidden");
        }
        if !self.enabled {
            out.markup(" disabled");
        }
        out.markup("></div>");
    }

    /// The chip of `item`, with an x that takes it out while the auto-complete is enabled; an empty one for the
    /// module to copy without it.
    fn chip(&self, out: &mut HtmlWriter, item: Option<&ChoiceItem>) {
        out.markup("<span");
        out.attribute("class", &self.classes(&[Part::CHIP]));
        out.attribute("data-id", item.map(|item| item.id.as_str()).unwrap_or_default());
        out.markup("><span");
        out.attribute("class", &self.classes(&[Part::CHIP_TEXT]));
        out.markup(">");
        if let Some(item) = item {
            out.text(&item.label);
        }
        out.markup("</span>");
        if self.enabled {
            out.markup("<span");
            out.attribute("class", &self.classes(&[Part::CHIP_REMOVE]));
            out.markup(" role=\"button\"");
            // With one choice, the box to type in is hidden, and the x is where the focus goes.
            out.attribute("tabindex", if self.multiple { "-1" } else { "0" });
            if let Some(item) = item {
                let remove = self
                    .options
                    .remove
                    .as_deref()
                    .unwrap_or_default()
                    .replace("{0}", &item.label);
                out.attribute("aria-label", &remove);
                out.attribute("title", &remove);
            }
            out.markup("></span>");
        }
        out.markup("</span>");
    }

    /// The list, closed and empty, and its status, hidden.
    fn menu(&self, out: &mut HtmlWriter) {
        out.markup("<div");
        out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_MENU]));
        out.markup(" hidden popover=\"manual\"><div class=\"antilia-scrollbar\"><ul");
        out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_LIST]));
        out.attribute("id", &format!("{}-list", self.id));
        out.markup(" role=\"listbox\"></ul></div><div");
        out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_STATUS]));
        out.markup(" role=\"status\" hidden></div></div>");
    }

    /// The parts the module copies, in a `<template>`: an option, the mark of a match, and a chip.
    fn parts(&self, out: &mut HtmlWriter) {
        out.markup("<template><li");
        out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_OPTION]));
        out.markup(" role=\"option\"></li><mark");
        out.attribute("class", MATCH_CLASS);
        out.markup("></mark>");
        self.chip(out, None);
        out.markup("</template>");
    }
}

/// An auto-complete of one choice: a form field whose value is an `Option` of the provider's choice in the state,
/// through a lens; see the [module](self).
///
/// [Required](Self::required), it refuses no choice.
///
/// ```
/// # use bails::{BoxFuture, PageContext, Result};
/// # use antilia_widgets::ChoiceProvider;
/// # #[derive(Clone)] struct Customer;
/// # struct Customers;
/// # impl<S: Sync> ChoiceProvider<S> for Customers {
/// #     type Choice = Customer;
/// #     fn search<'a>(&'a self, _: &'a str, _: usize, _: &'a S, _: &'a PageContext<'_>) -> BoxFuture<'a, Result<Vec<Customer>>> { Box::pin(async { Ok(Vec::new()) }) }
/// #     fn key(&self, _: &Customer) -> String { String::new() }
/// #     fn label(&self, _: &Customer) -> String { String::new() }
/// #     fn choice<'a>(&'a self, _: &'a str, _: &'a S, _: &'a PageContext<'_>) -> BoxFuture<'a, Option<Customer>> { Box::pin(async { None }) }
/// # }
/// use bails::lens;
/// use antilia_widgets::Autocomplete;
///
/// struct Invoice {
///     customer: Option<Customer>,
/// }
///
/// let customer = Autocomplete::new(lens!(Invoice => customer), Customers).required().max_choices(10);
/// # fn of<C: bails::Component<Invoice>>(_: C) {}
/// # of(customer);
/// ```
pub struct Autocomplete<L, P> {
    lens: L,
    choices: Choices<P>,
}

impl<L, P> Autocomplete<L, P> {
    /// An auto-complete of the place `lens` points at, its choices found by `provider`.
    pub fn new(lens: L, provider: P) -> Self {
        Self {
            lens,
            choices: Choices::new(provider),
        }
    }

    /// The same auto-complete, which refuses no choice.
    pub fn required(mut self) -> Self {
        self.choices.required = true;
        self
    }

    /// The same auto-complete, which shows at most `max` choices; 20 by default.
    pub fn max_choices(mut self, max: usize) -> Self {
        self.choices.max = max;
        self
    }

    /// The same auto-complete, whose options `configure` changes once they hold the URL, the choices chosen and the
    /// texts: from how many characters on it asks for choices, another placeholder.
    pub fn configure(mut self, configure: impl Fn(&mut AutocompleteOptions) + Send + Sync + 'static) -> Self {
        self.choices.configure = Some(Box::new(configure));
        self
    }
}

impl<S, L, P> Component<S> for Autocomplete<L, P>
where
    S: Send + Sync,
    L: Lens<S, Target = Option<P::Choice>>,
    P: ChoiceProvider<S>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let current = self.lens.get(state).and_then(Option::as_ref);
        let chosen = match cx.input() {
            Some(input) => self
                .choices
                .kept(input, &current.into_iter().collect::<Vec<_>>(), false),
            None => current.map(|choice| self.choices.item(choice)).into_iter().collect(),
        };
        self.choices.render(markup, chosen, false, cx)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        styles(head);
        Ok(())
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.choices.answer(name, params, &*state, cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, P> Field<S> for Autocomplete<L, P>
where
    S: Send + Sync,
    L: Lens<S, Target = Option<P::Choice>>,
    P: ChoiceProvider<S>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(async move {
            let choice = self.choices.choose(input, false, &*state, cx).await?.into_iter().next();
            self.lens.set(state, choice);
            Ok(())
        })
    }
}

/// An auto-complete of several choices: a form field whose value is a `Vec` of the provider's choices in the state,
/// through a lens, in the order they were chosen; see the [module](self). It shows them as chips, each with an x
/// that takes it out.
///
/// [Required](Self::required), it refuses no choice at all.
pub struct MultiAutocomplete<L, P> {
    lens: L,
    choices: Choices<P>,
}

impl<L, P> MultiAutocomplete<L, P> {
    /// An auto-complete of several choices of the place `lens` points at, its choices found by `provider`.
    pub fn new(lens: L, provider: P) -> Self {
        Self {
            lens,
            choices: Choices::new(provider),
        }
    }

    /// The same auto-complete, which refuses no choice at all.
    pub fn required(mut self) -> Self {
        self.choices.required = true;
        self
    }

    /// The same auto-complete, which shows at most `max` choices; 20 by default.
    pub fn max_choices(mut self, max: usize) -> Self {
        self.choices.max = max;
        self
    }

    /// The same auto-complete, whose options `configure` changes once they hold the URL, the choices chosen and the
    /// texts.
    pub fn configure(mut self, configure: impl Fn(&mut AutocompleteOptions) + Send + Sync + 'static) -> Self {
        self.choices.configure = Some(Box::new(configure));
        self
    }
}

impl<S, L, P> Component<S> for MultiAutocomplete<L, P>
where
    S: Send + Sync,
    L: Lens<S, Target = Vec<P::Choice>>,
    P: ChoiceProvider<S>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let current: Vec<&P::Choice> = self
            .lens
            .get(state)
            .map(|choices| choices.iter().collect())
            .unwrap_or_default();
        let chosen = match cx.input() {
            Some(input) => self.choices.kept(input, &current, true),
            None => current.iter().map(|choice| self.choices.item(choice)).collect(),
        };
        self.choices.render(markup, chosen, true, cx)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        styles(head);
        Ok(())
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.choices.answer(name, params, &*state, cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, P> Field<S> for MultiAutocomplete<L, P>
where
    S: Send + Sync,
    L: Lens<S, Target = Vec<P::Choice>>,
    P: ChoiceProvider<S>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(async move {
            let choices = self.choices.choose(input, true, &*state, cx).await?;
            self.lens.set(state, choices);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_typed_loses_its_control_characters_and_its_spaces_around() {
        assert_eq!(term("  An\u{0}a\t\n ").unwrap(), "Ana");
        assert_eq!(term("").unwrap(), "");
    }

    #[test]
    fn what_was_typed_is_counted_in_characters() {
        let most = "é".repeat(MAX_TERM);
        assert_eq!(term(&most).unwrap(), most);
        assert_eq!(term(&format!(" {most}\u{7} ")).unwrap(), most);
        let error = term(&format!("{most}é")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BadRequest);
    }

    #[test]
    fn the_minimum_is_one_character_at_least() {
        let mut options = AutocompleteOptions::default();
        assert_eq!(min_length(&options), 1);
        options.min_length = Some(0);
        assert_eq!(min_length(&options), 1);
        options.min_length = Some(3);
        assert_eq!(min_length(&options), 3);
    }
}
