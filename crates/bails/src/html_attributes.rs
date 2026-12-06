//! The attributes the components give the page's `<html>` while it renders (#262), with
//! [`RenderContext::html_attribute`](crate::RenderContext::html_attribute) and
//! [`append_html_attribute`](crate::RenderContext::append_html_attribute): for a component that styles the whole page,
//! as one that sets its theme, when the page's `<body>` is no component and a layout cannot make `<html>` one.
//!
//! They are collected while a whole page renders, for that render alone, and written into its `<html>` start tag, as
//! its `lang` is (#252). An Ajax answer never replaces `<html>`, so in one the calls do nothing.
//!
//! A name is a lowercase ASCII attribute name: no event handler (`on…`), since a page runs no inline code; neither
//! `lang` nor `dir`, which Bails writes from the request's language (#252, #256); no `xmlns`. The separator of words
//! appended is ASCII spaces, commas and semicolons, which need no escaping. A refused name or separator is an error in
//! [`Mode::Development`]; in production it is logged once and the call left out.

use std::sync::Mutex;

use crate::html::escape;
use crate::{Error, ErrorKind, Mode, Result};

/// The longest name taken, in bytes.
const MAX_NAME: usize = 64;

/// How many names are remembered to be warned about once, refused or set twice: past it, they are no longer logged.
const MAX_WARNED: usize = 64;

/// The attributes the components gave the page's `<html>`, by name, in the order first given.
#[derive(Debug, Default)]
pub(crate) struct HtmlAttributes {
    attributes: Vec<(String, Value)>,
}

/// What the page's `<html>` gets for one attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    /// This value, in place of the template's.
    Set(String),
    /// These words appended to the template's value, after the separator, but those it holds already.
    Append(String, &'static str),
}

impl HtmlAttributes {
    /// Whether no component gave the page's `<html>` an attribute.
    pub(crate) fn is_empty(&self) -> bool {
        self.attributes.is_empty()
    }

    /// The attributes, each with what the page's `<html>` gets, in the order first given.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.attributes.iter().map(|(name, value)| (name.as_str(), value))
    }

    /// Sets the attribute `name`, an [admitted](admitted) one, to `value`: the last value set wins, with a warning in
    /// [`Mode::Development`] the first time a name is set again.
    pub(crate) fn set(&mut self, name: &str, value: &str, mode: Mode) {
        match self.attributes.iter_mut().find(|(given, _)| given == name) {
            Some((_, old)) => {
                if mode == Mode::Development && first_warning(&SET_AGAIN, name) {
                    tracing::warn!(
                        "the attribute `{name}` of the page's <html> is set twice while it renders: the last value wins"
                    );
                }
                *old = Value::Set(value.to_owned());
            }
            None => self.attributes.push((name.to_owned(), Value::Set(value.to_owned()))),
        }
    }

    /// Appends the words of `value` to the attribute `name`, an [admitted](admitted) one, after `separator`, but those
    /// it holds already.
    pub(crate) fn append(&mut self, name: &str, value: &str, separator: &'static str) {
        match self.attributes.iter_mut().find(|(given, _)| given == name) {
            Some((_, Value::Set(old))) => *old = joined(old, value, separator),
            Some((_, Value::Append(old, _))) => *old = joined(old, value, separator),
            None => self
                .attributes
                .push((name.to_owned(), Value::Append(joined("", value, separator), separator))),
        }
    }
}

/// `old`'s words, then those of `new` that `old` does not hold, each once, joined by `separator`: both values as
/// given, not escaped.
pub(crate) fn joined(old: &str, new: &str, separator: &str) -> String {
    once(
        words(old, separator).into_iter().chain(words(new, separator)),
        separator,
    )
}

/// The value written for words appended to an attribute of the template: the words of `template`, the value as the
/// page holds it, escaped already, then those of `value`, as given, each escaped, but those `template` holds, joined by
/// `separator`, an [admitted](separator_admitted) one. Each word is escaped alone, after the value was split, so the
/// separator never cuts an entity: with `;`, `a"b` is `a&quot;b`.
pub(crate) fn appended(template: &str, value: &str, separator: &str) -> String {
    let template = escaped_words(template, separator).into_iter().map(str::to_owned);
    let value = words(value, separator).into_iter().map(escape);
    once(template.chain(value), separator)
}

