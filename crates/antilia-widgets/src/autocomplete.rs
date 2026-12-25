//! The auto-complete of Advanced Widgets (#64), rendered on the server (#229): a form field whose choices the server
//! finds as the user types, an `<input>` the form sends, with a box to type in and the list of what was found.
//!
//! A [`ChoiceProvider`] finds them: the choices whose labels match what was typed, from the database or anywhere, the
//! key of each, which the form sends, its label, which the user sees, and the choice of a key, which is what the field
//! writes into the state.
//!
//! An [`Autocomplete`] chooses one, an `Option` in the state, and a [`MultiAutocomplete`] several, a `Vec`; both show
//! what is chosen as chips. A key the provider has no choice of is the error `not-a-choice`. A [`FindAutocomplete`]
//! keeps none: it hands the choice picked to its handler, as a find bar. A [`SearchAutocomplete`] keeps the text typed,
//! a `String`, which the choices only complete, as a search box.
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
//! - in a `<template>`, the parts the module copies: an option, with its [row](Autocomplete::row) and its
//!   [actions](AutocompleteAction), the mark of a match, a chip and the actions' tooltips.
//!
//! The texts are the widgets' (`antilia-autocomplete-…`, #89); [`configure`](Autocomplete::configure) changes them,
//! from how many characters on it asks for choices and how many the box takes, through the [`AutocompleteOptions`].
//!
//! The box to type in takes the text-field attributes of the template's `<input>`, its own, a `bails:message-…` or
//! those the code sets: `spellcheck`, off unless one says it, `autocapitalize`, `autocorrect`, `inputmode`,
//! `enterkeyhint`, `title`, `aria-label`, `aria-describedby` and `aria-errormessage`; the auto-complete writes its
//! others itself.
//!
//! # In the browser
//!
//! The module of Advanced Widgets' `@antilia/rendered`, `modules/autocomplete.js` with Bails' adapter, asks for the
//! choices at the component's resource `choices` (#27), the page's URL with `?r=<path>.choices&term=<text>` and the
//! token of the page's state, which the adapter adds, once the user stops typing for 200 ms; the answer is JSON,
//! `[{"id":"7","label":"Ana"}]`, and an answer to what the user has typed past is dropped. The module shows the choices
//! in the list, the parts of their labels that match the words typed marked, regardless of case and accents, and moves
//! the active one by the keys and the pointer. A choice becomes a chip, and the `<input>` holds the choices as a JSON
//! array with their labels, `[{"id":"7","label":"Ana"}]`, so a page that refuses the form shows the chips it keeps with
//! them; it sends its `input` and `change` events, so a form and [`on_update`](bails::ComponentExt::on_update) take it.
//! The box's own `input` and `change` events go no further than the module. The `<input>` is out of sight and out of
//! the keyboard's way, and a `<label>` that names it gives the box its name and the focus. A change the server refuses
//! leaves the auto-complete as it was before.
//!
//! # Without the client
//!
//! A browser that runs no script shows the `<input>` itself, with the keys chosen, apart by commas, and hides the field
//! and the list: `@antilia/rendered`'s style sheet `server/autocomplete.css` does so where `@media (scripting: none)`
//! holds.
//!
//! # What the resource answers
//!
//! What was typed, without its control characters and trimmed, is what the provider searches. Shorter than the
//! auto-complete's minimum, one character unless [`AutocompleteOptions::min_length`] says another, it finds nothing,
//! and the provider is not asked; a minimum of 0 asks it for the empty text, as the box, empty, opens its list. Longer
//! than the most the box takes, [`MAX_TERM`] characters unless [`AutocompleteOptions::max_length`] or a validator of a
//! [`SearchAutocomplete`] says fewer, it is refused as a bad request. The answer is
//! JSON (`application/json`, `nosniff`), which no cache keeps (`no-store`), of at most
//! [`max_choices`](Autocomplete::max_choices) choices, whatever the provider found, each with the fields its templates
//! name, `{"id":"7","label":"Ana","fields":{"city":"Panamá"}}`, at most [`MAX_FIELDS`] of [`MAX_FIELD`] characters.

