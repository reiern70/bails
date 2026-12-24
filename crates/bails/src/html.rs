//! Writing HTML: escaped by default, raw only through a clearly named type (#3).

use std::borrow::Cow;
use std::fmt;

use bails_template::html::is_xml_char;

/// Where components write their HTML.
///
/// Text and attribute values are escaped. Unescaped HTML goes in only as static template chunks
/// ([`markup`](Self::markup)) or as [`TrustedHtml`], so nothing a user typed can reach the page unescaped by accident.
#[derive(Debug, Default)]
pub struct HtmlWriter {
    html: String,
    /// Whether it writes a document of XML (#1591), whose only markup is that of its templates.
    xml: bool,
    /// Whether a component wrote markup of its own into the XML, which is left out.
    refused: bool,
}

impl HtmlWriter {
    /// An empty writer.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty writer with room for `capacity` bytes, so writing that much never grows it (#141).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            html: String::with_capacity(capacity),
            ..Self::default()
        }
    }

    /// An empty writer of XML (#1591): it leaves out, and [tells](Self::take_refused), what is not text, an attribute or
    /// a [template's](Self::template).
    pub(crate) fn xml() -> Self {
        Self {
            xml: true,
            ..Self::default()
        }
    }

    /// Starts a part written on its own: leaves an empty writer of the same kind here, and gives the one that was, for
    /// [`rejoin`](Self::rejoin).
    pub(crate) fn part(&mut self) -> Self {
        let part = Self {
            xml: self.xml,
            ..Self::default()
        };
        std::mem::replace(self, part)
    }

    /// Puts back `whole`, which [`part`](Self::part) gave; gives what was written since.
    pub(crate) fn rejoin(&mut self, whole: Self) -> TrustedHtml {
        let part = std::mem::replace(self, whole);
        self.refused |= part.refused;
        TrustedHtml(part.html)
    }

    /// Whether markup was left out of the XML since the last time it was asked.
    pub(crate) fn take_refused(&mut self) -> bool {
        std::mem::take(&mut self.refused)
    }

    /// Writes static markup as it is: the chunks of a template (#2) between its components. Only `&'static str`, so
    /// nothing read at runtime passes through here.
    ///
    /// In a document of XML ([`Document::render_xml`](crate::Document::render_xml)) it fails the render, as
    /// [`trusted`](Self::trusted) does: there a component writes the elements of its template alone.
    pub fn markup(&mut self, markup: &'static str) {
        self.push_raw(markup);
    }

    /// Writes markup of a template, as it is.
    pub(crate) fn template(&mut self, markup: &str) {
        self.html.push_str(markup);
    }

    /// Writes the value of an attribute, escaped already.
    pub(crate) fn escaped_value(&mut self, value: &str) {
        if self.xml {
            self.html.push_str(&xml_text(value));
        } else {
            self.html.push_str(value);
        }
    }

    /// Writes text, escaped for the content of an element.
    pub fn text(&mut self, text: &str) {
        if self.xml {
            escape_into(&mut self.html, &xml_text(text));
        } else {
            escape_into(&mut self.html, text);
        }
    }

    /// Writes an attribute, ` name="value"`, with the value escaped. The name comes from code, never from input.
    ///
    /// It does not check a URL, as [`RenderContext::set_attribute`](crate::RenderContext::set_attribute) does: one
    /// that comes from outside may be a `javascript:` one, which the caller refuses.
    pub fn attribute(&mut self, name: &str, value: &str) {
        self.html.push(' ');
        self.html.push_str(name);
        self.html.push_str("=\"");
        self.text(value);
        self.html.push('"');
    }

    /// Writes HTML that the application vouches for, as it is.
    pub fn trusted(&mut self, html: &TrustedHtml) {
        self.push_raw(&html.0);
    }

    /// The HTML written so far.
    pub fn as_str(&self) -> &str {
        &self.html
    }

    /// The HTML written.
    pub fn into_string(self) -> String {
        self.html
    }

    /// Writes HTML that the framework built and escaped itself.
    pub(crate) fn push_raw(&mut self, html: &str) {
        if self.xml {
            self.refused |= !html.is_empty();
            return;
        }
        self.html.push_str(html);
    }

    /// Writes HTML that the framework built and escaped itself at `at`, a place it wrote before, as an attribute
    /// into a start tag written (#124).
    pub(crate) fn insert_raw(&mut self, at: usize, html: &str) {
        if self.xml {
            self.refused = true;
            return;
        }
        self.html.insert_str(at, html);
    }
}

