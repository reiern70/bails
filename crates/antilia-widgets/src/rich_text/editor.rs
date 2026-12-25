//! Advanced Widgets' rich text editor (#422): a form field whose value is HTML, drawn in the browser by Tiptap 3 on
//! ProseMirror, its toolbars rendered here, the HTML it sends cleaned by a sanitizer; a `<textarea>` without
//! JavaScript.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use bails::form::{Field, FormPart, ValidationError};
use bails::handle::Address;
use bails::markup::ElementKind;
use bails::multipart::{Files, Multipart, MultipartLimits};
use bails::{
    Answer, Arg, Args, Binding, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Lens,
    Markup, Mode, Named, PageContext, Params, Place, RenderContext, ResourceBody, ResourceContext, Result, TrustedHtml,
    UploadedFile,
};
use http::{Method, StatusCode};
use serde::{Deserialize, Serialize};

use super::extension::ToolKind;
use super::files::{Addresses, GoneFile, Grant, HEAD_BYTES, head_of};
use super::writing::{SentIssue, SentSuggestion};
use super::{
    CleaningReport, HtmlSanitizer, JsonSanitizer, MOST_PROOFREAD_CHARACTERS, MOST_PROOFREAD_TEXTS, MOST_SUGGEST_QUERY,
    MOST_SUGGESTIONS, MarkdownPolicy, MarkdownSanitizer, RichTextAttachmentFormat, RichTextBackground, RichTextColor,
    RichTextExtension, RichTextExtensionTool, RichTextFeature, RichTextFiles, RichTextFilesRemoved, RichTextFormat,
    RichTextImageDimensions, RichTextImageType, RichTextPolicy, RichTextProofreader, RichTextScan, RichTextScanner,
    RichTextSuggester, RichTextSuggestionInsert, RichTextUploadKind, RichTextUploads,
};
use crate::code_editor::MODIFIED_ATTRIBUTE;
use crate::editor_sends::SentSends;
use crate::resizable::{self, Bounds, RESIZE_EVENT};
use crate::{EditorSends, Look, Part, ResizableSize, ResizeAxis, assets, modules, scrollbar};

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

/// The most characters of the text selected the browser sends, which [`RichTextState::selected`] holds.
pub const MOST_SELECTED: usize = 1000;

/// The event the module sends once the editor left elements or event handlers of HTML pasted out, with `lost`: a
/// JSON object `{"elements": {"iframe": 2}, "attributes": {"onclick": 3}}`, at most 32 names of each, read into a
/// [`CleaningReport`] for [`RichTextEditor::on_paste_cleaned`].
pub const PASTE_CLEANED_EVENT: &str = "rich-text-paste-cleaned";

/// The most bytes of what a paste lost the browser sends.
const MOST_LOST: usize = 4096;

/// The event a feature of the page's own fires, [`RichTextEditor::on_extension_event`]: the name of its event, and
/// its value as JSON.
pub const EXTENSION_EVENT: &str = "rich-text-extension";

/// The most bytes of the JSON of the value of an event of the page's own.
pub const MOST_EXTENSION_VALUE: usize = 16 * 1024;

/// The text of the error of a text refused, with `names`, what the cleaning would take away.
pub const REJECTED_TEXT: &str = "antilia-rich-text-editor-rejected";

/// The event the module sends once images or files were uploaded, with `uploads`: a JSON array of what each upload's
/// answer granted, `{"grant": "…", "permanent": true, "dropped": false}`, those the user dropped before they went into
/// the text marked so, those to keep permanently too.
pub const UPLOADED_EVENT: &str = "rich-text-uploaded";

/// The resource the module posts an image to, as the file `file` of a `multipart/form-data` body.
const IMAGE_RESOURCE: &str = "image";

/// The resource the module posts a file to attach to.
const ATTACHMENT_RESOURCE: &str = "attachment";
/// The resource the module posts the texts to check to, `{"texts": ["…"], "language": "en"}`.
const PROOFREAD_RESOURCE: &str = "proofread";
/// The resource the module posts a query of a suggester to, `{"name": "people", "query": "ad"}`.
const SUGGEST_RESOURCE: &str = "suggest";
/// The most bytes of the body of a query of a suggester.
const SUGGEST_BODY: u64 = 4096;

/// The resource the module finds the images kept permanently at, by `GET` with the query `q`.
const STORED_RESOURCE: &str = "stored";

/// The name of the file in the body of an upload.
const UPLOAD_FILE: &str = "file";

/// How many uploads one event tells of at most.
const MOST_UPLOADS: usize = 64;

/// The longest search of the images kept permanently.
const MOST_QUERY: usize = 100;

/// What a body holds besides the file.
const HEADROOM: u64 = 16 * 1024;

/// The attribute the module finds an editor by, its options as JSON.
const OPTIONS_ATTRIBUTE: &str = "data-antilia-rich-text-editor";

/// The attribute of the state the editor starts with, as JSON.
const STATE_ATTRIBUTE: &str = "data-antilia-rich-text-state";

/// The attribute of the text last saved, while the text differs from it.
const SAVED_ATTRIBUTE: &str = "data-antilia-rich-text-saved";

/// The attribute of the addresses of the files attached to a text in Markdown, which keeps them as plain links, as a
/// JSON list.
const FILES_ATTRIBUTE: &str = "data-antilia-rich-text-files";

/// The attribute of the editor's key, by which [`RichTextEditorAt`] names it.
const KEY_ATTRIBUTE: &str = "data-antilia-rich-text-key";

/// The function of the module that takes the text last saved, which [`RichTextEditorAt::saved`] calls.
pub const SAVED_CALL: &str = "antilia-rich-text-editor-saved";

/// The editor's Trusted Types policy (#1096), through which the HTML it is given and the HTML pasted are parsed: a
/// page that [requires them](bails::headers::Csp::trusted_types) lets it through with
/// `.allow(Directive::TrustedTypes, RICH_TEXT_TRUSTED_TYPES)`.
pub const RICH_TEXT_TRUSTED_TYPES: &str = "antilia-rich-text";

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
    /// The image selected, or one to insert, in a form: its address and its text, and with a
    /// [store](RichTextEditor::files), the images to upload.
    Image,
    /// The images of the text in a list, each selected or deleted from there.
    Images,
    /// An image kept permanently, found by its name, to insert.
    StoredImage,
    /// Files to attach, uploaded into the [store](RichTextEditor::files) and inserted as links.
    Attachment,
    /// The files attached to the text in a list, each selected or deleted from there.
    Attachments,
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
    /// The tool of this name of a [feature of the page's own](super::RichTextExtension).
    Own(&'static str),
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
        &[
            Self::Table,
            Self::Image,
            Self::StoredImage,
            Self::Images,
            Self::Attachment,
            Self::Attachments,
        ],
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
        Self::Superscript,
        Self::Subscript,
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
            Self::Images => "images",
            Self::StoredImage => "storedImage",
            Self::Attachment => "attachment",
            Self::Attachments => "attachments",
            Self::AlignLeft => "alignLeft",
            Self::AlignCenter => "alignCenter",
            Self::AlignRight => "alignRight",
            Self::AlignJustify => "alignJustify",
            Self::ClearFormatting => "clearFormatting",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::Own(name) => name,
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
            Self::Image | Self::Images | Self::StoredImage => RichTextFeature::Image,
            Self::Attachment | Self::Attachments => RichTextFeature::Attachment,
            Self::AlignLeft | Self::AlignCenter | Self::AlignRight | Self::AlignJustify => RichTextFeature::TextAlign,
            Self::ClearFormatting | Self::Undo | Self::Redo | Self::Own(_) => return None,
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
            Self::Images => "antilia-rich-text-editor-tool-images",
            Self::StoredImage => "antilia-rich-text-editor-tool-stored-image",
            Self::Attachment => "antilia-rich-text-editor-tool-attachment",
            Self::Attachments => "antilia-rich-text-editor-tool-attachments",
            Self::AlignLeft => "antilia-rich-text-editor-tool-align-left",
            Self::AlignCenter => "antilia-rich-text-editor-tool-align-center",
            Self::AlignRight => "antilia-rich-text-editor-tool-align-right",
            Self::AlignJustify => "antilia-rich-text-editor-tool-align-justify",
            Self::ClearFormatting => "antilia-rich-text-editor-tool-clear-formatting",
            Self::Undo => "antilia-rich-text-editor-tool-undo",
            Self::Redo => "antilia-rich-text-editor-tool-redo",
            Self::Own(name) => name,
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
            Self::Images => {
                r#"<path d="M8 3h11a2 2 0 0 1 2 2v9M4 7h11a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2zM17 16l-4-4-8 8"/><circle cx="6.5" cy="11" r="1.4"/>"#
            }
            Self::StoredImage => {
                r#"<path d="M3 6c0-1.7 4-3 9-3s9 1.3 9 3-4 3-9 3-9-1.3-9-3zM3 6v12c0 1.7 4 3 9 3M21 6v5M14 15h7v6h-7zM14 19l2-2 2 2 1.5-1.5L21 19"/>"#
            }
            Self::Attachment => {
                r#"<path d="m20 11.5-8.2 8.2a5.3 5.3 0 0 1-7.5-7.5l8.5-8.5a3.5 3.5 0 0 1 5 5l-8.5 8.5a1.8 1.8 0 0 1-2.5-2.5L14.5 7"/>"#
            }
            Self::Attachments => {
                r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M9 13h6M9 17h6"/>"#
            }
            Self::AlignLeft => r#"<path d="M4 6h16M4 10h10M4 14h16M4 18h10"/>"#,
            Self::AlignCenter => r#"<path d="M4 6h16M7 10h10M4 14h16M7 18h10"/>"#,
            Self::AlignRight => r#"<path d="M4 6h16M10 10h10M4 14h16M10 18h10"/>"#,
            Self::AlignJustify => r#"<path d="M4 6h16M4 10h16M4 14h16M4 18h16"/>"#,
            Self::ClearFormatting => r#"<path d="M5 6V5h12v1M11 5 8 19M6 19h5M15 14l5 5M20 14l-5 5"/>"#,
            Self::Undo => r#"<path d="M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>"#,
            Self::Redo => r#"<path d="m15 14 5-5-5-5M20 9H9.5a5.5 5.5 0 0 0 0 11H13"/>"#,
            Self::Own(_) => "",
        }
    }

    /// Whether it opens a menu, or a form, of its own.
    fn has_popup(self) -> bool {
        matches!(
            self,
            Self::Heading
                | Self::TextColor
                | Self::TextBackground
                | Self::Link
                | Self::Table
                | Self::Image
                | Self::Images
                | Self::StoredImage
                | Self::Attachment
                | Self::Attachments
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
    /// How the text is kept: HTML by default, Markdown, which leaves out the features it has no syntax for, or the
    /// editor's document as JSON.
    pub format: RichTextFormat,
    /// What the text may hold; every feature but mentions and attachments by default.
    pub features: BTreeSet<RichTextFeature>,
    /// The palette of the colors of the text, 64 at most; all the built-in ones by default.
    pub colors: Vec<RichTextColor>,
    /// The palette of the colors behind the text, 64 at most; all the built-in ones by default.
    pub backgrounds: Vec<RichTextBackground>,
    /// Whether images load from other sites; no by default.
    pub images_from_other_sites: bool,
    /// The tools of the toolbar, in groups, those the editor has the features of; none for no toolbar.
    pub toolbar: Vec<Vec<RichTextTool>>,
    /// Whether a menu of the formats of a line shows over a selection; no by default.
    pub bubble_menu: bool,
    /// The levels of the headings, from 1 to 6; 1 to 4 by default.
    pub heading_levels: Vec<u8>,
    /// Whether the blocks of code show in the colors of their language, those of the code editor, for the languages
    /// of [`HIGHLIGHTED_LANGUAGES`](super::HIGHLIGHTED_LANGUAGES); no by default. The HTML stays plain: the colors
    /// are the editor's, and a [`RichTextView`](super::RichTextView) [highlighted](super::RichTextView::highlighted).
    ///
    /// A script of the page may highlight languages itself, as `window.antiliaRichTextHighlighter`, a function
    /// `(text, language)` answering a list of `{ from, to, classes }`, or null for those left to the editor; it
    /// dispatches `antilia-rich-text-extensions` on the document once it is set, or knows another language. A text the
    /// server shows with [`RichTextView`](super::RichTextView) keeps the editor's colors.
    pub highlight_code: bool,
    /// The languages of the blocks of code the menu of the tool code block offers, by the names their class holds,
    /// `language-java`: empty for no menu, the tool then making a block without a language; `None` for those
    /// highlighted while [`highlight_code`](Self::highlight_code), else none, as by default.
    pub code_languages: Option<Vec<String>>,
    /// The features of the page's own: what they write, which the policy keeps, and their tools, at the end of the
    /// toolbar unless it [names them](RichTextTool::Own); none by default. An editor of Markdown has those told
    /// [so](RichTextExtension::in_markdown).
    pub extensions: Vec<RichTextExtension>,
    /// The most characters of the text, as the user reads it; none by default.
    pub limit: Option<u32>,
    /// Whether the characters and the words are counted below the text; no by default.
    pub count: bool,
    /// Whether the editor tells the user what a paste lost, in a polite line under its toolbar, until the text
    /// changes again; no by default. The server hears of it either way, with
    /// [`on_paste_cleaned`](RichTextEditor::on_paste_cleaned).
    pub paste_notice: bool,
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
    /// What the user uploads, with a [store](RichTextEditor::files): its limits, and when what is taken out of the
    /// text is deleted.
    pub uploads: RichTextUploadOptions,
    /// What makes the editor send its state, and after how long.
    pub sends: EditorSends,
}

/// When the images and the files the user took out of a text are deleted: those they uploaded, and those of the text
/// saved before the store says they [may delete](super::RichTextImageStore::may_delete).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RichTextDeletion {
    /// As soon as the server hears of the text without them.
    AtOnce,
    /// Once the text is saved, [`RichTextFiles::saved`]: those put back before stay.
    #[default]
    OnSave,
}

