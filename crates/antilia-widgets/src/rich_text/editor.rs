//! Advanced Widgets' rich text editor (#422): a form field whose value is HTML, drawn in the browser by Tiptap 3 on
//! ProseMirror, its toolbars rendered here, the HTML it sends cleaned by a sanitizer; a `<textarea>` without
//! JavaScript.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use bails::form::{Field, FormPart, ValidationError};
use bails::markup::ElementKind;
use bails::{
    Args, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Lens, Markup, Mode,
    PageContext, RenderContext, Result, TrustedHtml,
};
use serde::{Deserialize, Serialize};

use super::{CleaningReport, HtmlSanitizer, RichTextBackground, RichTextColor, RichTextFeature, RichTextPolicy};
use crate::resizable::{self, Bounds, RESIZE_EVENT};
use crate::{ResizableSize, ResizeAxis, assets, modules};

/// The event the module sends, a while after the user typed, moved the cursor or scrolled, with the state and, when
/// it changed, the text.
pub const CHANGE_EVENT: &str = "rich-text-change";

/// The event the module sends as the editor takes the focus.
pub const FOCUS_EVENT: &str = "rich-text-focus";

/// The event the module sends as the focus leaves the editor, with the state and, when it changed, the text.
pub const BLUR_EVENT: &str = "rich-text-blur";

/// The event the module sends on Ctrl+S, or ⌘+S, with the state and, when it changed, the text.
pub const SAVE_EVENT: &str = "rich-text-save";

/// The most characters of HTML an editor takes unless it [says another number](RichTextEditor::max_length).
pub const RICH_TEXT_EDITOR_MAX_LENGTH: usize = 262_144;

/// The most a position or a scroll the browser sends holds.
pub const MOST_POSITION: u32 = 10_000_000;

/// The text of the error of a text refused, with `names`, what the cleaning would take away.
pub const REJECTED_TEXT: &str = "antilia-rich-text-editor-rejected";

/// The attribute the module finds an editor by, its options as JSON.
const OPTIONS_ATTRIBUTE: &str = "data-antilia-rich-text-editor";

/// The attribute of the state the editor starts with, as JSON.
const STATE_ATTRIBUTE: &str = "data-antilia-rich-text-state";

/// The levels of the headings of an editor not told otherwise.
const DEFAULT_HEADING_LEVELS: [u8; 4] = [1, 2, 3, 4];

/// A tool of an editor's toolbar, shown when the editor has its feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RichTextTool {
    /// The text style, a paragraph or a heading, in a menu.
    Heading,
    /// Bold, Ctrl+B.
    Bold,
    /// Italic, Ctrl+I.
    Italic,
    /// Underline, Ctrl+U.
    Underline,
    /// Struck through.
    Strike,
    /// Code in a line.
    Code,
    /// Raised, x².
    Superscript,
    /// Lowered, H₂O.
    Subscript,
    /// The color of the text, in a menu of the palette.
    TextColor,
    /// The color behind the text, in a menu of the palette of the backgrounds.
    TextBackground,
    /// The link at the cursor, in a form: its address and whether it opens in a new tab.
    Link,
    /// A list of bullets.
    BulletList,
    /// A numbered list.
    OrderedList,
    /// A list of tasks.
    TaskList,
    /// A quote.
    Blockquote,
    /// A block of code.
    CodeBlock,
    /// A line across.
    HorizontalRule,
    /// A menu that inserts a table and adds and deletes its rows and columns.
    Table,
    /// The image selected, or one to insert, in a form: its address and its text.
    Image,
    /// Aligned to the start.
    AlignLeft,
    /// Centered.
    AlignCenter,
    /// Aligned to the end.
    AlignRight,
    /// Justified.
    AlignJustify,
    /// Takes the formats away from the text selected.
    ClearFormatting,
    /// Undoes the last change.
    Undo,
    /// Does again what was undone.
    Redo,
}

