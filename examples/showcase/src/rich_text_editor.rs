//! Rich text editor, `/rich-text-editor`: an article in HTML, its text, cursor, selection, scroll and size kept by the
//! server in the session and told below it, the editor's options chosen above it, the article as a page shows it and
//! the HTML kept; notes in Markdown, kept as the user types; HTML from anywhere cleaned, and what the editor tells of
//! its cleaning; writing, checked by the page's proofreader, with mentions and completions from the server; the texts
//! as saved.

use std::sync::Arc;

use antilia_widgets::rich_text::{
    CleaningReport, LanguageTool, LanguageToolHttp, LanguageToolProofreader, RichTextBackground, RichTextCleaning,
    RichTextColor, RichTextDeletion, RichTextEditor, RichTextEditorAt, RichTextEditorOptions, RichTextExtension,
    RichTextExtensionTool, RichTextFeature, RichTextFormat, RichTextMention, RichTextPolicy, RichTextProofreader,
    RichTextState, RichTextTool, RichTextUploadOptions, RichTextView,
};
use antilia_widgets::{
    ButtonExt, ButtonOptions, ButtonSize, ButtonVariant, Dropdown, DropdownOptions, MarkdownPreview, MultiDropdown,
    Notification, NotifyExt, ResizableSize, Tabs,
};
use bails::form::{LabelPosition, Level};
use bails::{
    Args, Button, CheckBox, CheckBoxMultipleChoice, Component, ComponentExt, Container, EventContext, Form, Handle,
    Label, Page, PageContext, RadioChoice, Result, TextArea, template,
};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::rich_text_files::{
    ATTACHMENT_MAX_COUNT, ATTACHMENT_MAX_SIZE, IMAGE_MAX_COUNT, IMAGE_MAX_DIMENSIONS, IMAGE_MAX_SIZE, files_of,
    new_visitor,
};
use crate::rich_text_samples::{ARTICLE, NOTES, UNSAFE, WRITING};
use crate::rich_text_writing;

#[template("rich_text_editor.html")]
struct RichTextEditorView;

/// The form of the article's editor, which the options render again.
const EDITOR_FORM: &str = "cases:article_case:editor_form";

/// The editors of the article, the notes and the writing.
const ARTICLE_EDITOR: Handle = Handle::new();
const NOTES_EDITOR: Handle = Handle::new();
const WRITING_EDITOR: Handle = Handle::new();

/// What the server heard last.
const HEARD: &str = "cases:article_case:editor_form:heard";

/// What the server knows of the article.
const KNOWN: &str = "cases:article_case:known";

/// The text the server heard selected in the article.
const SELECTION: &str = "cases:article_case:selection";

/// The article as a page shows it, and the HTML kept.
const SAVED: &str = "cases:article_case:saved";

/// The Rust making the toolbar.
const TOOLBAR_RUST: &str = "cases:article_case:toolbar_rust";

/// The check boxes of the tools, shown for the toolbar chosen tool by tool.
const CHOOSER: &str = "cases:article_case:controls:chooser";

/// The texts as saved.
const VIEWS: &str = "cases:view_case";

/// What the notes' status says.
const NOTES_STATUS: &str = "cases:notes_case:notes_form:status";

/// The Markdown of the notes the server keeps.
const NOTES_KEPT: &str = "cases:notes_case:kept";

/// The HTML from anywhere, cleaned.
const CLEANED: &str = "cases:cleaning_case:cleaned";

/// The editor of the cleaning's modes.
const MODES_EDITOR: &str = "cases:cleaning_case:modes_form:editor";

/// The form of the editor of the cleaning's modes.
const MODES_FORM: &str = "cases:cleaning_case:modes_form";

/// What the server kept of the text of that editor.
const MODES_KEPT: &str = "cases:cleaning_case:kept";

/// The most characters of HTML the article takes, so that it fits in the page's state.
const MOST_CHARACTERS: usize = 20_000;

/// The most characters of the HTML from anywhere.
const MOST_UNSAFE: usize = 10_000;

/// The toolbars of the drop-down, the last chosen tool by tool.
const TOOLBARS: [&str; 4] = ["full", "compact", "none", "chosen"];

/// The toolbar chosen tool by tool.
const CHOSEN: &str = "chosen";

/// The compact toolbar.
const COMPACT: &[&[RichTextTool]] = &[
    &[RichTextTool::Heading],
    &[RichTextTool::Bold, RichTextTool::Italic, RichTextTool::Link],
    &[RichTextTool::BulletList, RichTextTool::OrderedList],
    &[RichTextTool::Undo, RichTextTool::Redo],
];

/// What the server does when its cleaning takes something away, in the order of the radio buttons.
const CLEANINGS: [&str; 3] = ["silent", "report", "reject"];

/// The form of the writing case, whose editor the controls render again.
const WRITING_FORM: &str = "cases:writing_case:writing_form";

/// What the server says of the writing as it was saved.
const WRITING_STATUS: &str = "cases:writing_case:writing_form:status";

/// The writing as the server keeps it, and its mentions.
const WRITING_KEPT: &str = "cases:writing_case:kept";

/// The browser's spell checks: as it does, on and off.
const SPELLCHECKS: [&str; 3] = ["browser", "on", "off"];

/// The languages of the writing: the page's, or one of these.
const LANGUAGES: [&str; 6] = ["page", "en-GB", "en-US", "de", "es", "fr"];

/// The proofreaders: none, the page's own, or LanguageTool when [`LANGUAGETOOL`] gives its address.
const PROOFREADINGS: [&str; 3] = ["none", "demo", "languagetool"];

/// The environment variable giving the address of the `/v2/check` of a server of LanguageTool's:
/// `http://localhost:8081/v2/check`.
const LANGUAGETOOL: &str = "BAILS_LANGUAGETOOL";