use bails::ajax::EVENT_ATTRIBUTE_PREFIX;
use bails::form::{Field, FormPart, TextBounds, ValidationError, Validator, update_field};
use bails::resource::Answer;
use bails::{
    Binding, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Markup, PageContext,
    Params, Place, RenderContext, ResourceContext, Result, TrustedHtml,
};
use http::{HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::future::ready;
use std::marker::PhantomData;

use crate::input::{self, Configure, Control, ControlAttributes};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The name of the auto-complete's resource: `?r=<path>.choices`.
pub const CHOICES: &str = "choices";

/// The parameter of the resource that holds what was typed: `&term=<text>`.
pub const TERM: &str = "term";

/// The most characters of what was typed the resource takes, and the box to type in: a longer text is refused.
pub const MAX_TERM: usize = 200;

/// The most choices an auto-complete of several takes unless [`MultiAutocomplete::max_values`] says another number.
pub const DEFAULT_MAX_VALUES: usize = 50;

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

/// The class of the wrapper of a find bar, as Advanced Widgets' auto-complete has it.
const PICK_CLASS: &str = "antilia-autocomplete-pick";

/// The class of the wrapper of a search box, as Advanced Widgets' auto-complete has it.
const SEARCH_CLASS: &str = "antilia-autocomplete-free-text";

/// The class of the wrapper of a disabled auto-complete, as Advanced Widgets' auto-complete has it.
const DISABLED_CLASS: &str = "antilia-autocomplete-disabled";

/// The class of the mark around a part of a label that matches what was typed, as Advanced Widgets' has it.
const MATCH_CLASS: &str = "antilia-autocomplete-match";

/// The class of the option of a row with actions, as Advanced Widgets' has it.
const HAS_ACTIONS_CLASS: &str = "antilia-autocomplete-has-actions";

/// The class of an action with a tooltip, as Advanced Widgets' has it.
const INFO_CLASS: &str = "antilia-autocomplete-info";

/// The event the module sends as an action without a tooltip is clicked, with the params `action` and `id`.
pub const ACTION_EVENT: &str = "action";

/// The event the module sends as a choice is taken, with the field's input and the choice's key.
pub const CHOOSE_EVENT: &str = "choose";

/// The parameter of [`CHOOSE_EVENT`] that holds the key of the choice taken.
const CHOSEN: &str = "antilia-chosen";

/// The most fields the resource answers for each choice, as the module takes them.
pub const MAX_FIELDS: usize = 32;

/// The most characters of a field the resource answers, as the module takes them.
pub const MAX_FIELD: usize = 1000;

/// The fields the module fills itself: the label, and the label with its matches marked.
const LABEL_FIELDS: [&str; 2] = ["@label", "@labelMatch"];

/// The field of a choice's key.
const ID_FIELD: &str = "@id";

/// The field of a choice's place in the list, from 0.
const INDEX_FIELD: &str = "@index";

/// What the panics of a template say the values are.
const VALUES: &str = "only {{name}} and {{{name}}} are values";

/// Markup whose `{{name}}` and `{{{name}}}` are the fields of a row's choice, as Advanced Widgets' `FieldTemplate`:
/// each an empty `<span data-antilia-field="name">`, which the module fills with text.
#[derive(Clone, Debug)]
struct FieldTemplate {
    markup: TrustedHtml,
    fields: Vec<String>,
}

impl FieldTemplate {
    /// `template`, `what`'s, compiled; a panic for a value inside a tag, braces it does not read or an `@` of none.
    fn of(template: &TrustedHtml, what: &str) -> Self {
        let source = template.as_str();
        let mut markup = String::with_capacity(source.len() + 64);
        let mut fields: Vec<String> = Vec::new();
        let mut in_tag = false;
        let mut rest = source;
        while let Some(at) = rest.find("{{") {
            let before = &rest[..at];
            in_tag = before.chars().fold(in_tag, |inside, c| match c {
                '<' => true,
                '>' => false,
                _ => inside,
            });
            let (open, close) = if rest[at..].starts_with("{{{") {
                (3, "}}}")
            } else {
                (2, "}}")
            };
            let after = &rest[at + open..];
            let Some(end) = after.find(close).filter(|end| is_field_name(after[..*end].trim())) else {
                panic!("{what} has braces it does not read, as a block of another engine: {VALUES}: {source}");
            };
            let name = after[..end].trim();
            assert!(
                !name.starts_with('@') || LABEL_FIELDS.contains(&name) || [ID_FIELD, INDEX_FIELD].contains(&name),
                "{what} names {name}, which is none of @label, @labelMatch, @id and @index: {source}"
            );
            assert!(
                !in_tag,
                "{what} has the value {name} in a tag: values go in the text of an element, never in an attribute: \
                 {source}"
            );
            markup.push_str(before);
            markup.push_str("<span data-antilia-field=\"");
            markup.push_str(name);
            markup.push_str("\"></span>");
            if !fields.iter().any(|field| field == name) {
                fields.push(name.to_owned());
            }
            rest = &after[end + close.len()..];
        }
        markup.push_str(rest);
        Self {
            markup: TrustedHtml::trust(markup),
            fields,
        }
    }
}

/// Whether `name` is that of a field: ASCII letters, digits, `_`, `$` and `.`, after an `@` or not.
fn is_field_name(name: &str) -> bool {
    let name = name.strip_prefix('@').unwrap_or(name);
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.'))
}

/// `text` cut to [`MAX_FIELD`] characters.
fn cut(text: String) -> String {
    match text.char_indices().nth(MAX_FIELD) {
        Some((at, _)) => text[..at].to_owned(),
        None => text,
    }
}

/// A button at the end of each row of an auto-complete's list, as Advanced Widgets' `AutocompleteAction`: a click
/// tells the auto-complete's handler, [`on_action`](Autocomplete::on_action), the action and the row's choice, or shows
/// the action's [tooltip](Self::tooltip), as F1 does for the active row.
///
/// ```
/// use antilia_widgets::AutocompleteAction;
/// use bails::TrustedHtml;
///
/// let mail = AutocompleteAction::new("mail", TrustedHtml::trust("✉")).label("Write to {0}");
/// let info = AutocompleteAction::new("info", TrustedHtml::trust("ⓘ"))
///     .label("About {0}")
///     .tooltip(TrustedHtml::trust("<strong>{{@label}}</strong> {{email}}"));
/// ```
#[derive(Clone, Debug)]
pub struct AutocompleteAction {
    name: String,
    content: FieldTemplate,
    label: Option<String>,
    tooltip: Option<FieldTemplate>,
}

impl AutocompleteAction {
    /// The action `name`, whose button holds `content`, a template of the row's fields as the
    /// [row](Autocomplete::row)'s.
    ///
    /// # Panics
    ///
    /// When `name` is empty or has other than ASCII letters, digits, `-` and `_`, or `content` is no template.
    pub fn new(name: impl Into<String>, content: TrustedHtml) -> Self {
        let name = name.into();
        assert!(
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')),
            "the name of an auto-complete's action is ASCII letters, digits, - and _: {name:?}"
        );
        let content = FieldTemplate::of(&content, "an auto-complete's action");
        Self {
            name,
            content,
            label: None,
            tooltip: None,
        }
    }

    /// The same action, whose button screen readers and its title name `label`, `{0}` standing for the row's label.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The same action, which shows `tooltip`, a template of the row's fields, instead of telling the server.
    ///
    /// # Panics
    ///
    /// When `tooltip` is no template.
    pub fn tooltip(mut self, tooltip: TrustedHtml) -> Self {
        self.tooltip = Some(FieldTemplate::of(&tooltip, "an auto-complete's tooltip"));
        self
    }
}

/// The row of an auto-complete's choices and the actions at its end, which its `<template>` holds.
#[derive(Debug, Default)]
pub(crate) struct Rows {
    row: Option<FieldTemplate>,
    actions: Vec<AutocompleteAction>,
}

/// The rows of an auto-complete without a row or actions, as chips.
pub(crate) static NO_ROWS: Rows = Rows {
    row: None,
    actions: Vec::new(),
};

impl Rows {
    fn set_row(&mut self, row: &TrustedHtml) {
        self.row = Some(FieldTemplate::of(row, "an auto-complete's row"));
        self.check();
    }

    fn add(&mut self, action: AutocompleteAction) {
        assert!(
            !self.actions.iter().any(|each| each.name == action.name),
            "an auto-complete has the action {} already",
            action.name
        );
        self.actions.push(action);
        self.check();
    }

    fn check(&self) {
        assert!(
            self.sent().len() <= MAX_FIELDS,
            "an auto-complete's templates name at most {MAX_FIELDS} fields"
        );
    }

    /// The names of the fields the resource answers: those of the templates, but the module's own.
    fn sent(&self) -> Vec<&str> {
        let templates = self.row.iter().chain(
            self.actions
                .iter()
                .flat_map(|action| std::iter::once(&action.content).chain(&action.tooltip)),
        );
        let mut names: Vec<&str> = Vec::new();
        for name in templates.flat_map(|template| &template.fields) {
            if !LABEL_FIELDS.contains(&name.as_str()) && !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
        names
    }

    /// The actions a click tells the server: those without a tooltip.
    fn reported(&self) -> impl Iterator<Item = &AutocompleteAction> {
        self.actions.iter().filter(|action| action.tooltip.is_none())
    }
}

/// What an auto-complete does on the server as an action without a tooltip is clicked: nothing for [`NoAction`], else
/// what the function [`on_action`](Autocomplete::on_action) gives does.
pub trait OnAction<S, C>: Send + Sync {
    /// Runs for the action `action` of the row of `choice`.
    fn act(&self, state: &mut S, action: &str, choice: C, cx: &mut EventContext<'_>);
}

/// No handler of the actions: a click on one only tells the page, by the `<input>`'s `antilia-autocomplete-action`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoAction;

impl<S, C> OnAction<S, C> for NoAction {
    fn act(&self, _state: &mut S, _action: &str, _choice: C, _cx: &mut EventContext<'_>) {}
}

impl<S, C, F> OnAction<S, C> for F
where
    F: Fn(&mut S, &str, C, &mut EventContext<'_>) + Send + Sync,
{
    fn act(&self, state: &mut S, action: &str, choice: C, cx: &mut EventContext<'_>) {
        self(state, action, choice, cx);
    }
}

/// What an auto-complete does on the server as the user takes a choice: nothing for [`NoChoose`], else what the function
/// [`on_choose`](Autocomplete::on_choose) gives does.
pub trait OnChoose<S, C>: Send + Sync {
    /// Runs for `choice`, once the field took its input.
    fn choose(&self, state: &mut S, choice: C, cx: &mut EventContext<'_>);
}

/// No handler of the choices: one only tells the page, by the `<input>`'s `antilia-autocomplete-choose`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoChoose;

impl<S, C> OnChoose<S, C> for NoChoose {
    fn choose(&self, _state: &mut S, _choice: C, _cx: &mut EventContext<'_>) {}
}

impl<S, C, F> OnChoose<S, C> for F
where
    F: Fn(&mut S, C, &mut EventContext<'_>) + Send + Sync,
{
    fn choose(&self, state: &mut S, choice: C, cx: &mut EventContext<'_>) {
        self(state, choice, cx);
    }
}

/// Asks for the auto-complete's module, that of the scroll bars of its list, and its style sheets: Advanced Widgets',
/// the server's among them, which keeps the `<input>` out of sight, and shows it in a browser without script.
pub(crate) fn styles(head: &mut Head<'_>) {
    head.script(modules::AUTOCOMPLETE_JS.url());
    head.script(modules::SCROLLBAR_JS.url());
    for style in [
        &assets::THEMES_CSS,
        &assets::LOOK_CSS,
        &assets::AUTOCOMPLETE_CSS,
        &assets::SERVER_AUTOCOMPLETE_CSS,
    ] {
        head.style(style.url());
    }
}

/// The fewest characters of what was typed `options` ask for choices from: their minimum, 1 unless they say another.
fn min_length(options: &AutocompleteOptions) -> u32 {
    options.min_length.unwrap_or(1)
}

/// The most characters the box to type in takes as `options` say: their most, [`MAX_TERM`] for none, 0 or more.
fn max_length(options: &AutocompleteOptions) -> usize {
    match options.max_length {
        Some(most) if most > 0 => usize::try_from(most).map_or(MAX_TERM, |most| most.min(MAX_TERM)),
        _ => MAX_TERM,
    }
}

/// The text-field attributes of the template's `<input>` the box to type in takes; see the [module](self).
const TEXT_ATTRIBUTES: [&str; 9] = [
    "spellcheck",
    "autocapitalize",
    "autocorrect",
    "inputmode",
    "enterkeyhint",
    "title",
    "aria-label",
    "aria-describedby",
    "aria-errormessage",
];

/// What was typed, `sent`, as the provider searches it: without its control characters, and trimmed; refused as a bad
/// request when it is longer than `most` characters.
fn term(sent: &str, most: usize) -> Result<String> {
    let term: String = sent.chars().filter(|c| !c.is_control()).collect();
    let term = term.trim();
    if term.chars().count() > most {
        return Err(Error::new(
            ErrorKind::BadRequest,
            format!("this auto-complete searches at most {most} characters"),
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
    /// The number of characters typed from which on the choices are asked for; 1 when `None`, and 0 lists them for
    /// the empty box, as it gets the focus or ArrowDown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u32>,
    /// The most characters the box to type in takes, its `maxlength`: the resource refuses a longer text. [`MAX_TERM`]
    /// when `None` or 0, and never more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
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

    /// The text of the field `name` of `choice`, which a [row](Autocomplete::row) shows as `{{name}}`; `None`, as by
    /// default, shows nothing.
    fn field(&self, choice: &Self::Choice, name: &str) -> Option<String> {
        let _ = (choice, name);
        None
    }
}

/// A choice as the resource answers it: its key, its label, and the fields its templates name.
#[derive(Serialize)]
struct Answered {
    id: String,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fields: Option<BTreeMap<String, String>>,
}

/// What both kinds of auto-complete share: their provider, how many choices they show, and their options.
struct Choices<P> {
    provider: P,
    max: usize,
    /// The most choices an auto-complete of several takes.
    max_values: usize,
    required: bool,
    /// Whether a choice sends the form.
    submit: bool,
    /// Whether a choice tells the server, by [`CHOOSE_EVENT`].
    tells: bool,
    configure: Configure<AutocompleteOptions>,
    rows: Rows,
    /// What the validators of a search box let its text be.
    bounds: TextBounds,
}

impl<P> Choices<P> {
    fn new(provider: P) -> Self {
        Self {
            provider,
            max: 10,
            max_values: DEFAULT_MAX_VALUES,
            required: false,
            submit: false,
            tells: false,
            configure: None,
            rows: Rows::default(),
            bounds: TextBounds::default(),
        }
    }

    /// The most characters the box to type in takes, and the resource: the fewer of `options`' and the validators'.
    fn most(&self, options: &AutocompleteOptions) -> usize {
        let most = max_length(options);
        self.bounds.max_length.map_or(most, |own| own.min(most))
    }

    /// Renders the auto-complete of `markup`'s `<input>`, with `chosen` chosen: the keys and labels of the state's
    /// choices, or those of the input a refused form kept.
    fn render<S>(&self, markup: &Markup, chosen: Vec<ChoiceItem>, kind: Kind, cx: &mut RenderContext<'_>) -> Result<()>
    where
        P: ChoiceProvider<S>,
    {
        let multiple = kind == Kind::Several;
        let what = match kind {
            Kind::One => "an Autocomplete",
            Kind::Several => "a MultiAutocomplete",
            Kind::Pick => "a FindAutocomplete",
            Kind::Search(_) => "a SearchAutocomplete",
        };
        input::expect_element(markup, &["input"], what)?;
        let name = input::control_name(cx, markup)?;
        let mut options = AutocompleteOptions {
            url: input::without_state(&cx.resource_url(CHOICES)),
            multiple,
            chosen,
            min_length: None,
            max_length: None,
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
        let value = match &kind {
            Kind::Search(text) => text.clone(),
            _ => options
                .chosen
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        };
        let drawing = Drawing {
            name,
            value,
            required: self.required || cx.is_required(),
            multiple,
            pick: kind == Kind::Pick,
            search: matches!(kind, Kind::Search(_)),
            min_length: min_length(&options),
            max_length: self.most(&options),
            bounds: self.bounds.clone(),
            source: Source::Resource(options.url),
            submit: self.submit,
            tells: self.tells,
            max: self.max,
            max_values: multiple.then_some(self.max_values),
            highlight: options.highlight_match,
            placeholder: options.placeholder.unwrap_or_default(),
            no_match: options.no_match.unwrap_or_default(),
            searching: options.searching.unwrap_or_default(),
            remove: options.remove.unwrap_or_default(),
            chosen: options.chosen,
            rows: &self.rows,
        };
        draw(markup, &drawing, cx)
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
            let options = self.options();
            let term = term(params.get(TERM).unwrap_or_default(), self.most(&options))?;
            let items: Vec<Answered> = if term.chars().count() < min_length(&options) as usize {
                Vec::new()
            } else {
                let page = cx.page_context();
                let found = self.provider.search(&term, self.max, state, &page).await?;
                let names = self.rows.sent();
                found
                    .iter()
                    .take(self.max)
                    .enumerate()
                    .map(|(index, choice)| self.answered(choice, index, &names))
                    .collect()
            };
            Ok(Answer::json(&items)?.cache_control("no-store").header(
                HeaderName::from_static("x-content-type-options"),
                HeaderValue::from_static("nosniff"),
            ))
        })
    }

    /// `choice`, at `index` in the answer, with its fields `names`, each cut to [`MAX_FIELD`] characters.
    fn answered<S>(&self, choice: &P::Choice, index: usize, names: &[&str]) -> Answered
    where
        P: ChoiceProvider<S>,
    {
        let id = self.provider.key(choice);
        let fields = (!names.is_empty()).then(|| {
            names
                .iter()
                .filter_map(|name| {
                    let text = match *name {
                        ID_FIELD => Some(id.clone()),
                        INDEX_FIELD => Some(index.to_string()),
                        _ => self.provider.field(choice, name),
                    };
                    text.map(|text| ((*name).to_owned(), cut(text)))
                })
                .collect()
        });
        Answered {
            label: self.provider.label(choice),
            id,
            fields,
        }
    }

    /// Handles the event [`ACTION_EVENT`]: the action sent, one without a tooltip, and the provider's choice of the
    /// key sent go to `handler`; another action, or a key of no choice, is a bad request.
    async fn act<S, A>(&self, event: &Event, handler: &A, state: &mut S, cx: &mut EventContext<'_>) -> Result<()>
    where
        S: Send + Sync,
        P: ChoiceProvider<S>,
        A: OnAction<S, P::Choice>,
    {
        if event.name() != ACTION_EVENT {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("an auto-complete takes no `{}` events", event.name()),
            ));
        }
        let action: String = cx.param("action")?.unwrap_or_default();
        if !self.rows.reported().any(|each| each.name == action) {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "this auto-complete has no such action without a tooltip",
            ));
        }
        let key: String = cx.param("id")?.unwrap_or_default();
        let choice = {
            let page = cx.page_context();
            self.provider.choice(&key, &*state, &page).await
        };
        let choice = choice.ok_or_else(|| Error::new(ErrorKind::BadRequest, "not-a-choice: the row's key is none"))?;
        cx.keep_page();
        handler.act(state, &action, choice, cx);
        Ok(())
    }

    /// Handles the events of `field`, whose choices these are: [`CHOOSE_EVENT`], when a choice tells the server, has the
    /// field take its input, then gives `on_choose` the provider's choice of the key sent; a key of no choice is a bad
    /// request, and input the field refuses runs no handler. Another event is [`act`](Self::act)'s.
    async fn hear<S, F, A, C>(
        &self,
        field: &F,
        event: &Event,
        (on_action, on_choose): (&A, &C),
        state: &mut S,
        cx: &mut EventContext<'_>,
    ) -> Result<()>
    where
        S: Send + Sync,
        F: Component<S> + Field<S>,
        P: ChoiceProvider<S>,
        A: OnAction<S, P::Choice>,
        C: OnChoose<S, P::Choice>,
    {
        if !self.tells || event.name() != CHOOSE_EVENT {
            return self.act(event, on_action, state, cx).await;
        }
        let key: String = cx.param(CHOSEN)?.unwrap_or_default();
        let choice = {
            let page = cx.page_context();
            self.provider.choice(&key, &*state, &page).await
        };
        let choice = choice.ok_or_else(|| Error::new(ErrorKind::BadRequest, "not-a-choice: the key chosen is none"))?;
        if update_field(field, field, event, state, cx).await? {
            cx.keep_page();
            on_choose.choose(state, choice, cx);
        }
        Ok(())
    }

    /// The options as [`configure`](Autocomplete::configure) changes the defaults: those of the resource's search.
    fn options(&self) -> AutocompleteOptions {
        let mut options = AutocompleteOptions::default();
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        options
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
        if keys.is_empty() && (self.required || cx.is_required()) {
            return Err(input::required());
        }
        if !several && keys.len() > 1 {
            return Err(ValidationError::new("not-a-choice"));
        }
        if several && keys.len() > self.max_values {
            return Err(input::too_many(self.max_values));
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

/// What an auto-complete of a provider's choices keeps: one, several, none, as a find bar, or the text typed, as a
/// search box.
#[derive(Clone, PartialEq, Eq)]
enum Kind {
    One,
    Several,
    Pick,
    Search(String),
}

/// Where an auto-complete's choices come from: the component's resource, at its URL without the token of the page's
/// state, or the list the server writes into the page, whose texts are both the keys and the labels.
pub(crate) enum Source {
    Resource(String),
    Written { suggestions: Vec<String>, free: bool },
}

/// What the server writes of an auto-complete, or of chips, which are one whose choices are in the page.
pub(crate) struct Drawing<'a> {
    /// The `<input>`'s name and value: the keys chosen, apart by commas.
    pub(crate) name: String,
    pub(crate) value: String,
    pub(crate) required: bool,
    /// Whether it chooses several.
    pub(crate) multiple: bool,
    /// Whether it keeps no choice, as a find bar, which sends the key picked by its event [`PICK_EVENT`].
    pub(crate) pick: bool,
    /// Whether its value is the text typed, which the box shows, as a search box.
    pub(crate) search: bool,
    pub(crate) source: Source,
    /// The fewest characters typed the list shows choices from, 0 for all of them as the box gets the focus.
    pub(crate) min_length: u32,
    /// The most characters the box to type in takes.
    pub(crate) max_length: usize,
    /// What the field's validators let the text of a search box be.
    pub(crate) bounds: TextBounds,
    /// Whether a choice sends the form.
    pub(crate) submit: bool,
    /// Whether a choice tells the server, by [`CHOOSE_EVENT`].
    pub(crate) tells: bool,
    /// The most choices the list shows.
    pub(crate) max: usize,
    /// The most choices the field takes, if the server refuses more.
    pub(crate) max_values: Option<usize>,
    /// Whether the parts of the labels that match what was typed are marked.
    pub(crate) highlight: bool,
    pub(crate) placeholder: String,
    pub(crate) no_match: String,
    pub(crate) searching: String,
    /// The label of a chip's x, `{0}` standing for its text.
    pub(crate) remove: String,
    /// The choices chosen, with their labels.
    pub(crate) chosen: Vec<ChoiceItem>,
    /// The row of the choices, and the actions at its end.
    pub(crate) rows: &'a Rows,
}

/// Writes the auto-complete of `markup`'s `<input>` as `drawing` says: the wrapper, the `<input>`, the field, the list
/// and the parts the module copies; see the [module](self).
pub(crate) fn draw(markup: &Markup, drawing: &Drawing<'_>, cx: &mut RenderContext<'_>) -> Result<()> {
    let look = Look::around(cx);
    let id = cx
        .markup_id(markup)
        .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
    let enabled = cx.is_enabled();
    let text_attributes = ControlAttributes::take(markup, cx, &TEXT_ATTRIBUTES)?;

    let mut class = look.classes(&[Part::AUTOCOMPLETE]);
    if drawing.multiple {
        class.push(' ');
        class.push_str(MULTIPLE_CLASS);
    }
    if drawing.pick {
        class.push(' ');
        class.push_str(PICK_CLASS);
    }
    if drawing.search {
        class.push(' ');
        class.push_str(SEARCH_CLASS);
    }
    if !enabled {
        class.push(' ');
        class.push_str(DISABLED_CLASS);
    }
    cx.set_attribute("class", &class);
    cx.set_attribute("id", &id);
    cx.set_flag(HOST);
    cx.set_attribute("data-active-class", &look.classes(&[Part::AUTOCOMPLETE_OPTION_ACTIVE]));
    match &drawing.source {
        Source::Resource(url) => cx.set_attribute("data-url", url),
        Source::Written { free, .. } => {
            cx.set_flag("data-written");
            if *free {
                cx.set_flag("data-free");
            }
        }
    }
    cx.set_attribute("data-min-length", &drawing.min_length.to_string());
    cx.set_attribute("data-max", &drawing.max.to_string());
    if let Some(most) = drawing.max_values {
        cx.set_attribute("data-max-values", &most.to_string());
    }
    cx.set_attribute("data-placeholder", &drawing.placeholder);
    if let Source::Resource(_) = drawing.source {
        cx.set_attribute("data-searching", &drawing.searching);
    }
    cx.set_attribute("data-no-match", &drawing.no_match);
    cx.set_attribute("data-remove", &drawing.remove);
    if drawing.multiple {
        cx.set_flag("data-multiple");
    }
    if drawing.highlight {
        cx.set_flag("data-highlight");
    }
    if drawing.submit {
        cx.set_flag("data-submit");
    }
    if drawing.search {
        cx.set_flag("data-text");
    }
    if drawing.pick {
        cx.set_flag("data-pick");
        if enabled {
            let url = cx.event_url(PICK_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{PICK_EVENT}"), &url);
        }
    }
    if enabled && drawing.tells {
        let url = cx.event_url(CHOOSE_EVENT);
        cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{CHOOSE_EVENT}"), &url);
    }
    if enabled && drawing.rows.reported().next().is_some() {
        let url = cx.event_url(ACTION_EVENT);
        cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{ACTION_EVENT}"), &url);
    }
    cx.open_tag(&WRAPPER);

    let control = Control {
        name: drawing.name.clone(),
        required: drawing.required,
        kind: None,
        value: Some(&drawing.value),
        flags: &[],
    };
    text_attributes.give(cx);
    // Without scripts the user types in the `<input>`. It has no pattern: with them, the browser would refuse the submit
    // for an element out of sight.
    let own = |name: &str| markup.element()?.attribute(name)?.trim().parse::<usize>().ok();
    if drawing.bounds.max_length.is_some() && own("maxlength").is_none_or(|own| own > drawing.max_length) {
        cx.set_attribute("maxlength", &drawing.max_length.to_string());
    }
    if let Some(min) = drawing.bounds.min_length
        && own("minlength").is_none_or(|own| own < min)
    {
        cx.set_attribute("minlength", &min.to_string());
    }
    input::open_control(cx, markup, &id, &control, Some(NATIVE_CLASS));
    cx.close_tag(markup);

    let drawn = Drawn {
        id: &format!("{id}-control"),
        look: &look,
        drawing,
        text_attributes: &text_attributes.into_values(),
        enabled,
        invalid: cx.is_invalid(),
    };
    input::write(cx, &drawn.html());
    cx.close_tag(&WRAPPER);
    Ok(())
}

/// What the server draws of the auto-complete after its `<input>`: the field, with the chips and the box to type in,
/// the list, closed and empty, and the parts the module copies.
struct Drawn<'a> {
    /// The id of the `<input>`, which the ids of the other parts start with.
    id: &'a str,
    look: &'a Look,
    drawing: &'a Drawing<'a>,
    /// The text-field attributes of the template's `<input>`, which the box to type in takes.
    text_attributes: &'a [(&'static str, String)],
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
        let chosen = &self.drawing.chosen;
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
        out.markup(" type=\"text\" autocomplete=\"off\"");
        let spellcheck = self.text_attributes.iter().find(|(name, _)| *name == "spellcheck");
        out.attribute("spellcheck", spellcheck.map_or("false", |(_, value)| value.as_str()));
        out.markup(" role=\"combobox\" aria-autocomplete=\"list\" aria-expanded=\"false\"");
        out.attribute("aria-controls", &format!("{}-list", self.id));
        out.attribute("maxlength", &self.drawing.max_length.to_string());
        if let Some(min) = self.drawing.bounds.min_length {
            out.attribute("minlength", &min.to_string());
        }
        if let Some(pattern) = &self.drawing.bounds.pattern {
            out.attribute("pattern", pattern);
        }
        if self.drawing.required {
            out.markup(" aria-required=\"true\"");
        }
        if self.invalid {
            out.markup(" aria-invalid=\"true\"");
        }
        for (name, value) in self.text_attributes.iter().filter(|(name, _)| *name != "spellcheck") {
            out.attribute(name, value);
        }
        let placeholder = if chosen.is_empty() {
            self.drawing.placeholder.as_str()
        } else {
            ""
        };
        out.attribute("placeholder", placeholder);
        if self.drawing.search {
            out.attribute("value", &self.drawing.value);
        }
        if !self.drawing.multiple && !chosen.is_empty() {
            out.markup(" hidden");
        }
        if !self.enabled {
            out.markup(" disabled");
        }
        out.markup("></div>");
    }

    /// The button of `action` in the row, `data-label` the module names it by.
    fn action(&self, out: &mut HtmlWriter, action: &AutocompleteAction) {
        let mut class = self.classes(&[Part::AUTOCOMPLETE_ACTION]);
        if action.tooltip.is_some() {
            class.push(' ');
            class.push_str(INFO_CLASS);
        }
        out.markup("<button");
        out.attribute("class", &class);
        out.markup(" type=\"button\" tabindex=\"-1\"");
        out.attribute("data-action", &action.name);
        if let Some(label) = &action.label {
            out.attribute("data-label", label);
        }
        out.markup(">");
        out.trusted(&action.content.markup);
        out.markup("</button>");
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
            out.attribute("tabindex", if self.drawing.multiple { "-1" } else { "0" });
            if let Some(item) = item {
                let remove = self.drawing.remove.replace("{0}", &item.label);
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
        out.markup(" role=\"status\" hidden></div>");
        if self.drawing.rows.actions.iter().any(|action| action.tooltip.is_some()) {
            out.markup("<div");
            out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_TOOLTIP]));
            out.attribute("id", &format!("{}-tooltip", self.id));
            out.markup(" role=\"tooltip\" hidden></div>");
        }
        out.markup("</div>");
    }

    /// The parts the module copies, in a `<template>`: an option, with the row and the actions, the mark of a match, a
    /// chip and the actions' tooltips; and the choices written into the page, if they are, each the text of an `<li>`,
    /// which the module reads, never as markup.
    fn parts(&self, out: &mut HtmlWriter) {
        let rows = self.drawing.rows;
        let mut class = self.classes(&[Part::AUTOCOMPLETE_OPTION]);
        if !rows.actions.is_empty() {
            class.push(' ');
            class.push_str(HAS_ACTIONS_CLASS);
        }
        out.markup("<template><li");
        out.attribute("class", &class);
        out.markup(" role=\"option\">");
        if rows.actions.is_empty() {
            if let Some(row) = &rows.row {
                out.trusted(&row.markup);
            }
        } else {
            out.markup("<span");
            out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_CONTENT]));
            out.markup(">");
            match &rows.row {
                Some(row) => out.trusted(&row.markup),
                None if self.drawing.highlight => out.markup("<span data-antilia-field=\"@labelMatch\"></span>"),
                None => out.markup("<span data-antilia-field=\"@label\"></span>"),
            }
            out.markup("</span><span");
            out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_ACTIONS]));
            out.markup(">");
            for action in &rows.actions {
                self.action(out, action);
            }
            out.markup("</span>");
        }
        out.markup("</li><mark");
        out.attribute("class", MATCH_CLASS);
        out.markup("></mark>");
        self.chip(out, None);
        for action in &rows.actions {
            if let Some(tooltip) = &action.tooltip {
                out.markup("<div");
                out.attribute("class", &self.classes(&[Part::AUTOCOMPLETE_TOOLTIP]));
                out.attribute("data-action", &action.name);
                out.markup(">");
                out.trusted(&tooltip.markup);
                out.markup("</div>");
            }
        }
        if let Source::Written { suggestions, .. } = &self.drawing.source {
            out.markup("<ul data-suggestions>");
            for suggestion in suggestions {
                out.markup("<li>");
                out.text(suggestion);
                out.markup("</li>");
            }
            out.markup("</ul>");
        }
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
pub struct Autocomplete<L, P, A = NoAction, K = Place, C = NoChoose> {
    lens: L,
    choices: Choices<P>,
    on_action: A,
    on_choose: C,
    _kind: PhantomData<fn() -> K>,
}

impl<L, P, K> Autocomplete<L, P, NoAction, K> {
    /// An auto-complete of the place `lens` points at, its choices found by `provider`.
    pub fn new(lens: L, provider: P) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            choices: Choices::new(provider),
            on_action: NoAction,
            on_choose: NoChoose,
        }
    }
}