/// What the user of an editor uploads into its [store](RichTextEditor::files), each checked by the browser before it
/// is sent and by the server again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextUploadOptions {
    /// The largest image, in bytes; 5 MB by default.
    pub image_max_size: u64,
    /// The types of the images, as their bytes say, in the order the messages name them; all the built-in ones by default.
    pub image_types: Vec<RichTextImageType>,
    /// The widest and the highest image, read from its header without decoding it, since a file of a few kilobytes
    /// may hold a picture of many millions of pixels; none by default.
    pub image_max_dimensions: Option<RichTextImageDimensions>,
    /// How many images one drop, choice or paste takes, the first ones; no limit by default. The browser's alone:
    /// each image is a request of its own, which the server checks as any other.
    pub image_max_count: Option<u32>,
    /// Whether the form of the image has a button opening a dialog to upload images in, which lists them as they
    /// upload and lets the user take them out before they go into the text; else, by default, a zone in the form
    /// itself, each image going into the text once uploaded.
    pub image_dialog: bool,
    /// Whether the browser offers to scale down the pictures larger than the dimensions, each by a box to tick,
    /// rather than refusing them; no by default. An animated GIF loses its animation.
    pub image_scaling: bool,
    /// Whether the user keeps images permanently, by a box to tick, and inserts those kept with the tool
    /// [`StoredImage`](RichTextTool::StoredImage); no by default. The store must keep them.
    pub permanent_images: bool,
    /// When the images taken out of the text are deleted.
    pub image_deletion: RichTextDeletion,
    /// The largest file attached, in bytes; 10 MB by default.
    pub attachment_max_size: u64,
    /// The formats of the files attached, in the order the messages name them; all the built-in ones by default.
    pub attachment_formats: Vec<RichTextAttachmentFormat>,
    /// How many files one drop or choice takes; no limit by default.
    pub attachment_max_count: Option<u32>,
    /// Whether the form of the files has a button opening a dialog to upload them in; no by default.
    pub attachment_dialog: bool,
    /// When the files taken out of the text are deleted; as the images by default.
    pub attachment_deletion: Option<RichTextDeletion>,
    /// What scans each image and file once checked, before its store keeps it; none by default.
    pub scanner: Option<RichTextScanner>,
}

impl Default for RichTextUploadOptions {
    fn default() -> Self {
        Self {
            image_max_size: 5 * 1024 * 1024,
            image_types: RichTextImageType::ALL.to_vec(),
            image_max_dimensions: None,
            image_max_count: None,
            image_dialog: false,
            image_scaling: false,
            permanent_images: false,
            image_deletion: RichTextDeletion::OnSave,
            attachment_max_size: 10 * 1024 * 1024,
            attachment_formats: RichTextAttachmentFormat::ALL.to_vec(),
            attachment_max_count: None,
            attachment_dialog: false,
            attachment_deletion: None,
            scanner: None,
        }
    }
}

impl RichTextUploadOptions {
    /// The largest image or file.
    fn most(&self) -> u64 {
        self.image_max_size.max(self.attachment_max_size)
    }

    fn attachments_deleted(&self) -> RichTextDeletion {
        self.attachment_deletion.unwrap_or(self.image_deletion)
    }
}

impl Default for RichTextEditorOptions {
    fn default() -> Self {
        Self {
            format: RichTextFormat::Html,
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
            highlight_code: false,
            code_languages: None,
            extensions: Vec::new(),
            limit: None,
            count: false,
            paste_notice: false,
            read_only: false,
            spellcheck: None,
            language: None,
            resize: Some(ResizeAxis::Vertical),
            cleaning: RichTextCleaning::Silent,
            uploads: RichTextUploadOptions::default(),
            sends: EditorSends::default(),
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
            .extensions(self.own().cloned())
    }

    /// The features of the page's own the editor has.
    fn own(&self) -> impl Iterator<Item = &RichTextExtension> {
        self.extensions
            .iter()
            .filter(|extension| self.format != RichTextFormat::Markdown || extension.is_in_markdown())
    }

    /// The tool `name` of the features of the page's own, the first of that name.
    fn own_tool(&self, name: &str) -> Option<&RichTextExtensionTool> {
        self.own()
            .flat_map(RichTextExtension::tools)
            .find(|tool| tool.name == name)
    }

    /// Whether a feature of the page's own replaces the built-in `feature`, having its name.
    fn replaces(&self, feature: RichTextFeature) -> bool {
        self.own()
            .any(|extension| serde_json::to_value(feature).is_ok_and(|name| name == extension.name()))
    }

    /// The policy that cleans the Markdown of an editor of these options.
    pub fn markdown_policy(&self) -> MarkdownPolicy {
        MarkdownPolicy::new().images_from_other_sites(self.images_from_other_sites)
    }

    /// Whether the text holds `feature`: one of the features, which its format writes.
    pub fn holds(&self, feature: RichTextFeature) -> bool {
        self.features.contains(&feature) && (self.format != RichTextFormat::Markdown || feature.in_markdown())
    }

    /// Whether the editor has the tool: one of the page's own, or its feature, not replaced, and the palette of a tool
    /// of colors.
    fn has(&self, tool: RichTextTool) -> bool {
        if self.own_tool(tool.name()).is_some() {
            return true;
        }
        if matches!(tool, RichTextTool::Own(_)) || tool.feature().is_some_and(|feature| self.replaces(feature)) {
            return false;
        }
        let palette = match tool {
            RichTextTool::TextColor => !self.colors.is_empty(),
            RichTextTool::TextBackground => !self.backgrounds.is_empty(),
            RichTextTool::Heading => self.heading_levels.iter().any(|level| (1..=6).contains(level)),
            _ => true,
        };
        palette && tool.feature().is_none_or(|feature| self.holds(feature))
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

    /// The languages of the menu of the tool code block, each once, in order.
    fn languages(&self) -> Vec<&str> {
        let mut languages: Vec<&str> = match &self.code_languages {
            Some(languages) => languages
                .iter()
                .map(|language| language.trim())
                .filter(|language| super::language_class(&format!("language-{language}")))
                .collect(),
            None if self.highlight_code => super::HIGHLIGHTED_LANGUAGES.to_vec(),
            None => Vec::new(),
        };
        let mut seen = BTreeSet::new();
        languages.retain(|language| seen.insert(*language));
        languages
    }

    /// The names of the languages of code whose name is not the language itself, `None` when none is offered.
    fn code_names(&self) -> Option<BTreeMap<&str, &str>> {
        let offered = self.holds(RichTextFeature::CodeBlock) && !self.languages().is_empty();
        offered.then(|| {
            super::HIGHLIGHTED_LANGUAGES
                .iter()
                .map(|language| (*language, language_name(language)))
                .collect()
        })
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
    /// The text selected, its blocks joined by a space, at most [`MOST_SELECTED`] characters; empty for none.
    #[serde(default)]
    pub selected: String,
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
    /// The images and the files of the text the server may delete.
    #[serde(default)]
    pub uploads: RichTextUploads,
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
        self.selected.clear();
        self.top = 0;
        self.left = 0;
        self.cleaned = CleaningReport::default();
        self.uploads.forget();
        self.revision = self.revision.wrapping_add(1);
    }
}

/// The options as the module reads them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sent<'a> {
    #[serde(skip_serializing_if = "is_html")]
    format: RichTextFormat,
    features: Vec<RichTextFeature>,
    colors: Vec<&'static str>,
    backgrounds: Vec<&'static str>,
    other_sites: bool,
    heading_levels: Vec<u8>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    highlight: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    code_names: Option<BTreeMap<&'a str, &'a str>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extensions: Vec<&'static str>,
    #[serde(rename = "extensionOptions", skip_serializing_if = "BTreeMap::is_empty")]
    extension_options: BTreeMap<&'static str, &'a serde_json::Value>,
    limit: Option<u32>,
    count: Option<SentCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paste_notice: Option<SentPasteNotice>,
    task: Option<String>,
    read_only: bool,
    disabled: bool,
    spellcheck: Option<bool>,
    language: Option<&'a str>,
    placeholder: Option<String>,
    label: Option<String>,
    revision: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    images: Option<SentImages>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attachments: Option<SentAttachments>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    proofread: bool,
    #[serde(rename = "proofreadLimits", skip_serializing_if = "Option::is_none")]
    proofread_limits: Option<ProofreadLimits>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    suggesters: Vec<SentSuggester<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sends: Option<SentSends>,
    /// The classes the look adds to Antilia's, by the name of their part, for the parts the module writes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    classes: BTreeMap<&'static str, String>,
}

/// What the count under the text says, `{0}` in the place of the number, as the module reads it.
#[derive(Serialize)]
struct SentCount {
    characters: String,
    character: String,
    words: String,
    word: String,
}

/// What the line of a paste's loss says, as the module reads it.
#[derive(Serialize)]
struct SentPasteNotice {
    /// The line, `{0}` in the place of what was lost.
    line: String,
    scripts: String,
    embedded: String,
    forms: String,
    images: String,
    tables: String,
    links: String,
    formatting: String,
}

/// The most texts, and characters of them in all, checked in a request, as the module reads them.
#[derive(Clone, Copy, Serialize)]
struct ProofreadLimits {
    texts: usize,
    characters: usize,
}

impl ProofreadLimits {
    /// The most bytes of the body of a request: every character of the most escaped in JSON.
    fn body(self) -> u64 {
        let characters = self.texts.saturating_mul(4).saturating_add(self.characters);
        u64::try_from(characters)
            .unwrap_or(u64::MAX)
            .saturating_mul(12)
            .saturating_add(1024)
    }
}

/// A suggester as the module reads it.
#[derive(Serialize)]
struct SentSuggester<'a> {
    name: &'a str,
    #[serde(rename = "char", skip_serializing_if = "Option::is_none")]
    trigger: Option<char>,
    insert: RichTextSuggestionInsert,
}

fn is_html(format: &RichTextFormat) -> bool {
    *format == RichTextFormat::Html
}

/// The limits of the images uploaded, as the module reads them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SentImages {
    max_size: u64,
    max_size_text: String,
    types: Vec<&'static str>,
    /// The extensions of the types of the application's own, whose bytes the server alone tells.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    own: Vec<&'static str>,
    names: String,
    max_width: Option<u32>,
    max_height: Option<u32>,
    max_count: Option<u32>,
    dialog: bool,
    scaling: bool,
    permanent: bool,
}

/// The limits of the files attached, as the module reads them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SentAttachments {
    max_size: u64,
    max_size_text: String,
    formats: Vec<SentFormat>,
    names: String,
    max_count: Option<u32>,
    dialog: bool,
}

/// A format of the files attached, as the module tells it by a file's type or the extension of its name.
#[derive(Serialize)]
struct SentFormat {
    extension: &'static str,
    mime: &'static str,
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
type RemovedHandler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>, &RichTextFilesRemoved) + Send + Sync>;
type ExtensionHandler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>, &serde_json::Value) + Send + Sync>;
type Options<S> = Arc<dyn Fn(&S) -> RichTextEditorOptions + Send + Sync>;
type Saved<S> = Arc<dyn Fn(&S) -> Option<String> + Send + Sync>;
type Proofreader<S> = Arc<dyn Fn(&S) -> Option<Arc<dyn RichTextProofreader>> + Send + Sync>;

/// The images and the files a change took out of a text, and whether each kind was deleted at once.
#[derive(Debug, Default)]
struct Gone {
    images: Vec<GoneFile>,
    attachments: Vec<GoneFile>,
    images_deleted: bool,
    attachments_deleted: bool,
}

fn may_upload(files: &RichTextFiles, cx: &PageContext<'_>) -> Result<()> {
    if files.may_upload(cx) {
        Ok(())
    } else {
        Err(Error::new(
            ErrorKind::Forbidden,
            "the user may not upload into the rich text editor",
        ))
    }
}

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
pub struct RichTextEditor<S, T, V, K = Place> {
    text: T,
    state: V,
    options: Options<S>,
    sanitizer: Option<Arc<dyn HtmlSanitizer>>,
    markdown_sanitizer: Option<Arc<dyn MarkdownSanitizer>>,
    json_sanitizer: Option<Arc<dyn JsonSanitizer>>,
    max_length: usize,
    label: Option<Cow<'static, str>>,
    placeholder: Option<Cow<'static, str>>,
    width: Bounds,
    height: Bounds,
    on_change: Option<Handler<S>>,
    on_focus: Option<Handler<S>>,
    on_blur: Option<Handler<S>>,
    on_save: Option<Handler<S>>,
    saved: Option<Saved<S>>,
    on_cleaned: Option<CleanedHandler<S>>,
    on_paste_cleaned: Option<CleanedHandler<S>>,
    on_extension_events: BTreeMap<&'static str, ExtensionHandler<S>>,
    files: Option<RichTextFiles>,
    on_removed: Option<RemovedHandler<S>>,
    upload_limit: u64,
    proofreader: Option<Proofreader<S>>,
    proofread_limits: ProofreadLimits,
    suggesters: Vec<RichTextSuggester>,
    _kind: PhantomData<fn() -> K>,
}

