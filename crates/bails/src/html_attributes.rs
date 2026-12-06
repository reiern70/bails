//! The attributes the components give the page's `<html>` while it renders (#262), with
//! [`RenderContext::html_attribute`](crate::RenderContext::html_attribute) and
//! [`append_html_attribute`](crate::RenderContext::append_html_attribute): for a component that styles the whole page,
//! as one that sets its theme, when the page's `<body>` is no component and a layout cannot make `<html>` one.
//!
//! They are collected while a whole page renders, for that render alone, and written into its `<html>` start tag, as
//! its `lang` is (#252). An Ajax answer never replaces `<html>`, so in one the calls do nothing.
//!
//! A name is a lowercase ASCII attribute name: no event handler (`on…`), since a page runs no inline code; neither
//! `lang` nor `dir`, which Bails writes from the request's language (#252, #256); no `xmlns`. A refused name is an
//! error in [`Mode::Development`]; in production it is logged once and left out.

use std::sync::Mutex;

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

/// `old`'s words, then those of `new` that `old` does not hold, each once, joined by `separator`. The words are those
/// between the separators, without white space around them; between white space, for a separator of white space only.
pub(crate) fn joined(old: &str, new: &str, separator: &str) -> String {
    let words = |value: &'_ str| -> Vec<String> {
        let trimmed = separator.trim();
        let split: Box<dyn Iterator<Item = &str>> = if trimmed.is_empty() {
            Box::new(value.split_ascii_whitespace())
        } else {
            Box::new(value.split(trimmed).map(str::trim))
        };
        split.filter(|word| !word.is_empty()).map(str::to_owned).collect()
    };
    let mut joined: Vec<String> = Vec::new();
    for word in words(old).into_iter().chain(words(new)) {
        if !joined.contains(&word) {
            joined.push(word);
        }
    }
    joined.join(separator)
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

/// The names refused, logged once each.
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