impl<L, P, A, K, C> Autocomplete<L, P, A, K, C> {
    /// The same auto-complete, which refuses no choice.
    pub fn required(mut self) -> Self {
        self.choices.required = true;
        self
    }

    /// The same auto-complete, which shows at most `max` choices; 10 by default, as Advanced Widgets.
    pub fn max_choices(mut self, max: usize) -> Self {
        self.choices.max = max;
        self
    }

    /// The same auto-complete, whose choice sends its form, as Enter in one of its fields does: by the form's first
    /// submit button, unless it is disabled, else as the form itself.
    pub fn submit_on_choose(mut self) -> Self {
        self.choices.submit = true;
        self
    }

    /// The same auto-complete, whose options `configure` changes once they hold the URL, the choices chosen and the
    /// texts: from how many characters on it asks for choices, another placeholder.
    pub fn configure(mut self, configure: impl Fn(&mut AutocompleteOptions) + Send + Sync + 'static) -> Self {
        self.choices.configure = Some(Box::new(configure));
        self
    }

    /// The same auto-complete, whose list shows each choice as `row`: markup whose `{{name}}` or `{{{name}}}` the
    /// module fills with the text of the choice's field `name`, [`ChoiceProvider::field`]; `@label` is its label,
    /// `@labelMatch` the label with its matches marked, `@id` its key and `@index` its place in the list.
    ///
    /// # Panics
    ///
    /// When a value of `row` is inside a tag, `row` has braces it does not read or an `@` name of none, or the
    /// templates name more than [`MAX_FIELDS`] fields.
    pub fn row(mut self, row: TrustedHtml) -> Self {
        self.choices.rows.set_row(&row);
        self
    }