/// LanguageTool as a proofreader, when [`LANGUAGETOOL`] gives the address of its server.
fn languagetool() -> Option<&'static Arc<dyn RichTextProofreader>> {
    static TOOL: std::sync::OnceLock<Option<Arc<dyn RichTextProofreader>>> = std::sync::OnceLock::new();
    TOOL.get_or_init(|| {
        std::env::var(LANGUAGETOOL)
            .ok()
            .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
            .map(|url| {
                Arc::new(LanguageToolProofreader::new(LanguageTool::new(url), LanguageToolHttp))
                    as Arc<dyn RichTextProofreader>
            })
    })
    .as_ref()
}

/// The proofreaders offered: LanguageTool only when it is configured.
fn proofreadings() -> &'static [&'static str] {
    if languagetool().is_some() {
        &PROOFREADINGS
    } else {
        &PROOFREADINGS[..2]
    }
}

/// The article as the user left it, kept in the session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptArticle {
    /// Its text.
    pub text: String,
    /// The text it was last saved with.
    pub saved: String,
    /// What its editor showed.
    pub state: RichTextState,
}

impl KeptArticle {
    /// The article as the page starts it.
    fn new() -> Self {
        Self::of(ARTICLE)
    }

    /// The notes as the page starts them.
    fn notes() -> Self {
        Self::of(NOTES)
    }

    /// The writing as the page starts it.
    pub(crate) fn writing() -> Self {
        Self::of(WRITING)
    }

    fn of(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            saved: text.to_owned(),
            state: RichTextState::default(),
        }
    }
}

/// What the server heard last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Heard {
    /// The editor took the focus.
    Focus,
    /// The focus left it, with the characters of its HTML as the focus came and as it left.
    Blur(usize, usize),
    /// The user saved the article.
    Save,
    /// The user gave the editor a size.
    Resize(ResizableSize),
}

/// The page's state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RichTextDemo {
    /// The frame's.
    pub frame: Frame,
    /// The case chosen.
    pub case: String,
    /// The toolbar: `full`, `compact`, `none` or `chosen`.
    pub toolbar: String,
    /// The toolbar before the one chosen, whose tools the choice tool by tool starts with.
    #[serde(default)]
    pub toolbar_before: String,
    /// The names of the tools of the toolbar chosen tool by tool.
    pub tools: Vec<String>,
    /// The names of the colors of the text.
    pub colors: Vec<String>,
    /// The names of the colors behind the text.
    pub backgrounds: Vec<String>,
    /// Whether a menu shows over a selection.
    pub bubble_menu: bool,
    /// Whether the article is read only.
    pub read_only: bool,
    /// Whether the characters and the words are counted.
    pub count: bool,
    /// Whether the blocks of code show in the colors of their language.
    #[serde(default)]
    pub highlight: bool,
    /// Whether the forms of the images and of the files open a dialog to upload them in.
    pub upload_dialog: bool,
    /// Whether the images and the files taken out of the article are deleted at once, not once it is saved.
    pub delete_at_once: bool,
    /// Whether the article has the keys of the keyboard, a feature of the page's own.
    #[serde(default)]
    pub keys: bool,
    /// The headings of the article the server heard last, by the event of the page's own; none before.
    #[serde(default)]
    pub outline: Option<Vec<String>>,
    /// The text of the article the server heard selected last, empty for none; `None` before.
    #[serde(default)]
    pub selection: Option<String>,
    /// The article's text.
    pub text: String,
    /// What its editor shows.
    pub state: RichTextState,
    /// The text it was last saved with.
    pub saved: String,
    /// The characters of its HTML as the editor took the focus.
    pub focused: usize,
    /// What the server heard last.
    pub heard: Option<Heard>,
    /// The HTML from anywhere.
    pub unsafe_html: String,
    /// The notes' Markdown.
    pub notes: String,
    /// What their editor shows.
    pub notes_state: RichTextState,
    /// The Markdown they were last saved with.
    pub notes_saved: String,
    /// Whether the user saved them on the page.
    pub notes_saved_here: bool,
    /// What the editor of the modes does when the cleaning takes something away: `silent`, `report` or `reject`.
    pub cleaning: String,
    /// Whether that editor tells the user what a paste lost.
    #[serde(default)]
    pub paste_notice: bool,
    /// The text of the editor of the modes.
    pub sent: String,
    /// What that editor shows.
    pub sent_state: RichTextState,
    /// The writing's HTML.
    pub writing: String,
    /// What its editor shows.
    pub writing_state: RichTextState,
    /// The HTML it was last saved with.
    #[serde(default)]
    pub writing_saved: String,
    /// Whether the user saved it on the page.
    pub writing_saved_here: bool,
    /// The browser's spell check of the writing: `browser`, `on` or `off`.
    pub spellcheck: String,
    /// The language of the writing: `page`, or a tag of BCP 47.
    pub text_language: String,
    /// What checks the writing: `none`, or `demo`, the page's own proofreader.
    pub proofreading: String,
}

impl Framed for RichTextDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Every tool, in the order of the default toolbar.
fn every_tool() -> impl Iterator<Item = RichTextTool> {
    RichTextTool::DEFAULT_TOOLBAR
        .iter()
        .flat_map(|group| group.iter().copied())
}

/// The name of a color, `red`, from its class.
fn color_name(class: &'static str) -> &'static str {
    class.rsplit('-').next().unwrap_or(class)
}

/// A color's name, `Red`, as the editor's menus say it.
fn color_label(name: &str) -> String {
    text(&format!("antilia-rich-text-editor-color-{name}"))
}

/// A tool's name, `Bold`, as the editor's tooltips say it.
fn tool_label(name: &str) -> String {
    let key: String = name
        .chars()
        .flat_map(|character| {
            let dash = character.is_ascii_uppercase().then_some('-');
            dash.into_iter().chain(std::iter::once(character.to_ascii_lowercase()))
        })
        .collect();
    text(&format!("antilia-rich-text-editor-tool-{key}"))
}

/// The words of a text in HTML or Markdown: what is between its tags, its entities and its marks.
fn words(text: &str) -> usize {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let end = match next {
            '<' => rest.find('>'),
            '&' => rest[1..]
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '#')
                .filter(|&length| length > 0 && rest[1 + length..].starts_with(';'))
                .map(|length| 1 + length),
            _ => None,
        };
        if let Some(end) = end {
            plain.push(' ');
            rest = &rest[end + 1..];
        } else {
            plain.push(if "#*>`_[]()~-".contains(next) { ' ' } else { next });
            rest = &rest[next.len_utf8()..];
        }
    }
    plain.split_whitespace().count()
}