impl RichTextTool {
    /// The toolbar of an editor not told otherwise, in groups.
    pub const DEFAULT_TOOLBAR: &'static [&'static [Self]] = &[
        &[Self::Heading],
        &[
            Self::Bold,
            Self::Italic,
            Self::Underline,
            Self::Strike,
            Self::Code,
            Self::Superscript,
            Self::Subscript,
        ],
        &[Self::TextColor, Self::TextBackground],
        &[Self::Link],
        &[Self::BulletList, Self::OrderedList, Self::TaskList],
        &[Self::Blockquote, Self::CodeBlock, Self::HorizontalRule],
        &[Self::Table, Self::Image],
        &[Self::AlignLeft, Self::AlignCenter, Self::AlignRight, Self::AlignJustify],
        &[Self::ClearFormatting],
        &[Self::Undo, Self::Redo],
    ];

    /// The tools of the bubble menu over a selection, those the editor has.
    pub const BUBBLE: &'static [Self] = &[
        Self::Bold,
        Self::Italic,
        Self::Underline,
        Self::Strike,
        Self::Code,
        Self::Link,
    ];

    /// Its name in the browser.
    pub fn name(self) -> &'static str {
        match self {
            Self::Heading => "heading",
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::Underline => "underline",
            Self::Strike => "strike",
            Self::Code => "code",
            Self::Superscript => "superscript",
            Self::Subscript => "subscript",
            Self::TextColor => "textColor",
            Self::TextBackground => "textBackground",
            Self::Link => "link",
            Self::BulletList => "bulletList",
            Self::OrderedList => "orderedList",
            Self::TaskList => "taskList",
            Self::Blockquote => "blockquote",
            Self::CodeBlock => "codeBlock",
            Self::HorizontalRule => "horizontalRule",
            Self::Table => "table",
            Self::Image => "image",
            Self::AlignLeft => "alignLeft",
            Self::AlignCenter => "alignCenter",
            Self::AlignRight => "alignRight",
            Self::AlignJustify => "alignJustify",
            Self::ClearFormatting => "clearFormatting",
            Self::Undo => "undo",
            Self::Redo => "redo",
        }
    }

    /// The feature it needs, `None` for none.
    pub fn feature(self) -> Option<RichTextFeature> {
        Some(match self {
            Self::Heading => RichTextFeature::Heading,
            Self::Bold => RichTextFeature::Bold,
            Self::Italic => RichTextFeature::Italic,
            Self::Underline => RichTextFeature::Underline,
            Self::Strike => RichTextFeature::Strike,
            Self::Code => RichTextFeature::Code,
            Self::Superscript => RichTextFeature::Superscript,
            Self::Subscript => RichTextFeature::Subscript,
            Self::TextColor => RichTextFeature::TextColor,
            Self::TextBackground => RichTextFeature::TextBackground,
            Self::Link => RichTextFeature::Link,
            Self::BulletList => RichTextFeature::BulletList,
            Self::OrderedList => RichTextFeature::OrderedList,
            Self::TaskList => RichTextFeature::TaskList,
            Self::Blockquote => RichTextFeature::Blockquote,
            Self::CodeBlock => RichTextFeature::CodeBlock,
            Self::HorizontalRule => RichTextFeature::HorizontalRule,
            Self::Table => RichTextFeature::Table,
            Self::Image => RichTextFeature::Image,
            Self::AlignLeft | Self::AlignCenter | Self::AlignRight | Self::AlignJustify => RichTextFeature::TextAlign,
            Self::ClearFormatting | Self::Undo | Self::Redo => return None,
        })
    }

    /// The key of its name among the texts.
    fn text(self) -> &'static str {
        match self {
            Self::Heading => "antilia-rich-text-editor-tool-heading",
            Self::Bold => "antilia-rich-text-editor-tool-bold",
            Self::Italic => "antilia-rich-text-editor-tool-italic",
            Self::Underline => "antilia-rich-text-editor-tool-underline",
            Self::Strike => "antilia-rich-text-editor-tool-strike",
            Self::Code => "antilia-rich-text-editor-tool-code",
            Self::Superscript => "antilia-rich-text-editor-tool-superscript",
            Self::Subscript => "antilia-rich-text-editor-tool-subscript",
            Self::TextColor => "antilia-rich-text-editor-tool-text-color",
            Self::TextBackground => "antilia-rich-text-editor-tool-text-background",
            Self::Link => "antilia-rich-text-editor-tool-link",
            Self::BulletList => "antilia-rich-text-editor-tool-bullet-list",
            Self::OrderedList => "antilia-rich-text-editor-tool-ordered-list",
            Self::TaskList => "antilia-rich-text-editor-tool-task-list",
            Self::Blockquote => "antilia-rich-text-editor-tool-blockquote",
            Self::CodeBlock => "antilia-rich-text-editor-tool-code-block",
            Self::HorizontalRule => "antilia-rich-text-editor-tool-horizontal-rule",
            Self::Table => "antilia-rich-text-editor-tool-table",
            Self::Image => "antilia-rich-text-editor-tool-image",
            Self::AlignLeft => "antilia-rich-text-editor-tool-align-left",
            Self::AlignCenter => "antilia-rich-text-editor-tool-align-center",
            Self::AlignRight => "antilia-rich-text-editor-tool-align-right",
            Self::AlignJustify => "antilia-rich-text-editor-tool-align-justify",
            Self::ClearFormatting => "antilia-rich-text-editor-tool-clear-formatting",
            Self::Undo => "antilia-rich-text-editor-tool-undo",
            Self::Redo => "antilia-rich-text-editor-tool-redo",
        }
    }

    /// Its icon, an SVG of 24 by 24 drawn by strokes in the color of the text.
    fn icon(self) -> &'static str {
        match self {
            Self::Heading => r#"<path d="M5 5v14M13 5v14M5 12h8M17 9l2-1.5V19"/>"#,
            Self::Bold => r#"<path d="M7 4h6.5a4 4 0 0 1 0 8H7zM7 12h7.5a4 4 0 0 1 0 8H7z"/>"#,
            Self::Italic => r#"<path d="M10 4h8M6 20h8M14.5 4l-5 16"/>"#,
            Self::Underline => r#"<path d="M7 4v7a5 5 0 0 0 10 0V4M5 20h14"/>"#,
            Self::Strike => {
                r#"<path d="M4 12h16M16 6.8A4.5 3.4 0 0 0 12 5C9.5 5 7.6 6.3 7.6 8.2M8 17.2A4.5 3.4 0 0 0 12 19c2.5 0 4.4-1.3 4.4-3.2"/>"#
            }
            Self::Code => r#"<path d="m9 7-5 5 5 5M15 7l5 5-5 5"/>"#,
            Self::Superscript => r#"<path d="m4 8 8 11M12 8 4 19M15.5 5a2 2 0 0 1 4 .5c0 1.5-4 3-4 4.5h4"/>"#,
            Self::Subscript => r#"<path d="m4 5 8 11M12 5 4 16M15.5 15a2 2 0 0 1 4 .5c0 1.5-4 3-4 4.5h4"/>"#,
            Self::TextColor => r#"<path d="m6 16 6-13 6 13M8.3 11h7.4"/>"#,
            Self::TextBackground => r#"<path d="m15 3.5 5 5-7.5 7.5h-5v-5zM7.5 16 5 17l1-2.5"/>"#,
            Self::Link => {
                r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#
            }
            Self::BulletList => {
                r#"<path d="M9 6h11M9 12h11M9 18h11"/><circle cx="4.5" cy="6" r="1.2" fill="currentColor"/><circle cx="4.5" cy="12" r="1.2" fill="currentColor"/><circle cx="4.5" cy="18" r="1.2" fill="currentColor"/>"#
            }
            Self::OrderedList => {
                r#"<path d="M10 6h10M10 12h10M10 18h10M4 5l1.5-1v5M3.6 14.6a1.4 1.4 0 1 1 2.4 1L3.6 19h2.8"/>"#
            }
            Self::TaskList => r#"<path d="M3 4h6v6H3zM4.6 7l1 1 2-2M12 7h9M3 14h6v6H3zM12 17h9"/>"#,
            Self::Blockquote => r#"<path d="M4 5v14M9 7h11M9 12h11M9 17h7"/>"#,
            Self::CodeBlock => {
                r#"<path d="M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM10 10l-2 2 2 2M14 10l2 2-2 2"/>"#
            }
            Self::HorizontalRule => r#"<path d="M3 12h18"/><path d="M7 7h10M7 17h10" opacity="0.45"/>"#,
            Self::Table => {
                r#"<path d="M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM3 10h18M3 15h18M9 4v16M15 4v16"/>"#
            }
            Self::Image => {
                r#"<path d="M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM21 15l-5-5-9 10"/><circle cx="8.5" cy="9.5" r="1.8"/>"#
            }
            Self::AlignLeft => r#"<path d="M4 6h16M4 10h10M4 14h16M4 18h10"/>"#,
            Self::AlignCenter => r#"<path d="M4 6h16M7 10h10M4 14h16M7 18h10"/>"#,
            Self::AlignRight => r#"<path d="M4 6h16M10 10h10M4 14h16M10 18h10"/>"#,
            Self::AlignJustify => r#"<path d="M4 6h16M4 10h16M4 14h16M4 18h16"/>"#,
            Self::ClearFormatting => r#"<path d="M5 6V5h12v1M11 5 8 19M6 19h5M15 14l5 5M20 14l-5 5"/>"#,
            Self::Undo => r#"<path d="M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>"#,
            Self::Redo => r#"<path d="m15 14 5-5-5-5M20 9H9.5a5.5 5.5 0 0 0 0 11H13"/>"#,
        }
    }

    /// Whether it opens a menu, or a form, of its own.
    fn has_popup(self) -> bool {
        matches!(
            self,
            Self::Heading | Self::TextColor | Self::TextBackground | Self::Link | Self::Table | Self::Image
        )
    }
}

