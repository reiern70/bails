//! The data blocks of a page's `<head>` (#1386): JSON such as JSON-LD, the import map and speculation rules. Each is a
//! `<script>` of a type that is not JavaScript's, so it holds data, never code.

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use super::item::{check_integrity, check_url};
use super::{HeadItem, HeadKind};
use crate::app::base::BasePath;
use crate::app::routes::is_bails_path;
use crate::asset::Bundles;
use crate::{Error, ErrorKind, Result};

/// Where the page's modules find those they import by a bare name, `import { draw } from 'chart'`: the import map of
/// [`HeadItem::import_map`].
///
/// An address is a URL of the web: `https://…`, or relative and starting with `/`, `./` or `../`. One of Bails' own
/// assets is written below the application's [base path](crate::AppBuilder::base_path), and as its minified form when
/// the application minifies.
///
/// ```
/// use bails::head::{HeadItem, ImportMap};
///
/// let map = ImportMap::new()
///     .import("chart", "/assets/chart-9e107d9d.js")
///     .import("icons/", "/assets/icons/")
///     .scope("/legacy/", "chart", "/assets/chart-1.js");
/// let app = bails::App::builder().head(HeadItem::import_map(&map)).build();
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportMap {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    imports: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    scopes: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    integrity: BTreeMap<String, String>,
}

impl ImportMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// `specifier`, as a module imports it, is the module at `address`; one that ends with `/` maps all that start
    /// with it, and its address ends with `/` too.
    pub fn import(mut self, specifier: impl Into<String>, address: impl Into<String>) -> Self {
        self.imports.insert(specifier.into(), address.into());
        self
    }

    /// As [`import`](Self::import), only for the modules whose URL is `scope`, or starts with it when it ends with `/`.
    pub fn scope(mut self, scope: impl Into<String>, specifier: impl Into<String>, address: impl Into<String>) -> Self {
        self.scopes
            .entry(scope.into())
            .or_default()
            .insert(specifier.into(), address.into());
        self
    }

    /// The browser runs the module at `address` only when it has one of `hashes`, in the form of
    /// [`HeadItem::integrity`].
    pub fn integrity(mut self, address: impl Into<String>, hashes: impl Into<String>) -> Self {
        self.integrity.insert(address.into(), hashes.into());
        self
    }

    fn check(&self) -> Result<(), String> {
        for (specifier, address) in self.imports.iter().chain(self.scopes.values().flatten()) {
            if specifier.is_empty() {
                return Err("an import map has an empty specifier".into());
            }
            check_address(address)?;
            if specifier.ends_with('/') && !address.ends_with('/') {
                return Err(format!(
                    "the import map's specifier `{}` ends with `/`, but its address `{address}` does not",
                    specifier.escape_debug()
                ));
            }
        }
        for scope in self.scopes.keys() {
            check_url(scope)?;
        }
        for (address, hashes) in &self.integrity {
            check_address(address)?;
            check_integrity(hashes)?;
        }
        Ok(())
    }

    /// Writes the addresses of Bails' own assets as the page's scripts have them, so a module is not loaded twice.
    fn settle(&mut self, bundles: &Bundles, base: Option<&BasePath>) {
        let join = |url: &str| match base {
            Some(base) if is_bails_path(url) => base.join(url),
            _ => url.to_owned(),
        };
        let hashed = &self.integrity;
        for address in self
            .imports
            .values_mut()
            .chain(self.scopes.values_mut().flat_map(BTreeMap::values_mut))
        {
            if !hashed.contains_key(address)
                && let Some(minified) = bundles.minified_url(address)
            {
                minified.clone_into(address);
            }
            *address = join(address);
        }
        self.scopes = std::mem::take(&mut self.scopes)
            .into_iter()
            .map(|(scope, imports)| (join(&scope), imports))
            .collect();
        self.integrity = std::mem::take(&mut self.integrity)
            .into_iter()
            .map(|(address, hashes)| (join(&address), hashes))
            .collect();
    }
}

/// Checks a module's address in an import map: a relative one needs its `/`, `./` or `../`, or the browser drops it.
fn check_address(address: &str) -> Result<(), String> {
    check_url(address)?;
    let start = &address[..address.find(['/', '?', '#']).unwrap_or(address.len())];
    let relative = ["/", "./", "../"].iter().any(|start| address.starts_with(start));
    if relative || start.contains(':') {
        Ok(())
    } else {
        Err(format!(
            "the import map's address `{address}` is neither absolute nor starts with `/`, `./` or `../`"
        ))
    }
}