/// The Rust making `toolbar`.
fn rust_of(toolbar: &[Vec<RichTextTool>]) -> String {
    let default: Vec<Vec<RichTextTool>> = RichTextTool::DEFAULT_TOOLBAR
        .iter()
        .map(|group| group.to_vec())
        .collect();
    if toolbar == default.as_slice() {
        return "// RichTextTool::DEFAULT_TOOLBAR\nRichTextEditorOptions::default()".to_owned();
    }
    if toolbar.is_empty() {
        return "RichTextEditorOptions {\n    toolbar: vec![],\n    ..RichTextEditorOptions::default()\n}".to_owned();
    }
    let groups: Vec<String> = toolbar
        .iter()
        .map(|group| {
            let tools: Vec<String> = group.iter().map(|tool| format!("{tool:?}")).collect();
            format!("        vec![{}],", tools.join(", "))
        })
        .collect();
    format!(
        "use antilia_widgets::rich_text::RichTextTool::*;\n\nRichTextEditorOptions {{\n    toolbar: vec![\n{}\n    \
         ],\n    ..RichTextEditorOptions::default()\n}}",
        groups.join("\n")
    )
}

/// The groups of tools of the toolbar `name`: every tool for the one chosen tool by tool.
fn groups_of(name: &str) -> &'static [&'static [RichTextTool]] {
    match name {
        "compact" => COMPACT,
        "none" => &[],
        _ => RichTextTool::DEFAULT_TOOLBAR,
    }
}

impl RichTextDemo {
    /// The toolbar, as the controls say.
    fn toolbar(&self) -> Vec<Vec<RichTextTool>> {
        groups_of(&self.toolbar)
            .iter()
            .map(|group| {
                group
                    .iter()
                    .copied()
                    .filter(|tool| self.toolbar != CHOSEN || self.tools.iter().any(|name| name == tool.name()))
                    .flat_map(|tool| {
                        let keys = self.keys && tool == RichTextTool::Bold;
                        [Some(tool), keys.then_some(RichTextTool::Own("kbd"))]
                    })
                    .flatten()
                    .collect::<Vec<_>>()
            })
            .filter(|group| !group.is_empty())
            .collect()
    }

    /// The colors of the text chosen.
    fn text_colors(&self) -> Vec<RichTextColor> {
        RichTextColor::ALL
            .into_iter()
            .filter(|color| self.colors.iter().any(|name| name == color_name(color.class())))
            .collect()
    }

    /// The colors behind the text chosen.
    fn background_colors(&self) -> Vec<RichTextBackground> {
        RichTextBackground::ALL
            .into_iter()
            .filter(|color| self.backgrounds.iter().any(|name| name == color_name(color.class())))
            .collect()
    }

    /// The article's options, as the controls say.
    fn options(&self) -> RichTextEditorOptions {
        RichTextEditorOptions {
            colors: self.text_colors(),
            backgrounds: self.background_colors(),
            toolbar: self.toolbar(),
            bubble_menu: self.bubble_menu,
            read_only: self.read_only,
            count: self.count,
            highlight_code: self.highlight,
            extensions: if self.keys {
                vec![keys(), outline()]
            } else {
                vec![outline()]
            },
            uploads: RichTextUploadOptions {
                image_max_size: IMAGE_MAX_SIZE,
                image_max_dimensions: Some(IMAGE_MAX_DIMENSIONS),
                image_max_count: Some(IMAGE_MAX_COUNT),
                image_dialog: self.upload_dialog,
                image_scaling: true,
                permanent_images: true,
                image_deletion: if self.delete_at_once {
                    RichTextDeletion::AtOnce
                } else {
                    RichTextDeletion::OnSave
                },
                attachment_max_size: ATTACHMENT_MAX_SIZE,
                attachment_max_count: Some(ATTACHMENT_MAX_COUNT),
                attachment_dialog: self.upload_dialog,
                ..RichTextUploadOptions::default()
            },
            features: RichTextEditorOptions::default()
                .features
                .into_iter()
                .chain([antilia_widgets::rich_text::RichTextFeature::Attachment])
                .collect(),
            ..RichTextEditorOptions::default()
        }
    }

    /// The options of the notes' editor: Markdown, the menu over a selection, the code highlighted, images and files
    /// uploaded as into the article.
    fn notes_options(&self) -> RichTextEditorOptions {
        RichTextEditorOptions {
            format: RichTextFormat::Markdown,
            bubble_menu: true,
            highlight_code: true,
            uploads: RichTextUploadOptions {
                image_dialog: false,
                image_deletion: RichTextDeletion::OnSave,
                attachment_dialog: false,
                ..self.options().uploads
            },
            features: self.options().features,
            ..RichTextEditorOptions::default()
        }
    }

    /// The options of the writing's editor: mentions, the menu over a selection, the words counted, the spell check
    /// and the language chosen.
    fn writing_options(&self) -> RichTextEditorOptions {
        let defaults = RichTextEditorOptions::default();
        RichTextEditorOptions {
            features: defaults
                .features
                .iter()
                .copied()
                .chain([RichTextFeature::Mention])
                .collect(),
            bubble_menu: true,
            count: true,
            spellcheck: match self.spellcheck.as_str() {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            },
            language: LANGUAGES[1..]
                .contains(&self.text_language.as_str())
                .then(|| self.text_language.clone()),
            ..defaults
        }
    }

