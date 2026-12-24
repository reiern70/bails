//! Advanced Widgets' rich text: its features, its editor, the cleaning of their HTML on the server, and the view of a
//! saved text (#422).

#[cfg(feature = "ammonia")]
mod ammonia_sanitizer;
mod clean;
mod editor;
mod extension;
mod files;
mod highlight;
mod json;
mod languagetool;
mod markdown;
mod own;
mod parse;
mod view;
mod writing;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[cfg(feature = "ammonia")]
pub use ammonia_sanitizer::AmmoniaSanitizer;
pub use clean::{CleanHtml, Cleaned, CleaningReport, HtmlPolicy, HtmlSanitizer, Values, is_safe_url, is_site_url};
pub use editor::{
    BLUR_EVENT, CHANGE_EVENT, EXTENSION_EVENT, FOCUS_EVENT, MOST_EXTENSION_VALUE, MOST_POSITION, MOST_SELECTED,
    PASTE_CLEANED_EVENT, REJECTED_TEXT, RICH_TEXT_EDITOR_MAX_LENGTH, RICH_TEXT_TRUSTED_TYPES, RichTextCleaning,
    RichTextDeletion, RichTextEditor, RichTextEditorAt, RichTextEditorOptions, RichTextState, RichTextTool,
    RichTextUploadOptions, SAVE_EVENT, SAVED_CALL, UPLOADED_EVENT,
};
pub use extension::{RichTextExtension, RichTextExtensionTool};
pub use files::{
    RichTextAttachmentFormat, RichTextAttachmentStore, RichTextFileContent, RichTextFiles, RichTextFilesExt,
    RichTextFilesRemoved, RichTextImageDimensions, RichTextImageStore, RichTextImageType, RichTextKnownFiles,
    RichTextScan, RichTextScanner, RichTextServedFile, RichTextStoredImage, RichTextUploadKind, RichTextUploadScanner,
    RichTextUploads,
};
pub use highlight::{HIGHLIGHTED_LANGUAGES, Piece as CodePiece, highlight as highlight_code, highlight_html};
pub use json::{CleanedJson, JsonSanitizer};
#[cfg(feature = "languagetool")]
pub use languagetool::LanguageToolHttp;
pub use languagetool::{
    LANGUAGETOOL_PUBLIC_API, LanguageTool, LanguageToolClient, LanguageToolForm, LanguageToolProofreader,
};
pub use markdown::{CleanedMarkdown, MarkdownPolicy, MarkdownSanitizer};
pub use own::{
    RichTextFileFormat, RichTextImageFormat, RichTextOwnAttachmentFormat, RichTextOwnColor, RichTextOwnImageType,
};
pub use view::RichTextView;
pub use writing::{
    MOST_PROOFREAD_CHARACTERS, MOST_PROOFREAD_TEXTS, MOST_SUGGEST_QUERY, MOST_SUGGESTIONS, RichTextIssue,
    RichTextIssueKind, RichTextMention, RichTextProofreader, RichTextSuggester, RichTextSuggestion,
    RichTextSuggestionInsert, RichTextSuggestions,
};

/// How an editor keeps its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RichTextFormat {
    /// HTML, which the [policy](RichTextPolicy) of the editor's features cleans.
    #[default]
    Html,
    /// Markdown, without the features it has no syntax for ([`RichTextFeature::in_markdown`]); a [`MarkdownPolicy`]
    /// cleans the addresses of its links and images. The HTML written in it is the renderer's to show as text or
    /// leave out.
    Markdown,
    /// The editor's document as JSON, its nodes and marks those of the features; a [`RichTextPolicy`] cleans it as it
    /// cleans HTML.
    Json,
}

/// What a rich text holds, each feature with the HTML it writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RichTextFeature {
    /// Headings, `<h1>` to `<h6>`.
    Heading,
    /// `<strong>`.
    Bold,
    /// `<em>`.
    Italic,
    /// `<u>`.
    Underline,
    /// `<s>`.
    Strike,
    /// `<code>` in a line.
    Code,
    /// `<sup>`.
    Superscript,
    /// `<sub>`.
    Subscript,
    /// The color of text, a class of the palette on a `<span>`.
    TextColor,
    /// The color behind text, a class of the palette on a `<mark>`.
    TextBackground,
    /// Links, `<a href>`.
    Link,
    /// `<ul>`.
    BulletList,
    /// `<ol>`.
    OrderedList,
    /// Lists of tasks, each checked or not.
    TaskList,
    /// `<blockquote>`.
    Blockquote,
    /// `<pre><code>`, its language a class.
    CodeBlock,
    /// `<hr>`.
    HorizontalRule,
    /// Tables.
    Table,
    /// Images, `<img>`.
    Image,
    /// Files attached, each a link with the class of its format and its size.
    Attachment,
    /// Paragraphs and headings centered, to the right or justified.
    TextAlign,
    /// Mentions, `<span class="antilia-mention">`.
    Mention,
}