/// The pages the browser may fetch, or render, before the visitor goes to them: the rules of
/// [`HeadItem::speculation_rules`].
///
/// ```
/// use bails::head::{Eagerness, HeadItem, LinkCondition, SpeculationRule, SpeculationRules};
///
/// let rules = SpeculationRules::new()
///     .prefetch(SpeculationRule::urls(["/orders?page=2"]))
///     .prerender(
///         SpeculationRule::links(LinkCondition::href("/products/*").and(LinkCondition::selector(".buy").negate()))
///             .eagerness(Eagerness::Moderate),
///     );
/// let item = HeadItem::speculation_rules("shop", &rules);
///
/// assert_eq!(item.key(), "speculationrules shop");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeculationRules {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    prefetch: Vec<SpeculationRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    prerender: Vec<SpeculationRule>,
}

impl SpeculationRules {
    /// No rule.
    pub fn new() -> Self {
        Self::default()
    }

    /// The browser may fetch the pages of `rule` early.
    pub fn prefetch(mut self, rule: SpeculationRule) -> Self {
        self.prefetch.push(rule);
        self
    }

    /// The browser may fetch the pages of `rule` early, and render them, scripts included.
    pub fn prerender(mut self, rule: SpeculationRule) -> Self {
        self.prerender.push(rule);
        self
    }

    fn check(&self) -> Result<(), String> {
        for rule in self.prefetch.iter().chain(&self.prerender) {
            match (&rule.urls, &rule.links) {
                (Some(urls), None) => urls.iter().try_for_each(|url| check_url(url))?,
                (None, Some(_)) => {}
                _ => return Err("a speculation rule has either URLs or a condition of the page's links".into()),
            }
        }
        Ok(())
    }
}

/// Which pages a rule of [`SpeculationRules`] is about, and how eagerly the browser goes for them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeculationRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    urls: Option<Vec<String>>,
    #[serde(default, rename = "where", skip_serializing_if = "Option::is_none")]
    links: Option<LinkCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    eagerness: Option<Eagerness>,
}

impl SpeculationRule {
    /// The pages at `urls`.
    pub fn urls<U: Into<String>>(urls: impl IntoIterator<Item = U>) -> Self {
        Self {
            urls: Some(urls.into_iter().map(Into::into).collect()),
            links: None,
            eagerness: None,
        }
    }

    /// The pages the links of the page that meet `condition` lead to.
    pub fn links(condition: LinkCondition) -> Self {
        Self {
            urls: None,
            links: Some(condition),
            eagerness: None,
        }
    }

    /// When the browser goes for them; without it, at once for URLs, and as the visitor chooses a link for links.
    pub fn eagerness(mut self, eagerness: Eagerness) -> Self {
        self.eagerness = Some(eagerness);
        self
    }
}

/// Which links of the page a [`SpeculationRule`] is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LinkCondition {
    /// Those whose URL matches this URL pattern, `/orders/*`.
    HrefMatches(String),
    /// Those this CSS selector matches.
    SelectorMatches(String),
    /// Those that meet all of these.
    And(Vec<LinkCondition>),
    /// Those that meet one of these.
    Or(Vec<LinkCondition>),
    /// Those that do not meet this one.
    Not(Box<LinkCondition>),
}

impl LinkCondition {
    /// The links whose URL matches `pattern`, `/orders/*`.
    pub fn href(pattern: impl Into<String>) -> Self {
        Self::HrefMatches(pattern.into())
    }

    /// The links the CSS `selector` matches.
    pub fn selector(selector: impl Into<String>) -> Self {
        Self::SelectorMatches(selector.into())
    }

    /// The links that meet this and `other`.
    pub fn and(self, other: Self) -> Self {
        Self::And(vec![self, other])
    }

    /// The links that meet this or `other`.
    pub fn or(self, other: Self) -> Self {
        Self::Or(vec![self, other])
    }

    /// The links that do not meet this.
    pub fn negate(self) -> Self {
        Self::Not(Box::new(self))
    }
}

/// When the browser goes for the pages of a [`SpeculationRule`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Eagerness {
    /// As soon as the rule is there.
    Immediate,
    /// At a slight sign that the visitor goes there.
    Eager,
    /// When the pointer rests on the link.
    Moderate,
    /// When the visitor presses the link.
    Conservative,
}

/// `value` as JSON that nothing in a `<script>` ends.
fn json_text(value: &impl Serialize) -> serde_json::Result<String> {
    let text = serde_json::to_string(value)?;
    Ok(match escape_json(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(escaped) => escaped,
    })
}