impl<S, T, V, K> RichTextEditor<S, T, V, K>
where
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = RichTextState>,
{
    /// An editor of the HTML where `text` reaches, its state where `state` does, with the default options.
    pub fn new(text: T, state: V) -> Self {
        Self {
            text,
            state,
            options: Arc::new(|_| RichTextEditorOptions::default()),
            sanitizer: None,
            markdown_sanitizer: None,
            json_sanitizer: None,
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
            saved: None,
            on_cleaned: None,
            on_paste_cleaned: None,
            on_extension_events: BTreeMap::new(),
            files: None,
            on_removed: None,
            upload_limit: RichTextUploadOptions::default().most(),
            proofreader: None,
            proofread_limits: ProofreadLimits {
                texts: MOST_PROOFREAD_TEXTS,
                characters: MOST_PROOFREAD_CHARACTERS,
            },
            suggesters: Vec::new(),
            _kind: PhantomData,
        }
    }
}

impl<S, T, V, K> RichTextEditor<S, T, V, K> {
    /// The same editor, with `options`.
    pub fn options(mut self, options: RichTextEditorOptions) -> Self {
        self.upload_limit = options.uploads.most();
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

    /// The same editor, whose Markdown `sanitizer` cleans, in place of the
    /// [policy](RichTextEditorOptions::markdown_policy) of its options.
    pub fn markdown_sanitizer(mut self, sanitizer: impl MarkdownSanitizer + 'static) -> Self {
        self.markdown_sanitizer = Some(Arc::new(sanitizer));
        self
    }

    /// The same editor, whose JSON `sanitizer` cleans, in place of the [policy](RichTextEditorOptions::policy) of its
    /// options.
    pub fn json_sanitizer(mut self, sanitizer: impl JsonSanitizer + 'static) -> Self {
        self.json_sanitizer = Some(Arc::new(sanitizer));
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

    /// The same editor, whose changes not saved are told against the text where `saved` reaches, not the one the page
    /// was written with: as `data-modified` on its element, which the [`Tabs`](crate::Tabs) and the
    /// [`Desktop`](crate::Desktop) around it read. Dropped, the changes give way to that text. The handler that saves
    /// tells the browser with [`RichTextEditorAt::saved`].
    pub fn saved<L>(mut self, saved: L) -> Self
    where
        L: Lens<S, Target = String> + Send + Sync + 'static,
    {
        self.saved = Some(Arc::new(move |state| saved.get(state).cloned()));
        self
    }

    /// The same editor, whose user uploads images into the store of `files`, and attaches files into its store of
    /// files, as its [options](RichTextUploadOptions) say: within their limits, and those taken out of the text deleted
    /// at once or once [saved](RichTextFiles::saved). Without, an image is an address the user gives.
    pub fn files(mut self, files: RichTextFiles) -> Self {
        self.files = Some(files);
        self
    }

    /// Runs `handler` with the images, or the files attached, the user took out of the text or dropped before they went
    /// into it, before the event's own handler; the page hears of them too, by the [`RichTextFilesRemoved`] announced.
    pub fn on_removed(
        mut self,
        handler: impl Fn(&mut S, &mut EventContext<'_>, &RichTextFilesRemoved) + Send + Sync + 'static,
    ) -> Self {
        self.on_removed = Some(Arc::new(handler));
        self
    }

    /// The same editor, whose uploads may be of up to `bytes`, the largest image or file its
    /// [options](Self::options_with) take: a request larger is refused before they are read. As those of
    /// [`options`](Self::options), of the default options otherwise.
    pub fn upload_limit(mut self, bytes: u64) -> Self {
        self.upload_limit = bytes;
        self
    }

    fn most_upload(&self) -> u64 {
        self.upload_limit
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

    /// Runs `handler` with what the editor left out of HTML the user pasted, when it left anything out: the
    /// elements, the images and the links none of its features keeps, and the event handlers, not the wrappers and
    /// the styles of a word processor. The server cleans the text again as it hears it.
    pub fn on_paste_cleaned(
        mut self,
        handler: impl Fn(&mut S, &mut EventContext<'_>, &CleaningReport) + Send + Sync + 'static,
    ) -> Self {
        self.on_paste_cleaned = Some(Arc::new(handler));
        self
    }

    /// Runs `handler` with the value a script of the page's own sends as the event `name`, through the `send(name,
    /// value)` of a [feature of the page's own](super::RichTextExtension): JSON of at most [`MOST_EXTENSION_VALUE`]
    /// bytes, which the handler reads as anything a user sends. An event of another name is refused.
    ///
    /// # Panics
    ///
    /// When `name` is not a letter, then letters, digits, `-` and `:`, 40 at most.
    pub fn on_extension_event(
        mut self,
        name: &'static str,
        handler: impl Fn(&mut S, &mut EventContext<'_>, &serde_json::Value) + Send + Sync + 'static,
    ) -> Self {
        assert!(
            extension_event_name(name),
            "the name of an event of the page's own is a letter, then letters, digits, `-` and `:`, 40 at most: {name:?}"
        );
        self.on_extension_events.insert(name, Arc::new(handler));
        self
    }

    /// The same editor, whose text `proofreader` checks as the user writes, the issues it finds underlined, offering
    /// their replacements: the browser posts the blocks that changed to the editor's resource, at most
    /// [`MOST_PROOFREAD_TEXTS`] of [`MOST_PROOFREAD_CHARACTERS`] in all, or as many as
    /// [`most_proofread_texts`](Self::most_proofread_texts) and
    /// [`most_proofread_characters`](Self::most_proofread_characters) say, with the text's language. Not while the
    /// editor is read only or disabled.
    pub fn proofreader(self, proofreader: impl RichTextProofreader) -> Self {
        let proofreader: Arc<dyn RichTextProofreader> = Arc::new(proofreader);
        self.proofreader_with(move |_| Some(Arc::clone(&proofreader)))
    }

    /// The same editor, whose text the proofreader `proofreader` gives for the page's state checks, if any.
    pub fn proofreader_with(
        mut self,
        proofreader: impl Fn(&S) -> Option<Arc<dyn RichTextProofreader>> + Send + Sync + 'static,
    ) -> Self {
        self.proofreader = Some(Arc::new(proofreader));
        self
    }

    /// The same editor, whose proofreader is asked about at most `texts` blocks in a request.
    ///
    /// # Panics
    ///
    /// For none.
    pub fn most_proofread_texts(mut self, texts: usize) -> Self {
        assert!(texts > 0, "a proofreader is asked about one text at least");
        self.proofread_limits.texts = texts;
        self
    }

    /// The same editor, whose proofreader is asked about at most `characters` in a request, those of its blocks in
    /// all: a longer block is not checked.
    ///
    /// # Panics
    ///
    /// For none.
    pub fn most_proofread_characters(mut self, characters: usize) -> Self {
        assert!(characters > 0, "a proofreader is asked about one character at least");
        self.proofread_limits.characters = characters;
        self
    }

    /// The same editor, offering the items of `suggester` as the user types its character, or on Ctrl+Space for a
    /// suggester of completions: the browser posts the query, at most [`MOST_SUGGEST_QUERY`] characters, and shows at most
    /// [`MOST_SUGGESTIONS`] items. Not while the editor is read only or disabled.
    ///
    /// # Panics
    ///
    /// For a suggester named as one the editor has already.
    pub fn suggester(mut self, suggester: RichTextSuggester) -> Self {
        assert!(
            self.suggesters.iter().all(|each| each.name() != suggester.name()),
            "a rich text editor has a suggester named `{}` already",
            suggester.name()
        );
        self.suggesters.push(suggester);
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

/// What a paste lost, as the browser tells it.
fn lost(cx: &EventContext<'_>) -> Result<CleaningReport> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Lost {
        elements: std::collections::BTreeMap<String, u32>,
        attributes: std::collections::BTreeMap<String, u32>,
    }
    let sent = cx.param::<String>("lost")?.unwrap_or_default();
    if sent.len() > MOST_LOST {
        return Err(bad("a rich text editor tells less of a paste"));
    }
    let told: Lost = serde_json::from_str(&sent).map_err(|_| bad("a rich text editor tells what a paste lost"))?;
    let name = |name: &str| {
        let mut chars = name.chars();
        name.len() <= 40
            && chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '.' | '_' | '-'))
    };
    if told.elements.len() > 32
        || told.attributes.len() > 32
        || !told
            .elements
            .keys()
            .chain(told.attributes.keys())
            .all(|each| name(each))
        || told
            .elements
            .values()
            .chain(told.attributes.values())
            .any(|times| *times == 0)
    {
        return Err(bad(
            "a rich text editor tells a paste's loss by at most 32 names of each kind",
        ));
    }
    let mut report = CleaningReport::default();
    for (element, times) in &told.elements {
        report.add_elements(element, *times);
    }
    for (attribute, times) in &told.attributes {
        report.add_attributes(attribute, *times);
    }
    Ok(report)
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

impl<S, T, V, K> RichTextEditor<S, T, V, K>
where
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = RichTextState>,
{
    /// Cleans `text`, HTML, Markdown or JSON, and puts it, as the cleaning says, into the page state, and what the cleaning
    /// took away into the editor's state.
    fn clean_into(&self, options: &RichTextEditorOptions, text: &str, state: &mut S) -> Taken {
        let (clean, report) = match (options.format, &self.sanitizer, &self.markdown_sanitizer) {
            (RichTextFormat::Html, sanitizer, _) => {
                let cleaned = match sanitizer {
                    Some(sanitizer) => sanitizer.clean(text),
                    None => options.policy().clean(text),
                };
                (cleaned.html.into_string(), cleaned.report)
            }
            (RichTextFormat::Markdown, _, sanitizer) => {
                let cleaned = match sanitizer {
                    Some(sanitizer) => sanitizer.clean(text),
                    None => options.markdown_policy().clean(text),
                };
                (cleaned.markdown, cleaned.report)
            }
            (RichTextFormat::Json, _, _) => {
                let cleaned = match &self.json_sanitizer {
                    Some(sanitizer) => sanitizer.clean(text),
                    None => options.policy().clean_json(text),
                };
                (cleaned.json, cleaned.report)
            }
        };
        let taken = match options.cleaning {
            RichTextCleaning::Silent => Taken::Kept,
            _ if report.is_empty() => Taken::Kept,
            RichTextCleaning::Report => Taken::Cleaned(report.clone()),
            RichTextCleaning::Reject => Taken::Refused(report.clone()),
        };
        if !matches!(taken, Taken::Refused(_)) {
            self.text.write(state, clean);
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
        let mut gone = Gone::default();
        if let Some(text) = cx.param::<String>("text")? {
            if text.chars().count() > self.max_length {
                return Err(bad(format!(
                    "a rich text editor takes at most {} characters",
                    self.max_length
                )));
            }
            if options.takes_text() {
                let before = self
                    .files
                    .as_ref()
                    .map(|_| self.addresses(&options, state).unwrap_or_default());
                taken = self.clean_into(&options, &text, state);
                if let Some(before) = before
                    && !matches!(taken, Taken::Refused(_))
                {
                    gone = self.changed(&options, &before, state, &cx.page_context());
                }
            }
        }
        let anchor = number(cx, "anchor")?;
        let head = number(cx, "head")?;
        let selected = cx.param::<String>("selected")?.unwrap_or_default();
        if selected.chars().count() > MOST_SELECTED || selected.chars().any(char::is_control) {
            return Err(bad(format!(
                "a rich text editor sends at most {MOST_SELECTED} characters selected"
            )));
        }
        let top = number(cx, "top")?;
        let left = number(cx, "left")?;
        let editor = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the rich text editor is not there"))?;
        editor.anchor = anchor;
        editor.head = head;
        editor.selected = if anchor == head { String::new() } else { selected };
        editor.top = top;
        editor.left = left;
        cx.keep_page();
        self.removed(state, cx, gone);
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

    /// The addresses in the text, if there is one.
    fn addresses(&self, options: &RichTextEditorOptions, state: &S) -> Option<Addresses> {
        self.text.read(state, |text| Addresses::of(text, options.format))
    }

    /// The addresses of the files attached to `texts`, in Markdown, among those of their links.
    fn attached(&self, options: &RichTextEditorOptions, editor: &RichTextState, texts: &[&str]) -> BTreeSet<String> {
        let Some(files) = self.files.as_ref().filter(|files| {
            options.format == RichTextFormat::Markdown
                && options.holds(RichTextFeature::Attachment)
                && files.attachment_store().is_some()
        }) else {
            return BTreeSet::new();
        };
        texts
            .iter()
            .flat_map(|text| Addresses::of(text, options.format).attachments)
            .filter(|url| editor.uploads.attachments.uploaded.contains(url) || files.is_attachment(url))
            .collect()
    }

    /// Takes in what a change of the text took out of it and put back: deletes at once what goes at once, when the user
    /// may; answers what it took out.
    fn changed(
        &self,
        options: &RichTextEditorOptions,
        before: &Addresses,
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> Gone {
        let Some((files, after)) = self.files.as_ref().zip(self.addresses(options, state)) else {
            return Gone::default();
        };
        let Some(editor) = self.state.get_mut(state) else {
            return Gone::default();
        };
        let at_once = |deletion| deletion == RichTextDeletion::AtOnce && files.may_upload(cx);
        let images_deleted = at_once(options.uploads.image_deletion);
        let attachments_deleted = at_once(options.uploads.attachments_deleted());
        let uploads = &mut editor.uploads;
        uploads.format = options.format;
        uploads.see(before);
        let gone = Gone {
            images: uploads.images.changed(&before.images, &after.images, images_deleted),
            attachments: uploads
                .attachments
                .changed(&before.attachments, &after.attachments, attachments_deleted),
            images_deleted,
            attachments_deleted,
        };
        if images_deleted {
            files.delete_images(&gone.images);
        }
        if attachments_deleted {
            files.delete_attachments(&gone.attachments);
        }
        gone
    }

    /// Tells the application of what the user took out.
    fn removed(&self, state: &mut S, cx: &mut EventContext<'_>, gone: Gone) {
        for (files, attachments, deleted) in [
            (gone.images, false, gone.images_deleted),
            (gone.attachments, true, gone.attachments_deleted),
        ] {
            if files.is_empty() {
                continue;
            }
            let removed = RichTextFilesRemoved {
                editor: cx.path().clone(),
                urls: files.into_iter().map(|file| file.url).collect(),
                attachments,
                deleted,
            };
            if let Some(handler) = &self.on_removed {
                handler(state, cx, &removed);
            }
            cx.announce(removed);
        }
    }

    /// Takes in the uploads an event tells of, each by what its answer granted.
    fn uploaded(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        #[derive(Deserialize)]
        struct Told {
            grant: String,
            #[serde(default)]
            permanent: bool,
            #[serde(default)]
            dropped: bool,
        }
        cx.keep_page();
        let files = self
            .files
            .as_ref()
            .ok_or_else(|| bad("a rich text editor without a store took no uploads"))?;
        may_upload(files, &cx.page_context())?;
        let options = (self.options)(state);
        let sent = cx.param::<String>("uploads")?.unwrap_or_default();
        if sent.len() > MOST_UPLOADS * 4096 {
            return Err(bad("a rich text editor hears of fewer uploads at once"));
        }
        let told: Vec<Told> =
            serde_json::from_str(&sent).map_err(|_| bad("a rich text editor's uploads are a list"))?;
        if told.len() > MOST_UPLOADS {
            return Err(bad("a rich text editor hears of fewer uploads at once"));
        }
        let session = cx
            .page_context()
            .session_key()
            .ok_or_else(|| Error::new(ErrorKind::Forbidden, "an upload comes with a session"))?;
        let editor_path = cx.path().to_string();
        let grants = told
            .iter()
            .map(|each| {
                Grant::open(&each.grant, session.as_str(), &editor_path)
                    .ok_or_else(|| bad("the grant of an upload is not the server's"))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut failed = Vec::new();
        let editor = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the rich text editor is not there"))?;
        let (mut images, mut attachments) = (Vec::new(), Vec::new());
        editor.uploads.format = options.format;
        for (each, grant) in told.iter().zip(&grants) {
            let known = if grant.attachment {
                &mut editor.uploads.attachments
            } else {
                &mut editor.uploads.images
            };
            if each.dropped {
                known.dropped(&grant.url);
                if grant.attachment {
                    &mut attachments
                } else {
                    &mut images
                }
                .push(GoneFile {
                    url: grant.url.clone(),
                    uploaded: true,
                });
                continue;
            }
            known.uploaded(&grant.url);
            if each.permanent && !grant.attachment && options.uploads.permanent_images {
                let kept = files
                    .image_store()
                    .map(|store| store.store_permanently(&grant.url, &grant.name));
                if let Some(Err(error)) = kept {
                    tracing::warn!("an image was not kept permanently: {error}");
                    failed.push(grant.name.clone());
                }
            }
        }
        files.delete_images(&images);
        files.delete_attachments(&attachments);
        let gone = Gone {
            images,
            attachments,
            images_deleted: true,
            attachments_deleted: true,
        };
        self.removed(state, cx, gone);
        for name in failed {
            let said = cx.text_with(
                "antilia-rich-text-editor-permanent-failed",
                &Args::new().with("name", name),
            )?;
            cx.error(said);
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
            FOCUS_EVENT => {
                cx.keep_page();
                &self.on_focus
            }
            UPLOADED_EVENT => {
                self.uploaded(state, cx)?;
                return Ok(true);
            }
            EXTENSION_EVENT => {
                cx.keep_page();
                let name = cx.param::<String>("name")?.unwrap_or_default();
                let handler = self
                    .on_extension_events
                    .get(name.as_str())
                    .ok_or_else(|| bad("a rich text editor hears no such event of the page's own"))?;
                let sent = cx.param::<String>("value")?.unwrap_or_default();
                if sent.len() > MOST_EXTENSION_VALUE {
                    return Err(bad("an event of the page's own sends less"));
                }
                let value: serde_json::Value =
                    serde_json::from_str(&sent).map_err(|_| bad("an event of the page's own sends JSON"))?;
                handler(state, cx, &value);
                return Ok(true);
            }
            PASTE_CLEANED_EVENT => {
                cx.keep_page();
                let report = lost(cx)?;
                if let Some(handler) = &self.on_paste_cleaned
                    && !report.is_empty()
                {
                    handler(state, cx, &report);
                }
                return Ok(true);
            }
            _ => return Ok(false),
        };
        if let Some(handler) = handler {
            handler(state, cx);
        }
        Ok(true)
    }
}

/// Whether `name` names an event of the page's own: a letter, then letters, digits, `-` and `:`, 40 at most.
fn extension_event_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 40
        && bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':'))
}

/// The most characters of the message of a scanner's refusal.
const MOST_SCAN_MESSAGE: usize = 500;

/// The refusal of an upload by the scanner of `limits`, if it has one: its message, or that the file could not be
/// scanned.
fn scanned(
    limits: &RichTextUploadOptions,
    file: &UploadedFile,
    kind: RichTextUploadKind,
    name: &str,
    cx: &ResourceContext<'_>,
) -> Result<Option<Answer>> {
    let Some(scanner) = &limits.scanner else {
        return Ok(None);
    };
    let said = match scanner.0.scan(file, kind, cx.language()) {
        Ok(RichTextScan::Clean) => return Ok(None),
        Ok(RichTextScan::Refused(said)) => said.chars().take(MOST_SCAN_MESSAGE).collect(),
        Err(error) => {
            tracing::warn!("a file uploaded into a rich text could not be scanned: {error}");
            cx.text_with(
                "antilia-rich-text-editor-upload-unscanned",
                &Args::new().with("name", name),
            )?
        }
    };
    refused(said, StatusCode::UNPROCESSABLE_ENTITY).map(Some)
}

/// What an upload's resource answers a refusal with: its words, and its status.
fn refused(said: String, status: StatusCode) -> Result<Answer> {
    Answer::json(&serde_json::json!({ "error": said })).map(|answer| answer.with_status(status))
}

/// A size as the messages say it: 2 MB, 1.5 MB, 300 KB.
pub(super) fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let rounded = (value * 10.0).round() / 10.0;
    if unit == 0 || rounded.fract() == 0.0 {
        format!("{rounded:.0} {}", UNITS[unit])
    } else {
        format!("{rounded:.1} {}", UNITS[unit])
    }
}

impl<S, T, V, K> RichTextEditor<S, T, V, K>
where
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = RichTextState>,
{
    /// The store of the images the user uploads into now, the editor writable with the feature image.
    fn image_store(&self, options: &RichTextEditorOptions) -> Option<&dyn super::RichTextImageStore> {
        let files = self.files.as_ref()?;
        (options.takes_text() && options.holds(RichTextFeature::Image))
            .then(|| files.image_store())
            .flatten()
    }

    /// The store of the files the user attaches into now, the editor writable with the feature attachment.
    fn attachment_store(&self, options: &RichTextEditorOptions) -> Option<&dyn super::RichTextAttachmentStore> {
        let files = self.files.as_ref()?;
        (options.takes_text() && options.holds(RichTextFeature::Attachment))
            .then(|| files.attachment_store())
            .flatten()
    }

    /// Whether the user keeps images permanently and finds them.
    fn permanent(&self, options: &RichTextEditorOptions) -> bool {
        options.uploads.permanent_images && self.image_store(options).is_some()
    }

    /// Refuses the request of a user the check of the files does not let upload.
    fn check_upload(&self, cx: &ResourceContext<'_>) -> Result<()> {
        match &self.files {
            Some(files) => may_upload(files, &cx.page_context()),
            None => Ok(()),
        }
    }

    /// Takes an upload's body, its file within `most` bytes, and the session; else the answer refusing it. The file
    /// lasts as long as the body.
    async fn upload_of(
        &self,
        most: u64,
        cx: &ResourceContext<'_>,
    ) -> Result<std::result::Result<(Multipart, String), Answer>> {
        if cx.method() != Method::POST {
            return Err(bad("an upload is posted"));
        }
        let session = cx
            .session_key()
            .ok_or_else(|| Error::new(ErrorKind::Forbidden, "an upload comes with a session"))?;
        let limits = MultipartLimits::new().files(1).file_size(most);
        let body = cx.multipart(&limits, Files::Kept).await?;
        if let Some((_, error)) = body.refused().first() {
            let name = error
                .args()
                .iter()
                .find(|(arg, _)| *arg == "file")
                .map_or_else(|| Arg::from(""), |(_, name)| name.clone());
            let said = cx.text_with(
                "antilia-rich-text-editor-upload-too-large",
                &Args::new().with("name", name).with("size", size_text(most)),
            )?;
            return Ok(Err(refused(said, StatusCode::PAYLOAD_TOO_LARGE)?));
        }
        if body.file(UPLOAD_FILE).is_none() {
            return Err(bad("an upload holds a file"));
        }
        Ok(Ok((body, session.as_str().to_owned())))
    }

    /// Answers the address and the grant of an image uploaded, kept by the store once checked; or why it is refused.
    async fn receive_image(&self, state: &S, cx: &ResourceContext<'_>) -> Result<Answer> {
        let options = (self.options)(state);
        let store = self
            .image_store(&options)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "the rich text editor takes no images"))?;
        self.check_upload(cx)?;
        let limits = &options.uploads;
        let (body, session) = match self.upload_of(limits.image_max_size, cx).await? {
            Ok(upload) => upload,
            Err(answer) => return Ok(answer),
        };
        let file = body.file(UPLOAD_FILE).ok_or_else(|| bad("an upload holds a file"))?;
        let name = file.file_name().to_owned();
        let head =
            head_of(file, HEAD_BYTES).map_err(|error| Error::internal("cannot read an image uploaded", error))?;
        let Some(kind) = limits.image_types.iter().copied().find(|kind| kind.matches(&head)) else {
            let types: Vec<&str> = limits.image_types.iter().map(|kind| kind.name()).collect();
            let said = cx.text_with(
                "antilia-rich-text-editor-upload-type",
                &Args::new().with("name", name).with("types", types.join(", ")),
            )?;
            return refused(said, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        };
        if let Some(most) = limits.image_max_dimensions {
            let found = kind.dimensions(&head);
            if found.is_none_or(|found| !found.fits(most)) {
                let size = found.map_or_else(|| "?".to_owned(), |found| found.to_string());
                let said = cx.text_with(
                    "antilia-rich-text-editor-upload-too-big",
                    &Args::new()
                        .with("name", name)
                        .with("size", size)
                        .with("most", most.to_string()),
                )?;
                return refused(said, StatusCode::PAYLOAD_TOO_LARGE);
            }
        }
        if let Some(refusal) = scanned(limits, file, RichTextUploadKind::Image(kind), &name, cx)? {
            return Ok(refusal);
        }
        let url = store
            .store(file, kind)
            .map_err(|error| Error::internal("the store did not keep an image", error))?;
        if !super::is_safe_url(&url) || !(options.images_from_other_sites || super::is_site_url(&url)) {
            return Err(Error::new(
                ErrorKind::Internal,
                "the store of the images answered an address the editor does not take",
            ));
        }
        let grant = Grant::new(cx.path().to_string(), url.clone(), &name, false).seal(&session);
        Answer::json(&serde_json::json!({ "url": url, "grant": grant }))
    }

    /// Answers the address, the grant, the format and the size of a file attached, kept by the store once checked; or
    /// why it is refused.
    async fn receive_attachment(&self, state: &S, cx: &ResourceContext<'_>) -> Result<Answer> {
        let options = (self.options)(state);
        let store = self
            .attachment_store(&options)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "the rich text editor takes no files"))?;
        self.check_upload(cx)?;
        let limits = &options.uploads;
        let (body, session) = match self.upload_of(limits.attachment_max_size, cx).await? {
            Ok(upload) => upload,
            Err(answer) => return Ok(answer),
        };
        let file = body.file(UPLOAD_FILE).ok_or_else(|| bad("an upload holds a file"))?;
        let name = file.file_name().to_owned();
        let Some(format) = RichTextAttachmentFormat::among(&limits.attachment_formats, file)
            .map_err(|error| Error::internal("cannot read a file uploaded", error))?
        else {
            let formats: Vec<&str> = limits.attachment_formats.iter().map(|format| format.name()).collect();
            let said = cx.text_with(
                "antilia-rich-text-editor-attachment-type",
                &Args::new().with("name", name).with("types", formats.join(", ")),
            )?;
            return refused(said, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        };
        if let Some(refusal) = scanned(limits, file, RichTextUploadKind::Attachment(format), &name, cx)? {
            return Ok(refusal);
        }
        let url = store
            .store(file, format)
            .map_err(|error| Error::internal("the store did not keep a file", error))?;
        if !super::is_safe_url(&url) {
            return Err(Error::new(
                ErrorKind::Internal,
                "the store of the files answered an address the editor does not take",
            ));
        }
        let grant = Grant::new(cx.path().to_string(), url.clone(), &name, true).seal(&session);
        Answer::json(&serde_json::json!({
            "url": url,
            "grant": grant,
            "kind": format.extension(),
            "size": size_text(file.size()),
        }))
    }

    /// Answers the images kept permanently whose names hold the query `q`.
    fn find_stored(&self, state: &S, params: &Params, cx: &ResourceContext<'_>) -> Result<Answer> {
        let options = (self.options)(state);
        let store = self
            .image_store(&options)
            .filter(|_| options.uploads.permanent_images)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "the rich text editor keeps no images permanently"))?;
        self.check_upload(cx)?;
        let most = self.files.as_ref().map_or(1, RichTextFiles::most_found);
        let query: String = params
            .get("q")
            .unwrap_or_default()
            .trim()
            .chars()
            .take(MOST_QUERY)
            .collect();
        let found = store
            .find_permanent(&query, most)
            .map_err(|error| Error::internal("cannot search the images kept permanently", error))?;
        let images: Vec<_> = found
            .into_iter()
            .filter(|image| {
                super::is_safe_url(&image.url) && (options.images_from_other_sites || super::is_site_url(&image.url))
            })
            .take(most)
            .collect();
        Answer::json(&serde_json::json!({ "images": images }))
    }

    /// The proofreader checking the text now, if any: not while it is read only.
    fn proofreader_of(&self, state: &S, options: &RichTextEditorOptions) -> Option<Arc<dyn RichTextProofreader>> {
        self.proofreader
            .as_ref()
            .filter(|_| !options.read_only)
            .and_then(|proofreader| proofreader(state))
    }

    /// Answers the issues the proofreader finds in the texts posted, those on their characters, in the code units the
    /// browser counts; or why they are not checked.
    async fn proofread(&self, state: &S, cx: &ResourceContext<'_>) -> Result<Answer> {
        if cx.method() != Method::POST {
            return Err(bad("the texts to check are posted"));
        }
        let options = (self.options)(state);
        let proofreader = self
            .proofreader_of(state, &options)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "the rich text editor checks no texts"))?;
        let asked: Proofread = serde_json::from_slice(cx.body()).map_err(|_| bad("the texts to check are JSON"))?;
        let ProofreadLimits {
            texts: most_texts,
            characters: most_characters,
        } = self.proofread_limits;
        if asked.texts.len() > most_texts {
            return Err(bad(format!("at most {most_texts} texts are checked at once")));
        }
        let characters: usize = asked.texts.iter().map(|text| text.chars().count()).sum();
        if characters > most_characters {
            return Err(bad(format!("at most {most_characters} characters are checked at once")));
        }
        let language = options
            .language
            .as_deref()
            .or_else(|| asked.language.as_deref().filter(|tag| checked_language(tag).is_ok()));
        if asked.texts.is_empty() {
            return Answer::json(&serde_json::json!({ "issues": [] }));
        }
        let found = match proofreader.check(&asked.texts, language).await {
            Ok(found) if found.len() == asked.texts.len() => found,
            Ok(found) => {
                tracing::warn!(
                    texts = asked.texts.len(),
                    answered = found.len(),
                    "a rich text editor's proofreader answered issues for other texts"
                );
                return refused(
                    cx.text("antilia-rich-text-editor-proofread-failed")?,
                    StatusCode::BAD_GATEWAY,
                );
            }
            Err(error) => {
                tracing::warn!(%error, "a rich text editor's proofreader failed");
                return refused(
                    cx.text("antilia-rich-text-editor-proofread-failed")?,
                    StatusCode::BAD_GATEWAY,
                );
            }
        };
        let issues: Vec<Vec<SentIssue>> = asked
            .texts
            .iter()
            .zip(&found)
            .map(|(text, issues)| issues.iter().filter_map(|issue| issue.sent(text)).collect())
            .collect();
        Answer::json(&serde_json::json!({ "issues": issues }))
    }

    /// The suggesters offering items now: none while the editor is read only.
    fn suggesters_of<'a>(&'a self, options: &RichTextEditorOptions) -> &'a [RichTextSuggester] {
        if options.read_only { &[] } else { &self.suggesters }
    }

    /// Answers the items the suggester named finds for the query posted, those of an id the cleaning keeps; or why
    /// there are none.
    async fn suggest(&self, state: &S, cx: &ResourceContext<'_>) -> Result<Answer> {
        if cx.method() != Method::POST {
            return Err(bad("a query is posted"));
        }
        let options = (self.options)(state);
        let asked: Suggest = serde_json::from_slice(cx.body()).map_err(|_| bad("a query is JSON"))?;
        let suggester = self
            .suggesters_of(&options)
            .iter()
            .find(|suggester| suggester.name() == asked.name)
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "the rich text editor has no such suggester"))?;
        if asked.query.chars().count() > MOST_SUGGEST_QUERY {
            return Err(bad(format!("a query is of at most {MOST_SUGGEST_QUERY} characters")));
        }
        let items = match suggester.suggest(&asked.query, MOST_SUGGESTIONS).await {
            Ok(items) => items,
            Err(error) => {
                tracing::warn!(%error, suggester = suggester.name(), "a rich text editor's suggester failed");
                return refused(
                    cx.text("antilia-rich-text-editor-suggest-failed")?,
                    StatusCode::BAD_GATEWAY,
                );
            }
        };
        let items: Vec<SentSuggestion> = items
            .iter()
            .filter_map(super::RichTextSuggestion::sent)
            .take(MOST_SUGGESTIONS)
            .collect();
        Answer::json(&serde_json::json!({ "items": items }))
    }
}