/// What an editor does when the cleaning of the HTML the browser sent took something away. The page state gets clean
/// HTML whatever the mode: the mode decides whether anyone hears of what was taken away.
///
/// The browser writes only what the editor's features hold, so the cleaning finds something mostly in a request made
/// by hand, or when the features of the editor and of its sanitizer differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RichTextCleaning {
    /// The page state gets the clean HTML, and no one hears of what was taken away.
    #[default]
    Silent,
    /// The page state gets the clean HTML; the editor's [state](RichTextState::cleaned) tells what was taken away,
    /// and [`on_cleaned`](RichTextEditor::on_cleaned) runs for an event of the editor.
    Report,
    /// The HTML is refused when the cleaning would take anything away: the page state keeps the text it had, the
    /// editor's [state](RichTextState::cleaned) tells what the HTML held, and the form's field gets the error
    /// [`REJECTED_TEXT`]; for an event of the editor, [`on_cleaned`](RichTextEditor::on_cleaned) runs and the page
    /// shows the error. The browser keeps what the user typed.
    Reject,
}

/// How an editor shows and takes its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextEditorOptions {
    /// What the text may hold; every feature but mentions and attachments by default.
    pub features: BTreeSet<RichTextFeature>,
    /// The palette of the colors of the text; all of them by default.
    pub colors: Vec<RichTextColor>,
    /// The palette of the colors behind the text; all of them by default.
    pub backgrounds: Vec<RichTextBackground>,
    /// Whether images load from other sites; no by default.
    pub images_from_other_sites: bool,
    /// The tools of the toolbar, in groups, those the editor has the features of; none for no toolbar.
    pub toolbar: Vec<Vec<RichTextTool>>,
    /// Whether a menu of the formats of a line shows over a selection; no by default.
    pub bubble_menu: bool,
    /// The levels of the headings, from 1 to 6; 1 to 4 by default.
    pub heading_levels: Vec<u8>,
    /// The most characters of the text, as the user reads it; none by default.
    pub limit: Option<u32>,
    /// Whether the characters and the words are counted below the text; no by default.
    pub count: bool,
    /// Whether the user only reads the text, which the server then keeps as it is; no by default.
    pub read_only: bool,
    /// Whether the browser checks the spelling; as the browser does by default.
    pub spellcheck: Option<bool>,
    /// The language of the text, a tag of BCP 47 such as `en` or `pt-BR`; that of the page by default.
    pub language: Option<String>,
    /// The edge, or the corner, the user resizes the editor by; its bottom edge by default, `None` for not at all.
    pub resize: Option<ResizeAxis>,
    /// What the editor does when the cleaning of the HTML sent takes something away.
    pub cleaning: RichTextCleaning,
}

impl Default for RichTextEditorOptions {
    fn default() -> Self {
        Self {
            features: RichTextFeature::ALL
                .into_iter()
                .filter(|feature| !matches!(feature, RichTextFeature::Mention | RichTextFeature::Attachment))
                .collect(),
            colors: RichTextColor::ALL.to_vec(),
            backgrounds: RichTextBackground::ALL.to_vec(),
            images_from_other_sites: false,
            toolbar: RichTextTool::DEFAULT_TOOLBAR
                .iter()
                .map(|group| group.to_vec())
                .collect(),
            bubble_menu: false,
            heading_levels: DEFAULT_HEADING_LEVELS.to_vec(),
            limit: None,
            count: false,
            read_only: false,
            spellcheck: None,
            language: None,
            resize: Some(ResizeAxis::Vertical),
            cleaning: RichTextCleaning::Silent,
        }
    }
}

impl RichTextEditorOptions {
    /// The default options, with `features` alone.
    pub fn of(features: impl IntoIterator<Item = RichTextFeature>) -> Self {
        Self {
            features: features.into_iter().collect(),
            ..Self::default()
        }
    }

    /// The policy that cleans the HTML of an editor of these options: its features and palettes.
    pub fn policy(&self) -> RichTextPolicy {
        RichTextPolicy::of(self.features.iter().copied())
            .colors(self.colors.iter().map(|color| color.class()))
            .backgrounds(self.backgrounds.iter().map(|color| color.class()))
            .images_from_other_sites(self.images_from_other_sites)
    }

    /// Whether the editor has the tool: its feature, and the palette of a tool of colors.
    fn has(&self, tool: RichTextTool) -> bool {
        let palette = match tool {
            RichTextTool::TextColor => !self.colors.is_empty(),
            RichTextTool::TextBackground => !self.backgrounds.is_empty(),
            RichTextTool::Heading => self.heading_levels.iter().any(|level| (1..=6).contains(level)),
            _ => true,
        };
        palette && tool.feature().is_none_or(|feature| self.features.contains(&feature))
    }

    /// The groups of the toolbar, each of the tools the editor has, those left empty left out.
    fn groups(&self) -> Vec<Vec<RichTextTool>> {
        self.toolbar
            .iter()
            .map(|group| group.iter().copied().filter(|tool| self.has(*tool)).collect::<Vec<_>>())
            .filter(|group| !group.is_empty())
            .collect()
    }

    /// The levels of the headings, from 1 to 6, each once, in order.
    fn levels(&self) -> Vec<u8> {
        let levels: BTreeSet<u8> = self
            .heading_levels
            .iter()
            .copied()
            .filter(|level| (1..=6).contains(level))
            .collect();
        levels.into_iter().collect()
    }

    fn takes_text(&self) -> bool {
        !self.read_only
    }
}

/// What the browser shows of the text: the selection, the scroll and the size; with the text, the state of an
/// editor the server keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichTextState {
    /// Where the selection started, a position of ProseMirror's in the text.
    pub anchor: u32,
    /// Where the selection ends, the cursor.
    pub head: u32,
    /// The pixels scrolled down.
    pub top: u32,
    /// The pixels scrolled to the right.
    pub left: u32,
    /// The size the user gave the editor.
    pub size: ResizableSize,
    /// What the cleaning of the last HTML sent took away, or would have, in [`RichTextCleaning::Report`] and
    /// [`RichTextCleaning::Reject`]; empty when it took nothing.
    pub cleaned: CleaningReport,
    /// Changed by [`reset`](Self::reset), so the browser takes the text and the state the server holds.
    pub revision: u32,
}