/// The JSON `text` with `<`, `>`, `&`, U+2028 and U+2029, which only its strings hold, as `\u` escapes; escaped twice,
/// it stays the same.
pub(super) fn escape_json(text: &str) -> Cow<'_, str> {
    let special = |c: char| matches!(c, '<' | '>' | '&' | '\u{2028}' | '\u{2029}');
    if !text.contains(special) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 32);
    for c in text.chars() {
        match c {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

/// Checks the type of a JSON block: `application/json`, `text/json` or one that ends with `+json`, so never one the
/// browser runs, such as JavaScript's or `importmap`.
fn check_json_type(data_type: &str) -> Result<(), String> {
    let part = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"+-._".contains(&byte))
    };
    match data_type.split_once('/') {
        Some((kind, subtype))
            if part(kind)
                && part(subtype)
                && (subtype.ends_with("+json") || (subtype == "json" && matches!(kind, "application" | "text"))) =>
        {
            Ok(())
        }
        _ => Err(format!(
            "`{}` is no type of JSON data, as `application/json` or `application/ld+json` is",
            data_type.escape_debug()
        )),
    }
}

impl HeadItem {
    /// JSON data for whoever reads the page, `<script type="<data type>">`, as a product's structured data for search
    /// engines, of type `application/ld+json`. `name` tells it from the page's other data of that type, in ASCII
    /// letters, digits, `:`, `.`, `_` and `-`: it is written once, and an Ajax answer adds it to a page without it,
    /// but never changes it.
    ///
    /// Nothing in `value` ends the element: `<`, `>`, `&`, U+2028 and U+2029 are written as escapes.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `value` cannot be written as JSON, or when `data_type`
    /// is not `application/json`, `text/json` or one that ends with `+json`: a script's type is refused.
    ///
    /// ```
    /// use bails::head::HeadItem;
    /// use serde_json::json;
    ///
    /// let product = json!({ "@context": "https://schema.org", "@type": "Product", "name": "Nuts & <bolts>" });
    /// let item = HeadItem::json("application/ld+json", "product", &product).unwrap();
    ///
    /// assert_eq!(item.key(), "application/ld+json product");
    /// assert!(item.html().contains(r#""name":"Nuts \u0026 \u003cbolts\u003e""#));
    /// assert!(HeadItem::json("text/javascript", "product", &product).is_err());
    /// ```
    pub fn json(data_type: &str, name: impl Into<String>, value: &impl Serialize) -> Result<Self> {
        let refused = |problem: String| Error::new(ErrorKind::Internal, format!("a head item: {problem}"));
        let data_type = data_type.to_ascii_lowercase();
        check_json_type(&data_type).map_err(refused)?;
        let text = json_text(value).map_err(|error| refused(format!("its data is no JSON: {error}")))?;
        let mut item = Self::data(HeadKind::Json, text);
        item.name = Some(name.into());
        Ok(item.content_type(data_type))
    }

    /// The page's import map, `<script type="importmap">`, with the page's nonce. A page has one, written before its
    /// first module wherever the item is among the others; two that differ conflict (see [`Head::add`]).
    ///
    /// An Ajax answer cannot add or change it, as the page's modules have started: the client logs an error for one the
    /// page lacks. So it is best the application's, [`AppBuilder::head`](crate::AppBuilder::head).
    ///
    /// [`Head::add`]: crate::Head::add
    pub fn import_map(map: &ImportMap) -> Self {
        Self::data(HeadKind::ImportMap, json_text(map).expect("an import map is JSON"))
    }

    /// Speculation rules, `<script type="speculationrules">`, with the page's nonce. A page may have several, told
    /// apart by `name`, in ASCII letters, digits, `:`, `.`, `_` and `-`; an Ajax answer may add those the page lacks.
    pub fn speculation_rules(name: impl Into<String>, rules: &SpeculationRules) -> Self {
        let text = json_text(rules).expect("speculation rules are JSON");
        let mut item = Self::data(HeadKind::SpeculationRules, text);
        item.name = Some(name.into());
        item
    }

    fn data(kind: HeadKind, text: String) -> Self {
        let mut item = Self::new(kind, String::new());
        item.content = Some(text);
        item
    }

    /// Whether it is a data block: JSON, an import map or speculation rules, whose text is its
    /// [`content`](Self::content).
    pub fn is_data(&self) -> bool {
        matches!(
            self.kind,
            HeadKind::Json | HeadKind::ImportMap | HeadKind::SpeculationRules
        )
    }

