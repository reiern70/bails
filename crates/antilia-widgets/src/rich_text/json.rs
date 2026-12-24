//! The document of the editor as JSON (#1224): its nodes, marks and attributes, those the features of a
//! [`RichTextPolicy`] write kept, the rest taken out on the server.

use std::fmt;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::{
    CleaningReport, MOST_COLUMNS_SPANNED, MOST_ROWS_SPANNED, RichTextFeature, RichTextPolicy, attachment_class,
    is_safe_url, is_site_url, mention_id, mention_name, size,
};

/// The deepest a document's nodes nest; one deeper is taken out.
const MOST_DEPTH: usize = 32;

/// What takes out of the editor's document, as JSON, what it may not hold.
pub trait JsonSanitizer: Send + Sync {
    /// Cleans `json`, telling what it took away.
    fn clean(&self, json: &str) -> CleanedJson;
}

impl<T: JsonSanitizer + ?Sized> JsonSanitizer for Arc<T> {
    fn clean(&self, json: &str) -> CleanedJson {
        (**self).clean(json)
    }
}

impl<T: JsonSanitizer + ?Sized> JsonSanitizer for Box<T> {
    fn clean(&self, json: &str) -> CleanedJson {
        (**self).clean(json)
    }
}

/// A document once cleaned, and what the cleaning took away: the type of a node or mark as `<type>`, an attribute as
/// `type.name`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanedJson {
    /// The document as JSON, empty for none.
    pub json: String,
    /// What the cleaning took away.
    pub report: CleaningReport,
}

impl fmt::Display for CleanedJson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.json)
    }
}

impl JsonSanitizer for RichTextPolicy {
    fn clean(&self, json: &str) -> CleanedJson {
        self.clean_json(json)
    }
}