    /// The proofreader chosen, if any.
    fn proofreader(&self) -> Option<Arc<dyn RichTextProofreader>> {
        match self.proofreading.as_str() {
            "demo" => Some(Arc::new(rich_text_writing::proofreader) as Arc<dyn RichTextProofreader>),
            "languagetool" => languagetool().cloned(),
            _ => None,
        }
    }

    /// The mentions the server reads in the writing, or that there are none.
    fn mentions(&self) -> String {
        let mentions = RichTextMention::of(&self.writing);
        if mentions.is_empty() {
            return text("rich-text-no-mentions");
        }
        let read: Vec<String> = mentions
            .iter()
            .map(|mention| format!("{} ({}: {})", mention.label, mention.kind, mention.id))
            .collect();
        format!("{} {}", text("rich-text-mentions"), read.join(", "))
    }

    /// The options of the editor of the cleaning's modes.
    fn modes_options(&self) -> RichTextEditorOptions {
        RichTextEditorOptions {
            cleaning: match self.cleaning.as_str() {
                "silent" => RichTextCleaning::Silent,
                "reject" => RichTextCleaning::Reject,
                _ => RichTextCleaning::Report,
            },
            paste_notice: self.paste_notice,
            ..RichTextEditorOptions::default()
        }
    }

    /// Whether the article has changes not saved.
    fn modified(&self) -> bool {
        self.text != self.saved
    }

    /// What the server heard last, in words.
    fn heard(&self) -> String {
        match &self.heard {
            None => text("rich-text-start"),
            Some(Heard::Focus) => text("rich-text-heard-focus"),
            Some(Heard::Blur(before, now)) if before == now => text("rich-text-heard-blur"),
            Some(Heard::Blur(before, now)) => text_with(
                "rich-text-heard-blur-changed",
                &Args::new().with("before", *before).with("now", *now),
            ),
            Some(Heard::Save) => text("rich-text-heard-save"),
            Some(Heard::Resize(size)) => {
                text_with("rich-text-heard-resize", &Args::new().with("size", size_given(*size)))
            }
        }
    }

    /// The text of the article the server heard selected last, in words.
    fn selection_heard(&self) -> String {
        match self.selection.as_deref() {
            None => text("rich-text-selection-start"),
            Some("") => text("rich-text-selection-none"),
            Some(selected) => text_with(
                "rich-text-selection-heard",
                &Args::new().with("text", selected.to_owned()),
            ),
        }
    }

    /// The outline of the article the server heard last, in words.
    fn outline_heard(&self) -> String {
        match &self.outline {
            None => text("rich-text-outline-start"),
            Some(headings) if headings.is_empty() => text("rich-text-outline-none"),
            Some(headings) => text_with(
                "rich-text-outline-heard",
                &Args::new().with("headings", headings.join(" · ")),
            ),
        }
    }

    /// What the server knows of the article, in words: its characters and words, where the cursor is or what is
    /// selected, the size of the editor and whether all is saved.
    fn known(&self) -> String {
        let state = &self.state;
        let selection = if state.is_cursor() {
            // until the browser tells, the first position of the text
            text_with("rich-text-cursor-at", &Args::new().with("position", state.head.max(1)))
        } else {
            text_with(
                "rich-text-selected",
                &Args::new()
                    .with("from", state.anchor.min(state.head))
                    .with("to", state.anchor.max(state.head)),
            )
        };
        let size = if state.size.width.is_none() && state.size.height.is_none() {
            text("rich-text-size-of-page")
        } else {
            size_given(state.size)
        };
        let args = Args::new()
            .with("characters", self.text.chars().count())
            .with("words", words(&self.text))
            .with("selection", selection)
            .with("size", size)
            .with(
                "saved",
                text(if self.modified() {
                    "rich-text-unsaved"
                } else {
                    "rich-text-all-saved"
                }),
            );
        text_with("rich-text-known", &args)
    }
}

/// The most characters of the text selected the page shows.
const MOST_SHOWN_SELECTED: usize = 60;

/// The text selected as the page shows it, its blanks as one space: at most [`MOST_SHOWN_SELECTED`] characters, `…`
/// for the rest.
fn shown_selection(selected: &str) -> String {
    let selected = selected.split_whitespace().collect::<Vec<_>>().join(" ");
    match selected.char_indices().nth(MOST_SHOWN_SELECTED) {
        Some((end, _)) => format!("{}…", &selected[..end]),
        None => selected,
    }
}

/// A size given, `640 × 320 px`.
fn size_given(size: ResizableSize) -> String {
    let pixels = |value: Option<u32>| value.map_or_else(|| "auto".to_owned(), |value| value.to_string());
    text_with(
        "rich-text-size-given",
        &Args::new()
            .with("width", pixels(size.width))
            .with("height", pixels(size.height)),
    )
}

/// Keeps the article in the session as the user left it.
fn keep(state: &RichTextDemo, cx: &mut EventContext<'_>) {
    if let Ok(mut kept) = cx.session::<Kept>() {
        let article = kept.article.get_or_insert_with(KeptArticle::new);
        article.text.clone_from(&state.text);
        article.state = state.state.clone();
    }
}

/// Keeps the article, says what the server heard and what it knows.
fn hear(state: &mut RichTextDemo, heard: Heard, cx: &mut EventContext<'_>) {
    keep(state, cx);
    state.heard = Some(heard);
    cx.add(HEARD);
    cx.add(KNOWN);
}

/// Keeps the article as the user types, moves the cursor, scrolls or resizes it, saying a size given.
fn changed(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    let before = cx
        .session::<Kept>()
        .ok()
        .and_then(|kept| kept.article.as_ref().map(|article| article.state.clone()))
        .unwrap_or_default();
    if state.state.selected != before.selected {
        state.selection = Some(shown_selection(&state.state.selected));
        cx.add(SELECTION);
    }
    if state.state.size == before.size {
        keep(state, cx);
        cx.add(KNOWN);
    } else {
        let size = state.state.size;
        hear(state, Heard::Resize(size), cx);
    }
}

