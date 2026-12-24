//! HTML from anywhere, cleaned on the server by a policy of the elements and attributes it keeps (#422).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use bails::{HtmlWriter, TrustedHtml};
use scraper::{ElementRef, Node};
use serde::{Deserialize, Serialize};

use super::parse::parse;

/// Elements whose content goes with them: what runs, styles, embeds or is no text of the page.
pub(super) const DROPPED_WITH_CONTENT: &[&str] = &[
    "applet",
    "audio",
    "base",
    "canvas",
    "embed",
    "frame",
    "frameset",
    "head",
    "iframe",
    "link",
    "math",
    "meta",
    "noembed",
    "noframes",
    "noscript",
    "object",
    "plaintext",
    "script",
    "select",
    "style",
    "svg",
    "template",
    "textarea",
    "title",
    "video",
    "xmp",
];

/// Elements without content or end tag.
pub(super) const VOID: &[&str] = &["br", "col", "hr", "img", "input", "wbr"];

/// How deep elements nest before the deeper ones are taken away, their text kept.
const MAX_DEPTH: usize = 128;

/// How many names a report keeps, and how long each.
const MAX_NAMES: usize = 32;
const MAX_NAME: usize = 40;

/// What cleans HTML a user wrote before a page shows it: [`HtmlPolicy`], [`RichTextPolicy`](super::RichTextPolicy), or
/// a sanitizer of the application's own on another library.
pub trait HtmlSanitizer: Send + Sync {
    /// Cleans `html`, a fragment of a body, telling what it took away.
    fn clean(&self, html: &str) -> Cleaned;
}

impl<T: HtmlSanitizer + ?Sized> HtmlSanitizer for Arc<T> {
    fn clean(&self, html: &str) -> Cleaned {
        (**self).clean(html)
    }
}

impl<T: HtmlSanitizer + ?Sized> HtmlSanitizer for Box<T> {
    fn clean(&self, html: &str) -> Cleaned {
        (**self).clean(html)
    }
}

impl HtmlSanitizer for HtmlPolicy {
    fn clean(&self, html: &str) -> Cleaned {
        HtmlPolicy::clean(self, html)
    }
}

/// The values an attribute of an allowed element may take; a value passes when one rule of its attribute allows it.
#[derive(Clone, Debug)]
pub enum Values {
    /// Any value.
    Any,
    /// One of these, exactly.
    OneOf(Vec<String>),
    /// One the function accepts.
    Matching(fn(&str) -> bool),
    /// An address a link goes to: relative, `http`, `https` or `mailto`.
    Link,
    /// An address the browser loads by itself: the site's own, or a link's when the policy allows other sites.
    Source,
}

impl Values {
    /// Whether they allow `value`, an address of a [source](Self::Source) on another site if `other_sites`.
    pub(super) fn allow(&self, value: &str, other_sites: bool) -> bool {
        match self {
            Self::Any => true,
            Self::OneOf(allowed) => allowed.iter().any(|allowed| allowed == value),
            Self::Matching(test) => test(value),
            Self::Link => is_safe_url(value),
            Self::Source if other_sites => is_safe_url(value),
            Self::Source => is_site_url(value),
        }
    }
}

/// What a cleaning keeps: elements, each with the attributes and values it keeps.
#[derive(Clone, Debug, Default)]
pub struct HtmlPolicy {
    pub(super) elements: BTreeSet<&'static str>,
    pub(super) attributes: BTreeMap<&'static str, Vec<(&'static str, Values)>>,
    pub(super) required: BTreeMap<&'static str, &'static str>,
    pub(super) link_rel: Option<&'static str>,
    other_sites: bool,
}

impl HtmlPolicy {
    /// A policy keeping nothing but text.
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps the elements `names`, lowercase, without attributes but those allowed.
    pub fn allow_elements(mut self, names: &[&'static str]) -> Self {
        self.elements.extend(names);
        self
    }

    /// Keeps `attribute` with `values` on those of `elements` the policy keeps.
    pub fn allow_attribute(mut self, attribute: &'static str, values: Values, elements: &[&'static str]) -> Self {
        for element in elements {
            self.attributes
                .entry(element)
                .or_default()
                .push((attribute, values.clone()));
        }
        self
    }

