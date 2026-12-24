use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use ammonia::{Builder, UrlRelative};
use scraper::Node;

use super::clean::DROPPED_WITH_CONTENT;
use super::parse::{Parsed, parse};
use super::{CleanHtml, Cleaned, CleaningReport, HtmlPolicy, HtmlSanitizer, RichTextPolicy, Values};

/// Values ammonia can set on an element lacking them, as `&'static str`.
const FORCED: &[&str] = &["checkbox"];

/// A sanitizer on [ammonia](https://docs.rs/ammonia), with the feature `ammonia`, in place of the crate's own: a
/// policy turned into ammonia's builder, or a builder of the application's own; what it took away told by comparing
/// the elements and attributes before and after.
///
/// ```
/// use antilia_widgets::rich_text::{AmmoniaSanitizer, HtmlSanitizer, RichTextFeature, RichTextPolicy};
///
/// let sanitizer = AmmoniaSanitizer::from(&RichTextPolicy::of([RichTextFeature::Bold]));
/// let cleaned = sanitizer.clean(r#"<p onclick="steal()">Hi <b>you</b><script>x()</script></p>"#);
/// assert_eq!(cleaned.html.as_str(), "<p>Hi <b>you</b></p>");
/// assert_eq!(cleaned.report.names(), ["<script>", "onclick"]);
/// ```
pub struct AmmoniaSanitizer {
    builder: Builder<'static>,
}

impl AmmoniaSanitizer {
    /// A sanitizer of ammonia's `builder`, as the application set it up.
    pub fn new(builder: Builder<'static>) -> Self {
        Self { builder }
    }

    /// A sanitizer keeping what `policy` keeps, as far as ammonia can: an element lacking an attribute it requires stays.
    pub fn of(policy: &HtmlPolicy) -> Self {
        let mut attributes: HashMap<&'static str, HashSet<&'static str>> = policy
            .attributes
            .iter()
            .map(|(&element, rules)| (element, rules.iter().map(|&(attribute, _)| attribute).collect()))
            .collect();
        let mut builder = Builder::empty();
        for (&element, &attribute) in &policy.required {
            let rules: Vec<&Values> = policy
                .attributes
                .get(element)
                .into_iter()
                .flatten()
                .filter(|(name, _)| *name == attribute)
                .map(|(_, values)| values)
                .collect();
            let forced = match rules.as_slice() {
                [Values::OneOf(values)] if values.len() == 1 => FORCED.iter().find(|forced| **forced == values[0]),
                _ => None,
            };
            if let Some(forced) = forced {
                attributes.entry(element).or_default().remove(attribute);
                builder.set_tag_attribute_value(element, attribute, *forced);
            }
        }
        let content: HashSet<&'static str> = DROPPED_WITH_CONTENT
            .iter()
            .copied()
            .filter(|element| !policy.elements.contains(element) && !attributes.contains_key(element))
            .collect();
        let filter = policy.clone();
        let rel = policy.link_rel;
        builder
            .tags(policy.elements.iter().copied().collect())
            .clean_content_tags(content)
            .tag_attributes(attributes)
            .generic_attributes(HashSet::new())
            .generic_attribute_prefixes(HashSet::new())
            .url_schemes(["http", "https", "mailto"].into_iter().collect())
            .url_relative(UrlRelative::PassThrough)
            .link_rel(policy.link_rel)
            .strip_comments(true)
            .attribute_filter(move |element, attribute, value| {
                let written = element == "a" && attribute == "rel" && rel == Some(value);
                (written || filter.passes(element, attribute, value).is_some()).then_some(Cow::Borrowed(value))
            });
        Self { builder }
    }
}

impl From<&RichTextPolicy> for AmmoniaSanitizer {
    fn from(policy: &RichTextPolicy) -> Self {
        Self::of(&policy.html())
    }
}

impl HtmlSanitizer for AmmoniaSanitizer {
    fn clean(&self, html: &str) -> Cleaned {
        let parsed = parse(html);
        let (mut elements, attributes) = names(&parsed);
        for (name, count) in parsed.report.elements() {
            *elements.entry(name.clone()).or_insert(0) += count;
        }
        // what the parser of ammonia would take too long over comes to it with that left out
        let bounded = parsed.cut.then(|| parsed.html.root_element().inner_html());
        let clean = self.builder.clean(bounded.as_deref().unwrap_or(html)).to_string();
        let (kept_elements, kept_attributes) = names(&parse(&clean));
        let mut report = CleaningReport::default();
        for (name, count) in elements {
            for _ in kept_elements.get(&name).copied().unwrap_or(0)..count {
                report.add_element(&name);
            }
        }
        for (name, count) in attributes {
            for _ in kept_attributes.get(&name).copied().unwrap_or(0)..count {
                report.add_attribute(&name);
            }
        }
        Cleaned {
            html: CleanHtml::trust(clean),
            report,
        }
    }
}

impl std::fmt::Debug for AmmoniaSanitizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AmmoniaSanitizer").finish_non_exhaustive()
    }
}

/// How many times each element and each attribute appears in the fragment `parsed`.
fn names(parsed: &Parsed) -> (BTreeMap<String, u32>, BTreeMap<String, u32>) {
    let mut elements = BTreeMap::new();
    let mut attributes = BTreeMap::new();
    for node in parsed.html.root_element().descendants().skip(1) {
        if let Node::Element(element) = node.value() {
            *elements.entry(element.name().to_owned()).or_insert(0) += 1;
            for (attribute, _) in element.attrs() {
                *attributes.entry(attribute.to_owned()).or_insert(0) += 1;
            }
        }
    }
    (elements, attributes)
}