impl RichTextPolicy {
    /// Cleans `json`, a document of the editor, by its features: a text that is no document is taken away whole.
    ///
    /// ```
    /// use antilia_widgets::rich_text::{RichTextFeature, RichTextPolicy};
    ///
    /// let policy = RichTextPolicy::of([RichTextFeature::Bold, RichTextFeature::Link]);
    /// let cleaned = policy.clean_json(
    ///     r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Hi",
    ///     "marks":[{"type":"link","attrs":{"href":"javascript:steal()"}},{"type":"bold"}]}]},{"type":"image"}]}"#,
    /// );
    /// assert_eq!(
    ///     cleaned.json,
    ///     r#"{"content":[{"content":[{"marks":[{"type":"bold"}],"text":"Hi","type":"text"}],"type":"paragraph"}],"type":"doc"}"#
    /// );
    /// assert_eq!(cleaned.report.names(), ["<image>", "<link>"]);
    /// ```
    pub fn clean_json(&self, json: &str) -> CleanedJson {
        let mut report = CleaningReport::default();
        if json.trim().is_empty() {
            return CleanedJson {
                json: String::new(),
                report,
            };
        }
        let document = match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(node)) if node.get("type").and_then(Value::as_str) == Some("doc") => {
                self.node(&node, "doc", 0, &mut report)
            }
            _ => None,
        };
        match document {
            Some(document) => CleanedJson {
                json: Value::Object(document).to_string(),
                report,
            },
            None => {
                report.add_element("doc");
                CleanedJson {
                    json: String::new(),
                    report,
                }
            }
        }
    }

    fn has(&self, feature: RichTextFeature) -> bool {
        self.features.contains(&feature)
    }

    /// Whether a node of `kind` may be in the document.
    fn holds_node(&self, kind: &str) -> bool {
        use RichTextFeature as F;
        let built_in = match kind {
            "paragraph" | "text" | "hardBreak" => true,
            "heading" => self.has(F::Heading),
            "blockquote" => self.has(F::Blockquote),
            "horizontalRule" => self.has(F::HorizontalRule),
            "bulletList" => self.has(F::BulletList),
            "orderedList" => self.has(F::OrderedList),
            "listItem" => self.has(F::BulletList) || self.has(F::OrderedList),
            "taskList" | "taskItem" => self.has(F::TaskList),
            "codeBlock" => self.has(F::CodeBlock),
            "table" | "tableRow" | "tableHeader" | "tableCell" => self.has(F::Table),
            "image" => self.has(F::Image),
            "mention" => self.has(F::Mention),
            _ => false,
        };
        built_in || self.extensions.iter().any(|extension| extension.holds_node(kind))
    }

    /// Whether a mark of `kind` may be on text.
    fn holds_mark(&self, kind: &str) -> bool {
        use RichTextFeature as F;
        let built_in = match kind {
            "bold" => self.has(F::Bold),
            "italic" => self.has(F::Italic),
            "underline" => self.has(F::Underline),
            "strike" => self.has(F::Strike),
            "code" => self.has(F::Code),
            "superscript" => self.has(F::Superscript),
            "subscript" => self.has(F::Subscript),
            "textColor" => self.has(F::TextColor) && !self.colors.is_empty(),
            "textBackground" => self.has(F::TextBackground) && !self.backgrounds.is_empty(),
            "link" => self.has(F::Link) || self.has(F::Attachment),
            _ => false,
        };
        built_in || self.extensions.iter().any(|extension| extension.holds_mark(kind))
    }

    /// Whether an attribute `name` of a node or mark of `kind` may be `value`: `None` for one it may not have.
    fn allows(&self, kind: &str, name: &str, value: &Value) -> Option<bool> {
        use RichTextFeature as F;
        let text = value.as_str();
        let whole = |most: u64| value.as_u64().is_some_and(|number| number <= most);
        let allowed = match (kind, name) {
            ("paragraph" | "heading" | "tableCell" | "tableHeader", "align") if self.has(F::TextAlign) => {
                text.is_some_and(|align| matches!(align, "center" | "right" | "justify"))
            }
            ("heading", "level") => value.as_u64().is_some_and(|level| (1..=6).contains(&level)),
            ("orderedList", "start") => whole(999_999),
            ("orderedList", "type") => text.is_some_and(|kind| matches!(kind, "1" | "a" | "A" | "i" | "I")),
            ("taskItem", "checked") => value.is_boolean(),
            ("codeBlock", "language") => text.is_some_and(code_language),
            ("tableCell" | "tableHeader", "colspan") => whole(MOST_COLUMNS_SPANNED),
            ("tableCell" | "tableHeader", "rowspan") => whole(MOST_ROWS_SPANNED),
            ("tableCell" | "tableHeader", "colwidth") => value.as_array().is_some_and(|widths| {
                widths.len() <= 21 && widths.iter().all(|width| width.as_u64().is_some_and(|w| w <= 99_999))
            }),
            ("image", "src") => text.is_some_and(|src| {
                if self.other_sites {
                    is_safe_url(src)
                } else {
                    is_site_url(src)
                }
            }),
            ("image", "alt" | "title") => value.is_string(),
            ("image", "width" | "height") => whole(999_999),
            ("mention", "mention") => text.is_some_and(mention_name),
            ("mention", "id") => text.is_some_and(mention_id),
            ("mention", "label") => text.is_some_and(|label| label.chars().count() <= 200),
            ("textColor", "color") => text.is_some_and(|color| self.colors.iter().any(|each| each == color)),
            ("textBackground", "color") => text.is_some_and(|color| self.backgrounds.iter().any(|each| each == color)),
            ("link", "href") => text.is_some_and(is_safe_url),
            ("link", "target") => text == Some("_blank"),
            ("link", "rel") => text == Some(LINK_REL),
            ("link", "class") if self.has(F::Attachment) => text.is_some_and(attachment_class),
            ("link", "data-size") if self.has(F::Attachment) => text.is_some_and(size),
            ("link", "title") => false,
            _ => {
                return self
                    .extensions
                    .iter()
                    .find_map(|extension| extension.allows(kind, name, value, self.other_sites));
            }
        };
        Some(allowed)
    }

    /// The attributes of a node or mark of `kind` it may have, `None` when one it needs fails.
    fn attributes(
        &self,
        kind: &str,
        attributes: Option<&Value>,
        report: &mut CleaningReport,
    ) -> Option<Map<String, Value>> {
        let mut kept = Map::new();
        match attributes {
            None | Some(Value::Null) => {}
            Some(Value::Object(attributes)) => {
                for (name, value) in attributes {
                    if value.is_null() {
                        // the editor writes every attribute it knows, those it has not as null
                        if self.allows(kind, name, value).is_some() {
                            kept.insert(name.clone(), Value::Null);
                        }
                        continue;
                    }
                    match self.allows(kind, name, value) {
                        Some(true) => {
                            kept.insert(name.clone(), value.clone());
                        }
                        Some(false) if REQUIRED.contains(&(kind, name.as_str())) => return None,
                        _ => report.add_attribute(&format!("{kind}.{name}")),
                    }
                }
            }
            Some(_) => report.add_attribute(&format!("{kind}.attrs")),
        }
        let needs = REQUIRED.iter().filter(|(of, _)| *of == kind);
        needs
            .into_iter()
            .all(|(_, name)| kept.get(*name).is_some_and(|value| !value.is_null()))
            .then_some(kept)
    }

    /// The node `node` of `kind` cleaned, `None` when it goes whole.
    fn node(
        &self,
        node: &Map<String, Value>,
        kind: &str,
        depth: usize,
        report: &mut CleaningReport,
    ) -> Option<Map<String, Value>> {
        let mut kept = Map::new();
        kept.insert("type".to_owned(), Value::String(kind.to_owned()));
        let attributes = self.attributes(kind, node.get("attrs"), report)?;
        if !attributes.is_empty() {
            kept.insert("attrs".to_owned(), Value::Object(attributes));
        }
        if kind == "text" {
            let text = node
                .get("text")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())?;
            kept.insert("text".to_owned(), Value::String(text.to_owned()));
        }
        if let Some(content) = node.get("content") {
            match content {
                Value::Array(children) if kind != "text" => {
                    let children: Vec<Value> = children
                        .iter()
                        .filter_map(|child| self.child(child, depth + 1, report))
                        .map(Value::Object)
                        .collect();
                    kept.insert("content".to_owned(), Value::Array(children));
                }
                _ => report.add_attribute(&format!("{kind}.content")),
            }
        }
        if let Some(marks) = node.get("marks") {
            match marks {
                Value::Array(marks) if kind == "text" => {
                    let marks: Vec<Value> = marks.iter().filter_map(|mark| self.mark(mark, report)).collect();
                    if !marks.is_empty() {
                        kept.insert("marks".to_owned(), Value::Array(marks));
                    }
                }
                _ => report.add_attribute(&format!("{kind}.marks")),
            }
        }
        for name in node.keys() {
            if !matches!(name.as_str(), "type" | "attrs" | "content" | "marks" | "text") {
                report.add_attribute(&format!("{kind}.{name}"));
            }
        }
        Some(kept)
    }

    /// A node inside another cleaned, `None` when it goes, told in `report`.
    fn child(&self, child: &Value, depth: usize, report: &mut CleaningReport) -> Option<Map<String, Value>> {
        let Value::Object(node) = child else {
            report.add_element("node");
            return None;
        };
        let kind = node.get("type").and_then(Value::as_str).unwrap_or("node");
        if depth > MOST_DEPTH || !self.holds_node(kind) {
            report.add_element(kind);
            return None;
        }
        let cleaned = self.node(node, kind, depth, report);
        if cleaned.is_none() && kind != "text" {
            report.add_element(kind);
        }
        cleaned
    }

    /// A mark cleaned, `None` when it goes, told in `report`.
    fn mark(&self, mark: &Value, report: &mut CleaningReport) -> Option<Value> {
        let Value::Object(mark) = mark else {
            report.add_element("mark");
            return None;
        };
        let kind = mark.get("type").and_then(Value::as_str).unwrap_or("mark");
        if !self.holds_mark(kind) {
            report.add_element(kind);
            return None;
        }
        let Some(attributes) = self.attributes(kind, mark.get("attrs"), report) else {
            report.add_element(kind);
            return None;
        };
        for name in mark.keys() {
            if !matches!(name.as_str(), "type" | "attrs") {
                report.add_attribute(&format!("{kind}.{name}"));
            }
        }
        let mut kept = Map::new();
        kept.insert("type".to_owned(), Value::String(kind.to_owned()));
        if !attributes.is_empty() {
            kept.insert("attrs".to_owned(), Value::Object(attributes));
        }
        Some(Value::Object(kept))
    }
}

