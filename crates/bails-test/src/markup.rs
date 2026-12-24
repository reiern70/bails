//! Finds elements in the HTML the application wrote, as it wrote it, so the tester puts an Ajax answer's updates in
//! their place (#10) and keeps the rest of the page's HTML as it was.
//!
//! The application's HTML comes from templates checked at compile time, so it is well formed: every element that is
//! not void has its end tag. A small reader of its tags is enough; it skips comments, doctypes, and the text of
//! `<script>`, `<style>`, `<textarea>` and `<title>`, where a `<` starts no tag.

use std::collections::BTreeMap;
use std::ops::Range;

use bails::ajax::{EVENT_ATTRIBUTE_PREFIX, STATE_FIELD};
use bails::form::{DISABLED_CLASS, INVALID_CLASS, REQUIRED_CLASS};

/// The elements that have no end tag.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];

/// The elements whose content is text, with no tags in it.
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];

/// Where the element whose `id` is `id` is in `html`: its start tag, its content and its end tag. `None` when there is
/// no such element, or its end tag is missing.
pub(crate) fn element(html: &str, id: &str) -> Option<Range<usize>> {
    let mut tags = Tags::new(html);
    let start = tags
        .by_ref()
        .find(|tag| !tag.end && tag.attribute("id").is_some_and(|value| unescape(value) == id))?;
    if start.self_closing || VOID.contains(&start.name.as_str()) {
        return Some(start.range);
    }
    let mut depth = 0_usize;
    for tag in tags.filter(|tag| tag.name == start.name && !tag.self_closing) {
        if !tag.end {
            depth += 1;
        } else if depth == 0 {
            return Some(start.range.start..tag.range.end);
        } else {
            depth -= 1;
        }
    }
    None
}

/// Gives the `<label>`s of each control of `labels` in `html` the classes its state has now, as the client does.
pub(crate) fn sync_labels(html: &mut String, labels: &BTreeMap<String, String>) {
    if labels.is_empty() {
        return;
    }
    let mut changes = Vec::new();
    for tag in Tags::new(html).filter(|tag| !tag.end && tag.name == "label") {
        let Some(now) = tag.attribute("for").and_then(|control| labels.get(&unescape(control))) else {
            continue;
        };
        let old = tag.attribute("class").unwrap_or_default();
        let own = old
            .split_ascii_whitespace()
            .filter(|class| ![REQUIRED_CLASS, INVALID_CLASS, DISABLED_CLASS].contains(class));
        let class: Vec<&str> = own.chain(now.split_ascii_whitespace()).collect();
        let class = class.join(" ");
        if class == old {
            continue;
        }
        let mut text = format!("<label class=\"{class}\"");
        for (attribute, value) in tag.attributes.iter().filter(|(attribute, _)| attribute != "class") {
            text.push_str(&format!(" {attribute}=\"{value}\""));
        }
        text.push('>');
        changes.push((tag.range, text));
    }
    for (range, text) in changes.into_iter().rev() {
        html.replace_range(range, &text);
    }
}

/// The start tags of `html`, in order: each element's name and its attributes' names, in lower case, with their values
/// as written, escaped.
pub(crate) fn start_tags(html: &str) -> impl Iterator<Item = (String, Vec<(String, &str)>)> {
    Tags::new(html)
        .filter(|tag| !tag.end)
        .map(|tag| (tag.name, tag.attributes))
}

/// Where the start tag of the `<meta>` element named `name` is in `html`.
pub(crate) fn meta(html: &str, name: &str) -> Option<Range<usize>> {
    Tags::new(html)
        .find(|tag| !tag.end && tag.name == "meta" && tag.attribute("name") == Some(name))
        .map(|tag| tag.range)
}

/// Where the page's head ends in `html`: where the client adds the scripts and style sheets of an Ajax answer (#60), at
/// the end of the `<head>`. That is the end tag of the page's `<head>`; on a page without one, where the application
/// wrote its tokens' `<meta>` elements, the client's `<script>` and the head items after the doctype, the end of those,
/// which the browser puts into the head it makes. `None` when the page has neither.
pub(crate) fn head_end(html: &str) -> Option<usize> {
    if let Some(tag) = Tags::new(html).find(|tag| tag.end && tag.name == "head") {
        return Some(tag.range.start);
    }
    let first = meta(html, STATE_FIELD)?;
    let mut end = first.start;
    for tag in Tags::new(html).skip_while(|tag| tag.range.start < first.start) {
        let written = match tag.name.as_str() {
            "meta" | "link" => !tag.end,
            "script" => true,
            _ => false,
        };
        if !written || !html[end..tag.range.start].trim().is_empty() {
            break;
        }
        end = tag.range.end;
    }
    Some(end)
}

/// Where the items at the end of the page's `<body>` go (#182): before its last `</body>`, or at the end of the page.
pub(crate) fn body_end(html: &str) -> usize {
    Tags::new(html)
        .filter(|tag| tag.end && tag.name == "body")
        .last()
        .map_or(html.len(), |tag| tag.range.start)
}