/// `text` with U+FFFD in the place of each character XML cannot hold, not even as a reference (#1591).
fn xml_text(text: &str) -> Cow<'_, str> {
    if text.chars().all(is_xml_char) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.chars()
            .map(|c| if is_xml_char(c) { c } else { char::REPLACEMENT_CHARACTER })
            .collect(),
    )
}

/// The entities that replace the bytes that must be escaped, by their number in [`ENTITY`].
const ENTITIES: [&str; 6] = ["", "&amp;", "&lt;", "&gt;", "&quot;", "&#39;"];

/// For each byte, the number of its entity in [`ENTITIES`]; `0` for the bytes written as they are.
static ENTITY: [u8; 256] = {
    let mut entity = [0; 256];
    entity[b'&' as usize] = 1;
    entity[b'<' as usize] = 2;
    entity[b'>' as usize] = 3;
    entity[b'"' as usize] = 4;
    entity[b'\'' as usize] = 5;
    entity
};

/// Where the first byte that must be escaped is in `bytes`; `None` when there is none.
fn first_escaped(bytes: &[u8]) -> Option<usize> {
    bytes.iter().position(|&byte| ENTITY[usize::from(byte)] != 0)
}

/// Escapes `&`, `<`, `>`, `"` and `'`, which is safe both in element content and in quoted attribute values.
///
/// The bytes are scanned, not the characters: the five are ASCII, and UTF-8 never uses an ASCII byte inside another
/// character, so the text is not decoded, and the runs between them are copied whole (#141).
fn escape_into(html: &mut String, text: &str) {
    html.reserve(text.len());
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(found) = first_escaped(&bytes[start..]) {
        let at = start + found;
        html.push_str(&text[start..at]);
        html.push_str(ENTITIES[usize::from(ENTITY[usize::from(bytes[at])])]);
        start = at + 1;
    }
    html.push_str(&text[start..]);
}

/// `text`, escaped as [`HtmlWriter::text`] and [`HtmlWriter::attribute`] escape it.
pub(crate) fn escape(text: &str) -> String {
    let mut html = String::with_capacity(text.len());
    escape_into(&mut html, text);
    html
}

/// `text`, escaped as [`escape`] does it; `text` itself, without copying it, when nothing in it needs escaping, as in
/// the URLs and the ids the framework makes.
pub(crate) fn escape_owned(text: String) -> String {
    if first_escaped(text.as_bytes()).is_none() {
        text
    } else {
        escape(&text)
    }
}

/// HTML that is written without escaping, because the application vouches for it: never anything a user typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedHtml(String);

impl TrustedHtml {
    /// Marks `html` as trusted. The caller answers for it holding nothing from user input.
    pub fn trust(html: impl Into<String>) -> Self {
        Self(html.into())
    }

    /// The HTML.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TrustedHtml {
    /// Shows the HTML as it is; writing it into a page still goes through [`HtmlWriter::trusted`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_attribute_values_are_escaped() {
        let mut out = HtmlWriter::new();
        out.markup("<p");
        out.attribute("title", r#"Tom & "Jerry""#);
        out.markup(">");
        out.text("<script>alert('x')</script>");
        out.markup("</p>");

        assert_eq!(
            out.into_string(),
            r#"<p title="Tom &amp; &quot;Jerry&quot;">&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;</p>"#
        );
    }

