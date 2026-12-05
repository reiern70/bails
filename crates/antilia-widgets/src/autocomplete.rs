//! The auto-complete of Advanced Widgets (#64): a form field drawn by `@antilia/core` (`autocomplete.ts`) next to an
//! `<input>`, whose choices the server finds as the user types.
//!
//! A [`ChoiceProvider`] finds them: the choices whose labels match what was typed, from the database or anywhere, the
//! key of each, which the form sends, its label, which the user sees, and the choice of a key, which is what the field
//! writes into the state. The browser asks for the choices at the component's resource `choices` (#27), the page's
//! URL with `?r=<path>.choices&term=<text>`, which answers them as JSON, `[{"id":"7","label":"Ana"}]`, the first
//! [`max_choices`](Autocomplete::max_choices) of them.
//!
//! An [`Autocomplete`] chooses one, an `Option` in the state, and a [`MultiAutocomplete`] several, a `Vec`, shown as
//! chips. A key the provider has no choice of is the error `not-a-choice`.
//!
//! The `<input>` stays in the page, hidden, and holds the keys chosen as a JSON array, `["7"]`, which the form sends,
//! with their labels, so a page that refuses the form shows the chips it keeps with them. A page without the widget's
//! script shows the template's `<input>` as it is, which then takes keys, apart by commas for several.
//!
//! Its texts are the widgets' (`antilia-autocomplete-…`, #89); [`configure`](Autocomplete::configure) changes its
//! [`AutocompleteOptions`].

use bails::form::{Field, FormPart, ValidationError};
use bails::resource::Answer;
use bails::{
    BoxFuture, Component, Error, ErrorKind, Head, Lens, Markup, PageContext, Params, RenderContext, ResourceContext,
    Result,
};
use serde::{Deserialize, Serialize};

use crate::input::{self, Configure, Control, wrapper};
use crate::{Widget, assets};

/// The name of the auto-complete's resource: `?r=<path>.choices`.
pub const CHOICES: &str = "choices";

/// The parameter of the resource that holds what was typed: `&term=<text>`, as `@antilia/core` sends it.
pub const TERM: &str = "term";

/// The wrapper the auto-complete draws in.
static WRAPPER: Markup = wrapper!("antilia-autocomplete");

/// The auto-complete as a [`Widget`]: `data-antilia="autocomplete"`.
struct AutocompleteWidget;

impl Widget for AutocompleteWidget {
    const NAME: &'static str = "autocomplete";
    type Options = AutocompleteOptions;

    fn script() -> &'static bails::asset::Asset {
        &assets::AUTOCOMPLETE_JS
    }

    fn styles() -> Vec<&'static bails::asset::Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::AUTOCOMPLETE_CSS]
    }
}

/// A choice as the browser side reads it: its key and its label.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceItem {
    /// The key, which the form sends.
    pub id: String,
    /// The label, which the user sees.
    pub label: String,
}

/// The options of an auto-complete, as `@antilia/core`'s `AutocompleteOptions`: where its choices come from, the ones
/// chosen, and its texts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutocompleteOptions {
    /// The URL of the component's resource that answers `term` with the choices, without the token of the page's
    /// state, which the browser side adds.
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
        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: Some(&value),
            flags: &[],
            content: "",
        };
        input::open::<AutocompleteWidget>(cx, markup, &WRAPPER, &options, &control)?;
        input::close(cx, markup, &WRAPPER);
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

    /// Answers the resource [`CHOICES`]: the choices that match `term`, as JSON.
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
            let term = params.get(TERM).unwrap_or_default().trim();
            let page = cx.page_context();
            let found = self.provider.search(term, self.max, state, &page).await?;
            let items: Vec<ChoiceItem> = found.iter().take(self.max).map(|choice| self.item(choice)).collect();
            Answer::json(&items)
        })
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
        crate::head::<AutocompleteWidget>(head);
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
        crate::head::<AutocompleteWidget>(head);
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
    fn the_options_are_written_as_the_browser_side_reads_them() {
        let options = AutocompleteOptions {
            url: "?r=form:customer.choices".into(),
            chosen: vec![ChoiceItem {
                id: "7".into(),
                label: "Ana".into(),
            }],
            highlight_match: true,
            searching: Some("Searching…".into()),
            ..AutocompleteOptions::default()
        };

        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"url":"?r=form:customer.choices","multiple":false,"chosen":[{"id":"7","label":"Ana"}],"highlightMatch":true,"searching":"Searching…"}"#
        );
    }
}