    /// The same auto-complete, with `action` at the end of each row.
    ///
    /// # Panics
    ///
    /// When it has an action of that name already, or the templates name more than [`MAX_FIELDS`] fields.
    pub fn action(mut self, action: AutocompleteAction) -> Self {
        self.choices.rows.add(action);
        self
    }

    /// The same auto-complete, whose clicks on an action without a tooltip `handler` gets on the server, with the
    /// action's name and the provider's choice of the row's key; another action, or a key of no choice, is refused as
    /// a bad request.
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
    /// use antilia_widgets::{Autocomplete, AutocompleteAction};
    /// use bails::{EventContext, Handle, TrustedHtml, lens};
    ///
    /// struct Invoice {
    ///     customer: Option<Customer>,
    ///     written: Vec<Customer>,
    /// }
    ///
    /// let written = Handle::new(); // Given to the list of those written to.
    /// let customer = Autocomplete::new(lens!(Invoice => customer), Customers)
    ///     .row(TrustedHtml::trust("{{@labelMatch}} <small>{{city}}</small>"))
    ///     .action(AutocompleteAction::new("mail", TrustedHtml::trust("✉")).label("Write to {0}"))
    ///     .on_action(move |invoice: &mut Invoice, _action: &str, customer, cx: &mut EventContext<'_>| {
    ///         invoice.written.push(customer);
    ///         cx.add(&written);
    ///     });
    /// # fn of<C: bails::Component<Invoice>>(_: C) {}
    /// # of(customer);
    /// ```
    pub fn on_action<S, H>(self, handler: H) -> Autocomplete<L, P, H, K, C>
    where
        P: ChoiceProvider<S>,
        H: Fn(&mut S, &str, P::Choice, &mut EventContext<'_>) + Send + Sync,
    {
        Autocomplete {
            lens: self.lens,
            _kind: PhantomData,
            choices: self.choices,
            on_action: handler,
            on_choose: self.on_choose,
        }
    }

    /// The same auto-complete, whose choice `handler` gets on the server as the user takes it, once the field took its
    /// input, as [`on_update`](bails::ComponentExt::on_update) has it: the provider's choice of the key taken. Input
    /// the field refuses runs [`on_update_error`](bails::ComponentExt::on_update_error)'s handler instead, and a key of
    /// no choice is refused as a bad request.
    pub fn on_choose<S, H>(mut self, handler: H) -> Autocomplete<L, P, A, K, H>
    where
        P: ChoiceProvider<S>,
        H: Fn(&mut S, P::Choice, &mut EventContext<'_>) + Send + Sync,
    {
        self.choices.tells = true;
        Autocomplete {
            lens: self.lens,
            _kind: PhantomData,
            choices: self.choices,
            on_action: self.on_action,
            on_choose: handler,
        }
    }
}

impl<S, L, P, A, K, C> Component<S> for Autocomplete<L, P, A, K, C>
where
    S: Send + Sync,
    L: Binding<S, K, Value = Option<P::Choice>>,
    P: ChoiceProvider<S>,
    A: OnAction<S, P::Choice>,
    C: OnChoose<S, P::Choice>,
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
        let input = cx.input();
        let chosen = |current: &Option<P::Choice>| match input {
            Some(input) => self.choices.kept(input, &current.iter().collect::<Vec<_>>(), false),
            None => current.iter().map(|choice| self.choices.item(choice)).collect(),
        };
        let chosen = self.lens.read(state, chosen).unwrap_or_else(|| chosen(&None));
        self.choices.render(markup, chosen, Kind::One, cx)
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

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(
            self.choices
                .hear(self, event, (&self.on_action, &self.on_choose), state, cx),
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, P, A, K, C> Field<S> for Autocomplete<L, P, A, K, C>
where
    S: Send + Sync,
    L: Binding<S, K, Value = Option<P::Choice>>,
    P: ChoiceProvider<S>,
    A: OnAction<S, P::Choice>,
    C: OnChoose<S, P::Choice>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.choices.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(async move {
            let choice = self.choices.choose(input, false, &*state, cx).await?.into_iter().next();
            self.lens.write(state, choice);
            Ok(())
        })
    }
}

/// An auto-complete of several choices: a form field whose value is a `Vec` of the provider's choices in the state,
/// through a lens, in the order they were chosen; see the [module](self). It shows them as chips, each with an x
/// that takes it out.
///
/// [Required](Self::required), it refuses no choice at all.
pub struct MultiAutocomplete<L, P, A = NoAction, K = Place, C = NoChoose> {
    lens: L,
    choices: Choices<P>,
    on_action: A,
    on_choose: C,
    _kind: PhantomData<fn() -> K>,
}

impl<L, P, K> MultiAutocomplete<L, P, NoAction, K> {
    /// An auto-complete of several choices of the place `lens` points at, its choices found by `provider`.
    pub fn new(lens: L, provider: P) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            choices: Choices::new(provider),
            on_action: NoAction,
            on_choose: NoChoose,
        }
    }
}

