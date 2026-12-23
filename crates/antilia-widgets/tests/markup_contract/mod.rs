//! The markup contracts of the widgets the server renders (#400), in `tests/contracts/`: a widget's markup keeps its contract when it is the fixture of its state, but for what is Bails'
//! own: its `bails:` and `data-bails-*` attributes, the URLs of its events, the `href` of a link whose click is its own
//! event (#140), there and in the fixture, in a form inside another (#142) the `formaction` of its buttons and the
//! path of the inner form that starts the names of its fields and buttons, the hidden inputs of the page's state and
//! token, and its markup ids, which stand for the fixture's ids, or are left out where the fixture has none; and names
//! only the `data-antilia-*` attributes the contract names. Stricter than the contract, it compares the values a server
//! chooses (`server`) and the classes a part may have besides its own (`optional-classes`) as the fixture has them. An
//! element may have another of its part's `tags` than the fixture's (#450).

pub mod schema;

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
    /// What finds it in the element of the part it is in.
    #[serde(default)]
    pub selector: String,
    /// The part it is in; the root's when `None`.
    #[serde(default, rename = "in")]
    pub within: Option<String>,
    /// The tags its element may have, lower case; any when `None`.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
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
    /// Whether every server writes it; false for one a server may leave out.
    #[serde(default = "always")]
    #[allow(dead_code)]
    pub required: bool,
}

/// A state is required unless its contract says otherwise.
fn always() -> bool {
    true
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
    problems.extend(tags(contract, rendered));
    let mut ids = Ids::default();
    let mut walk = Walk {
        contract,
        roots: (rendered, root),
        problems: &mut problems,
        ids: &mut ids,
    };
    walk.same(rendered, root, tag(root));
    for other in elements {
        let found = other
            .value()
            .id()
            .map(|id| ids.of_fixture.get(id).map_or(id, String::as_str))
            .and_then(|id| Selector::parse(&format!("[id=\"{id}\"]")).ok())
            .and_then(|by_id| page.select(&by_id).next());
        match found {
            Some(element) => {
                problems.extend(inline(element));
                problems.extend(tags(contract, element));
                Walk {
                    contract,
                    roots: (element, other),
                    problems: &mut problems,
                    ids: &mut ids,
                }
                .same(element, other, tag(other));
            }
            None => problems.push(format!("the page has no {} of {name}, by its id", tag(other))),
        }
    }
    problems
}

/// What in the element `selector` finds in the page `html` breaks the contract's parts `names`, which are optional
/// parts no fixture of Bails' holds whole: each found in the part it is in, with the attributes its rules take.
#[allow(dead_code)]
pub fn parts(contract: &Contract, names: &[&str], html: &str, selector: &str) -> Vec<String> {
    let page = Html::parse_document(html);
    let Some(root) = page.select(&Selector::parse(selector).expect("a selector")).next() else {
        return vec![format!("the page has no {selector}")];
    };
    let mut problems = Vec::new();
    for name in names {
        let Some(part) = contract.parts.iter().find(|part| part.name == *name) else {
            problems.push(format!("{} has no part {name}", contract.widget));
            continue;
        };
        let found = found(contract, part, root);
        if found.is_empty() {
            problems.push(format!("the page has no {name}"));
        }
        for element in found {
            problems.extend(wrong_tag(part, element));
            problems.extend(attributes(part, element));
        }
    }
    problems.dedup();
    problems
}

/// The elements of `part` in `root`, each in an element of the part it is in.
fn found<'a>(contract: &Contract, part: &Part, root: ElementRef<'a>) -> Vec<ElementRef<'a>> {
    let selector = Selector::parse(&part.selector).unwrap_or_else(|_| panic!("{}: {}", part.name, part.selector));
    let Some(within) = &part.within else {
        return if selector.matches(&root) {
            vec![root]
        } else {
            root.select(&selector).collect()
        };
    };
    let parent = contract
        .parts
        .iter()
        .find(|each| each.name == *within)
        .unwrap_or_else(|| panic!("{} is in no part {within}", part.name));
    let mut elements = Vec::new();
    for each in found(contract, parent, root) {
        for element in each.select(&selector) {
            if !elements.contains(&element) {
                elements.push(element);
            }
        }
    }
    elements
}

/// The name of an element in messages.
fn tag(element: ElementRef<'_>) -> String {
    format!("<{}>", element.value().name())
}