impl RichTextFeature {
    /// Every feature.
    pub const ALL: [Self; 22] = [
        Self::Heading,
        Self::Bold,
        Self::Italic,
        Self::Underline,
        Self::Strike,
        Self::Code,
        Self::Superscript,
        Self::Subscript,
        Self::TextColor,
        Self::TextBackground,
        Self::Link,
        Self::BulletList,
        Self::OrderedList,
        Self::TaskList,
        Self::Blockquote,
        Self::CodeBlock,
        Self::HorizontalRule,
        Self::Table,
        Self::Image,
        Self::Attachment,
        Self::TextAlign,
        Self::Mention,
    ];

    /// Whether Markdown writes it.
    pub fn in_markdown(self) -> bool {
        !matches!(
            self,
            Self::Underline
                | Self::Superscript
                | Self::Subscript
                | Self::TextColor
                | Self::TextBackground
                | Self::TextAlign
                | Self::Mention
        )
    }

    fn allow(self, policy: HtmlPolicy, rich: &RichTextPolicy) -> HtmlPolicy {
        const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
        const LINK_REL: &str = "noopener noreferrer nofollow";
        let blank = || Values::OneOf(vec!["_blank".to_owned()]);
        match self {
            Self::Heading => policy.allow_elements(HEADINGS),
            Self::Bold => policy.allow_elements(&["strong", "b"]),
            Self::Italic => policy.allow_elements(&["em", "i"]),
            Self::Underline => policy.allow_elements(&["u"]),
            Self::Strike => policy.allow_elements(&["s", "del"]),
            Self::Code => policy.allow_elements(&["code"]),
            Self::Superscript => policy.allow_elements(&["sup"]),
            Self::Subscript => policy.allow_elements(&["sub"]),
            Self::TextColor if rich.colors.is_empty() => policy,
            Self::TextColor => {
                policy
                    .allow_elements(&["span"])
                    .allow_attribute("class", Values::OneOf(rich.colors.clone()), &["span"])
            }
            Self::TextBackground if rich.backgrounds.is_empty() => policy,
            Self::TextBackground => policy.allow_elements(&["mark"]).allow_attribute(
                "class",
                Values::OneOf(rich.backgrounds.clone()),
                &["mark"],
            ),
            Self::Link => policy
                .allow_elements(&["a"])
                .allow_attribute("href", Values::Link, &["a"])
                .allow_attribute("target", blank(), &["a"])
                .require("a", "href")
                .link_rel(LINK_REL),
            Self::BulletList => policy.allow_elements(&["ul", "li"]),
            Self::OrderedList => policy
                .allow_elements(&["ol", "li"])
                .allow_attribute("start", Values::Matching(number), &["ol"])
                .allow_attribute("type", one_of(&["1", "a", "A", "i", "I"]), &["ol"]),
            Self::TaskList => policy
                .allow_elements(&["ul", "li", "label", "input", "div", "span"])
                .allow_attribute("data-type", one_of(&["taskList"]), &["ul"])
                .allow_attribute("data-type", one_of(&["taskItem"]), &["li"])
                .allow_attribute("data-checked", one_of(&["true", "false"]), &["li"])
                .allow_attribute("type", one_of(&["checkbox"]), &["input"])
                .allow_attribute("checked", Values::Matching(checked), &["input"])
                .require("input", "type"),
            Self::Blockquote => policy.allow_elements(&["blockquote"]),
            Self::CodeBlock => policy.allow_elements(&["pre", "code"]).allow_attribute(
                "class",
                Values::Matching(language_class),
                &["code"],
            ),
            Self::HorizontalRule => policy.allow_elements(&["hr"]),
            Self::Table => policy
                .allow_elements(&["table", "thead", "tbody", "tr", "th", "td"])
                .allow_attribute("colspan", Values::Matching(columns_spanned), &["th", "td"])
                .allow_attribute("rowspan", Values::Matching(rows_spanned), &["th", "td"])
                .allow_attribute("colwidth", Values::Matching(widths), &["th", "td"])
                .allow_attribute("class", align(), &["th", "td"]),
            Self::Image => policy
                .allow_elements(&["img"])
                .allow_attribute("src", Values::Source, &["img"])
                .allow_attribute("alt", Values::Any, &["img"])
                .allow_attribute("title", Values::Any, &["img"])
                .allow_attribute("width", Values::Matching(number), &["img"])
                .allow_attribute("height", Values::Matching(number), &["img"])
                .require("img", "src"),
            Self::Attachment => policy
                .allow_elements(&["a"])
                .allow_attribute("href", Values::Link, &["a"])
                .allow_attribute("class", Values::Matching(attachment_class), &["a"])
                .allow_attribute("data-size", Values::Matching(size), &["a"])
                .allow_attribute("target", blank(), &["a"])
                .require("a", "href")
                .link_rel(LINK_REL),
            Self::TextAlign => {
                policy
                    .allow_attribute("class", align(), &["p"])
                    .allow_attribute("class", align(), HEADINGS)
            }
            Self::Mention => policy
                .allow_elements(&["span"])
                .allow_attribute("class", one_of(&[MENTION_CLASS]), &["span"])
                .allow_attribute("data-mention", Values::Matching(mention_name), &["span"])
                .allow_attribute("data-id", Values::Matching(mention_id), &["span"]),
        }
    }
}