impl<L, P, A, K, C> MultiAutocomplete<L, P, A, K, C> {
    /// The same auto-complete, which refuses no choice at all.
    pub fn required(mut self) -> Self {
        self.choices.required = true;
        self
    }

    /// The same auto-complete, which shows at most `max` choices; 10 by default, as Advanced Widgets.
    pub fn max_choices(mut self, max: usize) -> Self {
        self.choices.max = max;
        self
    }

    /// The same auto-complete, whose choice sends its form, as Enter in one of its fields does: by the form's first
    /// submit button, unless it is disabled, else as the form itself.
    pub fn submit_on_choose(mut self) -> Self {
        self.choices.submit = true;
        self
    }

    /// The same auto-complete, which takes at most `most` choices, [`DEFAULT_MAX_VALUES`] unless this says another
    /// number: the field refuses more with `antilia-autocomplete-too-many`, and the browser adds no more.
    pub fn max_values(mut self, most: usize) -> Self {
        self.choices.max_values = most;
        self
    }

    /// The same auto-complete, whose options `configure` changes once they hold the URL, the choices chosen and the
    /// texts.
    pub fn configure(mut self, configure: impl Fn(&mut AutocompleteOptions) + Send + Sync + 'static) -> Self {
        self.choices.configure = Some(Box::new(configure));
        self
    }

