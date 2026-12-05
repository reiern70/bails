//! Writing HTML: escaped by default, raw only through a clearly named type (#3).

use std::fmt;

/// Where components write their HTML.
///
/// Text and attribute values are escaped. Unescaped HTML goes in only as static template chunks
/// ([`markup`](Self::markup)) or as [`TrustedHtml`], so nothing a user typed can reach the page unescaped by accident.
#[derive(Debug, Default)]
pub struct HtmlWriter {
    html: String,
}

impl HtmlWriter {
    /// An empty writer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes static markup as it is: the chunks of a template (#2) between its components. Only `&'static str`, so
    /// nothing read at runtime passes through here.
    pub fn markup(&mut self, markup: &'static str) {
        self.html.push_str(markup);
    }

    /// Writes text, escaped for the content of an element.
    pub fn text(&mut self, text: &str) {
        escape_into(&mut self.html, text);
    }

    /// Writes an attribute, ` name="value"`, with the value escaped. The name comes from code, never from input.
    pub fn attribute(&mut self, name: &str, value: &str) {
        self.html.push(' ');
        self.html.push_str(name);
        self.html.push_str("=\"");
        escape_into(&mut self.html, value);
        self.html.push('"');
    }

    /// Writes HTML that the application vouches for, as it is.
    pub fn trusted(&mut self, html: &TrustedHtml) {
        self.html.push_str(&html.0);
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
        self.html.push_str(html);
    }

    /// Writes HTML that the framework built and escaped itself at `at`, a place it wrote before, as an attribute
    /// into a start tag written (#124).
    pub(crate) fn insert_raw(&mut self, at: usize, html: &str) {
        self.html.insert_str(at, html);
    }
}

/// Escapes `&`, `<`, `>`, `"` and `'`, which is safe both in element content and in quoted attribute values.
fn escape_into(html: &mut String, text: &str) {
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

    #[test]
    fn trusted_html_goes_in_as_it_is() {
        let mut out = HtmlWriter::new();
        out.trusted(&TrustedHtml::trust("<b>bold</b>"));

        assert_eq!(out.as_str(), "<b>bold</b>");
    }
}