/// Saves the article, saying so.
fn save(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    state.saved.clone_from(&state.text);
    files_of().saved(&state.text, &mut state.state);
    if let Ok(mut kept) = cx.session::<Kept>() {
        kept.article
            .get_or_insert_with(KeptArticle::new)
            .saved
            .clone_from(&state.text);
    }
    RichTextEditorAt::new(&ARTICLE_EDITOR).saved(cx, &state.saved);
    hear(state, Heard::Save, cx);
    cx.add(SAVED);
    cx.add(VIEWS);
}

/// Keeps the notes in the session as the user left them.
fn keep_notes(state: &RichTextDemo, cx: &mut EventContext<'_>) {
    if let Ok(mut kept) = cx.session::<Kept>() {
        let notes = kept.markdown_notes.get_or_insert_with(KeptArticle::notes);
        notes.text.clone_from(&state.notes);
        notes.state = state.notes_state.clone();
    }
}

/// Keeps the notes as the user types, showing the Markdown the server keeps.
fn notes_changed(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    keep_notes(state, cx);
    cx.add(NOTES_KEPT);
}

/// Saves the notes, saying so.
fn save_notes(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    state.notes_saved.clone_from(&state.notes);
    state.notes_saved_here = true;
    files_of().saved(&state.notes, &mut state.notes_state);
    keep_notes(state, cx);
    if let Ok(mut kept) = cx.session::<Kept>() {
        kept.markdown_notes
            .get_or_insert_with(KeptArticle::notes)
            .saved
            .clone_from(&state.notes);
    }
    RichTextEditorAt::new(&NOTES_EDITOR).saved(cx, &state.notes_saved);
    cx.add(NOTES_STATUS);
    cx.add(NOTES_KEPT);
    cx.add(VIEWS);
}

/// Keeps the writing in the session as the user left it.
fn keep_writing(state: &RichTextDemo, cx: &mut EventContext<'_>) {
    if let Ok(mut kept) = cx.session::<Kept>() {
        let writing = kept.writing.get_or_insert_with(KeptArticle::writing);
        writing.text.clone_from(&state.writing);
        writing.state = state.writing_state.clone();
    }
}

/// Keeps the writing as the user types, showing it as a page does and the mentions the server reads.
fn writing_changed(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    keep_writing(state, cx);
    cx.add(WRITING_KEPT);
}

/// Saves the writing, saying so.
fn save_writing(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    state.writing_saved_here = true;
    state.writing_saved.clone_from(&state.writing);
    keep_writing(state, cx);
    if let Ok(mut kept) = cx.session::<Kept>() {
        kept.writing
            .get_or_insert_with(KeptArticle::writing)
            .saved
            .clone_from(&state.writing);
    }
    RichTextEditorAt::new(&WRITING_EDITOR).saved(cx, &state.writing_saved);
    cx.add(WRITING_STATUS);
    cx.add(WRITING_KEPT);
    cx.add(VIEWS);
}

/// Renders the editor again with the toolbar chosen; the one tool by tool starts with the tools of the one before.
fn toolbar_chosen(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    if state.toolbar == CHOSEN && state.toolbar_before != CHOSEN {
        state.tools = groups_of(&state.toolbar_before)
            .iter()
            .flat_map(|group| group.iter().map(|tool| tool.name().to_owned()))
            .collect();
    }
    state.toolbar_before.clone_from(&state.toolbar);
    chosen(state, cx);
}

/// Renders the editor again with the options chosen, and what depends on them.
fn chosen(_state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    cx.add(EDITOR_FORM);
    cx.add(KNOWN);
    cx.add(TOOLBAR_RUST);
    cx.add(CHOOSER);
    cx.add(SAVED);
    cx.add(VIEWS);
}

/// Tells what the server's cleaning took away from the text of the editor of the modes.
fn removed(cx: &mut EventContext<'_>, report: &CleaningReport) {
    let names = Args::new().with("names", report.to_string());
    cx.notify_with(
        Notification::new(Level::Warning, text_with("rich-text-server-removed", &names))
            .title(text("rich-text-server-title")),
    );
}

/// The event of the page's own telling the headings of the article.
const OUTLINE_EVENT: &str = "outline";

/// The most headings of the outline the page hears.
const MOST_HEADINGS: usize = 50;

/// The most characters of a heading of the outline.
const MOST_HEADING: usize = 200;

/// The path of the outline the server heard.
const OUTLINE: &str = "cases:article_case:outline";

/// The icon of the tool of the keys: a key.
const KEY_ICON: &str =
    r#"<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10"/>"#;

/// The keys of the keyboard, `<kbd>`, a feature of the page's own, which its script `rich_text_editor.js` registers
/// with its tool and Ctrl+Shift+K.
fn keys() -> RichTextExtension {
    RichTextExtension::new("kbd").elements(&["kbd"]).with_tool(
        RichTextExtensionTool::toggle("kbd", "rich-text-kbd")
            .icon(KEY_ICON)
            .shortcut("Mod-Shift-K"),
    )
}

/// The outline, a feature of the page's own writing no HTML, whose script tells the server the headings as they
/// change.
fn outline() -> RichTextExtension {
    RichTextExtension::new("outline")
}

/// The headings the page's script sent, `{"headings": ["…"]}`, kept if within their caps.
fn outline_heard(state: &mut RichTextDemo, cx: &mut EventContext<'_>, value: &serde_json::Value) {
    let Some(sent) = value.get("headings").and_then(serde_json::Value::as_array) else {
        return;
    };
    let headings: Option<Vec<String>> = sent
        .iter()
        .map(|heading| {
            heading
                .as_str()
                .filter(|text| text.chars().count() <= MOST_HEADING)
                .map(str::to_owned)
        })
        .collect();
    if let Some(headings) = headings.filter(|headings| headings.len() <= MOST_HEADINGS) {
        state.outline = Some(headings);
        cx.add(OUTLINE);
    }
}