/// The texts the module asks the proofreader about.
#[derive(Deserialize)]
struct Proofread {
    texts: Vec<String>,
    #[serde(default)]
    language: Option<String>,
}

/// A query of a suggester.
#[derive(Deserialize)]
struct Suggest {
    name: String,
    #[serde(default)]
    query: String,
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

/// The parts the module writes, or marks as the cursor moves.
const MODULE_PARTS: [Part; 16] = [
    Part::RICH_TEXT_EDITOR,
    Part::RICH_TEXT_EDITOR_FIELD,
    Part::RICH_TEXT_TOOL_ACTIVE,
    Part::RICH_TEXT_MENU,
    Part::RICH_TEXT_MENU_ITEM,
    Part::RICH_TEXT_MENU_ITEM_ACTIVE,
    Part::RICH_TEXT_FORM_BUTTONS,
    Part::BUTTON,
    Part::BUTTON_SMALL,
    Part::BUTTON_SECONDARY,
    Part::BUTTON_GHOST,
    Part::POPOVER,
    Part::POPOVER_HEADER,
    Part::POPOVER_TITLE,
    Part::POPOVER_CLOSE,
    Part::POPOVER_BODY,
];

fn sent_classes(look: Look) -> BTreeMap<&'static str, String> {
    MODULE_PARTS
        .iter()
        .map(|part| (part.name(), look.added_classes(&[*part])))
        .filter(|(_, classes)| !classes.is_empty())
        .collect()
}

