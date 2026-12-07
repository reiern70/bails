//! The markup contracts of the widgets of `@antilia/rendered` (#400), which `widgets/scripts/assets.mjs` vendors into
//! `tests/contracts/`: a widget's markup keeps its contract when it is the fixture of its state, but for Bails' own
//! `bails:` attributes and markup ids, and names only the `data-antilia-*` attributes the contract names.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use scraper::{ElementRef, Html, Node, Selector};
use serde::Deserialize;

/// A widget's contract, as far as the server's markup goes.
#[derive(Debug, Deserialize)]
pub struct Contract {
    /// The widget.
    pub widget: String,
    /// The elements of its markup, the root first.
    pub parts: Vec<Part>,
    /// Its states, by their names.
    pub states: BTreeMap<String, State>,
}

/// An element of a widget's markup.
#[derive(Debug, Deserialize)]
pub struct Part {
    /// Its name.
    pub name: String,
    /// Its attributes, by their names.
    #[serde(default)]
    pub attributes: BTreeMap<String, Attribute>,
}

/// An attribute of a part.
#[derive(Debug, Deserialize)]
pub struct Attribute {
    /// Whether the part always has it.
    pub required: bool,
    /// The values it may take; any when `None`.
    #[serde(default)]
    pub values: Option<Vec<String>>,
}

/// A state of a widget.
#[derive(Debug, Deserialize)]
pub struct State {
    /// Its fixtures.
    pub fixtures: Vec<String>,
}

/// The folder of the vendored contracts, from this crate or from the browser tests', which use this module too.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../antilia-widgets/tests/contracts")
}