/// Tells what the editor's schema dropped of what the user pasted.
fn paste_lost(_state: &mut RichTextDemo, cx: &mut EventContext<'_>, report: &CleaningReport) {
    let names = Args::new().with("names", report.to_string());
    cx.notify_with(
        Notification::new(Level::Info, text_with("rich-text-paste-lost", &names)).title(text("rich-text-paste-title")),
    );
}

/// The small button `key` says, of `variant`.
fn small(key: &str, variant: ButtonVariant) -> ButtonOptions {
    ButtonOptions::new(text(key)).variant(variant).size(ButtonSize::Small)
}

/// The page.
pub struct RichTextEditorPage;

impl Page for RichTextEditorPage {
    type Params = ();
    type State = RichTextDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<RichTextDemo> {
        if let Ok(mut kept) = cx.session::<Kept>()
            && kept.visitor.is_empty()
        {
            kept.visitor = new_visitor();
        }
        let article = cx
            .session::<Kept>()
            .ok()
            .and_then(|kept| kept.article.clone())
            .unwrap_or_else(KeptArticle::new);
        let notes = cx
            .session::<Kept>()
            .ok()
            .and_then(|kept| kept.markdown_notes.clone())
            .unwrap_or_else(KeptArticle::notes);
        let writing = cx
            .session::<Kept>()
            .ok()
            .and_then(|kept| kept.writing.clone())
            .unwrap_or_else(KeptArticle::writing);
        Ok(RichTextDemo {
            frame: Frame::of(cx),
            toolbar: TOOLBARS[0].to_owned(),
            toolbar_before: TOOLBARS[0].to_owned(),
            tools: every_tool().map(|tool| tool.name().to_owned()).collect(),
            colors: RichTextColor::ALL
                .iter()
                .map(|color| color_name(color.class()).to_owned())
                .collect(),
            backgrounds: RichTextBackground::ALL
                .iter()
                .map(|color| color_name(color.class()).to_owned())
                .collect(),
            bubble_menu: true,
            count: true,
            highlight: true,
            text: article.text,
            state: article.state,
            saved: article.saved,
            notes: notes.text,
            notes_state: notes.state,
            notes_saved: notes.saved,
            unsafe_html: UNSAFE.to_owned(),
            cleaning: CLEANINGS[1].to_owned(),
            paste_notice: true,
            writing: writing.text,
            writing_state: writing.state,
            writing_saved: writing.saved,
            spellcheck: SPELLCHECKS[0].to_owned(),
            text_language: LANGUAGES[0].to_owned(),
            proofreading: PROOFREADINGS[1].to_owned(),
            ..RichTextDemo::default()
        })
    }