/// Writes the class of an element that is the parts `parts` in the look around the editor, with those of its `own`.
fn class_of(out: &mut HtmlWriter, texts: &RenderContext<'_>, parts: &[Part], own: &str) {
    let classes = Look::around(texts).classes(parts);
    if own.is_empty() {
        out.attribute("class", &classes);
    } else {
        out.attribute("class", &format!("{classes} {own}"));
    }
}

/// Which tools of a bar carry the menu or the form they open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Popups {
    All,
    /// The form of the link alone, in a bubble menu whose toolbar has none.
    Link,
    None,
}

/// Writes a button of the toolbar or of the bubble menu, with the menu or the form of a tool that has one.
fn tool(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    tool: RichTextTool,
    options: &RichTextEditorOptions,
    popups: Popups,
    uploading: &Uploading,
) -> Result<()> {
    if let Some(own) = options.own_tool(tool.name()) {
        return own_tool(out, texts, own, popups);
    }
    let name = texts.text(tool.text())?;
    let carried = popups == Popups::All || (popups == Popups::Link && tool == RichTextTool::Link);
    let popup = carried && (tool.has_popup() || (tool == RichTextTool::CodeBlock && !options.languages().is_empty()));
    if popup {
        out.markup("<span class=\"antilia-rich-text-tool-box\">");
    }
    out.markup("<button type=\"button\"");
    let wide = if tool == RichTextTool::Heading {
        "antilia-rich-text-tool-wide"
    } else {
        ""
    };
    class_of(out, texts, &[Part::RICH_TEXT_TOOL], wide);
    out.attribute("data-tool", tool.name());
    out.attribute("title", &name);
    out.attribute("aria-label", &name);
    out.markup(" tabindex=\"-1\"");
    if popup {
        let kind = if matches!(
            tool,
            RichTextTool::Link | RichTextTool::Image | RichTextTool::StoredImage | RichTextTool::Attachment
        ) {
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
    if popup
        && !matches!(
            tool,
            RichTextTool::Link | RichTextTool::Image | RichTextTool::StoredImage | RichTextTool::Attachment
        )
    {
        icon(out, ARROW);
    }
    out.markup("</button>");
    if popup {
        match tool {
            RichTextTool::Heading => heading_menu(out, texts, options)?,
            RichTextTool::CodeBlock => code_menu(out, texts, options)?,
            RichTextTool::TextColor => palette(
                out,
                texts,
                tool,
                &options
                    .colors
                    .iter()
                    .map(|color| match color {
                        RichTextColor::Own(own) => (own.class(), own.text().to_owned()),
                        _ => (color.class(), color_text(color.class())),
                    })
                    .collect::<Vec<_>>(),
            )?,
            RichTextTool::TextBackground => palette(
                out,
                texts,
                tool,
                &options
                    .backgrounds
                    .iter()
                    .map(|color| match color {
                        RichTextBackground::Own(own) => (own.class(), own.text().to_owned()),
                        _ => (color.class(), color_text(color.class())),
                    })
                    .collect::<Vec<_>>(),
            )?,
            RichTextTool::Table => table_menu(out, texts)?,
            RichTextTool::Link => link_form(out, texts)?,
            RichTextTool::Image => image_form(out, texts, uploading)?,
            RichTextTool::Images => list_menu(out, texts, tool, "images")?,
            RichTextTool::Attachments => list_menu(out, texts, tool, "attachments")?,
            RichTextTool::StoredImage => stored_form(out, texts)?,
            RichTextTool::Attachment => attachment_form(out, texts, uploading)?,
            _ => {}
        }
        out.markup("</span>");
    }
    Ok(())
}

/// The key of the name of a built-in color by its class, `antilia-color-red` or `antilia-background-red`.
fn color_text(class: &str) -> String {
    let name = class
        .strip_prefix("antilia-color-")
        .or_else(|| class.strip_prefix("antilia-background-"))
        .unwrap_or(class);
    format!("antilia-rich-text-editor-color-{name}")
}

fn heading_menu(out: &mut HtmlWriter, texts: &RenderContext<'_>, options: &RichTextEditorOptions) -> Result<()> {
    out.markup("<ul");
    class_of(out, texts, &[Part::RICH_TEXT_MENU], "");
    out.markup(" role=\"menu\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Heading.text())?);
    out.markup(" hidden>");
    let item = |out: &mut HtmlWriter, level: u8, label: &str| {
        out.markup("<li role=\"none\"><button type=\"button\" role=\"menuitemradio\"");
        class_of(out, texts, &[Part::RICH_TEXT_MENU_ITEM], "");
        out.markup(" tabindex=\"-1\" aria-checked=\"false\"");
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

/// The menu of the tool code block: a paragraph again, a block without a language, and one in each language.
fn code_menu(out: &mut HtmlWriter, texts: &RenderContext<'_>, options: &RichTextEditorOptions) -> Result<()> {
    out.markup("<ul");
    class_of(out, texts, &[Part::RICH_TEXT_MENU], "");
    out.markup(" role=\"menu\"");
    out.attribute("aria-label", &texts.text(RichTextTool::CodeBlock.text())?);
    out.markup(" hidden>");
    let item = |out: &mut HtmlWriter, language: Option<&str>, label: &str| {
        out.markup("<li role=\"none\"><button type=\"button\" role=\"menuitemradio\"");
        class_of(out, texts, &[Part::RICH_TEXT_MENU_ITEM], "");
        out.markup(" tabindex=\"-1\" aria-checked=\"false\"");
        if let Some(language) = language {
            out.attribute("data-language", language);
        }
        out.markup(">");
        out.text(label);
        out.markup("</button></li>");
    };
    item(out, None, &texts.text("antilia-rich-text-editor-paragraph")?);
    out.markup("<li role=\"separator\"");
    class_of(out, texts, &[Part::RICH_TEXT_MENU_SEPARATOR], "");
    out.markup("></li>");
    item(out, Some(""), &texts.text("antilia-rich-text-editor-plain-code")?);
    for language in options.languages() {
        item(out, Some(language), language_name(language));
    }
    out.markup("</ul>");
    Ok(())
}

/// The name of a language of code as a menu shows it.
fn language_name(language: &str) -> &str {
    match language {
        "java" => "Java",
        "javascript" => "JavaScript",
        "typescript" => "TypeScript",
        "json" => "JSON",
        "markdown" => "Markdown",
        other => other,
    }
}

fn palette(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    tool: RichTextTool,
    colors: &[(&str, String)],
) -> Result<()> {
    let background = tool == RichTextTool::TextBackground;
    out.markup("<div");
    class_of(out, texts, &[Part::RICH_TEXT_MENU], "antilia-rich-text-palette");
    out.markup(" role=\"menu\"");
    out.attribute("aria-label", &texts.text(tool.text())?);
    out.markup(" hidden>");
    out.markup("<button type=\"button\" role=\"menuitemradio\"");
    class_of(
        out,
        texts,
        &[Part::RICH_TEXT_MENU_ITEM],
        "antilia-rich-text-palette-default",
    );
    out.markup(" tabindex=\"-1\" data-color=\"\" aria-checked=\"true\">");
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
    let recent = texts.text("antilia-rich-text-editor-recent-colors")?;
    out.markup("</div><div class=\"antilia-rich-text-palette-recent\" hidden><div");
    class_of(out, texts, &[Part::RICH_TEXT_MENU_SEPARATOR], "");
    out.markup(" role=\"separator\"></div><div class=\"antilia-rich-text-palette-label\" aria-hidden=\"true\">");
    out.text(&recent);
    out.markup("</div><div class=\"antilia-rich-text-palette-grid\" role=\"group\"");
    out.attribute("aria-label", &recent);
    out.markup("></div></div></div>");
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
    out.markup("<ul");
    class_of(out, texts, &[Part::RICH_TEXT_MENU], "");
    out.markup(" role=\"menu\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Table.text())?);
    out.markup(" hidden>");
    for command in TABLE_COMMANDS {
        match command {
            Some((command, key)) => {
                out.markup("<li role=\"none\"><button type=\"button\" role=\"menuitem\"");
                class_of(out, texts, &[Part::RICH_TEXT_MENU_ITEM], "");
                out.markup(" tabindex=\"-1\"");
                out.attribute("data-command", command);
                out.markup(">");
                out.text(&texts.text(key)?);
                out.markup("</button></li>");
            }
            None => {
                out.markup("<li role=\"separator\"");
                class_of(out, texts, &[Part::RICH_TEXT_MENU_SEPARATOR], "");
                out.markup("></li>");
            }
        }
    }
    out.markup("</ul>");
    Ok(())
}

/// Writes a field of a form of a link or of an image: its label and its input.
fn form_input(out: &mut HtmlWriter, texts: &RenderContext<'_>, field: &str, label: &str, kind: &str) -> Result<()> {
    out.markup("<label");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_LABEL], "");
    out.markup(">");
    out.text(&texts.text(label)?);
    out.markup("<input");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_INPUT], "");
    out.markup(" autocomplete=\"off\" maxlength=\"2048\"");
    out.attribute("type", kind);
    out.attribute("data-field", field);
    out.markup("></label>");
    Ok(())
}

/// Writes the error and the buttons of a form of a link or of an image, and closes it.
fn form_end(out: &mut HtmlWriter, texts: &RenderContext<'_>, invalid: &str, remove: &str) -> Result<()> {
    out.markup("<p");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_ERROR], "");
    out.markup(" role=\"alert\" hidden>");
    out.text(&texts.text(invalid)?);
    out.markup("</p><div");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_BUTTONS], "");
    out.markup(">");
    for (action, key, variant) in [
        ("apply", "antilia-rich-text-editor-apply", Part::BUTTON_PRIMARY),
        ("remove", remove, Part::BUTTON_SECONDARY),
        ("cancel", "antilia-rich-text-editor-cancel", Part::BUTTON_GHOST),
    ] {
        out.markup("<button type=\"button\"");
        class_of(out, texts, &[Part::BUTTON, Part::BUTTON_SMALL, variant], "");
        out.attribute("data-action", action);
        out.markup(">");
        out.text(&texts.text(key)?);
        out.markup("</button>");
    }
    out.markup("</div></div>");
    Ok(())
}