    /// The same auto-complete, whose list shows each choice as `row`, as [`Autocomplete::row`]'s.
    ///
    /// # Panics
    ///
    /// When a value of `row` is inside a tag, `row` has braces it does not read or an `@` name of none, or the
    /// templates name more than [`MAX_FIELDS`] fields.
    pub fn row(mut self, row: TrustedHtml) -> Self {
        self.choices.rows.set_row(&row);
        self
    }

    /// The same auto-complete, with `action` at the end of each row.
    ///
    /// # Panics
    ///
    /// When it has an action of that name already, or the templates name more than [`MAX_FIELDS`] fields.
    pub fn action(mut self, action: AutocompleteAction) -> Self {
        self.choices.rows.add(action);
        self
    }

    /// The same auto-complete, whose clicks on an action without a tooltip `handler` gets, as
    /// [`Autocomplete::on_action`]'s.
    pub fn on_action<S, H>(self, handler: H) -> MultiAutocomplete<L, P, H, K, C>
    where
        P: ChoiceProvider<S>,
        H: Fn(&mut S, &str, P::Choice, &mut EventContext<'_>) + Send + Sync,
    {
        MultiAutocomplete {
            lens: self.lens,
            _kind: PhantomData,
            choices: self.choices,
            on_action: handler,
            on_choose: self.on_choose,
        }
    }

    /// The same auto-complete, whose choice added `handler` gets, as [`Autocomplete::on_choose`]'s.
    pub fn on_choose<S, H>(mut self, handler: H) -> MultiAutocomplete<L, P, A, K, H>
    where
        P: ChoiceProvider<S>,
        H: Fn(&mut S, P::Choice, &mut EventContext<'_>) + Send + Sync,
    {
        self.choices.tells = true;
        MultiAutocomplete {
            lens: self.lens,
            _kind: PhantomData,
            choices: self.choices,
            on_action: self.on_action,
            on_choose: handler,
        }
    }
}

impl<S, L, P, A, K, C> Component<S> for MultiAutocomplete<L, P, A, K, C>
where
    S: Send + Sync,
    L: Binding<S, K, Value = Vec<P::Choice>>,
    P: ChoiceProvider<S>,
    A: OnAction<S, P::Choice>,
    C: OnChoose<S, P::Choice>,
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
        let input = cx.input();
        let chosen = |current: &Vec<P::Choice>| match input {
            Some(input) => self.choices.kept(input, &current.iter().collect::<Vec<_>>(), true),
            None => current.iter().map(|choice| self.choices.item(choice)).collect(),
        };
        let chosen = self.lens.read(state, chosen).unwrap_or_else(|| chosen(&Vec::new()));
        self.choices.render(markup, chosen, Kind::Several, cx)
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

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(
            self.choices
                .hear(self, event, (&self.on_action, &self.on_choose), state, cx),
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, P, A, K, C> Field<S> for MultiAutocomplete<L, P, A, K, C>
where
    S: Send + Sync,
    L: Binding<S, K, Value = Vec<P::Choice>>,
    P: ChoiceProvider<S>,
    A: OnAction<S, P::Choice>,
    C: OnChoose<S, P::Choice>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.choices.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(async move {
            let choices = self.choices.choose(input, true, &*state, cx).await?;
            self.lens.write(state, choices);
            Ok(())
        })
    }
}

/// The event the module sends as a find bar takes a choice: the `<input>`'s `change`, with the choice's key.
const PICK_EVENT: &str = "change";

/// An auto-complete as a find bar: it keeps no choice, but hands the provider's choice of the key picked to its
/// handler, on the server, and its box is empty again for the next one, with the focus; see the [module](self). The
/// page keeps what was picked where it likes, as rows under the bar, and its provider may leave those out.
///
/// It holds no value: its `<input>` holds the key picked only for the request that tells it, and a form sent changes
/// nothing. A key the provider has no choice of, as one edited into the page, is refused as a bad request, and the
/// handler does not run.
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
/// use antilia_widgets::FindAutocomplete;
/// use bails::{EventContext, Handle};
///
/// struct Mailing {
///     recipients: Vec<Customer>,
/// }
///
/// let recipients = Handle::new(); // Given to the list of recipients.
/// let find = FindAutocomplete::new(Customers, move |mailing: &mut Mailing, customer, cx: &mut EventContext<'_>| {
///     mailing.recipients.push(customer);
///     cx.add(&recipients);
/// });
/// # fn of<C: bails::Component<Mailing>>(_: C) {}
/// # of(find);
/// ```
pub struct FindAutocomplete<P, H, A = NoAction> {
    choices: Choices<P>,
    on_pick: H,
    on_action: A,
}

impl<P, H> FindAutocomplete<P, H> {
    /// A find bar whose choices `provider` finds, and whose choice picked `on_pick` gets, with the page's state and
    /// what the event can do besides, as adding the components that show it.
    pub fn new(provider: P, on_pick: H) -> Self {
        Self {
            choices: Choices::new(provider),
            on_pick,
            on_action: NoAction,
        }
    }
}

impl<P, H, A> FindAutocomplete<P, H, A> {
    /// The same find bar, which shows at most `max` choices; 10 by default, as Advanced Widgets.
    pub fn max_choices(mut self, max: usize) -> Self {
        self.choices.max = max;
        self
    }