    fn build(state: &RichTextDemo) -> Box<dyn Component<RichTextDemo>> {
        let policy = RichTextEditorOptions {
            extensions: vec![keys(), outline()],
            ..state.options()
        }
        .policy();
        Box::new(RichTextEditorView {
            layout: demo(state.frame.notifications, Demo::shown_by("rich_text_editor.rs")),
            cases: Tabs::new("case", bails::lens!(RichTextDemo => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(rich_text_editor_view::Cases {
                    article_case: Container::new(rich_text_editor_view::cases::ArticleCase {
                        controls: Form::new(rich_text_editor_view::cases::article_case::Controls {
                            toolbar: Dropdown::new(bails::lens!(RichTextDemo => toolbar), |_: &RichTextDemo| {
                                TOOLBARS.map(str::to_owned).to_vec()
                            })
                            .renderer((
                                |key: &String| key.clone(),
                                |key: &String| text(&format!("rich-text-toolbar-{key}")),
                            ))
                            .required()
                            .on_update("change", toolbar_chosen),
                            colors: MultiDropdown::new(bails::lens!(RichTextDemo => colors), |_: &RichTextDemo| {
                                RichTextColor::ALL
                                    .iter()
                                    .map(|color| color_name(color.class()).to_owned())
                                    .collect()
                            })
                            .renderer((|name: &String| name.clone(), |name: &String| color_label(name)))
                            .configure(no_color)
                            .on_update("change", chosen),
                            backgrounds: MultiDropdown::new(
                                bails::lens!(RichTextDemo => backgrounds),
                                |_: &RichTextDemo| {
                                    RichTextBackground::ALL
                                        .iter()
                                        .map(|color| color_name(color.class()).to_owned())
                                        .collect()
                                },
                            )
                            .renderer((|name: &String| name.clone(), |name: &String| color_label(name)))
                            .configure(no_color)
                            .on_update("change", chosen),
                            bubble_menu: CheckBox::new(bails::lens!(RichTextDemo => bubble_menu))
                                .on_update("change", chosen),
                            read_only: CheckBox::new(bails::lens!(RichTextDemo => read_only))
                                .on_update("change", chosen),
                            count: CheckBox::new(bails::lens!(RichTextDemo => count)).on_update("change", chosen),
                            highlight: CheckBox::new(bails::lens!(RichTextDemo => highlight))
                                .on_update("change", chosen),
                            keys: CheckBox::new(bails::lens!(RichTextDemo => keys)).on_update("change", chosen),
                            upload_dialog: CheckBox::new(bails::lens!(RichTextDemo => upload_dialog))
                                .on_update("change", chosen),
                            delete_at_once: CheckBox::new(bails::lens!(RichTextDemo => delete_at_once))
                                .on_update("change", chosen),
                            chooser: Container::new(rich_text_editor_view::cases::article_case::controls::Chooser {
                                tools: CheckBoxMultipleChoice::new(
                                    bails::lens!(RichTextDemo => tools),
                                    |_: &RichTextDemo| every_tool().map(|tool| tool.name().to_owned()).collect(),
                                )
                                .renderer((|name: &String| name.clone(), |name: &String| tool_label(name)))
                                .label_position(LabelPosition::WrapAfter)
                                .on_update("change", chosen),
                            })
                            .visible_when(|state: &RichTextDemo| state.toolbar == CHOSEN)
                            .with_placeholder(),
                        }),
                        toolbar_rust: Container::new(rich_text_editor_view::cases::article_case::ToolbarRust {
                            rust: Label::new(|state: &RichTextDemo| rust_of(&state.toolbar())),
                        })
                        .with_markup_id(),
                        editor_form: Form::new(rich_text_editor_view::cases::article_case::EditorForm {
                            editor: RichTextEditor::new(
                                bails::lens!(RichTextDemo => text),
                                bails::lens!(RichTextDemo => state),
                            )
                            .options_with(RichTextDemo::options)
                            .upload_limit(IMAGE_MAX_SIZE.max(ATTACHMENT_MAX_SIZE))
                            .files(files_of())
                            .max_length(MOST_CHARACTERS)
                            .label("rich-text-article-label")
                            .placeholder("rich-text-placeholder")
                            .on_change(changed)
                            .on_focus(|state: &mut RichTextDemo, cx: &mut EventContext<'_>| {
                                state.focused = state.text.chars().count();
                                hear(state, Heard::Focus, cx);
                            })
                            .on_blur(|state: &mut RichTextDemo, cx: &mut EventContext<'_>| {
                                let now = state.text.chars().count();
                                hear(state, Heard::Blur(state.focused, now), cx);
                            })
                            .on_extension_event(OUTLINE_EVENT, outline_heard)
                            .saved(bails::lens!(RichTextDemo => saved))
                            .on_save(save)
                            .handle(ARTICLE_EDITOR),
                            save: Button::new(save)
                                .drawn_as_button(|_: &RichTextDemo| small("rich-text-save", ButtonVariant::Primary)),
                            heard: Label::new(RichTextDemo::heard).with_markup_id(),
                        })
                        .with_markup_id(),
                        known: Label::new(RichTextDemo::known).with_markup_id(),
                        selection: Label::new(RichTextDemo::selection_heard).with_markup_id(),
                        outline: Label::new(RichTextDemo::outline_heard).with_markup_id(),
                        saved: Container::new(rich_text_editor_view::cases::article_case::Saved {
                            view: RichTextView::new(|state: &RichTextDemo| state.saved.clone(), policy.clone())
                                .highlighted(),
                            html: Label::new(|state: &RichTextDemo| state.saved.clone()),
                        })
                        .with_markup_id(),
                    }),
                    notes_case: Container::new(rich_text_editor_view::cases::NotesCase {
                        notes_form: Form::new(rich_text_editor_view::cases::notes_case::NotesForm {
                            editor: RichTextEditor::new(
                                bails::lens!(RichTextDemo => notes),
                                bails::lens!(RichTextDemo => notes_state),
                            )
                            .options_with(RichTextDemo::notes_options)
                            .upload_limit(IMAGE_MAX_SIZE.max(ATTACHMENT_MAX_SIZE))
                            .files(files_of())
                            .max_length(MOST_CHARACTERS)
                            .label("rich-text-notes-label")
                            .on_change(notes_changed)
                            .on_blur(notes_changed)
                            .saved(bails::lens!(RichTextDemo => notes_saved))
                            .on_save(save_notes)
                            .handle(NOTES_EDITOR),
                            save: Button::new(save_notes)
                                .drawn_as_button(|_: &RichTextDemo| small("rich-text-save", ButtonVariant::Primary)),
                            count: Label::new(|_: &RichTextDemo| String::new()).set_attribute(
                                "data-rich-text-demo-count",
                                |_: &RichTextDemo| {
                                    text_with("rich-text-notes-count", &Args::new().with("characters", "{0}"))
                                },
                            ),
                            status: Label::new(|state: &RichTextDemo| {
                                text(if state.notes_saved_here {
                                    "rich-text-notes-saved"
                                } else {
                                    "rich-text-notes-start"
                                })
                            })
                            .with_markup_id(),
                        }),
                        kept: Container::new(rich_text_editor_view::cases::notes_case::Kept {
                            markdown: Label::new(|state: &RichTextDemo| state.notes.clone()),
                        })
                        .with_markup_id(),
                    }),
                    cleaning_case: Container::new(rich_text_editor_view::cases::CleaningCase {
                        cleaning_form: Form::new(rich_text_editor_view::cases::cleaning_case::CleaningForm {
                            unsafe_html: TextArea::new(bails::lens!(RichTextDemo => unsafe_html))
                                .max_length(MOST_UNSAFE),
                            clean: Button::new(|_: &mut RichTextDemo, cx: &mut EventContext<'_>| cx.add(CLEANED))
                                .drawn_as_button(|_: &RichTextDemo| small("rich-text-clean", ButtonVariant::Primary)),
                        }),
                        cleaned: Container::new(rich_text_editor_view::cases::cleaning_case::Cleaned {
                            html: Label::new(|state: &RichTextDemo| {
                                RichTextPolicy::all().clean(&state.unsafe_html).html.to_string()
                            }),
                            view: RichTextView::new(
                                |state: &RichTextDemo| state.unsafe_html.clone(),
                                RichTextPolicy::all(),
                            ),
                        })
                        .with_markup_id(),
                        modes_form: Form::new(rich_text_editor_view::cases::cleaning_case::ModesForm {
                            cleaning: RadioChoice::new(bails::lens!(RichTextDemo => cleaning), |_: &RichTextDemo| {
                                CLEANINGS.map(str::to_owned).to_vec()
                            })
                            .renderer((
                                |key: &String| key.clone(),
                                |key: &String| text(&format!("rich-text-cleaning-{key}")),
                            ))
                            // the server alone: nothing to render
                            .on_update("change", |_: &mut RichTextDemo, _: &mut EventContext<'_>| {}),
                            paste_notice: CheckBox::new(bails::lens!(RichTextDemo => paste_notice)).on_update(
                                "change",
                                |_: &mut RichTextDemo, cx: &mut EventContext<'_>| {
                                    cx.add(MODES_EDITOR);
                                },
                            ),
                            editor: RichTextEditor::new(
                                bails::lens!(RichTextDemo => sent),
                                bails::lens!(RichTextDemo => sent_state),
                            )
                            .options_with(RichTextDemo::modes_options)
                            .max_length(MOST_UNSAFE)
                            .label("rich-text-paste-label")
                            .on_paste_cleaned(paste_lost)
                            .on_cleaned(
                                |_: &mut RichTextDemo, cx: &mut EventContext<'_>, report: &CleaningReport| {
                                    removed(cx, report);
                                },
                            ),
                            send: Button::new(sent)
                                .drawn_as_button(|_: &RichTextDemo| small("rich-text-send", ButtonVariant::Primary)),
                            send_unsafe: Button::new(sent).drawn_as_button(|_: &RichTextDemo| {
                                small("rich-text-send-unsafe", ButtonVariant::Secondary)
                            }),
                        })
                        .on_error(|_: &mut RichTextDemo, cx: &mut EventContext<'_>| {
                            cx.add(MODES_FORM);
                            cx.add("notifications");
                        })
                        .with_markup_id(),
                        kept: Container::new(rich_text_editor_view::cases::cleaning_case::Kept {
                            html: Label::new(|state: &RichTextDemo| state.sent.clone()),
                        })
                        .with_markup_id(),
                    }),
                    writing_case: Container::new(rich_text_editor_view::cases::WritingCase {
                        writing_controls: Form::new(rich_text_editor_view::cases::writing_case::WritingControls {
                            spellcheck: choice(bails::lens!(RichTextDemo => spellcheck), &SPELLCHECKS, "spellcheck"),
                            text_language: choice(
                                bails::lens!(RichTextDemo => text_language),
                                &LANGUAGES,
                                "text-language",
                            ),
                            proofreading: choice(
                                bails::lens!(RichTextDemo => proofreading),
                                proofreadings(),
                                "proofreading",
                            ),
                        }),
                        writing_form: Form::new(rich_text_editor_view::cases::writing_case::WritingForm {
                            editor: RichTextEditor::new(
                                bails::lens!(RichTextDemo => writing),
                                bails::lens!(RichTextDemo => writing_state),
                            )
                            .options_with(RichTextDemo::writing_options)
                            .proofreader_with(RichTextDemo::proofreader)
                            .suggester(rich_text_writing::people())
                            .suggester(rich_text_writing::topics())
                            .suggester(rich_text_writing::terms())
                            .max_length(MOST_CHARACTERS)
                            .label("rich-text-writing-label")
                            .on_change(writing_changed)
                            .saved(bails::lens!(RichTextDemo => writing_saved))
                            .on_save(save_writing)
                            .handle(WRITING_EDITOR),
                            save: Button::new(save_writing)
                                .drawn_as_button(|_: &RichTextDemo| small("rich-text-save", ButtonVariant::Primary)),
                            status: Label::new(|state: &RichTextDemo| {
                                text(if state.writing_saved_here {
                                    "rich-text-writing-saved"
                                } else {
                                    "rich-text-writing-start"
                                })
                            })
                            .with_markup_id(),
                        })
                        .with_markup_id(),
                        kept: Container::new(rich_text_editor_view::cases::writing_case::Kept {
                            view: RichTextView::new(
                                |state: &RichTextDemo| state.writing.clone(),
                                RichTextDemo::default().writing_options().policy(),
                            ),
                            mentions: Label::new(RichTextDemo::mentions),
                        })
                        .with_markup_id(),
                    }),
                    view_case: Container::new(rich_text_editor_view::cases::ViewCase {
                        article_view: RichTextView::new(|state: &RichTextDemo| state.saved.clone(), policy)
                            .highlighted(),
                        notes_view: MarkdownPreview::of(|state: &RichTextDemo| state.notes_saved.clone())
                            .label("rich-text-notes-label"),
                        writing_view: RichTextView::new(
                            |state: &RichTextDemo| state.writing_saved.clone(),
                            RichTextDemo::default().writing_options().policy(),
                        ),
                    })
                    .with_markup_id(),
                }),
        })
    }
}