fn link_form(out: &mut HtmlWriter, texts: &RenderContext<'_>) -> Result<()> {
    out.markup("<div");
    class_of(out, texts, &[Part::RICH_TEXT_FORM], "antilia-rich-text-menu");
    out.markup(" role=\"dialog\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Link.text())?);
    out.markup(" hidden>");
    form_input(out, texts, "href", "antilia-rich-text-editor-link-address", "url")?;
    out.markup("<label");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_CHECK], "");
    out.markup("><input type=\"checkbox\"");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_CHECKBOX], "");
    out.markup(" data-field=\"blank\">");
    out.text(&texts.text("antilia-rich-text-editor-link-new-tab")?);
    out.markup("</label>");
    form_end(
        out,
        texts,
        "antilia-rich-text-editor-link-invalid",
        "antilia-rich-text-editor-link-remove",
    )
}

fn image_form(out: &mut HtmlWriter, texts: &RenderContext<'_>, uploading: &Uploading) -> Result<()> {
    out.markup("<div");
    class_of(out, texts, &[Part::RICH_TEXT_FORM], "antilia-rich-text-menu");
    out.markup(" role=\"dialog\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Image.text())?);
    out.markup(" hidden>");
    form_input(out, texts, "src", "antilia-rich-text-editor-image-address", "url")?;
    form_input(out, texts, "alt", "antilia-rich-text-editor-image-text", "text")?;
    if let Some(images) = &uploading.images {
        upload_zone(
            out,
            texts,
            "image",
            images.dialog,
            uploading.permanent && !images.dialog,
        )?;
    }
    form_end(
        out,
        texts,
        "antilia-rich-text-editor-image-invalid",
        "antilia-rich-text-editor-image-remove",
    )
}

/// What an editor's user uploads now: images, files, and how.
#[derive(Clone, Debug, Default)]
struct Uploading {
    images: Option<UploadKind>,
    attachments: Option<UploadKind>,
    permanent: bool,
    scaling: bool,
}

/// How the user uploads images, or files.
#[derive(Clone, Debug)]
struct UploadKind {
    dialog: bool,
    accept: String,
}

impl Uploading {
    /// Whether the editor shows the tool: those of uploads only with their store.
    fn shows(&self, tool: RichTextTool) -> bool {
        match tool {
            RichTextTool::StoredImage => self.permanent,
            RichTextTool::Attachment => self.attachments.is_some(),
            _ => true,
        }
    }
}

/// Writes the zone a form of uploads holds: of `kind`, `image` or `attachment`, a button opening their dialog, or the
/// zone to drop them on with the box keeping images permanently; and the line telling the uploads.
fn upload_zone(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    kind: &str,
    dialog: bool,
    permanent: bool,
) -> Result<()> {
    let image = kind == "image";
    out.markup("<div class=\"antilia-rich-text-form-upload\"");
    out.attribute("data-upload", kind);
    out.markup(">");
    if dialog {
        out.markup("<button type=\"button\"");
        out.attribute(
            "class",
            &Look::around(texts).classes(&[Part::BUTTON, Part::BUTTON_SECONDARY, Part::BUTTON_SMALL]),
        );
        out.markup(" data-action=\"dialog\">");
        out.text(&texts.text(if image {
            "antilia-rich-text-editor-upload-images"
        } else {
            "antilia-rich-text-editor-attach-files"
        })?);
        out.markup("</button>");
    } else {
        dropzone(out, texts, kind)?;
        if permanent {
            permanent_box(
                out,
                texts,
                "antilia-rich-text-form-check antilia-rich-text-form-permanent",
            )?;
        }
    }
    out.markup("<p class=\"antilia-rich-text-form-status\" role=\"status\" hidden></p></div>");
    Ok(())
}

/// Writes a zone to drop images or files on, with its button choosing them.
fn dropzone(out: &mut HtmlWriter, texts: &RenderContext<'_>, kind: &str) -> Result<()> {
    let image = kind == "image";
    out.markup("<div class=\"antilia-rich-text-dropzone\"");
    out.attribute("data-dropzone", kind);
    out.markup("><p class=\"antilia-rich-text-dropzone-text\">");
    out.text(&texts.text(if image {
        "antilia-rich-text-editor-drop-images"
    } else {
        "antilia-rich-text-editor-drop-files"
    })?);
    out.markup("</p><button type=\"button\"");
    out.attribute(
        "class",
        &Look::around(texts).classes(&[Part::BUTTON, Part::BUTTON_SECONDARY, Part::BUTTON_SMALL]),
    );
    out.markup(" data-action=\"choose\">");
    out.text(&texts.text(if image {
        "antilia-rich-text-editor-choose-images"
    } else {
        "antilia-rich-text-editor-choose-files"
    })?);
    out.markup("</button></div>");
    Ok(())
}

/// Writes the box keeping images permanently.
fn permanent_box(out: &mut HtmlWriter, texts: &RenderContext<'_>, class: &str) -> Result<()> {
    out.markup("<label");
    out.attribute("class", class);
    out.markup("><input type=\"checkbox\"");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_CHECKBOX], "");
    out.markup(" data-field=\"permanent\">");
    out.text(&texts.text("antilia-rich-text-editor-store-permanently")?);
    out.markup("</label>");
    Ok(())
}

/// Writes the form attaching files.
fn attachment_form(out: &mut HtmlWriter, texts: &RenderContext<'_>, uploading: &Uploading) -> Result<()> {
    out.markup("<div");
    class_of(out, texts, &[Part::RICH_TEXT_FORM], "antilia-rich-text-menu");
    out.markup(" role=\"dialog\"");
    out.attribute("aria-label", &texts.text(RichTextTool::Attachment.text())?);
    out.markup(" hidden>");
    let dialog = uploading.attachments.as_ref().is_some_and(|kind| kind.dialog);
    upload_zone(out, texts, "attachment", dialog, false)?;
    cancel_buttons(out, texts)
}

/// Writes the form finding an image kept permanently: its field, the line telling the search, and the list.
fn stored_form(out: &mut HtmlWriter, texts: &RenderContext<'_>) -> Result<()> {
    out.markup("<div");
    class_of(
        out,
        texts,
        &[Part::RICH_TEXT_FORM],
        "antilia-rich-text-menu antilia-rich-text-picker",
    );
    out.markup(" role=\"dialog\"");
    out.attribute("aria-label", &texts.text(RichTextTool::StoredImage.text())?);
    out.markup(" hidden><label");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_LABEL], "");
    out.markup(">");
    out.text(&texts.text("antilia-rich-text-editor-find-images")?);
    out.markup("<input");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_INPUT], "");
    out.markup(" type=\"search\" autocomplete=\"off\" maxlength=\"100\" data-field=\"query\" role=\"combobox\" aria-autocomplete=\"list\" aria-expanded=\"false\"></label>");
    out.markup("<p class=\"antilia-rich-text-picker-status\" role=\"status\" hidden></p>");
    out.markup("<ul class=\"antilia-rich-text-picker-list\" role=\"listbox\" hidden></ul>");
    cancel_buttons(out, texts)
}

/// Writes the button closing a form, and closes it.
fn cancel_buttons(out: &mut HtmlWriter, texts: &RenderContext<'_>) -> Result<()> {
    out.markup("<div");
    class_of(out, texts, &[Part::RICH_TEXT_FORM_BUTTONS], "");
    out.markup("><button type=\"button\"");
    class_of(out, texts, &[Part::BUTTON, Part::BUTTON_SMALL, Part::BUTTON_GHOST], "");
    out.markup(" data-action=\"cancel\">");
    out.text(&texts.text("antilia-rich-text-editor-cancel")?);
    out.markup("</button></div></div>");
    Ok(())
}

/// Writes the menu listing the images, or the files, of the text, which the module fills as it opens.
fn list_menu(out: &mut HtmlWriter, texts: &RenderContext<'_>, tool: RichTextTool, list: &str) -> Result<()> {
    out.markup("<div");
    class_of(out, texts, &[Part::RICH_TEXT_MENU], "");
    out.markup(" role=\"menu\"");
    out.attribute("aria-label", &texts.text(tool.text())?);
    out.attribute("data-list", list);
    out.markup(" hidden></div>");
    Ok(())
}