    /// The `type` of a data block's `<script>`.
    pub(super) fn data_type(&self) -> &str {
        match self.kind {
            HeadKind::ImportMap => "importmap",
            HeadKind::SpeculationRules => "speculationrules",
            _ => self.content_type.as_deref().unwrap_or("application/json"),
        }
    }

    /// Checks a data block, whose kind a decorator may have changed: its type, its name and its text.
    pub(super) fn check_data(&self) -> Result<(), String> {
        let text = self.content.as_deref().unwrap_or_default();
        let wrong = |error: serde_json::Error| format!("the text of `{}` is not its data: {error}", self.key());
        match self.kind {
            HeadKind::ImportMap => {
                if self.body {
                    return Err(
                        "an import map is written before the page's modules, not at the end of its body".into(),
                    );
                }
                serde_json::from_str::<ImportMap>(text).map_err(wrong)?.check()?;
            }
            HeadKind::SpeculationRules => serde_json::from_str::<SpeculationRules>(text).map_err(wrong)?.check()?,
            _ => {
                check_json_type(self.content_type.as_deref().unwrap_or_default())?;
                serde_json::from_str::<IgnoredAny>(text).map_err(wrong)?;
            }
        }
        if self.kind != HeadKind::ImportMap {
            super::item::check_name("data block", self.name.as_deref().unwrap_or_default())?;
        }
        if !self.url.is_empty() || self.media.is_some() || self.integrity.is_some() || self.crossorigin.is_some() {
            return Err("a data block has no URL, `media`, `integrity` or `crossorigin`".into());
        }
        Ok(())
    }

    /// Writes the addresses of an import map as the page's scripts have them; one that is wrong stays for
    /// [`check`](Self::check) to refuse.
    pub(super) fn settle_import_map(&mut self, bundles: &Bundles, base: Option<&BasePath>) {
        if self.kind == HeadKind::ImportMap
            && (base.is_some() || !bundles.is_empty())
            && let Some(Ok(mut map)) = self.content.as_deref().map(serde_json::from_str::<ImportMap>)
        {
            map.settle(bundles, base);
            self.content = Some(json_text(&map).expect("an import map is JSON"));
        }
    }

