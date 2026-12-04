//! Writing HTML: escaped by default, raw only through a clearly named type (#3).
#![allow(unused_variables)] // Stubs of #1: #3 fills in the bodies.

/// Where components write their HTML.
///
/// Text and attribute values are escaped. Unescaped HTML goes in only as static template chunks
/// ([`markup`](Self::markup)) or as [`TrustedHtml`], so nothing a user typed can reach the page unescaped by accident.
#[derive(Debug, Default)]
pub struct HtmlWriter {
    _todo: (),
}

impl HtmlWriter {
    /// An empty writer.
    pub fn new() -> Self {
        todo!("#3")
    }

    /// Writes static markup as it is: the chunks of a template (#2) between its components. Only `&'static str`, so
    /// nothing read at runtime passes through here.
    pub fn markup(&mut self, markup: &'static str) {
        todo!("#3")
    }

    /// Writes text, escaped for the content of an element.
    pub fn text(&mut self, text: &str) {
        todo!("#3")
    }

    /// Writes an attribute, ` name="value"`, with the value escaped. The name comes from code, never from input.
    pub fn attribute(&mut self, name: &str, value: &str) {
        todo!("#3")
    }

    /// Writes HTML that the application vouches for, as it is.
    pub fn trusted(&mut self, html: &TrustedHtml) {
        todo!("#3")
    }

    /// The HTML written so far.
    pub fn as_str(&self) -> &str {
        todo!("#3")
    }

    /// The HTML written.
    pub fn into_string(self) -> String {
        todo!("#3")
    }
}

/// HTML that is written without escaping, because the application vouches for it: never anything a user typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedHtml {
    _todo: (),
}

impl TrustedHtml {
    /// Marks `html` as trusted. The caller answers for it holding nothing from user input.
    pub fn trust(html: impl Into<String>) -> Self {
        todo!("#3")
    }

    /// The HTML.
    pub fn as_str(&self) -> &str {
        todo!("#3")
    }
}