/// Writes a dialog of the editor, hidden: its title, its body, and its buttons, each `(action, key, primary)`.
fn dialog(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    id: &str,
    name: &str,
    title: &str,
    body: impl FnOnce(&mut HtmlWriter) -> Result<()>,
    buttons: &[(&str, &str, bool)],
) -> Result<()> {
    let look = Look::around(texts);
    let title_id = format!("{id}-{name}-title");
    out.markup("<div");
    out.attribute(
        "class",
        &format!("{} antilia-rich-text-dialog", look.classes(&[Part::DIALOG_THEME])),
    );
    out.attribute("data-dialog", name);
    out.markup("><div");
    out.attribute("class", &look.classes(&[Part::DIALOG_OVERLAY]));
    out.markup(" popover=\"manual\" hidden><div");
    out.attribute(
        "class",
        &format!(
            "{} modal-dialog-sized",
            look.classes(&[Part::DIALOG, Part::DIALOG_MEDIUM])
        ),
    );
    out.markup(" role=\"dialog\" aria-modal=\"true\" tabindex=\"-1\"");
    out.attribute("aria-labelledby", &title_id);
    out.markup("><div");
    out.attribute("class", &look.classes(&[Part::DIALOG_CONTENT]));
    out.markup("><div");
    out.attribute("class", &look.classes(&[Part::DIALOG_HEADER]));
    out.markup("><h2");
    out.attribute("class", &look.classes(&[Part::DIALOG_TITLE]));
    out.attribute("id", &title_id);
    out.markup(">");
    out.text(&texts.text(title)?);
    out.markup("</h2><button type=\"button\"");
    out.attribute("class", &look.classes(&[Part::DIALOG_CLOSE]));
    out.markup(" data-action=\"cancel\"");
    out.attribute("aria-label", &texts.text("antilia-rich-text-editor-close")?);
    out.markup(">×</button></div><div");
    out.attribute("class", &look.classes(&[Part::DIALOG_BODY]));
    out.markup(">");
    body(out)?;
    out.markup("</div><div");
    out.attribute("class", &look.classes(&[Part::DIALOG_FOOTER]));
    out.markup(">");
    for (action, key, primary) in buttons {
        let variant = if *primary {
            Part::BUTTON_PRIMARY
        } else {
            Part::BUTTON_SECONDARY
        };
        out.markup("<button type=\"button\"");
        out.attribute("class", &look.classes(&[Part::BUTTON, variant, Part::BUTTON_SMALL]));
        out.attribute("data-action", action);
        out.markup(">");
        out.text(&texts.text(key)?);
        out.markup("</button>");
    }
    out.markup("</div></div></div></div></div>");
    Ok(())
}

/// Writes the empty list of a dialog, with the classes the look gives the parts the module writes into it.
fn dialog_list(out: &mut HtmlWriter, texts: &RenderContext<'_>, class: &str) {
    let look = Look::around(texts);
    out.markup("<ul");
    out.attribute("class", class);
    out.attribute("data-check-class", &look.classes(&[Part::RICH_TEXT_FORM_CHECK]));
    out.attribute("data-checkbox-class", &look.classes(&[Part::RICH_TEXT_FORM_CHECKBOX]));
    out.attribute(
        "data-remove-class",
        &look.classes(&[
            Part::BUTTON,
            Part::BUTTON_GHOST,
            Part::BUTTON_SMALL,
            Part::BUTTON_ICON_ONLY,
        ]),
    );
    out.markup("></ul>");
}

/// Writes the dialogs of the uploads the editor has: of the images, of the files, and that scaling images down.
fn upload_dialogs(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    id: &str,
    uploading: &Uploading,
    most: Option<RichTextImageDimensions>,
) -> Result<()> {
    let buttons = [
        ("insert", "antilia-rich-text-editor-insert", true),
        ("cancel", "antilia-rich-text-editor-cancel", false),
    ];
    if uploading.images.as_ref().is_some_and(|kind| kind.dialog) {
        dialog(
            out,
            texts,
            id,
            "image",
            "antilia-rich-text-editor-upload-images-title",
            |out| {
                dropzone(out, texts, "image")?;
                dialog_list(out, texts, "antilia-rich-text-upload-list");
                Ok(())
            },
            &buttons,
        )?;
    }
    if uploading.attachments.as_ref().is_some_and(|kind| kind.dialog) {
        dialog(
            out,
            texts,
            id,
            "attachment",
            "antilia-rich-text-editor-attach-files-title",
            |out| {
                dropzone(out, texts, "attachment")?;
                dialog_list(out, texts, "antilia-rich-text-upload-list");
                Ok(())
            },
            &buttons,
        )?;
    }
    if let (Some(most), true) = (most, uploading.scaling && uploading.images.is_some()) {
        dialog(
            out,
            texts,
            id,
            "scale",
            "antilia-rich-text-editor-scale-title",
            |out| {
                out.markup("<p>");
                out.text(&texts.text_with(
                    "antilia-rich-text-editor-scale-text",
                    &Args::new().with("most", most.to_string()),
                )?);
                out.markup("</p>");
                dialog_list(out, texts, "antilia-rich-text-scale-list");
                Ok(())
            },
            &[
                ("upload", "antilia-rich-text-editor-upload", true),
                ("cancel", "antilia-rich-text-editor-cancel", false),
            ],
        )?;
    }
    Ok(())
}

/// The texts the module writes the uploads with, each `{0}`, `{1}` where its values go: the key, and the names of
/// its arguments in order.
const UPLOAD_TEXTS: &[(&str, &[&str])] = &[
    ("uploading", &["name"]),
    ("attaching", &["name"]),
    ("cancel-upload", &["name"]),
    ("upload-done", &[]),
    ("upload-failed", &["name"]),
    ("upload-too-large", &["name", "size"]),
    ("upload-type", &["name", "types"]),
    ("upload-too-many", &["count", "left"]),
    ("upload-too-big", &["name", "size", "most"]),
    ("attachment-type", &["name", "types"]),
    ("attach-too-many", &["count", "left"]),
    ("remove-file", &["name"]),
    ("delete-file", &["name"]),
    ("no-images", &[]),
    ("no-attachments", &[]),
    ("the-image", &[]),
    ("the-file", &[]),
    ("finding-images", &[]),
    ("no-stored-images", &[]),
    ("scale-down", &["name", "size"]),
    ("store-permanently", &[]),
];

/// The texts the module writes the writing aids with.
const WRITING_TEXTS: &[(&str, &[&str])] = &[
    ("issue-spelling", &[]),
    ("issue-grammar", &[]),
    ("issue-style", &[]),
    ("issue-replacements", &[]),
    ("issue-replace", &["text"]),
    ("issue-delete", &[]),
    ("issue-none", &[]),
    ("issue-ignore", &[]),
    ("issue-close", &[]),
    ("suggestions", &[]),
    ("suggestions-none", &[]),
    ("suggestions-finding", &[]),
];