impl RichTextState {
    /// Whether the cursor stands with nothing selected.
    pub fn is_cursor(&self) -> bool {
        self.anchor == self.head
    }

    /// Puts the cursor at the start, scrolled to the top, and has the browser take the text and the state the server
    /// holds: for a text the server changed. The size stays.
    pub fn reset(&mut self) {
        self.anchor = 0;
        self.head = 0;
        self.top = 0;
        self.left = 0;
        self.cleaned = CleaningReport::default();
        self.revision = self.revision.wrapping_add(1);
    }
}

/// The options as the module reads them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sent<'a> {
    features: Vec<RichTextFeature>,
    colors: Vec<&'static str>,
    backgrounds: Vec<&'static str>,
    other_sites: bool,
    heading_levels: Vec<u8>,
    limit: Option<u32>,
    count: Option<String>,
    task: Option<String>,
    read_only: bool,
    disabled: bool,
    spellcheck: Option<bool>,
    language: Option<&'a str>,
    placeholder: Option<String>,
    label: Option<String>,
    revision: u32,
}

/// The state as the module reads it.
#[derive(Serialize)]
struct SentState {
    anchor: u32,
    head: u32,
    top: u32,
    left: u32,
}

type Handler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;
type CleanedHandler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>, &CleaningReport) + Send + Sync>;
type Options<S> = Arc<dyn Fn(&S) -> RichTextEditorOptions + Send + Sync>;

/// A rich text editor: a form field whose value is the HTML where `text` reaches, the selection, the scroll and the
/// size the user gave it where `state` reaches, drawn by Tiptap 3 in the browser, which tells the server of them as
/// the user works; a `<textarea>` of the HTML without JavaScript.
///
/// Its template's element is a `<div>`, which holds the toolbar, the text and the `<textarea>` the component writes,
/// named as the field. The form posts the HTML; and the module sends it, with the state, a while after the user typed,
/// moved the cursor or scrolled ([`on_change`](Self::on_change)), as the focus leaves the editor
/// ([`on_blur`](Self::on_blur)) and on Ctrl+S ([`on_save`](Self::on_save)). Whatever comes, the server cleans it
/// with the editor's sanitizer, by default the [policy](RichTextEditorOptions::policy) of its features, and does what
/// its [cleaning](RichTextEditorOptions::cleaning) says. The text of an editor
/// [read only](RichTextEditorOptions::read_only) stays as the server has it, whatever is sent.
///
/// The browser keeps its editor while an Ajax update writes it with the same options: a text the server changes
/// shows once it [resets the state](RichTextState::reset).
///
/// ```
/// use antilia_widgets::rich_text::{RichTextEditor, RichTextEditorOptions, RichTextState};
///
/// #[derive(Default)]
/// struct Article {
///     body: String,
///     editor: RichTextState,
/// }
///
/// let editor = RichTextEditor::new(bails::lens!(Article => body), bails::lens!(Article => editor))
///     .options(RichTextEditorOptions {
///         count: true,
///         ..RichTextEditorOptions::default()
///     })
///     .label("article-body");
/// # let _ = editor;
/// ```
pub struct RichTextEditor<S, T, V> {
    text: T,
    state: V,
    options: Options<S>,
    sanitizer: Option<Arc<dyn HtmlSanitizer>>,
    max_length: usize,
    label: Option<Cow<'static, str>>,
    placeholder: Option<Cow<'static, str>>,
    width: Bounds,
    height: Bounds,
    on_change: Option<Handler<S>>,
    on_focus: Option<Handler<S>>,
    on_blur: Option<Handler<S>>,
    on_save: Option<Handler<S>>,
    on_cleaned: Option<CleanedHandler<S>>,
}

impl<S, T, V> RichTextEditor<S, T, V>
where
    T: Lens<S, Target = String>,
    V: Lens<S, Target = RichTextState>,
{
    /// An editor of the HTML where `text` reaches, its state where `state` does, with the default options.
    pub fn new(text: T, state: V) -> Self {
        Self {
            text,
            state,
            options: Arc::new(|_| RichTextEditorOptions::default()),
            sanitizer: None,
            max_length: RICH_TEXT_EDITOR_MAX_LENGTH,
            label: None,
            placeholder: None,
            width: Bounds {
                min: Some(240),
                max: None,
            },
            height: Bounds {
                min: Some(96),
                max: None,
            },
            on_change: None,
            on_focus: None,
            on_blur: None,
            on_save: None,
            on_cleaned: None,
        }
    }
}

impl<S, T, V> RichTextEditor<S, T, V> {
    /// The same editor, with `options`.
    pub fn options(mut self, options: RichTextEditorOptions) -> Self {
        self.options = Arc::new(move |_| options.clone());
        self
    }

    /// The same editor, with the options `options` gives for the page state: an editor whose options change writes
    /// it anew.
    pub fn options_with(mut self, options: impl Fn(&S) -> RichTextEditorOptions + Send + Sync + 'static) -> Self {
        self.options = Arc::new(options);
        self
    }

    /// The same editor, whose HTML `sanitizer` cleans, in place of the [policy](RichTextEditorOptions::policy) of its
    /// options.
    pub fn sanitizer(mut self, sanitizer: impl HtmlSanitizer + 'static) -> Self {
        self.sanitizer = Some(Arc::new(sanitizer));
        self
    }

    /// The same editor, which takes at most `max` characters of HTML, in place of [`RICH_TEXT_EDITOR_MAX_LENGTH`]: a
    /// text that goes into the page's state may need a larger [`state_limit`](bails::AppBuilder::state_limit) too.
    pub fn max_length(mut self, max: usize) -> Self {
        self.max_length = max;
        self
    }

    /// The key of the editor's name, among the page's texts, which assistive technology tells; else that of the
    /// `<label>` of its `<textarea>`.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The key of the text the editor shows while it is empty, among the page's texts.
    pub fn placeholder(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(key.into());
        self
    }

    /// The smallest and the largest width the user gives the editor, 240 pixels at least by default.
    pub fn width_between(mut self, min: u32, max: Option<u32>) -> Self {
        self.width = Bounds {
            min: Some(min.min(resizable::MOST_PIXELS)),
            max: max.map(|max| max.min(resizable::MOST_PIXELS)),
        };
        self
    }

    /// The smallest and the largest height the user gives the editor, 96 pixels at least by default.
    pub fn height_between(mut self, min: u32, max: Option<u32>) -> Self {
        self.height = Bounds {
            min: Some(min.min(resizable::MOST_PIXELS)),
            max: max.map(|max| max.min(resizable::MOST_PIXELS)),
        };
        self
    }