/// Whether `html` holds an element whose attribute `name` has `value`.
pub(crate) fn has_attribute(html: &str, name: &str, value: &str) -> bool {
    with_attribute(html, name, value, name).is_some()
}

/// Where the start tag of the element whose attribute `name` has `value` is in `html`, and its attribute `other`'s value,
/// as written.
pub(crate) fn with_attribute(html: &str, name: &str, value: &str, other: &str) -> Option<(Range<usize>, Range<usize>)> {
    Tags::new(html)
        .find(|tag| !tag.end && tag.attribute(name).is_some_and(|found| unescape(found) == value))
        .map(|tag| {
            let inner = tag.attribute(other).map_or(0..0, |value| within(html, value));
            (tag.range, inner)
        })
}

/// Where `part`, a slice of `html`, is in it.
fn within(html: &str, part: &str) -> Range<usize> {
    let start = part.as_ptr() as usize - html.as_ptr() as usize;
    start..start + part.len()
}

/// An attribute that holds the page's version, which the client keeps at the version of each Ajax answer (#131).
pub(crate) enum Versioned {
    /// The `href` of a link with a key, `<a href="…?s=…&amp;e=…~…" data-bails-on-click>`.
    Link,
    /// The `value` of a form's hidden `<input type="hidden" name="bails-state">`.
    Field,
}

/// Where the values of the attributes that hold the page's version are in `html`, as written, in order: those the
/// client keeps at the version of each Ajax answer (#131).
pub(crate) fn versioned(html: &str) -> Vec<(Range<usize>, Versioned)> {
    let at = |value: &str| within(html, value);
    Tags::new(html)
        .filter(|tag| !tag.end)
        .filter_map(|tag| match tag.name.as_str() {
            "a" if tag.attribute(&format!("{EVENT_ATTRIBUTE_PREFIX}click")).is_some() => {
                tag.attribute("href").map(|href| (at(href), Versioned::Link))
            }
            "input"
                if tag
                    .attribute("type")
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"))
                    && tag.attribute("name").is_some_and(|name| unescape(name) == STATE_FIELD) =>
            {
                tag.attribute("value").map(|value| (at(value), Versioned::Field))
            }
            _ => None,
        })
        .collect()
}

/// Escapes `text` for an attribute value.
pub(crate) fn escape(text: &str) -> String {
    let mut html = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            '\'' => html.push_str("&#39;"),
            c => html.push(c),
        }
    }
    html
}

/// The text of an attribute value: the entities the application writes, read back.
pub(crate) fn unescape(html: &str) -> String {
    html.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// A start or end tag.
struct Tag<'h> {
    /// The element's name, in lower case.
    name: String,
    end: bool,
    /// Whether the start tag ends with `/>`.
    self_closing: bool,
    /// The attributes' names, in lower case, and their values as written.
    attributes: Vec<(String, &'h str)>,
    /// Where the tag is, from its `<` to its `>`.
    range: Range<usize>,
}

impl<'h> Tag<'h> {
    fn attribute(&self, name: &str) -> Option<&'h str> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, value)| *value)
    }
}

/// The tags of some HTML, in order.
struct Tags<'h> {
    html: &'h str,
    at: usize,
    /// The element whose text comes next, when it holds no tags.
    raw: Option<String>,
}

impl<'h> Tags<'h> {
    fn new(html: &'h str) -> Self {
        Self { html, at: 0, raw: None }
    }

    /// Reads the tag at `start`, the `<` of a start tag (`<p`) or an end tag (`</p`) whose name starts at `name`.
    fn tag(&self, start: usize, name: usize, end: bool) -> Option<Tag<'h>> {
        let bytes = self.html.as_bytes();
        let length = bytes[name..]
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':' | b'_'))
            .count();
        if length == 0 {
            return None;
        }
        let mut tag = Tag {
            name: self.html[name..name + length].to_ascii_lowercase(),
            end,
            self_closing: false,
            attributes: Vec::new(),
            range: start..start,
        };
        let mut at = name + length;
        loop {
            while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            match bytes.get(at)? {
                b'>' => {
                    tag.range.end = at + 1;
                    return Some(tag);
                }
                b'/' if bytes.get(at + 1) == Some(&b'>') => {
                    tag.self_closing = true;
                    tag.range.end = at + 2;
                    return Some(tag);
                }
                b'/' => {
                    at += 1;
                    continue;
                }
                _ => {}
            }
            let from = at;
            while bytes
                .get(at)
                .is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'=' | b'>' | b'/'))
            {
                at += 1;
            }
            let attribute = self.html[from..at].to_ascii_lowercase();
            while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            let mut value = &self.html[at..at];
            if bytes.get(at) == Some(&b'=') {
                at += 1;
                while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                    at += 1;
                }
                match bytes.get(at)? {
                    quote @ (b'"' | b'\'') => {
                        let close = at + 1 + self.html[at + 1..].find(char::from(*quote))?;
                        value = &self.html[at + 1..close];
                        at = close + 1;
                    }
                    _ => {
                        let from = at;
                        while bytes
                            .get(at)
                            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'>')
                        {
                            at += 1;
                        }
                        value = &self.html[from..at];
                    }
                }
            }
            tag.attributes.push((attribute, value));
        }
    }
}