    /// The same find bar, whose options `configure` changes once they hold the URL and the texts.
    pub fn configure(mut self, configure: impl Fn(&mut AutocompleteOptions) + Send + Sync + 'static) -> Self {
        self.choices.configure = Some(Box::new(configure));
        self
    }

    /// The same find bar, whose list shows each choice as `row`, as [`Autocomplete::row`]'s.
    ///
    /// # Panics
    ///
    /// When a value of `row` is inside a tag, `row` has braces it does not read or an `@` name of none, or the
    /// templates name more than [`MAX_FIELDS`] fields.
    pub fn row(mut self, row: TrustedHtml) -> Self {
        self.choices.rows.set_row(&row);
        self
    }

    /// The same find bar, with `action` at the end of each row.
    ///
    /// # Panics
    ///
    /// When it has an action of that name already, or the templates name more than [`MAX_FIELDS`] fields.
    pub fn action(mut self, action: AutocompleteAction) -> Self {
        self.choices.rows.add(action);
        self
    }

    /// The same find bar, whose clicks on an action without a tooltip `handler` gets, as
    /// [`Autocomplete::on_action`]'s.
    pub fn on_action<S, F>(self, handler: F) -> FindAutocomplete<P, H, F>
    where
        P: ChoiceProvider<S>,
        F: Fn(&mut S, &str, P::Choice, &mut EventContext<'_>) + Send + Sync,
    {
        FindAutocomplete {
            choices: self.choices,
            on_pick: self.on_pick,
            on_action: handler,
        }
    }
}

impl<S, P, H, A> Component<S> for FindAutocomplete<P, H, A>
where
    S: Send + Sync,
    P: ChoiceProvider<S>,
    H: Fn(&mut S, P::Choice, &mut EventContext<'_>) + Send + Sync,
    A: OnAction<S, P::Choice>,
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

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.choices.render(markup, Vec::new(), Kind::Pick, cx)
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

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if event.name() != PICK_EVENT {
                return self.choices.act(event, &self.on_action, state, cx).await;
            }
            let sent: Vec<String> = cx.param_values(&cx.field_name())?;
            let keys = input::values_of(&sent, false)
                .map_err(|_| Error::new(ErrorKind::BadRequest, "a FindAutocomplete takes the key of one choice"))?;
            let [key] = keys.as_slice() else {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    "a FindAutocomplete takes the key of one choice",
                ));
            };
            let choice = {
                let page = cx.page_context();
                self.choices.provider.choice(key, &*state, &page).await
            };
            let choice =
                choice.ok_or_else(|| Error::new(ErrorKind::BadRequest, "not-a-choice: the key picked is none"))?;
            cx.keep_page();
            (self.on_pick)(state, choice, cx);
            Ok(())
        })
    }
}

