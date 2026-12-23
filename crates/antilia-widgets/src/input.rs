//! What the inputs share (#64): the wrapper the server writes around a field's form control, and the control's marks.
//!
//! The inputs are drawn by the server itself (#229): the [drop-down](crate::dropdown), the
//! [auto-complete](crate::autocomplete) and the [date picker](crate::date_picker). The component's element is a
//! wrapper, `<div class="antilia-dropdown">` and so on, which has the component's `id`, which an Ajax update replaces,
//! and what the component's behaviors add, as the `data-bails-on-change` of
//! [`on_update`](bails::ComponentExt::on_update). It holds the template's control, the `<select>` or the `<input>` the
//! form sends, with the template's attributes, the field's `name`, `id="<id>-control"` and the marks of a field:
//! `disabled`, `aria-required`, and with an error message `aria-invalid="true"` and the class
//! [`INVALID_CLASS`](bails::form::INVALID_CLASS) ([`open_control`]). After it, the server writes what Bails' own
//! modules drive: the button or the box to type in, the listbox or the calendar.
//!
//! The control is out of sight while the module draws, so it carries no constraint of the browser's own that would
//! stop the form without a word, as `required` or `pattern`: the field checks its input on the server. A date
//! picker's `<input>` carries `min` and `max`, the same first and last dates the server takes, for a browser that runs
//! no script, where the `<input>` is the field.

use std::collections::HashSet;

use bails::ajax::{STATE_FIELD, TOKEN_FIELD};
use bails::form::{INVALID_CLASS, ValidationError};
use bails::html::TrustedHtml;
use bails::{Error, ErrorKind, Markup, RenderContext, Result};

/// What changes an input's options once they hold its texts, if anything.
pub(crate) type Configure<O> = Option<Box<dyn Fn(&mut O) + Send + Sync>>;

/// What an input writes of its control besides the template's: its name, whether it is required, its type when the
/// widget needs one, its value and its flags.
pub(crate) struct Control<'a> {
    /// The control's `name`.
    pub(crate) name: String,
    /// Whether the field must not be left empty.
    pub(crate) required: bool,
    /// The control's `type`, in place of the template's, if the widget needs one.
    pub(crate) kind: Option<&'a str>,
    /// The control's `value`, for an `<input>`.
    pub(crate) value: Option<&'a str>,
    /// Flags of the control, as `multiple`.
    pub(crate) flags: &'a [&'static str],
}

/// Refuses an element other than those named `names`, for `what`, such as "a Dropdown".
pub(crate) fn expect_element(markup: &Markup, names: &[&str], what: &str) -> Result<()> {
    let element = markup.element().filter(|_| markup.has_tag());
    if element.is_some_and(|element| names.iter().any(|name| element.is(name))) {
        return Ok(());
    }
    let wanted: Vec<String> = names.iter().map(|name| format!("<{name}>")).collect();
    let found = element.map_or_else(
        || "no element of its own".to_owned(),
        |element| format!("<{}>", element.name()),
    );
    Err(Error::new(
        ErrorKind::Internal,
        format!(
            "{what} needs {}, but {} has {found}",
            wanted.join(" or "),
            markup.location()
        ),
    ))
}

/// The name of the form control of the component being rendered; an error when it is a name of the page's tokens.
pub(crate) fn control_name(cx: &RenderContext<'_>, markup: &Markup) -> Result<String> {
    let name = cx.field_name();
    if [STATE_FIELD, TOKEN_FIELD].contains(&name.as_str()) {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the form control at {} would be named `{name}`, the name of one of the page's tokens: give it \
                 another bails:id",
                markup.location()
            ),
        ));
    }
    Ok(name)
}

/// Writes the start tag of an input's control, the template's element of `markup`, inside the wrapper of the
/// component whose markup id is `id`: the template's attributes, `id="<id>-control"`, `control`'s, the marks of a
/// field, and `class`, if any, added to the template's. The caller writes what the control holds, if anything.
pub(crate) fn open_control(
    cx: &mut RenderContext<'_>,
    markup: &Markup,
    id: &str,
    control: &Control<'_>,
    class: Option<&str>,
) {
    let enabled = cx.is_enabled();
    let invalid = cx.is_invalid();
    cx.set_attribute("id", &format!("{id}-control"));
    if let Some(kind) = control.kind {
        cx.set_attribute("type", kind);
    }
    cx.set_attribute("name", &control.name);
    if let Some(value) = control.value {
        cx.set_attribute("value", value);
    }
    for flag in control.flags {
        cx.set_flag(*flag);
    }
    if !enabled {
        cx.set_flag("disabled");
    }
    if control.required || cx.is_required() {
        cx.set_attribute("aria-required", "true");
    }
    if let Some(class) = class {
        cx.append_attribute("class", class, " ");
    }
    if invalid {
        cx.set_attribute("aria-invalid", "true");
        cx.append_attribute("class", INVALID_CLASS, " ");
    }
    cx.open_tag(markup);
}