    /// The item for a log or an error: its element, but a data block without its data.
    pub(super) fn shown(&self) -> String {
        if self.is_data() {
            format!("<script type=\"{}\"> `{}`", self.data_type(), self.key())
        } else {
            self.html()
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::HtmlWriter;

    fn written(item: &HeadItem) -> String {
        let mut out = HtmlWriter::new();
        item.write(&mut out, Some("n"));
        out.into_string()
    }

    #[test]
    fn nothing_in_the_data_ends_the_element() {
        let text = "</script><!--<script>&amp;\u{2028}\u{2029}\"\\";
        let item = HeadItem::json("application/LD+json", "x", &json!({ "</script>": text })).unwrap();

        item.check().unwrap();
        let html = written(&item);
        let start = "<script type=\"application/ld+json\" data-bails-head=\"application/ld+json x\">";
        let data = html.strip_prefix(start).unwrap().strip_suffix("</script>").unwrap();
        assert!(!data.contains(['<', '>', '&', '\u{2028}', '\u{2029}']), "{data}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(data).unwrap(),
            json!({ "</script>": text })
        );
    }

    #[test]
    fn a_type_the_browser_runs_or_that_is_no_json_is_refused() {
        for data_type in [
            "",
            "module",
            "importmap",
            "speculationrules",
            "text/javascript",
            "Application/JavaScript",
            "application/ecmascript",
            "text/plain",
            "json",
            "x/json",
            "+json",
            "/+json",
            "application/ld+json; charset=utf-8",
            "text/javascript +json",
            "a/b/c+json",
        ] {
            let error = HeadItem::json(data_type, "x", &1).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{data_type}");
        }
        for data_type in ["application/json", "text/json", "application/ld+json"] {
            HeadItem::json(data_type, "x", &1).unwrap().check().unwrap();
        }
    }

    #[test]
    fn an_item_whose_kind_was_changed_is_checked_and_escaped_as_what_it_became() {
        let mut meta = HeadItem::meta("x", "</script><script>alert(1)");
        for kind in [HeadKind::Json, HeadKind::ImportMap, HeadKind::SpeculationRules] {
            meta.kind = kind;
            meta.check().unwrap_err();
            assert!(!written(&meta).contains("</script><script>"), "{}", written(&meta));
        }
        let mut json = HeadItem::json("application/json", "x", &json!({ "a": 1 })).unwrap();
        json.kind = HeadKind::ImportMap;
        json.check().unwrap_err();
        json.kind = HeadKind::Script;
        json.check().unwrap_err();
        let script = HeadItem::json("application/json", "x", &1).unwrap();
        script.clone().content_type("text/javascript").check().unwrap_err();
        script.clone().integrity("sha256-AAAA").check().unwrap_err();
        HeadItem::json("application/json", "a b", &1)
            .unwrap()
            .check()
            .unwrap_err();
    }

    #[test]
    fn an_import_map_carries_the_nonce_and_only_addresses_of_the_web() {
        let map = ImportMap::new()
            .import("chart", "/chart.js")
            .import("icons/", "https://cdn.example.com/icons/")
            .scope("/old/", "chart", "./chart-1.js")
            .integrity("/chart.js", "sha256-AAAA");
        let item = HeadItem::import_map(&map);

        item.check().unwrap();
        assert_eq!(
            written(&item),
            "<script type=\"importmap\" data-bails-head=\"type importmap\" nonce=\"n\">\
             {\"imports\":{\"chart\":\"/chart.js\",\"icons/\":\"https://cdn.example.com/icons/\"},\
             \"scopes\":{\"/old/\":{\"chart\":\"./chart-1.js\"}},\"integrity\":{\"/chart.js\":\"sha256-AAAA\"}}</script>"
        );
        for wrong in [
            ImportMap::new().import("a", "data:text/javascript,alert(1)"),
            ImportMap::new().import("a", "blob:https://example.com/x"),
            ImportMap::new().import("a", "chart.js"),
            ImportMap::new().import("a", "chart.js?from=http://x"),
            ImportMap::new().import("a", "?x=/"),
            ImportMap::new().import("a", "..?x=/"),
            ImportMap::new().import("", "/a.js"),
            ImportMap::new().import("a/", "/a.js"),
            ImportMap::new().scope("javascript:x", "a", "/a.js"),
            ImportMap::new().scope("/x/", "a", "data:text/javascript,1"),
            ImportMap::new().integrity("/a.js", "md5-x"),
        ] {
            HeadItem::import_map(&wrong).check().unwrap_err();
        }
        HeadItem::import_map(&map).at_body_end().check().unwrap_err();
    }

    #[test]
    fn speculation_rules_are_written_as_the_browser_reads_them() {
        let rules = SpeculationRules::new()
            .prefetch(SpeculationRule::urls(["/next"]))
            .prerender(
                SpeculationRule::links(LinkCondition::href("/p/*").and(LinkCondition::selector(".a > .b").negate()))
                    .eagerness(Eagerness::Moderate),
            );
        let item = HeadItem::speculation_rules("shop", &rules);

        item.check().unwrap();
        assert_eq!(
            written(&item),
            "<script type=\"speculationrules\" data-bails-head=\"speculationrules shop\" nonce=\"n\">\
             {\"prefetch\":[{\"urls\":[\"/next\"]}],\"prerender\":[{\"where\":{\"and\":[{\"href_matches\":\"/p/*\"},\
             {\"not\":{\"selector_matches\":\".a \\u003e .b\"}}]},\"eagerness\":\"moderate\"}]}</script>"
        );
        let script = SpeculationRules::new().prerender(SpeculationRule::urls(["javascript:alert(1)"]));
        HeadItem::speculation_rules("x", &script).check().unwrap_err();
    }

    #[test]
    fn an_answer_s_data_comes_back_as_it_was() {
        let item = HeadItem::json("application/ld+json", "x", &json!({ "a": "<b>" })).unwrap();

        let sent = serde_json::to_value(&item).unwrap();

        assert_eq!(
            sent,
            json!({
                "kind": "json", "type": "application/ld+json", "name": "x", "content": "{\"a\":\"\\u003cb\\u003e\"}"
            })
        );
        assert_eq!(serde_json::from_value::<HeadItem>(sent).unwrap(), item);
    }

    #[test]
    fn bails_own_addresses_are_below_the_base_path_once() {
        let base = BasePath::new("/shop").unwrap();
        let map = ImportMap::new()
            .import("a", "/_bails/assets/a.js")
            .import("b", "/b.js")
            .integrity("/_bails/assets/a.js", "sha256-AAAA");
        let mut item = HeadItem::import_map(&map);

        for _ in 0..2 {
            item.settle_import_map(&Bundles::default(), Some(&base));
        }

        let expected = ImportMap::new()
            .import("a", "/shop/_bails/assets/a.js")
            .import("b", "/b.js")
            .integrity("/shop/_bails/assets/a.js", "sha256-AAAA");
        assert_eq!(item, HeadItem::import_map(&expected));
    }
}
