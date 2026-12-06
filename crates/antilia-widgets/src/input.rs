//! What the inputs share (#64): the wrapper the server writes around a field's form control, which the widget draws
//! over, and the control's marks.
//!
//! `@antilia/core` draws an input next to the form control it keeps hidden, the `<select>` or `<input>` the form sends,
//! inside a wrapper, `<div class="antilia-dropdown">`, and asks a framework that renders the control to render the
//! wrapper too, so the widget never moves an element the framework owns. So the server writes the wrapper around the
//! template's control, and the wrapper is the component's element: it has the component's `id`, which an Ajax update
//! replaces, the widget's attributes ([`mark_versioned`](crate::mark_versioned)), and what the component's behaviors
//! add, as the `data-bails-on-change` of [`on_update`](bails::ComponentExt::on_update). The control inside has the
//! template's attributes, the field's `name`, `id="<id>-control"`, and the marks of a field: `disabled`,
//! `aria-required`, and with an error message `aria-invalid="true"` and the class
//! [`INVALID_CLASS`](bails::form::INVALID_CLASS).
//!
//! The control is hidden while the widget draws, so it carries no constraint of the browser's own, `required`, `min`,
//! `max` or `pattern`, which would stop the form without a word: the field checks its input on the server, and the
//! widget's options tell the widget, as a date picker's first date.
//!
//! The version of the wrapper's `data-bails-widget` holds what the server writes inside it, its value, choices and
//! marks: an Ajax update leaves the widget alone while they stay, and replaces it whole when the server changed them.
//!
//! The [drop-down](crate::dropdown) and the [auto-complete](crate::autocomplete) are drawn by the server itself (#229):
//! the wrapper holds the `<select>` or the `<input>`, with the same `id`, `name` and marks ([`open_control`]), and after
//! it what the server writes, the button or the box to type in, and the listbox, which Bails' own modules drive; it has
//! no widget's attributes and no version.

use std::collections::HashSet;

use bails::ajax::{STATE_FIELD, TOKEN_FIELD};
use bails::form::{INVALID_CLASS, ValidationError};
use bails::html::TrustedHtml;
use bails::{Error, ErrorKind, Markup, RenderContext, Result};

use crate::{Widget, mark_versioned};

/// The wrapper `<div class="<class>">` of an input widget, as the markup the component opens around its control.
macro_rules! wrapper {
    ($class:literal) => {
        ::bails::Markup::new(
            "",
            ::bails::markup::Element::new(
                "div",
                &[::bails::markup::Attribute::new("class", Some($class))],
                ::bails::markup::ElementKind::Normal,
            ),
            &[],
            concat!("the wrapper of antilia-widgets' ", $class),
        )
    };
}

pub(crate) use wrapper;

/// What changes an input's options once they hold its texts, if anything.
pub(crate) type Configure<O> = Option<Box<dyn Fn(&mut O) + Send + Sync>>;

/// What an input writes of its control besides the template's: whether it is required, its type when the widget
/// needs one, and the version of what it holds.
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
    /// What else the server writes inside the wrapper, such as a `<select>`'s options, for the widget's version.
    pub(crate) content: &'a str,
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

/// Opens the input: writes the start tag of its `wrapper`, as the component's element, with the widget `W`'s
/// attributes and `options`, then the start tag of its control, the template's element of `markup`, with `control`'s
/// attributes. The caller writes what the control holds, if anything, and [`close`]s both.
pub(crate) fn open<W: Widget>(
    cx: &mut RenderContext<'_>,
    markup: &Markup,
    wrapper: &'static Markup,
    options: &W::Options,
    control: &Control<'_>,
) -> Result<()> {
    let id = cx
        .markup_id(markup)
        .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
    let enabled = cx.is_enabled();
    let invalid = cx.is_invalid();
    let mut version = vec![
        control.name.as_str(),
        control.kind.unwrap_or_default(),
        control.value.unwrap_or_default(),
        control.content,
        if control.required { "required" } else { "" },
        if enabled { "" } else { "disabled" },
        if invalid { "invalid" } else { "" },
    ];
    version.extend(control.flags);
    let version = version.join("\0");
    mark_versioned::<W>(cx, options, &version)?;
    cx.set_attribute("id", &id);
    cx.open_tag(wrapper);
    open_control(cx, markup, &id, control, None);
    Ok(())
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
    if control.required {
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

/// Writes `html`, which the input built with an [`HtmlWriter`](bails::HtmlWriter) and so escaped, as it is.
pub(crate) fn write(cx: &mut RenderContext<'_>, html: &str) {
    cx.out().trusted(&TrustedHtml::trust(html));
}

/// Closes what [`open`] opened: the control of `markup`, and the `wrapper`.
pub(crate) fn close(cx: &mut RenderContext<'_>, markup: &Markup, wrapper: &Markup) {
    cx.close_tag(markup);
    cx.close_tag(wrapper);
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