/// What the drop-down of a palette without a color chosen says.
fn no_color(options: &mut DropdownOptions) {
    options.placeholder = Some(text("rich-text-no-color"));
}

/// Keeps the text of the editor of the modes, telling what the server's cleaning took away from it, and has the editor
/// show the text kept.
fn sent(state: &mut RichTextDemo, cx: &mut EventContext<'_>) {
    if !state.sent_state.cleaned.is_empty() {
        let report = state.sent_state.cleaned.clone();
        removed(cx, &report);
    }
    state.sent_state.reset();
    cx.add(MODES_FORM);
    cx.add(MODES_KEPT);
}

/// A choice of the writing case among `keys`, each said by its text, rendering the editor again as it changes.
fn choice<L>(lens: L, keys: &'static [&'static str], name: &'static str) -> impl Component<RichTextDemo>
where
    L: bails::Lens<RichTextDemo, Target = String> + 'static,
{
    Dropdown::new(lens, move |_: &RichTextDemo| {
        keys.iter().map(|key| (*key).to_owned()).collect()
    })
    .renderer((
        |key: &String| key.clone(),
        move |key: &String| text(&format!("rich-text-{name}-{key}")),
    ))
    .required()
    .on_update("change", |_: &mut RichTextDemo, cx: &mut EventContext<'_>| {
        cx.add(WRITING_FORM)
    })
}