/// Writes the template of the texts the module writes the uploads or the writing aids with.
fn module_texts(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    lists: &[&[(&'static str, &'static [&'static str])]],
) -> Result<()> {
    out.markup("<template class=\"antilia-rich-text-texts\"><ul>");
    for (key, names) in lists.iter().flat_map(|list| list.iter().copied()) {
        let mut args = Args::new();
        for (index, name) in names.iter().enumerate() {
            args.set(*name, format!("{{{index}}}"));
        }
        out.markup("<li");
        out.attribute("data-text", key);
        out.markup(">");
        out.text(&texts.text_with(&format!("antilia-rich-text-editor-{key}"), &args)?);
        out.markup("</li>");
    }
    out.markup("</ul></template>");
    Ok(())
}

/// Writes a bar of tools: the toolbar, or the bubble menu.
#[allow(clippy::too_many_arguments)]
fn bar(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    part: Part,
    label: &str,
    groups: &[Vec<RichTextTool>],
    options: &RichTextEditorOptions,
    popups: Popups,
    uploading: &Uploading,
) -> Result<()> {
    out.markup("<div role=\"toolbar\"");
    class_of(out, texts, &[part], "");
    out.attribute("aria-label", &texts.text(label)?);
    out.markup(" hidden>");
    for group in groups {
        out.markup("<div");
        class_of(out, texts, &[Part::RICH_TEXT_GROUP], "");
        out.markup(" role=\"group\">");
        for each in group {
            tool(out, texts, *each, options, popups, uploading)?;
        }
        out.markup("</div>");
    }
    let placed: BTreeSet<&str> = groups.iter().flatten().map(|tool| tool.name()).collect();
    let mut seen = BTreeSet::new();
    let own: Vec<_> = options
        .own()
        .flat_map(RichTextExtension::tools)
        .filter(|tool| !placed.contains(tool.name) && seen.insert(tool.name))
        .collect();
    if popups == Popups::All && !own.is_empty() {
        out.markup("<div");
        class_of(out, texts, &[Part::RICH_TEXT_GROUP], "");
        out.markup(" role=\"group\">");
        for tool in own {
            own_tool(out, texts, tool, popups)?;
        }
        out.markup("</div>");
    }
    out.markup("</div>");
    Ok(())
}

/// Writes a tool of the page's own, with its menu, which the module fills as it opens; no menu in a bubble.
fn own_tool(
    out: &mut HtmlWriter,
    texts: &RenderContext<'_>,
    tool: &RichTextExtensionTool,
    popups: Popups,
) -> Result<()> {
    let menu = tool.kind == ToolKind::Menu;
    if menu && popups != Popups::All {
        return Ok(());
    }
    let label = texts.text(tool.text)?;
    if menu {
        out.markup("<span class=\"antilia-rich-text-tool-box\">");
    }
    out.markup("<button type=\"button\"");
    class_of(out, texts, &[Part::RICH_TEXT_TOOL], "");
    out.markup(" data-extension=\"\"");
    out.attribute("data-tool", tool.name);
    out.attribute("title", &label);
    out.attribute("aria-label", &label);
    if let Some(shortcut) = tool.shortcut {
        out.attribute("data-shortcut", shortcut);
    }
    out.markup(" tabindex=\"-1\"");
    match tool.kind {
        ToolKind::Toggle => out.markup(" aria-pressed=\"false\">"),
        ToolKind::Action => out.markup(">"),
        ToolKind::Menu => out.markup(" aria-haspopup=\"menu\" aria-expanded=\"false\">"),
    }
    if let Some(paths) = tool.icon {
        icon(out, paths);
    } else {
        out.markup("<span class=\"antilia-rich-text-tool-label\">");
        out.text(&label);
        out.markup("</span>");
    }
    if menu {
        icon(out, ARROW);
    }
    out.markup("</button>");
    if menu {
        out.markup("<div");
        class_of(out, texts, &[Part::RICH_TEXT_MENU], "");
        out.markup(" role=\"menu\"");
        out.attribute("aria-label", &label);
        out.markup(" data-own=\"\" hidden></div></span>");
    }
    Ok(())
}

/// A rich text editor, as an event's handler tells the browser of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextEditorAt {
    editor: Address,
}

impl RichTextEditorAt {
    /// The editor `editor` names, by its path, `form:editor`, or its [`Handle`](bails::Handle) (#1533).
    pub fn new(editor: impl Named) -> Self {
        Self {
            editor: editor.address(),
        }
    }

    /// Tells the browser that the server saved the text `text`, which its editor then tells changes against, once
    /// the answer is applied.
    pub fn saved(&self, cx: &mut EventContext<'_>, text: &str) {
        let text = text.to_owned();
        cx.call_on_named(self.editor.clone(), SAVED_CALL, move |id| {
            vec![id.into(), text.as_str().into()]
        });
    }
}

impl<S, T, V, K> Component<S> for RichTextEditor<S, T, V, K>
where
    S: Send + Sync,
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = RichTextState>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-text")
    }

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
            None => self.text.read(state, Clone::clone).unwrap_or_default(),
        };
        let name = cx.field_name();
        let count = if options.count || options.limit.is_some() {
            let args = Args::new().with("count", "{0}");
            let (characters, character) = match options.limit {
                Some(limit) => {
                    let said = cx.text_with(
                        "antilia-rich-text-editor-characters-of-limit",
                        &args.clone().with("limit", limit),
                    )?;
                    (said.clone(), said)
                }
                None => (
                    cx.text_with("antilia-rich-text-editor-characters", &args)?,
                    cx.text_with("antilia-rich-text-editor-character", &args)?,
                ),
            };
            Some(SentCount {
                characters,
                character,
                words: cx.text_with("antilia-rich-text-editor-words", &args)?,
                word: cx.text_with("antilia-rich-text-editor-word", &args)?,
            })
        } else {
            None
        };
        let task = if options.holds(RichTextFeature::TaskList) {
            Some(cx.text_with("antilia-rich-text-editor-task", &Args::new().with("task", "{0}"))?)
        } else {
            None
        };
        let writable = enabled && !options.read_only;
        let paste_notice = if options.paste_notice && writable {
            Some(SentPasteNotice {
                line: cx.text_with("antilia-rich-text-editor-paste-lost", &Args::new().with("lost", "{0}"))?,
                scripts: cx.text("antilia-rich-text-editor-paste-scripts")?,
                embedded: cx.text("antilia-rich-text-editor-paste-embedded")?,
                forms: cx.text("antilia-rich-text-editor-paste-forms")?,
                images: cx.text("antilia-rich-text-editor-paste-images")?,
                tables: cx.text("antilia-rich-text-editor-paste-tables")?,
                links: cx.text("antilia-rich-text-editor-paste-links")?,
                formatting: cx.text("antilia-rich-text-editor-paste-formatting")?,
            })
        } else {
            None
        };
        let limits = &options.uploads;
        let images = writable
            .then(|| self.image_store(&options))
            .flatten()
            .map(|_| SentImages {
                max_size: limits.image_max_size,
                max_size_text: size_text(limits.image_max_size),
                types: limits.image_types.iter().map(|kind| kind.mime()).collect(),
                own: limits
                    .image_types
                    .iter()
                    .filter(|kind| matches!(kind, RichTextImageType::Own(_)))
                    .map(|kind| kind.extension())
                    .collect(),
                names: limits
                    .image_types
                    .iter()
                    .map(|kind| kind.name())
                    .collect::<Vec<_>>()
                    .join(", "),
                max_width: limits.image_max_dimensions.map(|most| most.width),
                max_height: limits.image_max_dimensions.map(|most| most.height),
                max_count: limits.image_max_count,
                dialog: limits.image_dialog,
                scaling: limits.image_scaling && limits.image_max_dimensions.is_some(),
                permanent: self.permanent(&options),
            });
        let attachments = writable
            .then(|| self.attachment_store(&options))
            .flatten()
            .map(|_| SentAttachments {
                max_size: limits.attachment_max_size,
                max_size_text: size_text(limits.attachment_max_size),
                formats: limits
                    .attachment_formats
                    .iter()
                    .map(|format| SentFormat {
                        extension: format.extension(),
                        mime: format.mime(),
                    })
                    .collect(),
                names: limits
                    .attachment_formats
                    .iter()
                    .map(|format| format.name())
                    .collect::<Vec<_>>()
                    .join(", "),
                max_count: limits.attachment_max_count,
                dialog: limits.attachment_dialog,
            });
        let uploading = Uploading {
            images: images.as_ref().map(|images| UploadKind {
                dialog: images.dialog,
                accept: images
                    .types
                    .iter()
                    .map(|&mime| mime.to_owned())
                    .chain(images.own.iter().map(|extension| format!(".{extension}")))
                    .collect::<Vec<_>>()
                    .join(","),
            }),
            attachments: attachments.as_ref().map(|attachments| UploadKind {
                dialog: attachments.dialog,
                accept: attachments
                    .formats
                    .iter()
                    .map(|format| format!(".{}", format.extension))
                    .collect::<Vec<_>>()
                    .join(","),
            }),
            permanent: images.as_ref().is_some_and(|images| images.permanent),
            scaling: images.as_ref().is_some_and(|images| images.scaling),
        };
        let proofread = writable && self.proofreader_of(state, &options).is_some();
        let mentions = options.format != RichTextFormat::Markdown && options.holds(RichTextFeature::Mention);
        let suggesters: Vec<SentSuggester> = if writable {
            self.suggesters_of(&options)
                .iter()
                .map(|suggester| SentSuggester {
                    name: suggester.name(),
                    trigger: suggester.trigger(),
                    insert: if mentions {
                        suggester.inserts()
                    } else {
                        RichTextSuggestionInsert::Text
                    },
                })
                .collect()
        } else {
            Vec::new()
        };
        let aids = proofread || !suggesters.is_empty();
        let look = Look::around(cx);
        let sent = Sent {
            format: options.format,
            features: options
                .features
                .iter()
                .copied()
                .filter(|feature| options.holds(*feature))
                .collect(),
            colors: options.colors.iter().map(|color| color.class()).collect(),
            backgrounds: options.backgrounds.iter().map(|color| color.class()).collect(),
            other_sites: options.images_from_other_sites,
            heading_levels: options.levels(),
            highlight: options.highlight_code,
            code_names: options.code_names(),
            extensions: options.own().map(RichTextExtension::name).collect(),
            extension_options: options
                .own()
                .filter_map(|extension| Some((extension.name(), extension.options_of()?)))
                .collect(),
            limit: options.limit,
            count,
            paste_notice,
            task,
            read_only: options.read_only,
            disabled: !enabled,
            spellcheck: options.spellcheck,
            language,
            placeholder: self.placeholder.as_deref().map(|key| cx.text(key)).transpose()?,
            label: self.label.as_deref().map(|key| cx.text(key)).transpose()?,
            revision: editor.revision,
            images,
            attachments,
            proofread,
            proofread_limits: proofread.then_some(self.proofread_limits),
            suggesters,
            sends: options.sends.sent(),
            classes: sent_classes(look),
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
        let groups: Vec<Vec<RichTextTool>> = if writable {
            options
                .groups()
                .into_iter()
                .map(|group| {
                    group
                        .into_iter()
                        .filter(|tool| uploading.shows(*tool))
                        .collect::<Vec<_>>()
                })
                .filter(|group| !group.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        let bubble: Vec<RichTextTool> = if writable && options.bubble_menu {
            RichTextTool::BUBBLE
                .iter()
                .copied()
                .filter(|tool| options.has(*tool))
                .collect()
        } else {
            Vec::new()
        };
        // The toolbars, the edge it resizes by and the look, which the options sent leave out, write the editor anew too.
        let uploads = uploading.images.is_some() || uploading.attachments.is_some();
        let mut drawn = format!("{json}{groups:?}{bubble:?}{:?}{look:?}", options.resize);
        for tool in options.own().flat_map(RichTextExtension::tools) {
            drawn.push_str(&format!("{tool:?}"));
        }
        let mut toolbars = HtmlWriter::new();
        {
            let texts: &RenderContext<'_> = cx;
            if !groups.is_empty() {
                bar(
                    &mut toolbars,
                    texts,
                    Part::RICH_TEXT_TOOLBAR,
                    "antilia-rich-text-editor-toolbar",
                    &groups,
                    &options,
                    Popups::All,
                    &uploading,
                )?;
            }
            if !bubble.is_empty() {
                let linked = groups.iter().flatten().any(|tool| *tool == RichTextTool::Link);
                bar(
                    &mut toolbars,
                    texts,
                    Part::RICH_TEXT_BUBBLE,
                    "antilia-rich-text-editor-bubble",
                    &[bubble],
                    &options,
                    if linked { Popups::None } else { Popups::Link },
                    &uploading,
                )?;
            }
            if uploads {
                upload_dialogs(
                    &mut toolbars,
                    texts,
                    &id,
                    &uploading,
                    options.uploads.image_max_dimensions,
                )?;
                for (kind, accept) in [("image", &uploading.images), ("attachment", &uploading.attachments)] {
                    if let Some(accept) = accept {
                        toolbars.markup("<input type=\"file\" class=\"antilia-rich-text-form-file\" multiple hidden tabindex=\"-1\" aria-hidden=\"true\"");
                        toolbars.attribute("accept", &accept.accept);
                        toolbars.attribute("data-files", kind);
                        toolbars.markup(">");
                    }
                }
            }
            if uploads || aids {
                let lists: &[&[(&str, &[&str])]] = match (uploads, aids) {
                    (true, true) => &[UPLOAD_TEXTS, WRITING_TEXTS],
                    (true, false) => &[UPLOAD_TEXTS],
                    _ => &[WRITING_TEXTS],
                };
                module_texts(&mut toolbars, texts, lists)?;
            }
        }
        let resize_label = options
            .resize
            .map(|_| cx.text("antilia-rich-text-editor-resize"))
            .transpose()?;
        cx.set_attribute(OPTIONS_ATTRIBUTE, &json);
        cx.set_attribute(STATE_ATTRIBUTE, &state_json);
        let key = cx.path().markup_id();
        cx.set_attribute(KEY_ATTRIBUTE, &key);
        let saved = self.saved.as_ref().map(|saved| saved(state).unwrap_or_default());
        let attached = self.attached(&options, &editor, &[&text, saved.as_deref().unwrap_or_default()]);
        if !attached.is_empty() {
            let attached = serde_json::to_string(&attached)
                .map_err(|error| Error::internal("cannot write the files of a rich text editor", error))?;
            cx.set_attribute(FILES_ATTRIBUTE, &attached);
        }
        if let Some(saved) = saved {
            let modified = saved != text;
            cx.set_attribute(MODIFIED_ATTRIBUTE, if modified { "true" } else { "false" });
            if modified {
                cx.set_attribute(SAVED_ATTRIBUTE, &saved);
            }
        }
        cx.set_attribute(bails::ajax::WIDGET_ATTRIBUTE, &crate::code_editor::version(&drawn));
        if options.read_only {
            cx.append_attribute("class", "antilia-rich-text-editor-readonly", " ");
        }
        if !enabled {
            cx.append_attribute("class", "antilia-rich-text-editor-disabled", " ");
        }
        if let (Some(axis), Some(label)) = (options.resize, &resize_label) {
            resizable::mark_resizable(cx, axis, self.width, self.height, editor.size, label, true);
        }
        if enabled {
            // What the editor tells the server of itself goes while the user goes on, so the page's veil does not
            // take a click meant for another control (#733); a save, which the user asked for, veils it.
            for event in [
                CHANGE_EVENT,
                FOCUS_EVENT,
                BLUR_EVENT,
                EXTENSION_EVENT,
                PASTE_CLEANED_EVENT,
                UPLOADED_EVENT,
            ] {
                cx.default_ajax_attributes(event, bails::ajax::AjaxAttributes::new().no_veil());
            }
            for event in [CHANGE_EVENT, FOCUS_EVENT, BLUR_EVENT, SAVE_EVENT] {
                if event == BLUR_EVENT && !options.sends.blur && self.on_blur.is_none() {
                    continue;
                }
                let url = cx.event_url(event);
                cx.set_attribute(format!("{}{event}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
            }
            if !self.on_extension_events.is_empty() {
                let url = cx.event_url(EXTENSION_EVENT);
                cx.set_attribute(
                    format!("{}{EXTENSION_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX),
                    &url,
                );
            }
            if self.on_paste_cleaned.is_some() {
                let url = cx.event_url(PASTE_CLEANED_EVENT);
                cx.set_attribute(
                    format!("{}{PASTE_CLEANED_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX),
                    &url,
                );
            }
            if uploading.images.is_some() || uploading.attachments.is_some() {
                let url = cx.event_url(UPLOADED_EVENT);
                cx.set_attribute(format!("{}{UPLOADED_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
            }
            for (on, resource) in [
                (uploading.images.is_some(), IMAGE_RESOURCE),
                (uploading.attachments.is_some(), ATTACHMENT_RESOURCE),
                (uploading.permanent, STORED_RESOURCE),
                (sent.proofread, PROOFREAD_RESOURCE),
                (!sent.suggesters.is_empty(), SUGGEST_RESOURCE),
            ] {
                if on {
                    let url = crate::input::without_state(&cx.resource_url(resource));
                    cx.set_attribute(format!("data-antilia-rich-text-{resource}"), &url);
                }
            }
        }
        let path = (cx.mode() == Mode::Development).then(|| cx.path().as_str().to_owned());
        cx.open_tag(markup);
        let out = cx.out();
        // Written by an HtmlWriter, which escaped every text and value.
        out.trusted(&TrustedHtml::trust(toolbars.into_string()));
        if uploading.images.is_some() || uploading.attachments.is_some() {
            out.markup("<p class=\"antilia-rich-text-message\" role=\"alert\" hidden></p>");
        }
        if sent.paste_notice.is_some() {
            out.markup("<div class=\"antilia-rich-text-notice\" role=\"status\"></div>");
        }
        out.markup("<div");
        out.attribute(
            "class",
            &format!("antilia-rich-text-scroller {}", look.classes(&[Part::SCROLLBAR])),
        );
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::RICH_TEXT_CONTENT]));
        out.markup(" data-antilia-scrollbar=\"both\"></div></div>");
        if sent.count.is_some() {
            out.markup("<div");
            out.attribute("class", &look.classes(&[Part::RICH_TEXT_STATUS]));
            out.markup(" aria-live=\"polite\" hidden></div>");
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

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            match name {
                IMAGE_RESOURCE => self.receive_image(state, cx).await,
                ATTACHMENT_RESOURCE => self.receive_attachment(state, cx).await,
                STORED_RESOURCE => self.find_stored(state, params, cx),
                PROOFREAD_RESOURCE => self.proofread(state, cx).await,
                SUGGEST_RESOURCE => self.suggest(state, cx).await,
                _ => Err(Error::new(
                    ErrorKind::NotFound,
                    format!("a rich text editor has no resource `{name}`"),
                )),
            }
        })
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        match name {
            IMAGE_RESOURCE | ATTACHMENT_RESOURCE => {
                ResourceBody::streamed().limit(self.most_upload().saturating_add(HEADROOM))
            }
            PROOFREAD_RESOURCE => ResourceBody::whole().limit(self.proofread_limits.body()),
            SUGGEST_RESOURCE => ResourceBody::whole().limit(SUGGEST_BODY),
            _ => ResourceBody::whole(),
        }
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::RESIZABLE_JS.url());
        head.script(modules::RICH_TEXT_EDITOR_JS.url());
        if (self.options)(state).highlight_code {
            head.style(assets::CODE_EDITOR_CSS.url());
        }
        scrollbar::styles(head);
        for style in [
            &assets::THEMES_CSS,
            &assets::BUTTON_CSS,
            &assets::RESIZABLE_CSS,
            &assets::DIALOG_CSS,
            &assets::RICH_TEXT_EDITOR_CSS,
        ] {
            head.style(style.url());
        }
        if self.proofreader.is_some() {
            head.style(assets::POPOVER_CSS.url());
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

impl<S, T, V, K> Field<S> for RichTextEditor<S, T, V, K>
where
    S: Send + Sync,
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = RichTextState>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.text.bound_to(state)
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let options = (self.options)(state);
        let result = if options.takes_text() {
            let html = input.first().map(String::as_str).unwrap_or_default();
            let before = self
                .files
                .as_ref()
                .map(|_| self.addresses(&options, state).unwrap_or_default());
            match self.clean_into(&options, html, state) {
                Taken::Refused(report) => Err(ValidationError::new(REJECTED_TEXT).with("names", report.to_string())),
                _ => {
                    if let Some(before) = before {
                        self.changed(&options, &before, state, cx);
                    }
                    Ok(())
                }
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

impl<S, T, V, K> fmt::Debug for RichTextEditor<S, T, V, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RichTextEditor")
            .field("max_length", &self.max_length)
            .field("label", &self.label)
            .field("placeholder", &self.placeholder)
            .finish_non_exhaustive()
    }
}