/// The `rel` of a link, the only one the editor writes.
const LINK_REL: &str = "noopener noreferrer nofollow";

/// The attributes a node or mark goes without: whole, when one fails.
const REQUIRED: &[(&str, &str)] = &[
    ("image", "src"),
    ("link", "href"),
    ("textColor", "color"),
    ("textBackground", "color"),
    ("mention", "id"),
];

fn code_language(language: &str) -> bool {
    (1..=40).contains(&language.len())
        && language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'#' | b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rich_text::RichTextColor;

    fn clean(policy: &RichTextPolicy, json: &str) -> (String, Vec<String>) {
        let cleaned = policy.clean_json(json);
        (cleaned.json, cleaned.report.names())
    }

    fn same(cleaned: &str, expected: &str) {
        assert_eq!(
            serde_json::from_str::<Value>(cleaned).unwrap(),
            serde_json::from_str::<Value>(expected).unwrap()
        );
    }

    #[test]
    fn keeps_a_document_of_its_features() {
        let json = r#"{"type":"doc","content":[{"type":"heading","attrs":{"level":2,"align":"center"},"content":[{"type":"text","text":"Title"}]},{"type":"paragraph","content":[{"type":"text","text":"x","marks":[{"type":"textColor","attrs":{"color":"antilia-color-red"}}]},{"type":"hardBreak"},{"type":"mention","attrs":{"mention":"user","id":"ana@x","label":"Ana"}}]},{"type":"image","attrs":{"src":"/files/a.png","alt":"A","title":null,"width":10,"height":null}},{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableCell","attrs":{"colspan":1,"rowspan":1,"colwidth":[100]},"content":[{"type":"paragraph"}]}]}]}]}"#;
        let (cleaned, report) = clean(&RichTextPolicy::all(), json);
        assert!(report.is_empty(), "{report:?}");
        assert_eq!(
            serde_json::from_str::<Value>(&cleaned).unwrap(),
            serde_json::from_str::<Value>(json).unwrap()
        );
    }

    #[test]
    fn takes_out_what_its_features_do_not_write() {
        let policy = RichTextPolicy::of([RichTextFeature::Bold]);
        let (cleaned, report) = clean(
            &policy,
            r#"{"type":"doc","content":[{"type":"heading","attrs":{"level":1}},{"type":"script"},{"type":"paragraph","attrs":{"align":"center","onclick":"x()"},"style":"x","content":[{"type":"text","text":"a","marks":[{"type":"italic"},{"type":"bold","attrs":{"x":1}}]}]}]}"#,
        );
        same(
            &cleaned,
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a","marks":[{"type":"bold"}]}]}]}"#,
        );
        assert_eq!(
            report,
            [
                "<heading>",
                "<italic>",
                "<script>",
                "bold.x",
                "paragraph.align",
                "paragraph.onclick",
                "paragraph.style"
            ]
        );
    }

    #[test]
    fn takes_out_unsafe_addresses_and_values() {
        let policy = RichTextPolicy::all().colors([RichTextColor::Red.class()]);
        let (cleaned, report) = clean(
            &policy,
            r#"{"type":"doc","content":[{"type":"image","attrs":{"src":"https://elsewhere.org/a.png"}},{"type":"image","attrs":{"src":"java\tscript:x()"}},{"type":"paragraph","content":[{"type":"text","text":"a","marks":[{"type":"link","attrs":{"href":"https://ok.org","target":"_top","class":"x"}},{"type":"textColor","attrs":{"color":"antilia-color-blue"}}]},{"type":"heading","attrs":{"level":9}}]}]}"#,
        );
        same(
            &cleaned,
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a","marks":[{"type":"link","attrs":{"href":"https://ok.org"}}]},{"type":"heading"}]}]}"#,
        );
        assert_eq!(
            report,
            ["<image>", "<textColor>", "heading.level", "link.class", "link.target"]
        );
        let other = RichTextPolicy::all().images_from_other_sites(true);
        let (cleaned, _) = clean(
            &other,
            r#"{"type":"doc","content":[{"type":"image","attrs":{"src":"https://elsewhere.org/a.png"}}]}"#,
        );
        assert!(cleaned.contains("elsewhere.org"));
    }

    #[test]
    fn a_cell_spans_as_many_columns_and_rows_as_html_lets_it() {
        let table = |colspan: u64, rowspan: u64| {
            format!(
                r#"{{"type":"doc","content":[{{"type":"table","content":[{{"type":"tableRow","content":[{{"type":"tableCell","attrs":{{"colspan":{colspan},"rowspan":{rowspan}}}}}]}}]}}]}}"#
            )
        };
        let (cleaned, report) = clean(&RichTextPolicy::all(), &table(1000, 65_534));
        assert!(report.is_empty(), "{report:?}");
        same(&cleaned, &table(1000, 65_534));
        let (cleaned, report) = clean(&RichTextPolicy::all(), &table(1001, 65_535));
        assert!(!cleaned.contains("span"), "{cleaned}");
        assert_eq!(report, ["tableCell.colspan", "tableCell.rowspan"]);
    }

    #[test]
    fn takes_away_what_is_no_document() {
        for text in ["<p>x</p>", "[1]", r#"{"type":"paragraph"}"#, "{"] {
            let (cleaned, report) = clean(&RichTextPolicy::all(), text);
            assert_eq!(cleaned, "", "{text}");
            assert_eq!(report, ["<doc>"], "{text}");
        }
        assert_eq!(clean(&RichTextPolicy::all(), " "), (String::new(), Vec::new()));
    }

    #[test]
    fn takes_out_what_nests_too_deep() {
        let mut json = r#"{"type":"paragraph"}"#.to_owned();
        for _ in 0..40 {
            json = format!(r#"{{"type":"blockquote","content":[{json}]}}"#);
        }
        let (cleaned, report) = clean(
            &RichTextPolicy::all(),
            &format!(r#"{{"type":"doc","content":[{json}]}}"#),
        );
        assert!(cleaned.len() < json.len());
        assert_eq!(report, ["<blockquote>"]);
    }
}