/// The class of a mention.
pub const MENTION_CLASS: &str = "antilia-mention";

fn one_of(values: &[&str]) -> Values {
    Values::OneOf(values.iter().map(|&value| value.to_owned()).collect())
}

fn align() -> Values {
    one_of(&["antilia-text-center", "antilia-text-right", "antilia-text-justify"])
}

fn digits(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

fn number(value: &str) -> bool {
    digits(value, 6)
}

/// The most columns and the most rows a cell spans, as HTML says: a browser reads more as these (#1668).
pub(crate) const MOST_COLUMNS_SPANNED: u64 = 1000;
pub(crate) const MOST_ROWS_SPANNED: u64 = 65_534;

fn columns_spanned(value: &str) -> bool {
    number(value) && value.parse().is_ok_and(|columns: u64| columns <= MOST_COLUMNS_SPANNED)
}

fn rows_spanned(value: &str) -> bool {
    number(value) && value.parse().is_ok_and(|rows: u64| rows <= MOST_ROWS_SPANNED)
}

fn widths(value: &str) -> bool {
    let mut count = 0;
    value.split(',').all(|width| {
        count += 1;
        count <= 21 && digits(width, 5)
    })
}

fn checked(value: &str) -> bool {
    value.is_empty() || value.eq_ignore_ascii_case("checked")
}

pub(crate) fn language_class(value: &str) -> bool {
    value.strip_prefix("language-").is_some_and(|language| {
        (1..=40).contains(&language.len())
            && language
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'#' | b'.' | b'-'))
    })
}

pub(crate) fn attachment_class(value: &str) -> bool {
    value == "antilia-attachment"
        || value
            .strip_prefix("antilia-attachment antilia-attachment-")
            .is_some_and(|format| {
                (1..=10).contains(&format.len()) && format.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
}

pub(crate) fn size(value: &str) -> bool {
    let Some((amount, unit)) = value.split_once(' ') else {
        return false;
    };
    let (whole, tenth) = amount.split_once('.').unwrap_or((amount, ""));
    digits(whole, 4)
        && (tenth.is_empty() && !amount.ends_with('.') || digits(tenth, 1))
        && matches!(unit, "B" | "KB" | "MB" | "GB")
}

pub(crate) fn mention_name(value: &str) -> bool {
    (1..=40).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(crate) fn mention_id(value: &str) -> bool {
    (1..=200).contains(&value.chars().count())
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '@' | ':' | '+' | '-'))
}

/// The colors of text, each a class of Advanced Widgets' style sheet, or of the application's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs)]
pub enum RichTextColor {
    Gray,
    Brown,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Cyan,
    Blue,
    Indigo,
    Purple,
    Pink,
    /// One of the application's own, which no serializer writes.
    #[serde(skip)]
    Own(RichTextOwnColor),
}

impl RichTextColor {
    /// The palette of Advanced Widgets, in its order.
    pub const ALL: [Self; 12] = [
        Self::Gray,
        Self::Brown,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Cyan,
        Self::Blue,
        Self::Indigo,
        Self::Purple,
        Self::Pink,
    ];

    /// Its class, `antilia-color-red`.
    pub fn class(self) -> &'static str {
        match self {
            Self::Gray => "antilia-color-gray",
            Self::Brown => "antilia-color-brown",
            Self::Red => "antilia-color-red",
            Self::Orange => "antilia-color-orange",
            Self::Yellow => "antilia-color-yellow",
            Self::Green => "antilia-color-green",
            Self::Teal => "antilia-color-teal",
            Self::Cyan => "antilia-color-cyan",
            Self::Blue => "antilia-color-blue",
            Self::Indigo => "antilia-color-indigo",
            Self::Purple => "antilia-color-purple",
            Self::Pink => "antilia-color-pink",
            Self::Own(color) => color.class(),
        }
    }
}