/// An auto-complete as a search box: a form field whose value is the text typed, a `String` in the state through a
/// lens, which the provider's choices only complete; see the [module](self).
///
/// The box shows the text, which the `<input>` holds and the form sends. Up and Down put the label of the choice they
/// reach in the box, Up above the first and Escape bring the text typed back, and a choice puts its label there; Enter
/// with no choice reached sends the form, as in a text field. The text is taken as a [`TextField`](bails::TextField)'s,
/// trimmed, and checked by the field's [validators](Self::validator) unless it is empty; one longer than the box
/// takes, its [`AutocompleteOptions::max_length`], is refused with `too-long`. Without scripts, the `<input>` is a text
/// field.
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
/// use antilia_widgets::SearchAutocomplete;
/// use bails::{form::Length, lens};
///
/// struct Search {
///     query: String,
/// }
///
/// let query = SearchAutocomplete::new(lens!(Search => query), Customers)
///     .validator(Length::min(2))
///     .configure(|options| options.max_length = Some(40));
/// # fn of<C: bails::Component<Search>>(_: C) {}
/// # of(query);
/// ```
pub struct SearchAutocomplete<L, P, A = NoAction, K = Place, C = NoChoose> {
    lens: L,
    validators: Vec<Box<dyn Validator<String>>>,
    choices: Choices<P>,
    on_action: A,
    on_choose: C,
    _kind: PhantomData<fn() -> K>,
}

impl<L, P, K> SearchAutocomplete<L, P, NoAction, K> {
    /// A search box of the text `lens` points at, its choices found by `provider`.
    pub fn new(lens: L, provider: P) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            validators: Vec::new(),
            choices: Choices::new(provider),
            on_action: NoAction,
            on_choose: NoChoose,
        }
    }
}

impl<L, P, A, K, C> SearchAutocomplete<L, P, A, K, C> {
    /// The same search box, which must not be left empty: `required`.
    pub fn required(mut self) -> Self {
        self.choices.required = true;
        self
    }

    /// The same search box, which also checks the text with `validator`, after those it has, as a text field does, and
    /// whose box has its [bounds](Validator::text_bounds): `maxlength`, `minlength` and `pattern`.
    pub fn validator(mut self, validator: impl Validator<String> + 'static) -> Self {
        self.choices.bounds = std::mem::take(&mut self.choices.bounds).and(validator.text_bounds());
        self.validators.push(Box::new(validator));
        self
    }

    /// The same search box, which shows at most `max` choices; 10 by default, as Advanced Widgets.
    pub fn max_choices(mut self, max: usize) -> Self {
        self.choices.max = max;
        self
    }

    /// The same search box, whose choice sends its form, as [`Autocomplete::submit_on_choose`]'s.
    pub fn submit_on_choose(mut self) -> Self {
        self.choices.submit = true;
        self
    }

    /// The same search box, whose options `configure` changes once they hold the URL and the texts: from how many
    /// characters on it asks for choices, how many the box takes.
    pub fn configure(mut self, configure: impl Fn(&mut AutocompleteOptions) + Send + Sync + 'static) -> Self {
        self.choices.configure = Some(Box::new(configure));
        self
    }

    /// The same search box, whose list shows each choice as `row`, as [`Autocomplete::row`]'s.
    ///
    /// # Panics
    ///
    /// When a value of `row` is inside a tag, `row` has braces it does not read or an `@` name of none, or the
    /// templates name more than [`MAX_FIELDS`] fields.
    pub fn row(mut self, row: TrustedHtml) -> Self {
        self.choices.rows.set_row(&row);
        self
    }

    /// The same search box, with `action` at the end of each row.
    ///
    /// # Panics
    ///
    /// When it has an action of that name already, or the templates name more than [`MAX_FIELDS`] fields.
    pub fn action(mut self, action: AutocompleteAction) -> Self {
        self.choices.rows.add(action);
        self
    }

    /// The same search box, whose clicks on an action without a tooltip `handler` gets, as
    /// [`Autocomplete::on_action`]'s.
    pub fn on_action<S, H>(self, handler: H) -> SearchAutocomplete<L, P, H, K, C>
    where
        P: ChoiceProvider<S>,
        H: Fn(&mut S, &str, P::Choice, &mut EventContext<'_>) + Send + Sync,
    {
        SearchAutocomplete {
            lens: self.lens,
            _kind: PhantomData,
            validators: self.validators,
            choices: self.choices,
            on_action: handler,
            on_choose: self.on_choose,
        }
    }

    /// The same search box, whose choice `handler` gets, as [`Autocomplete::on_choose`]'s: the choice itself, whose
    /// label alone the field holds, so a page opens the record picked.
    pub fn on_choose<S, H>(mut self, handler: H) -> SearchAutocomplete<L, P, A, K, H>
    where
        P: ChoiceProvider<S>,
        H: Fn(&mut S, P::Choice, &mut EventContext<'_>) + Send + Sync,
    {
        self.choices.tells = true;
        SearchAutocomplete {
            lens: self.lens,
            _kind: PhantomData,
            validators: self.validators,
            choices: self.choices,
            on_action: self.on_action,
            on_choose: handler,
        }
    }
}

impl<S, L, P, A, K, C> Component<S> for SearchAutocomplete<L, P, A, K, C>
where
    S: Send + Sync,
    L: Binding<S, K, Value = String>,
    P: ChoiceProvider<S>,
    A: OnAction<S, P::Choice>,
    C: OnChoose<S, P::Choice>,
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
        let text = match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self.lens.read(state, Clone::clone).unwrap_or_default(),
        };
        self.choices.render(markup, Vec::new(), Kind::Search(text), cx)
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

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(
            self.choices
                .hear(self, event, (&self.on_action, &self.on_choose), state, cx),
        )
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, P, A, K, C> Field<S> for SearchAutocomplete<L, P, A, K, C>
where
    S: Send + Sync,
    L: Binding<S, K, Value = String>,
    P: ChoiceProvider<S>,
    A: OnAction<S, P::Choice>,
    C: OnChoose<S, P::Choice>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let text = input.first().map_or("", |sent| sent.trim()).to_owned();
        let result = if text.is_empty() && (self.choices.required || cx.is_required()) {
            Err(input::required())
        } else if text.is_empty() {
            Ok(())
        } else {
            self.validators
                .iter()
                .try_for_each(|validator| validator.validate_in(&text, cx))
        };
        if result.is_ok() {
            self.lens.write(state, text);
        }
        Box::pin(ready(result))
    }

    fn max_length(&self) -> Option<usize> {
        Some(max_length(&self.choices.options()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_typed_loses_its_control_characters_and_its_spaces_around() {
        assert_eq!(term("  An\u{0}a\t\n ", MAX_TERM).unwrap(), "Ana");
        assert_eq!(term("", MAX_TERM).unwrap(), "");
    }

    #[test]
    fn what_was_typed_is_counted_in_characters() {
        let most = "é".repeat(MAX_TERM);
        assert_eq!(term(&most, MAX_TERM).unwrap(), most);
        assert_eq!(term(&format!(" {most}\u{7} "), MAX_TERM).unwrap(), most);
        let error = term(&format!("{most}é"), MAX_TERM).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BadRequest);
        assert_eq!(term(" Ana ", 3).unwrap(), "Ana");
        assert_eq!(term("Anaé", 3).unwrap_err().kind(), ErrorKind::BadRequest);
    }

    #[test]
    fn the_minimum_is_one_character_unless_the_options_say_another() {
        let mut options = AutocompleteOptions::default();
        assert_eq!(min_length(&options), 1);
        options.min_length = Some(0);
        assert_eq!(min_length(&options), 0);
        options.min_length = Some(3);
        assert_eq!(min_length(&options), 3);
    }

    #[test]
    fn the_most_is_that_of_the_resource_unless_the_options_say_fewer() {
        let mut options = AutocompleteOptions::default();
        assert_eq!(max_length(&options), MAX_TERM);
        options.max_length = Some(0);
        assert_eq!(max_length(&options), MAX_TERM);
        options.max_length = Some(40);
        assert_eq!(max_length(&options), 40);
        options.max_length = Some(u32::MAX);
        assert_eq!(max_length(&options), MAX_TERM);
    }
}