/// The vendored contract of `widget`.
pub fn contract(widget: &str) -> Contract {
    let path = folder().join(format!("{widget}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The vendored fixture `name` of `widget`.
pub fn fixture(widget: &str, name: &str) -> String {
    let path = folder().join(widget).join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// What in the element `selector` finds in the page `html` breaks the contract's `state`, whose fixture `name` it
/// should be, with the elements of the fixture after its first, which the page has by their ids: none when it keeps it.
pub fn check(contract: &Contract, state: &str, name: &str, html: &str, selector: &str) -> Vec<String> {
    let Some(expected) = contract.states.get(state) else {
        return vec![format!("{} has no state {state}", contract.widget)];
    };
    if !expected.fixtures.iter().any(|each| each == name) {
        return vec![format!("{name} is no fixture of {state}")];
    }
    let page = Html::parse_document(html);
    let rendered = Selector::parse(selector).expect("a selector");
    let Some(rendered) = page.select(&rendered).next() else {
        return vec![format!("the page has no {selector}")];
    };
    let fixture = Html::parse_fragment(&self::fixture(&contract.widget, name));
    let mut elements = fixture.root_element().child_elements();
    let Some(root) = elements.next() else {
        return vec![format!("{name} has no element")];
    };
    let mut problems = inline(rendered);
    if let Some(part) = contract.parts.first() {
        problems.extend(attributes(part, rendered));
    }
    same(rendered, root, tag(root), &mut problems);
    for other in elements {
        let found = other
            .value()
            .id()
            .and_then(|id| Selector::parse(&format!("[id=\"{id}\"]")).ok())
            .and_then(|by_id| page.select(&by_id).next());
        match found {
            Some(element) => {
                problems.extend(inline(element));
                same(element, other, tag(other), &mut problems);
            }
            None => problems.push(format!("the page has no {} of {name}, by its id", tag(other))),
        }
    }
    problems
}

/// The name of an element in messages.
fn tag(element: ElementRef<'_>) -> String {
    format!("<{}>", element.value().name())
}

/// What in the element a strict Content Security Policy refuses: style attributes, `<style>`, `<script>`, event
/// handlers and `javascript:` URLs, in its templates too.
fn inline(element: ElementRef<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    for node in element.descendants() {
        let Node::Element(each) = node.value() else {
            continue;
        };
        let tag = each.name();
        if tag == "script" || tag == "style" {
            problems.push(format!("a <{tag}>"));
        }
        for (name, value) in each.attrs() {
            if name == "style" {
                problems.push(format!("a style attribute on <{tag}>"));
            } else if name.starts_with("on") {
                problems.push(format!("an event handler {name} on <{tag}>"));
            } else if value.trim_start().to_ascii_lowercase().starts_with("javascript:") {
                problems.push(format!("a javascript: URL in {name} of <{tag}>"));
            }
        }
    }
    problems
}

/// What in the root's attributes the root part's rules refuse.
fn attributes(part: &Part, element: ElementRef<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, rule) in &part.attributes {
        match element.value().attr(name) {
            None if rule.required => problems.push(format!("{} has no {name}", part.name)),
            Some(value)
                if rule
                    .values
                    .as_ref()
                    .is_some_and(|values| !values.iter().any(|each| each == value)) =>
            {
                problems.push(format!(
                    "{} has {name}=\"{value}\", which the contract does not take",
                    part.name
                ));
            }
            _ => {}
        }
    }
    for (name, _) in element.value().attrs() {
        if name.starts_with("data-antilia-") && !part.attributes.contains_key(name) {
            problems.push(format!("{} has {name}, which the contract does not name", part.name));
        }
    }
    problems
}

/// The attributes of an element but Bails' own, `bails:` ones and its markup id, the classes as a set.
fn attributes_of(element: ElementRef<'_>) -> BTreeMap<String, String> {
    element
        .value()
        .attrs()
        .filter(|(name, value)| !name.starts_with("bails:") && !(*name == "id" && value.starts_with("bails-")))
        .map(|(name, value)| {
            let value = if name == "class" {
                value
                    .split_whitespace()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                value.to_owned()
            };
            (name.to_owned(), value)
        })
        .collect()
}

/// What a node is, as compared: an element, a text, or the content of a template.
#[derive(Debug)]
enum Item<'a> {
    Element(ElementRef<'a>),
    Text(String),
    Content(Vec<Item<'a>>),
}

/// An element or a text node as an item; nothing for a comment.
macro_rules! item {
    ($node:expr) => {
        match $node.value() {
            Node::Element(_) => ElementRef::wrap($node).map(Item::Element),
            Node::Text(text) => Some(Item::Text(text.to_string())),
            _ => None,
        }
    };
}

/// The children of an element that count, those of a template's content in it.
fn items(element: ElementRef<'_>) -> Vec<Item<'_>> {
    element
        .children()
        .filter_map(|child| match child.value() {
            Node::Fragment => Some(Item::Content(
                child.children().filter_map(|inner| item!(inner)).collect(),
            )),
            _ => item!(child),
        })
        .collect()
}

/// Compares the rendered element with the fixture's, and what they hold.
fn same(rendered: ElementRef<'_>, fixture: ElementRef<'_>, path: String, problems: &mut Vec<String>) {
    if rendered.value().name() != fixture.value().name() {
        problems.push(format!("{path} of the fixture is a <{}>", rendered.value().name()));
        return;
    }
    let (got, wanted) = (attributes_of(rendered), attributes_of(fixture));
    if got != wanted {
        problems.push(format!("{path} has the attributes {got:?}, not {wanted:?}"));
    }
    compare(items(rendered), items(fixture), &path, problems);
}

/// Compares the children of two nodes.
fn compare(rendered: Vec<Item<'_>>, fixture: Vec<Item<'_>>, path: &str, problems: &mut Vec<String>) {
    if rendered.len() != fixture.len() {
        problems.push(format!("{path} holds {} nodes, not {}", rendered.len(), fixture.len()));
        return;
    }
    for (index, (got, wanted)) in rendered.into_iter().zip(fixture).enumerate() {
        match (got, wanted) {
            (Item::Element(got), Item::Element(wanted)) => {
                let path = format!("{path} {}:{}", index + 1, tag(wanted));
                same(got, wanted, path, problems);
            }
            (Item::Text(got), Item::Text(wanted)) if got == wanted => {}
            (Item::Content(got), Item::Content(wanted)) => compare(got, wanted, &format!("{path} content"), problems),
            (got, wanted) => problems.push(format!("{path} {}: {got:?} is not {wanted:?}", index + 1)),
        }
    }
}
