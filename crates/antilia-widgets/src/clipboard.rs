//! The copy-to-clipboard button, the first widget (#61): it needs nothing of the server once the page has it.

use bails::asset::Asset;
use bails::{Model, RenderContext};
use serde::{Deserialize, Serialize};

use crate::{Widget, WidgetComponent, assets};

/// A widget whose element copies a text to the clipboard when it is clicked, or double-clicked, and then shows a check
/// mark in place of its label, keeping its width, and tells screen readers: `@antilia/core`'s `Clipboard`. Its element
/// is usually a `<button type="button">`.
///
/// ```
/// use antilia_widgets::Clipboard;
///
/// struct Order {
///     number: String,
/// }
///
/// let copy = Clipboard::copying(|order: &Order| order.number.clone());
/// # let _ = copy;
/// ```
#[derive(Debug)]
pub struct Clipboard;

impl Clipboard {
    /// A component whose element copies the text `text` reads from the page state, when it is clicked.
    pub fn copying<S, M>(text: M) -> WidgetComponent<Clipboard, impl Model<S, Value = ClipboardOptions>>
    where
        M: Model<S, Value = String>,
    {
        WidgetComponent::new(move |state: &S| ClipboardOptions::new(text.get(state)))
    }
}

impl Widget for Clipboard {
    const NAME: &'static str = "clipboard";
    type Options = ClipboardOptions;

    fn script() -> &'static Asset {
        &assets::CLIPBOARD_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::CLIPBOARD_CSS]
    }

    /// What screen readers read once the text is copied, when the options do not say: the text
    /// `antilia-clipboard-copied`, in the page's language (#224); without it, the browser side's `Copied`.
    fn localize(options: &mut ClipboardOptions, cx: &RenderContext<'_>) {
        if options.copied.is_none() {
            options.copied = cx.text("antilia-clipboard-copied").ok();
        }
    }
}

/// The options of a [`Clipboard`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardOptions {
    /// The text to copy.
    pub text: String,
    /// The event that copies it.
    pub on: CopyOn,
    /// What screen readers read once the text is copied, in the page's language: when `None`, the text
    /// `antilia-clipboard-copied` of the application's, or else `Copied`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied: Option<String>,
}

impl ClipboardOptions {
    /// Copies `text` when the element is clicked.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            on: CopyOn::Click,
            copied: None,
        }
    }

    /// The same options, copying on `on`.
    pub fn on(mut self, on: CopyOn) -> Self {
        self.on = on;
        self
    }

    /// The same options, with `text` read to screen readers once the text is copied.
    pub fn copied(mut self, text: impl Into<String>) -> Self {
        self.copied = Some(text.into());
        self
    }
}

/// The event that makes a [`Clipboard`] copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CopyOn {
    /// A click, `click`.
    #[default]
    #[serde(rename = "click")]
    Click,
    /// A double click, `dblclick`: for an element whose click does something else, as a table's cell.
    #[serde(rename = "dblclick")]
    DoubleClick,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_are_written_as_the_browser_side_reads_them() {
        let options = ClipboardOptions::new("A-42");
        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"text":"A-42","on":"click"}"#
        );

        let options = options.on(CopyOn::DoubleClick).copied("Copiado");
        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"text":"A-42","on":"dblclick","copied":"Copiado"}"#
        );
    }
}