    /// Runs `handler` once what the user typed, selected, scrolled or resized is in the page state.
    pub fn on_change(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_change = Some(Arc::new(handler));
        self
    }

    /// Runs `handler` as the editor takes the focus.
    pub fn on_focus(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_focus = Some(Arc::new(handler));
        self
    }

    /// Runs `handler` once the focus left the editor, its text and its state in the page state.
    pub fn on_blur(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_blur = Some(Arc::new(handler));
        self
    }

    /// Runs `handler` once the user asked to save, with Ctrl+S or ⌘+S, the text and the state in the page state.
    pub fn on_save(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_save = Some(Arc::new(handler));
        self
    }

    /// Runs `handler` with what the cleaning of the HTML an event sent took away, or would have, when it took
    /// anything, in [`RichTextCleaning::Report`] and [`RichTextCleaning::Reject`], before the event's own handler.
    pub fn on_cleaned(
        mut self,
        handler: impl Fn(&mut S, &mut EventContext<'_>, &CleaningReport) + Send + Sync + 'static,
    ) -> Self {
        self.on_cleaned = Some(Arc::new(handler));
        self
    }
}

/// An error of kind [`BadRequest`](ErrorKind::BadRequest) about what an event sent.
fn bad(what: impl Into<String>) -> Error {
    Error::new(ErrorKind::BadRequest, what.into())
}

/// A number an event sends, at most [`MOST_POSITION`]; zero when it is not there.
fn number(cx: &EventContext<'_>, name: &str) -> Result<u32> {
    let value = cx.param::<String>(name)?.unwrap_or_default();
    if value.is_empty() {
        return Ok(0);
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|number| *number <= MOST_POSITION)
        .ok_or_else(|| bad(format!("a rich text editor has no {name} `{value}`")))
}

/// What became of HTML sent, once cleaned.
enum Taken {
    /// Kept as it is, or cleaned silently.
    Kept,
    /// Kept clean, with what the cleaning took away.
    Cleaned(CleaningReport),
    /// Refused, with what the cleaning would take away.
    Refused(CleaningReport),
}

impl<S, T, V> RichTextEditor<S, T, V>
where
    T: Lens<S, Target = String>,
    V: Lens<S, Target = RichTextState>,
{
    /// Cleans `html` and puts it, as the cleaning says, into the page state, and what the cleaning took away into
    /// the editor's state.
    fn clean_into(&self, options: &RichTextEditorOptions, html: &str, state: &mut S) -> Taken {
        let cleaned = match &self.sanitizer {
            Some(sanitizer) => sanitizer.clean(html),
            None => options.policy().clean(html),
        };
        let report = cleaned.report;
        let taken = match options.cleaning {
            RichTextCleaning::Silent => Taken::Kept,
            _ if report.is_empty() => Taken::Kept,
            RichTextCleaning::Report => Taken::Cleaned(report.clone()),
            RichTextCleaning::Reject => Taken::Refused(report.clone()),
        };
        if !matches!(taken, Taken::Refused(_)) {
            self.text.set(state, cleaned.html.into_string());
        }
        let silent = options.cleaning == RichTextCleaning::Silent;
        if !silent && !report.is_empty() {
            tracing::warn!("the cleaning of a rich text took away {report}");
        }
        if let Some(editor) = self.state.get_mut(state) {
            // a report of a mode left before stays no longer
            editor.cleaned = if silent { CleaningReport::default() } else { report };
        }
        taken
    }

    /// Takes what an event sent, the text when it is there and the editor takes it, and the state, into the page
    /// state.
    fn take(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let options = (self.options)(state);
        let mut taken = Taken::Kept;
        if let Some(text) = cx.param::<String>("text")? {
            if text.chars().count() > self.max_length {
                return Err(bad(format!(
                    "a rich text editor takes at most {} characters",
                    self.max_length
                )));
            }
            if options.takes_text() {
                taken = self.clean_into(&options, &text, state);
            }
        }
        let anchor = number(cx, "anchor")?;
        let head = number(cx, "head")?;
        let top = number(cx, "top")?;
        let left = number(cx, "left")?;
        let editor = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the rich text editor is not there"))?;
        editor.anchor = anchor;
        editor.head = head;
        editor.top = top;
        editor.left = left;
        cx.keep_page();
        match taken {
            Taken::Kept => {}
            Taken::Cleaned(report) => self.cleaned(state, cx, &report),
            Taken::Refused(report) => {
                let said = cx.text_with(REJECTED_TEXT, &Args::new().with("names", report.to_string()))?;
                cx.error(said);
                self.cleaned(state, cx, &report);
            }
        }
        Ok(())
    }

    fn cleaned(&self, state: &mut S, cx: &mut EventContext<'_>, report: &CleaningReport) {
        if let Some(handler) = &self.on_cleaned {
            handler(state, cx, report);
        }
    }

    fn resize(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let Some(axis) = (self.options)(state).resize else {
            return Err(bad("a rich text editor that is not resizable was resized"));
        };
        let size = resizable::sent(cx, axis, self.width, self.height)?;
        let editor = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the rich text editor is not there"))?;
        editor.size = size;
        cx.keep_page();
        Ok(())
    }

    fn handle(&self, name: &str, state: &mut S, cx: &mut EventContext<'_>) -> Result<bool> {
        let handler = match name {
            CHANGE_EVENT => {
                self.take(state, cx)?;
                &self.on_change
            }
            BLUR_EVENT => {
                self.take(state, cx)?;
                &self.on_blur
            }
            SAVE_EVENT => {
                self.take(state, cx)?;
                &self.on_save
            }
            RESIZE_EVENT => {
                self.resize(state, cx)?;
                &self.on_change
            }
            FOCUS_EVENT => &self.on_focus,
            _ => return Ok(false),
        };
        if let Some(handler) = handler {
            handler(state, cx);
        }
        Ok(true)
    }
}

/// An SVG icon of 24 by 24 of `paths`, hidden from assistive technology.
fn icon(out: &mut HtmlWriter, paths: &'static str) {
    out.markup(
        "<svg viewBox=\"0 0 24 24\" width=\"1em\" height=\"1em\" fill=\"none\" stroke=\"currentColor\" \
         stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" \
         focusable=\"false\">",
    );
    out.markup(paths);
    out.markup("</svg>");
}

/// The arrow of a tool that opens a menu.
const ARROW: &str = r#"<path d="m6 9 6 6 6-6"/>"#;

/// The tick on the color where the cursor is: a light mark on a dark halo.
const TICK: &str = "<svg class=\"antilia-rich-text-palette-tick\" viewBox=\"0 0 24 24\" fill=\"none\" \
                    stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\">\
                    <path class=\"antilia-rich-text-palette-tick-halo\" d=\"m5 12 5 5 9-10\"/>\
                    <path class=\"antilia-rich-text-palette-tick-mark\" d=\"m5 12 5 5 9-10\"/></svg>";

/// Writes a button of the toolbar or of the bubble menu, with the menu or the form of a tool that has one.
fn tool(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    tool: RichTextTool,
    options: &RichTextEditorOptions,
    popups: bool,
) -> Result<()> {
    let name = texts.text(tool.text())?;
    let popup = popups && tool.has_popup();
    if popup {
        out.markup("<span class=\"antilia-rich-text-tool-box\">");
    }
    out.markup("<button type=\"button\" class=\"antilia-rich-text-tool");
    if tool == RichTextTool::Heading {
        out.markup(" antilia-rich-text-tool-wide");
    }
    out.markup("\"");
    out.attribute("data-tool", tool.name());
    out.attribute("title", &name);
    out.attribute("aria-label", &name);
    out.markup(" tabindex=\"-1\"");
    if popup {
        let kind = if matches!(tool, RichTextTool::Link | RichTextTool::Image) {
            "dialog"
        } else {
            "menu"
        };
        out.attribute("aria-haspopup", kind);
        out.markup(" aria-expanded=\"false\"");
    } else if !matches!(
        tool,
        RichTextTool::HorizontalRule | RichTextTool::ClearFormatting | RichTextTool::Undo | RichTextTool::Redo
    ) {
        out.markup(" aria-pressed=\"false\"");
    }
    out.markup(">");
    match tool {
        RichTextTool::Heading => {
            out.markup("<span class=\"antilia-rich-text-tool-label\">");
            out.text(&texts.text("antilia-rich-text-editor-paragraph")?);
            out.markup("</span>");
        }
        RichTextTool::TextColor | RichTextTool::TextBackground => {
            out.markup("<span class=\"antilia-rich-text-tool-icon\" aria-hidden=\"true\">");
            icon(out, tool.icon());
            out.markup("<span class=\"antilia-rich-text-tool-bar\"></span></span>");
        }
        _ => icon(out, tool.icon()),
    }
    if popup && tool != RichTextTool::Link && tool != RichTextTool::Image {
        icon(out, ARROW);
    }
    out.markup("</button>");
    if popup {
        match tool {
            RichTextTool::Heading => heading_menu(out, texts, options)?,
            RichTextTool::TextColor => palette(
                out,
                texts,
                tool,
                &options
                    .colors
                    .iter()
                    .map(|c| (c.class(), color_text(c.class())))
                    .collect::<Vec<_>>(),
            )?,
            RichTextTool::TextBackground => palette(
                out,
                texts,
                tool,
                &options
                    .backgrounds
                    .iter()
                    .map(|c| (c.class(), color_text(c.class())))
                    .collect::<Vec<_>>(),
            )?,
            RichTextTool::Table => table_menu(out, texts)?,
            RichTextTool::Link => link_form(out, texts)?,
            RichTextTool::Image => image_form(out, texts)?,
            _ => {}
        }
        out.markup("</span>");
    }
    Ok(())
}

/// The key of the name of a color by its class, `antilia-color-red` or `antilia-background-red`.
fn color_text(class: &str) -> String {
    let name = class
        .strip_prefix("antilia-color-")
        .or_else(|| class.strip_prefix("antilia-background-"))
        .unwrap_or(class);
    format!("antilia-rich-text-editor-color-{name}")
}

fn heading_menu(out: &mut HtmlWriter, texts: &RenderContext<'_>, options: &RichTextEditorOptions) -> Result<()> {
    out.markup("<ul class=\"antilia-rich-text-menu\" role=\"menu\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Heading.text())?);
    out.markup(" hidden>");
    let item = |out: &mut HtmlWriter, level: u8, label: &str| {
        out.markup("<li role=\"none\"><button type=\"button\" role=\"menuitemradio\" class=\"antilia-rich-text-menu-item\" tabindex=\"-1\" aria-checked=\"false\"");
        out.attribute("data-level", &level.to_string());
        out.markup(">");
        out.text(label);
        out.markup("</button></li>");
    };
    item(out, 0, &texts.text("antilia-rich-text-editor-paragraph")?);
    for level in options.levels() {
        let label = texts.text_with(
            "antilia-rich-text-editor-heading",
            &Args::new().with("level", u32::from(level)),
        )?;
        item(out, level, &label);
    }
    out.markup("</ul>");
    Ok(())
}

fn palette(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    tool: RichTextTool,
    colors: &[(&str, String)],
) -> Result<()> {
    let background = tool == RichTextTool::TextBackground;
    out.markup("<div class=\"antilia-rich-text-menu antilia-rich-text-palette\" role=\"menu\"");
    out.attribute("aria-label", &texts.text(tool.text())?);
    out.markup(" hidden>");
    out.markup("<button type=\"button\" role=\"menuitemradio\" class=\"antilia-rich-text-menu-item antilia-rich-text-palette-default\" tabindex=\"-1\" data-color=\"\" aria-checked=\"true\">");
    if background {
        out.markup(
            "<span class=\"antilia-rich-text-swatch antilia-rich-text-swatch-none\" aria-hidden=\"true\"></span>",
        );
    } else {
        out.markup("<span class=\"antilia-rich-text-swatch antilia-rich-text-swatch-text antilia-rich-text-swatch-default\" aria-hidden=\"true\"></span>");
    }
    out.markup("<span class=\"antilia-rich-text-palette-name\">");
    let default = if background {
        "antilia-rich-text-editor-no-background"
    } else {
        "antilia-rich-text-editor-default-color"
    };
    out.text(&texts.text(default)?);
    out.markup("</span>");
    out.markup(TICK);
    out.markup("</button><div class=\"antilia-rich-text-palette-grid\" role=\"group\">");
    for (class, key) in colors {
        let name = texts.text(key)?;
        out.markup("<button type=\"button\" role=\"menuitemradio\" class=\"antilia-rich-text-palette-color\" tabindex=\"-1\" aria-checked=\"false\"");
        out.attribute("data-color", class);
        out.attribute("title", &name);
        out.attribute("aria-label", &name);
        out.markup("><span");
        let swatch = if background {
            format!("antilia-rich-text-swatch {class}")
        } else {
            format!("antilia-rich-text-swatch antilia-rich-text-swatch-text {class}")
        };
        out.attribute("class", &swatch);
        out.markup(" aria-hidden=\"true\">");
        out.markup(TICK);
        out.markup("</span></button>");
    }
    out.markup("</div></div>");
    Ok(())
}

/// The commands of the menu of the table, each with the key of its name; `None` for a separator.
const TABLE_COMMANDS: [Option<(&str, &str)>; 12] = [
    Some(("insertTable", "antilia-rich-text-editor-table-insert")),
    None,
    Some(("addRowBefore", "antilia-rich-text-editor-table-row-before")),
    Some(("addRowAfter", "antilia-rich-text-editor-table-row-after")),
    Some(("deleteRow", "antilia-rich-text-editor-table-row-delete")),
    None,
    Some(("addColumnBefore", "antilia-rich-text-editor-table-column-before")),
    Some(("addColumnAfter", "antilia-rich-text-editor-table-column-after")),
    Some(("deleteColumn", "antilia-rich-text-editor-table-column-delete")),
    None,
    Some(("toggleHeaderRow", "antilia-rich-text-editor-table-header-row")),
    Some(("deleteTable", "antilia-rich-text-editor-table-delete")),
];

fn table_menu(out: &mut HtmlWriter, texts: &RenderContext<'_>) -> Result<()> {
    out.markup("<ul class=\"antilia-rich-text-menu\" role=\"menu\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Table.text())?);
    out.markup(" hidden>");
    for command in TABLE_COMMANDS {
        match command {
            Some((command, key)) => {
                out.markup("<li role=\"none\"><button type=\"button\" role=\"menuitem\" class=\"antilia-rich-text-menu-item\" tabindex=\"-1\"");
                out.attribute("data-command", command);
                out.markup(">");
                out.text(&texts.text(key)?);
                out.markup("</button></li>");
            }
            None => out.markup("<li role=\"separator\" class=\"antilia-rich-text-menu-separator\"></li>"),
        }
    }
    out.markup("</ul>");
    Ok(())
}

/// Writes a field of a form of a link or of an image: its label and its input.
fn form_input(out: &mut HtmlWriter, texts: &RenderContext<'_>, field: &str, label: &str, kind: &str) -> Result<()> {
    out.markup("<label class=\"antilia-rich-text-form-label\">");
    out.text(&texts.text(label)?);
    out.markup("<input class=\"antilia-rich-text-form-input\" autocomplete=\"off\" maxlength=\"2048\"");
    out.attribute("type", kind);
    out.attribute("data-field", field);
    out.markup("></label>");
    Ok(())
}

/// Writes the error and the buttons of a form of a link or of an image, and closes it.
fn form_end(out: &mut HtmlWriter, texts: &RenderContext<'_>, invalid: &str, remove: &str) -> Result<()> {
    out.markup("<p class=\"antilia-rich-text-form-error\" role=\"alert\" hidden>");
    out.text(&texts.text(invalid)?);
    out.markup("</p><div class=\"antilia-rich-text-form-buttons\">");
    for (action, key, class) in [
        (
            "apply",
            "antilia-rich-text-editor-apply",
            "ant-button ant-button--small ant-button--primary",
        ),
        ("remove", remove, "ant-button ant-button--small"),
        (
            "cancel",
            "antilia-rich-text-editor-cancel",
            "ant-button ant-button--small ant-button--ghost",
        ),
    ] {
        out.markup("<button type=\"button\"");
        out.attribute("class", class);
        out.attribute("data-action", action);
        out.markup(">");
        out.text(&texts.text(key)?);
        out.markup("</button>");
    }
    out.markup("</div></div>");
    Ok(())
}

fn link_form(out: &mut HtmlWriter, texts: &RenderContext<'_>) -> Result<()> {
    out.markup("<div class=\"antilia-rich-text-menu antilia-rich-text-form\" role=\"dialog\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Link.text())?);
    out.markup(" hidden>");
    form_input(out, texts, "href", "antilia-rich-text-editor-link-address", "url")?;
    out.markup("<label class=\"antilia-rich-text-form-check\"><input type=\"checkbox\" class=\"antilia-rich-text-form-checkbox\" data-field=\"blank\">");
    out.text(&texts.text("antilia-rich-text-editor-link-new-tab")?);
    out.markup("</label>");
    form_end(
        out,
        texts,
        "antilia-rich-text-editor-link-invalid",
        "antilia-rich-text-editor-link-remove",
    )
}

fn image_form(out: &mut HtmlWriter, texts: &RenderContext<'_>) -> Result<()> {
    out.markup("<div class=\"antilia-rich-text-menu antilia-rich-text-form\" role=\"dialog\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Image.text())?);
    out.markup(" hidden>");
    form_input(out, texts, "src", "antilia-rich-text-editor-image-address", "url")?;
    form_input(out, texts, "alt", "antilia-rich-text-editor-image-text", "text")?;
    form_end(
        out,
        texts,
        "antilia-rich-text-editor-image-invalid",
        "antilia-rich-text-editor-image-remove",
    )
}

/// Writes a bar of tools: the toolbar, or the bubble menu.
fn bar(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    class: &str,
    label: &str,
    groups: &[Vec<RichTextTool>],
    options: &RichTextEditorOptions,
    popups: bool,
) -> Result<()> {
    out.markup("<div role=\"toolbar\"");
    out.attribute("class", class);
    out.attribute("aria-label", &texts.text(label)?);
    out.markup(" hidden>");
    for group in groups {
        out.markup("<div class=\"antilia-rich-text-group\" role=\"group\">");
        for each in group {
            tool(out, texts, *each, options, popups)?;
        }
        out.markup("</div>");
    }
    out.markup("</div>");
    Ok(())
}

impl<S, T, V> Component<S> for RichTextEditor<S, T, V>
where
    S: Send + Sync,
    T: Lens<S, Target = String>,
    V: Lens<S, Target = RichTextState>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let own = markup
            .element()
            .is_some_and(|element| markup.has_tag() && element.kind() != ElementKind::Void && element.name() == "div");
        let Some(id) = cx.markup_id(markup).filter(|_| own) else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("{}: a RichTextEditor needs a <div> of its own", markup.location()),
            ));
        };
        let options = (self.options)(state);
        let language = options.language.as_deref().map(checked_language).transpose()?;
        let editor = self.state.get(state).cloned().unwrap_or_default();
        let enabled = cx.is_enabled();
        let text = match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self.text.get(state).cloned().unwrap_or_default(),
        };
        let name = cx.field_name();
        let count = if options.count || options.limit.is_some() {
            let mut args = Args::new().with("characters", "{0}").with("words", "{1}");
            let key = match options.limit {
                Some(limit) => {
                    args.set("limit", limit);
                    "antilia-rich-text-editor-count-limit"
                }
                None => "antilia-rich-text-editor-count",
            };
            Some(cx.text_with(key, &args)?)
        } else {
            None
        };
        let task = if options.features.contains(&RichTextFeature::TaskList) {
            Some(cx.text_with("antilia-rich-text-editor-task", &Args::new().with("task", "{0}"))?)
        } else {
            None
        };
        let sent = Sent {
            features: options.features.iter().copied().collect(),
            colors: options.colors.iter().map(|color| color.class()).collect(),
            backgrounds: options.backgrounds.iter().map(|color| color.class()).collect(),
            other_sites: options.images_from_other_sites,
            heading_levels: options.levels(),
            limit: options.limit,
            count,
            task,
            read_only: options.read_only,
            disabled: !enabled,
            spellcheck: options.spellcheck,
            language,
            placeholder: self.placeholder.as_deref().map(|key| cx.text(key)).transpose()?,
            label: self.label.as_deref().map(|key| cx.text(key)).transpose()?,
            revision: editor.revision,
        };
        let json = serde_json::to_string(&sent)
            .map_err(|error| Error::internal("cannot write the options of a rich text editor", error))?;
        let state_json = serde_json::to_string(&SentState {
            anchor: editor.anchor,
            head: editor.head,
            top: editor.top,
            left: editor.left,
        })
        .map_err(|error| Error::internal("cannot write the state of a rich text editor", error))?;
        let writable = enabled && !options.read_only;
        let groups = if writable { options.groups() } else { Vec::new() };
        let bubble: Vec<RichTextTool> = if writable && options.bubble_menu {
            RichTextTool::BUBBLE
                .iter()
                .copied()
                .filter(|tool| options.has(*tool))
                .collect()
        } else {
            Vec::new()
        };
        // The toolbars and the edge it resizes by, which the options sent leave out, write the editor anew too.
        let drawn = format!("{json}{groups:?}{bubble:?}{:?}", options.resize);
        let mut toolbars = HtmlWriter::new();
        {
            let texts: &RenderContext<'_> = cx;
            if !groups.is_empty() {
                bar(
                    &mut toolbars,
                    texts,
                    "antilia-rich-text-toolbar",
                    "antilia-rich-text-editor-toolbar",
                    &groups,
                    &options,
                    true,
                )?;
            }
            if !bubble.is_empty() {
                bar(
                    &mut toolbars,
                    texts,
                    "antilia-rich-text-bubble",
                    "antilia-rich-text-editor-bubble",
                    &[bubble],
                    &options,
                    false,
                )?;
            }
        }
        let resize_label = options
            .resize
            .map(|_| cx.text("antilia-rich-text-editor-resize"))
            .transpose()?;
        cx.set_attribute(OPTIONS_ATTRIBUTE, &json);
        cx.set_attribute(STATE_ATTRIBUTE, &state_json);
        cx.set_attribute(bails::ajax::WIDGET_ATTRIBUTE, &crate::code_editor::version(&drawn));
        if options.read_only {
            cx.append_attribute("class", "antilia-rich-text-editor-readonly", " ");
        }
        if !enabled {
            cx.append_attribute("class", "antilia-rich-text-editor-disabled", " ");
        }
        if let (Some(axis), Some(label)) = (options.resize, &resize_label) {
            resizable::mark_resizable(cx, axis, self.width, self.height, editor.size, label);
        }
        if enabled {
            for event in [CHANGE_EVENT, FOCUS_EVENT, BLUR_EVENT, SAVE_EVENT] {
                let url = cx.event_url(event);
                cx.set_attribute(format!("{}{event}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
            }
        }
        let path = (cx.mode() == Mode::Development).then(|| cx.path().as_str().to_owned());
        cx.open_tag(markup);
        let out = cx.out();
        // Written by an HtmlWriter, which escaped every text and value.
        out.trusted(&TrustedHtml::trust(toolbars.into_string()));
        out.markup("<div class=\"antilia-rich-text-scroller\"><div class=\"antilia-rich-text-content\"></div></div>");
        if sent.count.is_some() {
            out.markup("<div class=\"antilia-rich-text-status\" aria-live=\"polite\" hidden></div>");
        }
        out.markup("<textarea class=\"antilia-rich-text-editor-loading\"");
        if let Some(path) = &path {
            // The tester finds the form control by its component's path.
            out.attribute("bails:path", path);
        }
        out.attribute("id", &format!("{id}-text"));
        out.attribute("name", &name);
        out.attribute("maxlength", &self.max_length.to_string());
        if let Some(label) = &sent.label {
            out.attribute("aria-label", label);
        }
        if let Some(language) = language {
            out.attribute("lang", language);
        }
        if let Some(spellcheck) = options.spellcheck {
            out.attribute("spellcheck", if spellcheck { "true" } else { "false" });
        }
        if !options.takes_text() {
            out.markup(" readonly");
        }
        if !enabled {
            out.markup(" disabled");
        }
        out.markup(">");
        // The browser drops a line break right after the start tag, so a text that starts with one gets another.
        if text.starts_with('\n') {
            out.markup("\n");
        }
        out.text(&text);
        out.markup("</textarea>");
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let handled = self.handle(event.name(), state, cx);
        Box::pin(std::future::ready(handled.map(|_| ())))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::RESIZABLE_JS.url());
        head.script(modules::RICH_TEXT_EDITOR_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::BUTTON_CSS,
            &assets::RESIZABLE_CSS,
            &assets::RICH_TEXT_EDITOR_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn type_name(&self) -> &'static str {
        "RichTextEditor"
    }
}

impl<S, T, V> Field<S> for RichTextEditor<S, T, V>
where
    S: Send + Sync,
    T: Lens<S, Target = String>,
    V: Lens<S, Target = RichTextState>,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let options = (self.options)(state);
        let result = if options.takes_text() {
            let html = input.first().map(String::as_str).unwrap_or_default();
            match self.clean_into(&options, html, state) {
                Taken::Refused(report) => Err(ValidationError::new(REJECTED_TEXT).with("names", report.to_string())),
                _ => Ok(()),
            }
        } else {
            Ok(())
        };
        Box::pin(std::future::ready(result))
    }

    fn max_length(&self) -> Option<usize> {
        Some(self.max_length)
    }
}

/// `language` when it is a tag of BCP 47 as a page writes one: ASCII letters, digits and `-`, a letter first, at
/// most 35.
fn checked_language(language: &str) -> Result<&str> {
    let valid = (2..=35).contains(&language.len())
        && language.starts_with(|first: char| first.is_ascii_alphabetic())
        && language
            .split('-')
            .all(|part| (1..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    if valid {
        Ok(language)
    } else {
        Err(Error::new(
            ErrorKind::Internal,
            format!("a rich text editor's language `{language}` is no tag of BCP 47"),
        ))
    }
}

impl<S, T, V> fmt::Debug for RichTextEditor<S, T, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RichTextEditor")
            .field("max_length", &self.max_length)
            .field("label", &self.label)
            .field("placeholder", &self.placeholder)
            .finish_non_exhaustive()
    }
}