    /// Takes `element` away, its content kept, when it lacks `attribute` once cleaned: an `<img>` without `src`.
    pub fn require(mut self, element: &'static str, attribute: &'static str) -> Self {
        self.required.insert(element, attribute);
        self
    }

    /// Writes `rel` on every link with an address, in place of the one it had.
    pub fn link_rel(mut self, rel: &'static str) -> Self {
        self.link_rel = Some(rel);
        self
    }

    /// Lets [`Values::Source`] load from other sites, as [`Values::Link`] goes; by default the site's own alone.
    pub fn images_from_other_sites(mut self, allowed: bool) -> Self {
        self.other_sites = allowed;
        self
    }

    /// Whether the policy keeps `element`.
    pub fn allows(&self, element: &str) -> bool {
        self.elements.contains(element)
    }

    /// Cleans `html`, a fragment of a body, telling what it took away.
    pub fn clean(&self, html: &str) -> Cleaned {
        let parsed = parse(html);
        let mut cleaning = Cleaning {
            policy: self,
            out: HtmlWriter::with_capacity(html.len()),
            report: parsed.report,
        };
        cleaning.children(parsed.html.root_element(), 0);
        Cleaned {
            html: CleanHtml(cleaning.out.into_string()),
            report: cleaning.report,
        }
    }

    /// The name of `attribute` of `element` when `value` passes, as the policy spells it.
    pub(super) fn passes(&self, element: &str, attribute: &str, value: &str) -> Option<&'static str> {
        self.attributes
            .get(element)?
            .iter()
            .find(|(name, values)| *name == attribute && values.allow(value, self.other_sites))
            .map(|(name, _)| *name)
    }
}

/// The walk of a fragment, writing what the policy keeps.
struct Cleaning<'p> {
    policy: &'p HtmlPolicy,
    out: HtmlWriter,
    report: CleaningReport,
}