/// The attributes `names` of `markup`'s element, each with its value or the text of its `bails:message-…`, in that order.
pub(crate) fn template_attributes(
    markup: &Markup,
    cx: &RenderContext<'_>,
    names: &[&'static str],
) -> Result<Vec<(&'static str, String)>> {
    let Some(element) = markup.element() else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for &name in names {
        if let Some(value) = element.attribute(name) {
            found.push((name, value.to_owned()));
        } else if let Some(message) = element
            .messages()
            .iter()
            .find(|message| message.name().eq_ignore_ascii_case(name))
        {
            found.push((name, cx.text(message.message().key())?));
        }
    }
    Ok(found)
}

/// Attributes of a control inside a wrapper, which the visible control takes too: its template's, or what the code makes
/// of them (#1345).
pub(crate) struct ControlAttributes {
    /// Each with its value, if it has one, and whether the code changed the template's.
    found: Vec<(&'static str, Option<String>, bool)>,
}

impl ControlAttributes {
    /// Takes those of `markup`'s control named `names`, before its wrapper opens and gets them.
    pub(crate) fn take(markup: &Markup, cx: &mut RenderContext<'_>, names: &[&'static str]) -> Result<Self> {
        let mut found = Vec::with_capacity(names.len());
        for &name in names {
            let written = template_attributes(markup, cx, &[name])?.pop().map(|(_, value)| value);
            let value = cx.take_attribute(markup, name)?;
            let changed = value != written;
            found.push((name, value, changed));
        }
        Ok(Self { found })
    }

    /// Gives the control, the next element opened, those the code changed.
    pub(crate) fn give(&self, cx: &mut RenderContext<'_>) {
        for (name, value, _) in self.found.iter().filter(|(_, _, changed)| *changed) {
            match value {
                Some(value) => cx.set_attribute(*name, value),
                None => cx.remove_attribute(*name),
            }
        }
    }

    /// Those there are, for the visible control, in the order of their names.
    pub(crate) fn into_values(self) -> Vec<(&'static str, String)> {
        self.found
            .into_iter()
            .filter_map(|(name, value, _)| Some((name, value?)))
            .collect()
    }

    /// The first one's value, unless it is blank: the ids of an `aria-describedby`.
    pub(crate) fn into_ids(self) -> Option<String> {
        let (_, value, _) = self.found.into_iter().next()?;
        value.filter(|ids| !ids.trim().is_empty())
    }
}

/// Writes `html`, which the input built with an [`HtmlWriter`](bails::HtmlWriter) and so escaped, as it is.
pub(crate) fn write(cx: &mut RenderContext<'_>, html: &str) {
    cx.out().trusted(&TrustedHtml::trust(html));
}

/// The values an input sends in one: a JSON array of texts or numbers, as `["a","b"]`, or of choices with their labels,
/// as an auto-complete's module keeps them in its `<input>`; none for empty input. Other input is what a form sends
/// without the widget: the values apart by commas, for an input of `several`, else one value.
pub(crate) fn values_of(input: &[String], several: bool) -> std::result::Result<Vec<String>, ValidationError> {
    Ok(sent(input, several)?.into_iter().map(|(value, _)| value).collect())
}

/// [`values_of`], each with its label when the input has it: an auto-complete's form sends each value it holds as
/// `{"id":"7","label":"Ana"}`, so a page that refuses the form shows the values it keeps with their labels.
pub(crate) fn sent(
    input: &[String],
    several: bool,
) -> std::result::Result<Vec<(String, Option<String>)>, ValidationError> {
    let mut values: Vec<(String, Option<String>)> = Vec::new();
    // Each value once, found in a set: a forged input of thousands of values costs as many steps, not their square.
    let mut seen: HashSet<String> = HashSet::new();
    let mut add = |value: String, label: Option<String>| {
        if !value.is_empty() && seen.insert(value.clone()) {
            values.push((value, label));
        }
    };
    let text = |value: serde_json::Value| match value {
        serde_json::Value::String(text) => Ok(text),
        serde_json::Value::Number(number) => Ok(number.to_string()),
        _ => Err(ValidationError::new("not-a-choice")),
    };
    for sent in input {
        let sent = sent.trim();
        if !sent.starts_with('[') {
            if several {
                sent.split(',').for_each(|value| add(value.trim().to_owned(), None));
            } else {
                add(sent.to_owned(), None);
            }
            continue;
        }
        let array: Vec<serde_json::Value> =
            serde_json::from_str(sent).map_err(|_| ValidationError::new("not-a-choice"))?;
        for value in array {
            match value {
                serde_json::Value::Object(mut object) => {
                    let id = object
                        .remove("id")
                        .ok_or_else(|| ValidationError::new("not-a-choice"))?;
                    let label = object.remove("label").map(text).transpose()?;
                    add(text(id)?, label);
                }
                value => add(text(value)?, None),
            }
        }
    }
    Ok(values)
}

/// The parameter of a page's URL that holds the token of its state.
const STATE_PARAM: &str = "s";

/// `url` without its parameter `s`, the token of the page's state, which the browser side adds as the page has it
/// when it asks: the URL of a component's resource stays the same from one version of the state to the next, and so
/// does the widget.
pub(crate) fn without_state(url: &str) -> String {
    let Some((path, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| pair.split('=').next() != Some(STATE_PARAM))
        .collect();
    if kept.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", kept.join("&"))
    }
}

/// The error of a required field left empty: `required`, as Bails' own fields say it.
pub(crate) fn required() -> ValidationError {
    ValidationError::new("required")
}

/// The error of a field of several values sent more than `most`: `antilia-autocomplete-too-many`, with `max`.
pub(crate) fn too_many(most: usize) -> ValidationError {
    ValidationError::new("antilia-autocomplete-too-many").with("max", most)
}

/// A text the widgets' texts have (#89), such as `antilia-dropdown-more = +{ $count } more`, with `{0}` in place of
/// its argument `name`: the placeholder `@antilia/core` fills in itself, in the browser.
pub(crate) fn text_with_placeholder(cx: &RenderContext<'_>, key: &str, name: &'static str) -> Result<String> {
    cx.text_with(key, &bails::Args::new().with(name, "{0}"))
}

/// The narrower of two ranges, each a first and a last value.
pub(crate) fn narrower<B: Ord>(a: (Option<B>, Option<B>), b: (Option<B>, Option<B>)) -> (Option<B>, Option<B>) {
    (a.0.max(b.0), [a.1, b.1].into_iter().flatten().min())
}

/// `text`, a time or a date and a time, without the fraction of its second, which no picker shows.
pub(crate) fn whole_seconds(text: &str) -> &str {
    text.split_once('.').map_or(text, |(whole, _)| whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_of_a_resource_loses_the_token_of_the_state() {
        assert_eq!(
            without_state("/invoice?s=7f3a.4&r=form:customer.choices"),
            "/invoice?r=form:customer.choices"
        );
        assert_eq!(
            without_state("/invoice?id=4&s=1&r=x.choices"),
            "/invoice?id=4&r=x.choices"
        );
        assert_eq!(without_state("?r=x.choices"), "?r=x.choices");
    }

    #[test]
    fn several_values_come_as_a_json_array_or_as_they_are() {
        let input = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();

        assert_eq!(values_of(&input(&[]), true).unwrap(), Vec::<String>::new());
        assert_eq!(values_of(&input(&["", " "]), true).unwrap(), Vec::<String>::new());
        assert_eq!(
            values_of(&input(&[r#"["a", "b", "a", ""]"#]), true).unwrap(),
            ["a", "b"]
        );
        assert_eq!(values_of(&input(&["[7, 9]"]), false).unwrap(), ["7", "9"]);
        assert_eq!(values_of(&input(&["plain, text"]), false).unwrap(), ["plain, text"]);
        assert_eq!(values_of(&input(&["red, blue,,red "]), true).unwrap(), ["red", "blue"]);
        assert_eq!(
            values_of(&input(&["[{}]"]), true).unwrap_err().key(),
            Some("not-a-choice")
        );
        assert_eq!(
            values_of(&input(&["[[1]]"]), true).unwrap_err().key(),
            Some("not-a-choice")
        );
        assert_eq!(
            sent(&input(&[r#"[{"id":7,"label":"Ana"},{"id":"8"},"9"]"#]), true).unwrap(),
            [
                ("7".to_owned(), Some("Ana".to_owned())),
                ("8".to_owned(), None),
                ("9".to_owned(), None)
            ]
        );
        assert_eq!(
            values_of(&input(&["[1"]), true).unwrap_err().key(),
            Some("not-a-choice")
        );
    }
}