impl<'h> Iterator for Tags<'h> {
    type Item = Tag<'h>;

    fn next(&mut self) -> Option<Tag<'h>> {
        loop {
            if let Some(raw) = self.raw.take() {
                let close = format!("</{raw}");
                let rest = self.html[self.at..].to_ascii_lowercase();
                self.at += rest.find(&close)?;
            }
            let start = self.at + self.html[self.at..].find('<')?;
            let rest = &self.html[start..];
            let skip = if rest.starts_with("<!--") {
                rest.find("-->").map(|end| end + 3)
            } else if rest.starts_with("<!") || rest.starts_with("<?") {
                rest.find('>').map(|end| end + 1)
            } else {
                let end = rest.starts_with("</");
                let name = start + if end { 2 } else { 1 };
                match self.tag(start, name, end) {
                    Some(tag) => {
                        self.at = tag.range.end;
                        if !tag.end && !tag.self_closing && RAW_TEXT.contains(&tag.name.as_str()) {
                            self.raw = Some(tag.name.clone());
                        }
                        return Some(tag);
                    }
                    // A `<` in text, or a tag cut off at the end.
                    None => Some(1),
                }
            };
            self.at = start + skip?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<!DOCTYPE html>\n<html><head><title>a <b id=\"x\"></title>\
        <meta name=\"bails-state\" content=\"1.2\"><script>if (a < b) { document.write('<p id=\"x\">'); }</script>\
        </head><body><!-- <p id=\"x\"> --><div id=\"x\" class='box'><div>in <br> <img src=\"a.png\"/>\
        </div><p id=\"y\" title=\"a &amp; b\">y</p></div><input id=\"bails-form:name\" value=x>\
        <p id=\"a&amp;b\">amp</p><template id=\"z\" data-bails-placeholder></template></body></html>";

    fn at(range: Option<Range<usize>>) -> &'static str {
        range.map_or("", |range| &PAGE[range])
    }

    #[test]
    fn the_head_ends_at_its_end_tag_or_after_what_the_application_wrote_after_the_doctype() {
        assert_eq!(&PAGE[head_end(PAGE).unwrap()..][..7], "</head>");

        let headless = "<!DOCTYPE html><meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\">\
            <script src=\"/_bails/client-1.js\"></script><link rel=\"stylesheet\" href=\"/a.css\" data-bails-head=\"/a.css\">\
            <script type=\"module\" src=\"/a.js\" data-bails-head=\"/a.js\"></script>\n<p id=\"x\">x</p><script src=\"/b.js\"></script>";
        assert_eq!(
            &headless[head_end(headless).unwrap()..],
            "\n<p id=\"x\">x</p><script src=\"/b.js\"></script>"
        );

        assert_eq!(head_end("<p>no head, no tokens</p>"), None);
    }

    #[test]
    fn an_element_is_found_by_its_id_to_its_end_tag() {
        assert_eq!(
            at(element(PAGE, "x")),
            "<div id=\"x\" class='box'><div>in <br> <img src=\"a.png\"/></div><p id=\"y\" title=\"a &amp; b\">y</p></div>"
        );
        assert_eq!(at(element(PAGE, "y")), "<p id=\"y\" title=\"a &amp; b\">y</p>");
        assert_eq!(at(element(PAGE, "a&b")), "<p id=\"a&amp;b\">amp</p>");
        assert_eq!(
            at(element(PAGE, "z")),
            "<template id=\"z\" data-bails-placeholder></template>"
        );
    }

    #[test]
    fn a_void_element_is_its_start_tag() {
        assert_eq!(
            at(element(PAGE, "bails-form:name")),
            "<input id=\"bails-form:name\" value=x>"
        );
    }

    #[test]
    fn comments_scripts_and_titles_hold_no_elements() {
        assert!(element("<!-- <p id=\"x\"></p> -->", "x").is_none());
        assert!(element("<script>'<p id=\"x\"></p>'</script>", "x").is_none());
        assert!(element("<p id=\"x\">no end", "x").is_none());
        assert!(element("a < b <", "x").is_none());
    }

    #[test]
    fn the_meta_element_is_found_by_its_name() {
        assert_eq!(
            at(meta(PAGE, "bails-state")),
            "<meta name=\"bails-state\" content=\"1.2\">"
        );
        assert!(meta(PAGE, "bails-token").is_none());
    }

    #[test]
    fn attributes_are_found_with_their_values_read() {
        assert!(has_attribute(PAGE, "title", "a & b"));
        assert!(has_attribute(PAGE, "data-bails-placeholder", ""));
        assert!(!has_attribute(PAGE, "title", "a &amp; b"));
        let (_, title) = with_attribute(PAGE, "title", "a & b", "title").unwrap();
        assert_eq!(&PAGE[title], "a &amp; b");
        assert_eq!(escape("a&b\"<'>"), "a&amp;b&quot;&lt;&#39;&gt;");
    }
}