/// The colors behind text, each a class of Advanced Widgets' style sheet, or of the application's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs)]
pub enum RichTextBackground {
    Gray,
    Brown,
    Red,
    Orange,
    Yellow,
    Lime,
    Green,
    Teal,
    Cyan,
    Blue,
    Purple,
    Pink,
    /// One of the application's own, which no serializer writes.
    #[serde(skip)]
    Own(RichTextOwnColor),
}

impl RichTextBackground {
    /// The palette of Advanced Widgets, in its order.
    pub const ALL: [Self; 12] = [
        Self::Gray,
        Self::Brown,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Lime,
        Self::Green,
        Self::Teal,
        Self::Cyan,
        Self::Blue,
        Self::Purple,
        Self::Pink,
    ];

    /// Its class, `antilia-background-red`.
    pub fn class(self) -> &'static str {
        match self {
            Self::Gray => "antilia-background-gray",
            Self::Brown => "antilia-background-brown",
            Self::Red => "antilia-background-red",
            Self::Orange => "antilia-background-orange",
            Self::Yellow => "antilia-background-yellow",
            Self::Lime => "antilia-background-lime",
            Self::Green => "antilia-background-green",
            Self::Teal => "antilia-background-teal",
            Self::Cyan => "antilia-background-cyan",
            Self::Blue => "antilia-background-blue",
            Self::Purple => "antilia-background-purple",
            Self::Pink => "antilia-background-pink",
            Self::Own(color) => color.class(),
        }
    }
}

/// The policy of a rich text: its features, the classes of its palettes, and where its images come from.
///
/// ```
/// use antilia_widgets::rich_text::{RichTextFeature, RichTextPolicy};
///
/// let policy = RichTextPolicy::of([RichTextFeature::Bold, RichTextFeature::Link]);
/// let cleaned = policy.clean(r#"<p onclick="steal()">Hi <b>you</b><script>x()</script></p>"#);
/// assert_eq!(cleaned.html.as_str(), "<p>Hi <b>you</b></p>");
/// assert_eq!(cleaned.report.names(), ["<script>", "onclick"]);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextPolicy {
    features: BTreeSet<RichTextFeature>,
    colors: Vec<String>,
    backgrounds: Vec<String>,
    other_sites: bool,
    extensions: Vec<RichTextExtension>,
}

impl RichTextPolicy {
    /// The policy of every feature, with the palettes of Advanced Widgets.
    pub fn all() -> Self {
        Self::of(RichTextFeature::ALL)
    }

    /// The policy of `features`, with the palettes of Advanced Widgets; paragraphs and line breaks always.
    pub fn of(features: impl IntoIterator<Item = RichTextFeature>) -> Self {
        Self {
            features: features.into_iter().collect(),
            colors: RichTextColor::ALL
                .iter()
                .map(|color| color.class().to_owned())
                .collect(),
            backgrounds: RichTextBackground::ALL
                .iter()
                .map(|color| color.class().to_owned())
                .collect(),
            other_sites: false,
            extensions: Vec::new(),
        }
    }

    /// The classes of the colors of text it keeps.
    pub fn colors(mut self, classes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.colors = classes.into_iter().map(Into::into).collect();
        self
    }

    /// The classes of the colors behind text it keeps.
    pub fn backgrounds(mut self, classes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.backgrounds = classes.into_iter().map(Into::into).collect();
        self
    }

    /// Keeps images from other sites too; by default the site's own alone, as nothing loads from elsewhere unasked.
    pub fn images_from_other_sites(mut self, allowed: bool) -> Self {
        self.other_sites = allowed;
        self
    }

    /// Keeps the HTML of `extensions` too, the features of the page's own.
    pub fn extensions(mut self, extensions: impl IntoIterator<Item = RichTextExtension>) -> Self {
        self.extensions = extensions.into_iter().collect();
        self
    }

    /// Its features.
    pub fn features(&self) -> &BTreeSet<RichTextFeature> {
        &self.features
    }

    /// The policy of its HTML.
    pub fn html(&self) -> HtmlPolicy {
        let policy = self.features.iter().fold(
            HtmlPolicy::new()
                .allow_elements(&["p", "br"])
                .images_from_other_sites(self.other_sites),
            |policy, feature| feature.allow(policy, self),
        );
        self.extensions
            .iter()
            .fold(policy, |policy, extension| extension.allow(policy))
    }

    /// Cleans `html` by its policy.
    pub fn clean(&self, html: &str) -> Cleaned {
        self.html().clean(html)
    }
}

impl HtmlSanitizer for RichTextPolicy {
    fn clean(&self, html: &str) -> Cleaned {
        RichTextPolicy::clean(self, html)
    }
}

impl Default for RichTextPolicy {
    fn default() -> Self {
        Self::all()
    }
}
