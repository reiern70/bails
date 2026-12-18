//! The attributes of a page that point at another element by its id (#140): a `<label>`'s `for`, and `aria-controls`,
//! `aria-labelledby`, `aria-describedby` and the rest of ARIA's. A page writes a component's markup id, `bails-<path>`,
//! only where it is needed, so one that points at a component whose element carries none points at nothing: a screen
//! reader names or describes nothing, a tab controls nothing. The tester checks every page and every page an Ajax answer
//! updates, so a test fails where the reference would.
//!
//! It checks the references to components' ids, those that start with `bails-`: the ids a template writes are the
//! application's.

use std::collections::HashSet;

use crate::markup;

/// The attributes that hold the id of another element, or several separated by white space.
const REFERENCES: &[&str] = &[
    "for",
    "form",
    "list",
    "aria-activedescendant",
    "aria-controls",
    "aria-describedby",
    "aria-details",
    "aria-errormessage",
    "aria-flowto",
    "aria-labelledby",
    "aria-owns",
];

/// The references of `html` to the id of a component that no element of it has, each as its attribute and the id.
pub(crate) fn missing(html: &str) -> Vec<(String, String)> {
    let tags: Vec<_> = markup::start_tags(html).collect();
    let ids: HashSet<String> = tags
        .iter()
        .flat_map(|(_, attributes)| attributes.iter())
        .filter(|(name, _)| name == "id")
        .map(|(_, value)| markup::unescape(value))
        .collect();
    // A hidden component's placeholder, whose control a `bails:for` names already (#316).
    let placeholders: Vec<String> = tags
        .iter()
        .filter(|(_, attributes)| attributes.iter().any(|(name, _)| name == "data-bails-placeholder"))
        .flat_map(|(_, attributes)| attributes.iter())
        .filter(|(name, _)| name == "id")
        .map(|(_, value)| markup::unescape(value))
        .collect();
    let awaited = |name: &str, id: &str| {
        name == "for"
            && placeholders.iter().any(|placeholder| {
                id.strip_prefix(placeholder.as_str())
                    .is_some_and(|rest| rest.starts_with('-'))
            })
    };
    let mut missing = Vec::new();
    for (_, attributes) in &tags {
        for (name, value) in attributes {
            if !REFERENCES.contains(&name.as_str()) {
                continue;
            }
            for id in markup::unescape(value).split_ascii_whitespace() {
                if id.starts_with("bails-") && !ids.contains(id) && !awaited(name, id) {
                    missing.push((name.clone(), id.to_owned()));
                }
            }
        }
    }
    missing
}

/// Checks that each reference of `html`, the page at `place`, to a component's id names an element of it.
///
/// # Panics
///
/// When one names none: the message says which, and what to do.
pub(crate) fn check(html: &str, place: &str) {
    let missing = missing(html);
    if let Some((attribute, id)) = missing.first() {
        panic!(
            "{place} has `{attribute}=\"{id}\"`, but no element with that id{}: give the component it points at \
             `.with_markup_id()`, or have its render ask for its markup id before its tag",
            if missing.len() > 1 {
                format!(", nor {} other references", missing.len() - 1)
            } else {
                String::new()
            }
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_to_components_ids_must_name_an_element() {
        let html = r#"<label for="bails-form:name">Name</label><input id="bails-form:name">
            <button aria-controls="bails-tabs:a bails-tabs:b" aria-labelledby="own">Tab</button>
            <div id="bails-tabs:a"></div><label for="other">Other</label>"#;
        assert_eq!(missing(html), [("aria-controls".to_owned(), "bails-tabs:b".to_owned())]);
    }

    #[test]
    #[should_panic(expected = "has `aria-labelledby=\"bails-wizard:title\"`, but no element with that id")]
    fn a_reference_to_nothing_fails() {
        check(
            r#"<form aria-labelledby="bails-wizard:title"><h2>Step</h2></form>"#,
            "the page",
        );
    }
}