/// The parts in `root` whose elements have a tag the contract does not list.
fn tags(contract: &Contract, root: ElementRef<'_>) -> Vec<String> {
    contract
        .parts
        .iter()
        .filter(|part| part.tags.is_some())
        .flat_map(|part| {
            found(contract, part, root)
                .into_iter()
                .filter_map(|element| wrong_tag(part, element))
        })
        .collect()
}

/// The problem of an element of `part` whose tag is not one of the part's.
fn wrong_tag(part: &Part, element: ElementRef<'_>) -> Option<String> {
    let tags = part.tags.as_ref()?;
    let name = element.value().name();
    (!tags.iter().any(|each| each == name))
        .then(|| format!("{} is a <{name}>, not one of {}", part.name, tags.join(", ")))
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

/// The attributes whose URL Bails writes as that of one of the element's events, `data-bails-on-<event>`.
const ROUTED: [&str; 3] = ["action", "formaction", "href"];

/// The attributes whose values are ids of the page, or lists of them.
const ID_ATTRIBUTES: [&str; 11] = [
    "id",
    "for",
    "form",
    "list",
    "aria-activedescendant",
    "aria-controls",
    "aria-describedby",
    "aria-details",
    "aria-errormessage",
    "aria-labelledby",
    "aria-owns",
];

/// The markup ids of the page as the fixture's: each of Bails' ids, `bails-<path>`, stands for one id of the fixture,
/// the same everywhere.
#[derive(Default)]
struct Ids {
    /// The fixture's id each id of the page stands for.
    of_page: BTreeMap<String, String>,
    /// The id of the page that stands for each id of the fixture.
    of_fixture: BTreeMap<String, String>,
}

impl Ids {
    /// The page's `value`, of an attribute whose fixture's value is `fixture`, with Bails' ids as the fixture's: a new
    /// one stands for the fixture's id at its place, unless another stands for it already.
    fn rename(&mut self, value: &str, fixture: &str) -> String {
        let mut theirs = fixture.split_whitespace();
        value
            .split_whitespace()
            .map(|id| {
                let wanted = theirs.next();
                if let Some(known) = self.of_page.get(id) {
                    return known.clone();
                }
                match wanted {
                    Some(wanted) if id.starts_with("bails-") && !self.of_fixture.contains_key(wanted) => {
                        self.of_page.insert(id.to_owned(), wanted.to_owned());
                        self.of_fixture.insert(wanted.to_owned(), id.to_owned());
                        wanted.to_owned()
                    }
                    _ => id.to_owned(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The attributes of an element but Bails' own, `bails:` and `data-bails-*` ones and the URLs of its events, the
/// classes as a set.
fn attributes_of(element: ElementRef<'_>) -> BTreeMap<String, String> {
    let routes: BTreeSet<&str> = element
        .value()
        .attrs()
        .filter(|(name, _)| name.starts_with("data-bails-on-"))
        .map(|(_, url)| url)
        .collect();
    element
        .value()
        .attrs()
        .filter(|(name, value)| {
            !name.starts_with("bails:")
                && !name.starts_with("data-bails-")
                && !(ROUTED.contains(name) && routes.contains(value))
        })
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

/// The children of an element that count, those of a template's content in it, but Bails' own hidden inputs.
fn items(element: ElementRef<'_>) -> Vec<Item<'_>> {
    element
        .children()
        .filter_map(|child| match child.value() {
            Node::Fragment => Some(Item::Content(
                child.children().filter_map(|inner| item!(inner)).collect(),
            )),
            _ => item!(child),
        })
        .filter(|item| !matches!(item, Item::Element(element) if hidden_of_bails(*element)))
        .collect()
}

/// Whether the element is a hidden input of Bails' own, of the page's state or of its token.
fn hidden_of_bails(element: ElementRef<'_>) -> bool {
    let element = element.value();
    element.name() == "input"
        && element.attr("type") == Some("hidden")
        && element.attr("name").is_some_and(|name| name.starts_with("bails-"))
}

/// For an element in a form inside another (#142), a `<div>` that Bails processes, the URL its buttons post it to and
/// what starts the names of its fields and buttons, its path from the outermost `<form>`.
fn nested(element: ElementRef<'_>) -> Option<(String, String)> {
    let inner = std::iter::once(element)
        .chain(element.ancestors().filter_map(ElementRef::wrap))
        .find(|each| each.value().name() != "form" && each.value().attr("data-bails-on-submit").is_some())?;
    let outer = inner
        .ancestors()
        .filter_map(ElementRef::wrap)
        .filter(|each| each.value().name() == "form")
        .last()?;
    let path = inner
        .value()
        .attr("bails:path")?
        .strip_prefix(outer.value().attr("bails:path")?)?
        .strip_prefix(':')?;
    Some((
        inner.value().attr("data-bails-on-submit")?.to_owned(),
        format!("{path}:"),
    ))
}

/// A comparison of the rendered markup with a fixture's.
struct Walk<'a> {
    /// The contract.
    contract: &'a Contract,
    /// The outermost elements compared, the rendered one and the fixture's.
    roots: (ElementRef<'a>, ElementRef<'a>),
    /// What breaks the contract.
    problems: &'a mut Vec<String>,
    /// The page's ids as the fixture's.
    ids: &'a mut Ids,
}

impl Walk<'_> {
    /// Whether both elements are of one part that lists the tags of both.
    fn may_differ(&self, rendered: ElementRef<'_>, fixture: ElementRef<'_>) -> bool {
        self.contract.parts.iter().any(|part| {
            part.tags.is_some()
                && wrong_tag(part, rendered).is_none()
                && wrong_tag(part, fixture).is_none()
                && found(self.contract, part, self.roots.0).contains(&rendered)
                && found(self.contract, part, self.roots.1).contains(&fixture)
        })
    }

    /// Compares the rendered element with the fixture's, and what they hold.
    fn same(&mut self, rendered: ElementRef<'_>, fixture: ElementRef<'_>, path: String) {
        if rendered.value().name() != fixture.value().name() && !self.may_differ(rendered, fixture) {
            self.problems
                .push(format!("{path} of the fixture is a <{}>", rendered.value().name()));
            return;
        }
        let (mut got, mut wanted) = (attributes_of(rendered), attributes_of(fixture));
        // Bails' own markup id, of an element the fixture has without one.
        if !wanted.contains_key("id") && got.get("id").is_some_and(|id| id.starts_with("bails-")) {
            got.remove("id");
        }
        // The URL of a link whose click is its own event, `data-bails-on-click=""` (#140), is Bails' own.
        if rendered.value().attr("data-bails-on-click") == Some("") {
            got.remove("href");
            wanted.remove("href");
        }
        for name in ID_ATTRIBUTES {
            if let (Some(value), Some(theirs)) = (got.get(name), wanted.get(name)) {
                let renamed = self.ids.rename(value, theirs);
                got.insert(name.to_owned(), renamed);
            }
        }
        // In a form inside another, the URL its buttons post the inner form to, and its fields' and buttons' names from
        // the outer form.
        if let Some((action, prefix)) = nested(rendered) {
            if got.get("formaction") == Some(&action) {
                got.remove("formaction");
            }
            if let Some(name) = got.get("name").and_then(|name| name.strip_prefix(&prefix)) {
                got.insert("name".to_owned(), name.to_owned());
            }
        }
        if got != wanted {
            self.problems
                .push(format!("{path} has the attributes {got:?}, not {wanted:?}"));
        }
        self.compare(items(rendered), items(fixture), &path);
    }

    /// Compares the children of two nodes.
    fn compare(&mut self, rendered: Vec<Item<'_>>, fixture: Vec<Item<'_>>, path: &str) {
        if rendered.len() != fixture.len() {
            self.problems
                .push(format!("{path} holds {} nodes, not {}", rendered.len(), fixture.len()));
            return;
        }
        for (index, (got, wanted)) in rendered.into_iter().zip(fixture).enumerate() {
            match (got, wanted) {
                (Item::Element(got), Item::Element(wanted)) => {
                    let path = format!("{path} {}:{}", index + 1, tag(wanted));
                    self.same(got, wanted, path);
                }
                (Item::Text(got), Item::Text(wanted)) if got == wanted => {}
                (Item::Content(got), Item::Content(wanted)) => {
                    self.compare(got, wanted, &format!("{path} content"));
                }
                (got, wanted) => self
                    .problems
                    .push(format!("{path} {}: {got:?} is not {wanted:?}", index + 1)),
            }
        }
    }
}