    /// The escaping as it was before #141, a character at a time: what the escaping must still write.
    fn escaped_a_character_at_a_time(text: &str) -> String {
        let mut html = String::new();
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

    #[test]
    fn every_character_that_must_be_escaped_is_in_text_and_in_attribute_values() {
        let escaped = [
            ('&', "&amp;"),
            ('<', "&lt;"),
            ('>', "&gt;"),
            ('"', "&quot;"),
            ('\'', "&#39;"),
        ];
        for (c, entity) in escaped {
            let text = format!("a{c}b{c}{c}");
            let expected = format!("a{entity}b{entity}{entity}");

            let mut out = HtmlWriter::new();
            out.text(&text);
            assert_eq!(out.as_str(), expected, "{c} in text");

            let mut out = HtmlWriter::new();
            out.attribute("title", &text);
            assert_eq!(
                out.as_str(),
                format!(" title=\"{expected}\""),
                "{c} in an attribute value"
            );

            assert_eq!(escape(&text), expected, "{c} escaped");
            assert_eq!(escape_owned(text), expected, "{c} escaped from an owned string");
        }
    }

    #[test]
    fn every_other_ascii_character_is_written_as_it_is() {
        let text: String = (0..128u8).map(char::from).filter(|c| !"&<>\"'".contains(*c)).collect();

        assert_eq!(escape(&text), text);
    }

    #[test]
    fn escaping_writes_what_escaping_a_character_at_a_time_did() {
        // Characters of one, two, three and four bytes, the five to escape, and the controls and the end of the ASCII
        // range around them.
        let alphabet: Vec<char> = "&<>\"'ab Z09;#=/\\\0\t\n\x7f\u{80}é\u{a0}ñ中\u{200b}\u{feff}😀\u{10ffff}"
            .chars()
            .collect();
        // A fixed xorshift, so a failure can be run again.
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..20_000 {
            let len = usize::try_from(next() % 48).unwrap();
            let text: String = (0..len)
                .map(|_| alphabet[usize::try_from(next()).unwrap() % alphabet.len()])
                .collect();
            let expected = escaped_a_character_at_a_time(&text);

            let mut out = HtmlWriter::new();
            out.text(&text);
            assert_eq!(out.as_str(), expected, "text {text:?}");

            let mut out = HtmlWriter::new();
            out.attribute("value", &text);
            assert_eq!(
                out.into_string(),
                format!(" value=\"{expected}\""),
                "attribute value {text:?}"
            );

            assert_eq!(escape(&text), expected, "{text:?} escaped");
            assert_eq!(
                escape_owned(text.clone()),
                expected,
                "{text:?} escaped from an owned string"
            );
        }
    }

    #[test]
    fn an_owned_string_with_nothing_to_escape_is_given_back_as_it_is() {
        let id = String::from("bails-table:rows:0:click");
        let at = id.as_ptr();

        let escaped = escape_owned(id);

        assert_eq!(escaped, "bails-table:rows:0:click");
        assert_eq!(escaped.as_ptr(), at, "not copied");
    }

    #[test]
    fn xml_holds_text_and_attributes_and_no_markup_of_components() {
        let mut out = HtmlWriter::xml();
        out.template("<a");
        out.attribute("b", "1\u{0}\"");
        out.template(">");
        out.text("\u{b}<\t");
        out.push_raw("");
        assert!(!out.take_refused());

        out.markup("<br>");
        assert!(out.take_refused());
        out.trusted(&TrustedHtml::trust("<b>"));
        assert!(out.take_refused());
        out.insert_raw(0, "x");
        assert!(out.take_refused());

        assert_eq!(out.as_str(), "<a b=\"1\u{fffd}&quot;\">\u{fffd}&lt;\t");
    }

    #[test]
    fn trusted_html_goes_in_as_it_is() {
        let mut out = HtmlWriter::new();
        out.trusted(&TrustedHtml::trust("<b>bold</b>"));

        assert_eq!(out.as_str(), "<b>bold</b>");
    }
}