/// The words `words` gives, each once, in their order, joined by `separator`.
fn once(words: impl Iterator<Item = impl Into<String>>, separator: &str) -> String {
    let mut once: Vec<String> = Vec::new();
    for word in words.map(Into::into) {
        if !once.contains(&word) {
            once.push(word);
        }
    }
    once.join(separator)
}

/// The words of `value`, as given: those between the separators, without white space around them; between white
/// space, for a separator of white space only.
fn words<'v>(value: &'v str, separator: &str) -> Vec<&'v str> {
    let cut = separator.trim();
    let split: Box<dyn Iterator<Item = &str>> = if cut.is_empty() {
        Box::new(value.split_ascii_whitespace())
    } else {
        Box::new(value.split(cut).map(str::trim))
    };
    split.filter(|word| !word.is_empty()).collect()
}

/// The words of `value`, escaped as the page holds it, as [`words`] splits them, but where the separator's `;` ends a
/// character reference, `&amp;` or `&#39;`, which stays in its word.
fn escaped_words<'v>(value: &'v str, separator: &str) -> Vec<&'v str> {
    let cut = separator.trim();
    if !cut.starts_with(';') {
        return words(value, separator);
    }
    let mut words = Vec::new();
    let (mut start, mut at) = (0, 0);
    while at < value.len() {
        if value[at..].starts_with(cut) && !ends_in_reference(&value[start..at]) {
            words.push(value[start..at].trim());
            at += cut.len();
            start = at;
        } else {
            at += value[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    words.push(value[start..].trim());
    words.retain(|word| !word.is_empty());
    words
}

/// Whether `text` ends in a character reference that a `;` after it closes: `&amp`, `&#39`.
fn ends_in_reference(text: &str) -> bool {
    text.rfind('&').is_some_and(|amp| {
        let name = &text[amp + 1..];
        let name = name.strip_prefix('#').unwrap_or(name);
        !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

/// Whether words may be appended to an attribute of the page's `<html>` after `separator`: ASCII spaces, commas and
/// semicolons, at least one, which need no escaping in an attribute's value. `Ok(false)` for another in production,
/// logged the first time; an error of kind [`Internal`](ErrorKind::Internal) for one in [`Mode::Development`].
pub(crate) fn separator_admitted(separator: &str, mode: Mode) -> Result<bool> {
    if !separator.is_empty() && separator.bytes().all(|byte| matches!(byte, b' ' | b',' | b';')) {
        return Ok(true);
    }
    let shown: String = separator.chars().take(MAX_NAME).collect();
    let problem = format!(
        "the page's <html> takes no separator {shown:?}: a separator is ASCII spaces, commas and semicolons, one at \
         least"
    );
    if mode == Mode::Development {
        return Err(Error::new(ErrorKind::Internal, problem));
    }
    if first_warning(&REFUSED, &format!("separator {shown:?}")) {
        tracing::warn!("{problem}; the words are left out");
    }
    Ok(false)
}

/// Whether the page's `<html>` may take the attribute `name`: `Ok(false)` for a refused one in production, logged the
/// first time; an error of kind [`Internal`](ErrorKind::Internal) for one in [`Mode::Development`].
pub(crate) fn admitted(name: &str, mode: Mode) -> Result<bool> {
    let Some(why) = refusal(name) else {
        return Ok(true);
    };
    let shown: String = name.chars().take(MAX_NAME).collect();
    let problem = format!("the page's <html> takes no attribute {shown:?}: {why}");
    if mode == Mode::Development {
        return Err(Error::new(ErrorKind::Internal, problem));
    }
    if first_warning(&REFUSED, &shown) {
        tracing::warn!("{problem}; it is left out");
    }
    Ok(false)
}

/// Why the page's `<html>` takes no attribute `name`, if it does not.
fn refusal(name: &str) -> Option<&'static str> {
    let lowercase = name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if !lowercase {
        Some("a name is lowercase ASCII letters, digits and hyphens, a letter first, 64 at most")
    } else if name.starts_with("on") {
        Some("an event handler is inline code, which a page never runs")
    } else if name == "lang" || name == "dir" {
        Some("Bails writes the page's language")
    } else if name.starts_with("xmlns") {
        Some("a namespace is the page's own")
    } else {
        None
    }
}

/// The names and separators refused, logged once each.
static REFUSED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The names set twice in a render, warned about once each.
static SET_AGAIN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Whether `name` is to be logged: the first time, while fewer than [`MAX_WARNED`] are remembered. Filling the list is
/// logged once.
fn first_warning(warned: &Mutex<Vec<String>>, name: &str) -> bool {
    let mut warned = warned.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if warned.len() >= MAX_WARNED || warned.iter().any(|known| known == name) {
        return false;
    }
    warned.push(name.to_owned());
    if warned.len() == MAX_WARNED {
        tracing::warn!("{MAX_WARNED} attributes of the page's <html> were warned about: no more are logged");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_lowercase_attribute_name_bails_does_not_write_itself() {
        for name in ["class", "data-theme", "style", "aria-busy", "x1"] {
            assert!(admitted(name, Mode::Development).unwrap(), "{name}");
        }
        for name in [
            "",
            "Class",
            "data_theme",
            "1x",
            "-x",
            "data theme",
            "a\"b",
            "x>",
            "xml:lang",
            "onload",
            "onclick",
            "on",
            "lang",
            "dir",
            "xmlns",
            "xmlns-x",
            &"a".repeat(MAX_NAME + 1),
        ] {
            let error = admitted(name, Mode::Development).expect_err(name);
            assert_eq!(error.kind(), ErrorKind::Internal);
            assert!(error.to_string().contains("<html>"), "{error}");
            assert!(!admitted(name, Mode::Production).unwrap(), "{name}");
        }
        assert!(admitted(&"a".repeat(MAX_NAME), Mode::Development).unwrap());
    }

    #[test]
    fn appended_words_come_once() {
        assert_eq!(joined("", "a b a", " "), "a b");
        assert_eq!(joined("a  b", "b c", " "), "a b c");
        assert_eq!(joined("x", "", " "), "x");
        assert_eq!(joined("a; b", "b;c", "; "), "a; b; c");
        assert_eq!(joined("", "", " "), "");
    }

    #[test]
    fn words_are_escaped_one_by_one_after_the_split() {
        // The template's words, escaped already, and an entity's `;` kept in its word.
        assert_eq!(
            appended("x&amp;y;a&quot;b", "a\"b;c&d", ";"),
            "x&amp;y;a&quot;b;c&amp;d"
        );
        assert_eq!(appended("", "a\"b; c&d", "; "), "a&quot;b; c&amp;d");
        assert_eq!(appended("p&#39;q; r", "r;s<t>", "; "), "p&#39;q; r; s&lt;t&gt;");
        assert_eq!(appended("a&amp;amp; b", "b", "; "), "a&amp;amp; b");
        assert_eq!(appended("page dark", "dark \"x\"", " "), "page dark &quot;x&quot;");
        assert_eq!(appended("a, b", "b,c&", ", "), "a, b, c&amp;");
        assert_eq!(appended("", "", " "), "");
    }

    #[test]
    fn a_separator_is_spaces_commas_and_semicolons() {
        for separator in [" ", ";", "; ", ", ", ",", "  "] {
            assert!(
                separator_admitted(separator, Mode::Development).unwrap(),
                "{separator:?}"
            );
        }
        for separator in [
            "", "\"", "<", ">", "&", "'", "|", "\t", "\n", "\0", " \" ", "x", ";&amp;",
        ] {
            let error = separator_admitted(separator, Mode::Development).expect_err(separator);
            assert_eq!(error.kind(), ErrorKind::Internal);
            assert!(error.to_string().contains("separator"), "{error}");
            assert!(
                !separator_admitted(separator, Mode::Production).unwrap(),
                "{separator:?}"
            );
        }
    }

    #[test]
    fn the_last_value_set_wins_and_appends_add_to_it() {
        let mut html = HtmlAttributes::default();
        assert!(html.is_empty());
        html.append("class", "a b", " ");
        html.set("data-x", "1", Mode::Production);
        html.append("class", "b c", " ");
        html.set("data-x", "2", Mode::Development);
        html.append("data-x", "3", " ");
        let attributes: Vec<_> = html.iter().map(|(name, value)| (name, value.clone())).collect();
        assert_eq!(
            attributes,
            [
                ("class", Value::Append("a b c".into(), " ")),
                ("data-x", Value::Set("2 3".into())),
            ]
        );
    }
}