impl Cleaning<'_> {
    fn children(&mut self, parent: ElementRef<'_>, depth: usize) {
        for child in parent.children() {
            match child.value() {
                Node::Text(text) => self.out.text(text),
                Node::Element(_) => {
                    if let Some(element) = ElementRef::wrap(child) {
                        self.element(element, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }

    fn element(&mut self, element: ElementRef<'_>, depth: usize) {
        let name = element.value().name();
        if DROPPED_WITH_CONTENT.contains(&name) {
            self.report.add_element(name);
            return;
        }
        if depth > MAX_DEPTH {
            for node in element.descendants() {
                match node.value() {
                    Node::Text(text) => self.out.text(text),
                    Node::Element(inner) => self.report.add_element(inner.name()),
                    _ => {}
                }
            }
            return;
        }
        let Some(&tag) = self.policy.elements.get(name) else {
            self.report.add_element(name);
            self.children(element, depth);
            return;
        };
        let rel = self.policy.link_rel.filter(|_| tag == "a");
        let mut kept = Vec::new();
        for (attribute, value) in element.value().attrs() {
            if rel.is_some() && attribute == "rel" {
                continue;
            }
            match self.policy.passes(tag, attribute, value) {
                Some(attribute) => kept.push((attribute, value)),
                None => self.report.add_attribute(attribute),
            }
        }
        if let Some(required) = self.policy.required.get(tag)
            && !kept.iter().any(|(attribute, _)| attribute == required)
        {
            self.report.add_element(name);
            self.children(element, depth);
            return;
        }
        self.out.markup("<");
        self.out.markup(tag);
        for (attribute, value) in &kept {
            self.out.attribute(attribute, value);
        }
        if let Some(rel) = rel
            && kept.iter().any(|(attribute, _)| *attribute == "href")
        {
            self.out.attribute("rel", rel);
        }
        self.out.markup(">");
        if VOID.contains(&tag) {
            return;
        }
        if tag == "pre"
            && let Some(Node::Text(text)) = element.first_child().map(|child| child.value())
            && text.starts_with('\n')
        {
            self.out.markup("\n");
        }
        self.children(element, depth);
        self.out.markup("</");
        self.out.markup(tag);
        self.out.markup(">");
    }
}

/// HTML a sanitizer cleaned, which a page shows as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanHtml(String);

impl CleanHtml {
    /// Marks `html` as cleaned. A sanitizer of its own answers for it holding nothing that runs or loads unasked.
    pub fn trust(html: impl Into<String>) -> Self {
        Self(html.into())
    }

    /// The HTML.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The HTML, to keep.
    pub fn into_string(self) -> String {
        self.0
    }

    /// The HTML to write into a page, as its sanitizer vouches for it.
    pub fn trusted(&self) -> TrustedHtml {
        TrustedHtml::trust(self.0.as_str())
    }
}

impl fmt::Display for CleanHtml {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A cleaning's HTML and what it took away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    /// The HTML cleaned.
    pub html: CleanHtml,
    /// What the cleaning took away.
    pub report: CleaningReport,
}

/// The elements and attributes a cleaning took away, each with how many times.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleaningReport {
    elements: BTreeMap<String, u32>,
    attributes: BTreeMap<String, u32>,
}

impl CleaningReport {
    /// Whether the cleaning took nothing away.
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.attributes.is_empty()
    }

    /// The elements taken away.
    pub fn elements(&self) -> &BTreeMap<String, u32> {
        &self.elements
    }

    /// The attributes taken away.
    pub fn attributes(&self) -> &BTreeMap<String, u32> {
        &self.attributes
    }

    /// The names taken away, elements as `<script>`, then attributes.
    pub fn names(&self) -> Vec<String> {
        self.elements
            .keys()
            .map(|name| format!("<{name}>"))
            .chain(self.attributes.keys().cloned())
            .collect()
    }

    /// Tells an element `name` taken away.
    pub fn add_element(&mut self, name: &str) {
        Self::count(&mut self.elements, name);
    }

    /// Tells an attribute `name` taken away.
    pub fn add_attribute(&mut self, name: &str) {
        Self::count(&mut self.attributes, name);
    }

    /// Tells `times` elements `name` taken away.
    pub(crate) fn add_elements(&mut self, name: &str, times: u32) {
        Self::count_times(&mut self.elements, name, times);
    }

    /// Tells `times` attributes `name` taken away.
    pub(crate) fn add_attributes(&mut self, name: &str, times: u32) {
        Self::count_times(&mut self.attributes, name, times);
    }

    fn count(names: &mut BTreeMap<String, u32>, name: &str) {
        Self::count_times(names, name, 1);
    }

    fn count_times(names: &mut BTreeMap<String, u32>, name: &str, times: u32) {
        let name: String = name.chars().take(MAX_NAME).collect();
        if let Some(count) = names.get_mut(&name) {
            *count = count.saturating_add(times);
        } else if names.len() < MAX_NAMES {
            names.insert(name, times);
        }
    }
}

impl fmt::Display for CleaningReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.names().join(", "))
    }
}

/// `url` without what the browser ignores in an address, which hides no scheme then.
fn bare(url: &str) -> String {
    url.chars()
        .filter(|&c| {
            !(c <= '\u{20}'
                || ('\u{7f}'..='\u{a0}').contains(&c)
                || ('\u{2000}'..='\u{2029}').contains(&c)
                || matches!(c, '\u{1680}' | '\u{180e}' | '\u{205f}' | '\u{3000}' | '\u{feff}'))
        })
        .collect()
}

/// The scheme of `url`, lowercase, when it has one.
fn scheme(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    let mut chars = scheme.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| scheme.to_ascii_lowercase())
}

/// Whether a link may go to `url`: relative, `http`, `https` or `mailto`.
pub fn is_safe_url(url: &str) -> bool {
    let bare = bare(url);
    !bare.is_empty() && scheme(&bare).is_none_or(|scheme| matches!(scheme.as_str(), "http" | "https" | "mailto"))
}

/// Whether `url` is the site's own: relative, without a scheme or a host.
pub fn is_site_url(url: &str) -> bool {
    let bare = bare(url).replace('\\', "/");
    !bare.is_empty() && scheme(&bare).is_none() && !bare.starts_with("//")
}
