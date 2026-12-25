//! Advanced Widgets' code editor (#421): a form field whose value is its text, drawn in the browser by CodeMirror 6,
//! its selection, scroll and size kept in the page state through a lens; a `<textarea>` without JavaScript. It tells
//! whether its text has changes not saved, against the text last saved, as `data-modified` on its element, which the
//! [`Tabs`](crate::Tabs) mark; and shows the problems a check of the server's finds in the text, as [`json_problems`]
//! does for JSON, underlined and listed along its bottom.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use bails::form::{Field, FormPart, Level, ValidationError, Validator};
use bails::handle::Address;
use bails::markup::ElementKind;
use bails::{
    Args, Binding, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup, Mode, Named,
    PageContext, Place, RenderContext, Result,
};
use serde::{Deserialize, Serialize};

use crate::editor_sends::SentSends;
use crate::resizable::{self, Bounds, RESIZE_EVENT};
use crate::{EditorSends, ResizableSize, ResizeAxis, assets, input, modules, scrollbar};

/// The event the module sends, a while after the user typed, selected or scrolled, with the view and, when it
/// changed, the text.
pub const CHANGE_EVENT: &str = "code-change";

/// The event the module sends as the editor takes the focus.
pub const FOCUS_EVENT: &str = "code-focus";

/// The event the module sends as the focus leaves the editor, with the view and, when it changed, the text.
pub const BLUR_EVENT: &str = "code-blur";

/// The event the module sends on Ctrl+S, or ⌘+S, with the view and, when it changed, the text.
pub const SAVE_EVENT: &str = "code-save";

/// The most characters an editor takes unless it [says another number](CodeEditor::max_length).
pub const CODE_EDITOR_MAX_LENGTH: usize = 65_536;

/// The most ranges a selection the browser sends holds.
pub const MOST_RANGES: usize = 100;

/// The most pixels a scroll the browser sends holds.
pub const MOST_SCROLL: u32 = 10_000_000;

/// The attribute the module finds an editor by, its options as JSON.
const OPTIONS_ATTRIBUTE: &str = "data-antilia-code-editor";

/// The attribute of the view the editor starts with, as JSON.
const VIEW_ATTRIBUTE: &str = "data-antilia-code-view";

/// The attribute the module finds an editor by when the server [calls](CodeEditorAt) it, and a
/// [preview](crate::MarkdownPreview) the editor it follows: the markup id of the editor's path.
pub(crate) const KEY_ATTRIBUTE: &str = "data-antilia-code-key";

/// The attribute of whether the text has changes not saved.
pub(crate) const MODIFIED_ATTRIBUTE: &str = "data-modified";

/// The attribute of the text last saved, while the text differs from it.
const SAVED_ATTRIBUTE: &str = "data-antilia-code-saved";

/// The attribute of the problems the editor starts with, as JSON: `[[from, to, message], …]`, `from` and `to` null for
/// one about the whole text.
const ERRORS_ATTRIBUTE: &str = "data-antilia-code-errors";

/// The attribute of an editor whose text the form refused, whose problems an editor that stays shows too.
const REFUSED_ATTRIBUTE: &str = "data-antilia-code-refused";

/// The function of the module that takes the text last saved, which [`CodeEditorAt::saved`] calls.
pub const SAVED_CALL: &str = "antilia-code-editor-saved";

/// The function of the module that shows the problems of the text, which [`CodeEditorAt::problems`] calls.
pub const ERRORS_CALL: &str = "antilia-code-editor-errors";

/// The most problems an editor shows.
pub const MOST_PROBLEMS: usize = 100;

/// The phrases of CodeMirror's, and the keys of their texts.
const PHRASES: [(&str, &str); 29] = [
    ("Find", "antilia-code-editor-find"),
    ("Replace", "antilia-code-editor-replace"),
    ("next", "antilia-code-editor-next"),
    ("previous", "antilia-code-editor-previous"),
    ("all", "antilia-code-editor-all"),
    ("match case", "antilia-code-editor-match-case"),
    ("regexp", "antilia-code-editor-regexp"),
    ("by word", "antilia-code-editor-by-word"),
    ("replace", "antilia-code-editor-replace-one"),
    ("replace all", "antilia-code-editor-replace-all"),
    ("close", "antilia-code-editor-close"),
    ("current match", "antilia-code-editor-current-match"),
    ("on line", "antilia-code-editor-on-line"),
    ("replaced $ matches", "antilia-code-editor-replaced-matches"),
    ("replaced match on line $", "antilia-code-editor-replaced-match"),
    ("Go to line", "antilia-code-editor-go-to-line"),
    ("go", "antilia-code-editor-go"),
    ("Control character", "antilia-code-editor-control-character"),
    ("Selection deleted", "antilia-code-editor-selection-deleted"),
    ("folded code", "antilia-code-editor-folded-code"),
    ("unfold", "antilia-code-editor-unfold"),
    ("Fold line", "antilia-code-editor-fold-line"),
    ("Unfold line", "antilia-code-editor-unfold-line"),
    ("Folded lines", "antilia-code-editor-folded-lines"),
    ("Unfolded lines", "antilia-code-editor-unfolded-lines"),
    ("to", "antilia-code-editor-to"),
    ("Diagnostics", "antilia-code-editor-diagnostics"),
    ("No diagnostics", "antilia-code-editor-no-diagnostics"),
    ("Errors in the text", "antilia-code-editor-errors"),
];

/// A range of the selection: where it started and where it ends, the cursor, each an offset in the text counted in
/// UTF-16 code units, as the browser counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeRange {
    /// Where the range started.
    pub anchor: u32,
    /// Where it ends: the cursor.
    pub head: u32,
}

impl CodeRange {
    /// The characters, in UTF-16 code units, the range holds.
    pub fn len(self) -> u32 {
        self.anchor.abs_diff(self.head)
    }

    /// Whether it is a cursor alone.
    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

/// What the browser shows of the text: the selection, the scroll and the size; with the text, the state of an
/// editor the server keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeView {
    /// The ranges of the selection; none for the cursor at the start.
    pub ranges: Vec<CodeRange>,
    /// The index of the main range among them.
    pub main: u32,
    /// The pixels scrolled down.
    pub top: u32,
    /// The pixels scrolled to the right.
    pub left: u32,
    /// The size the user gave the editor.
    pub size: ResizableSize,
    /// Changed by [`reset`](Self::reset), so the browser takes the text and the view the server holds.
    pub revision: u32,
}

impl CodeView {
    /// The main range, the cursor at the start without one.
    pub fn main_range(&self) -> CodeRange {
        self.ranges.get(self.main as usize).copied().unwrap_or_default()
    }

    /// The characters selected, in UTF-16 code units, in all the ranges.
    pub fn selected(&self) -> u32 {
        self.ranges.iter().map(|range| range.len()).sum()
    }

    /// Puts the cursor at the start, scrolled to the top, and has the browser take the text and the view the server
    /// holds: for a text the server changed. The size stays.
    pub fn reset(&mut self) {
        self.ranges.clear();
        self.main = 0;
        self.top = 0;
        self.left = 0;
        self.revision = self.revision.wrapping_add(1);
    }
}

/// The line and the column, each counted from 1, of `offset` in `text`, an offset in UTF-16 code units as the
/// browser counts them; the end of the text for one past it.
pub fn line_column(text: &str, offset: u32) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    let mut units = 0;
    for character in text.chars() {
        if units >= offset as usize {
            break;
        }
        units += character.len_utf16();
        if character == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

/// The UTF-16 code units of `text`, as the browser counts its length.
fn units(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The grammar an editor highlights its text by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CodeLanguage {
    /// None: plain text.
    #[default]
    Plain,
    /// Java.
    Java,
    /// JavaScript.
    JavaScript,
    /// TypeScript.
    TypeScript,
    /// JSON.
    Json,
    /// Markdown, its fenced code in the grammars above.
    Markdown,
    /// A grammar of the page's own, which its script gives the module under this name: lower-case ASCII letters,
    /// digits and `-`, a letter first, at most 32.
    Page(Cow<'static, str>),
    /// A grammar of the page's own as [`Page`](Self::Page), whose script the editor brings with it.
    Scripted {
        /// The name the script gives the grammar under.
        name: Cow<'static, str>,
        /// The URL of the script, an ES module.
        script: Cow<'static, str>,
    },
}

impl CodeLanguage {
    /// The grammar the ES module at `script` gives under `name`, which the editor brings with it.
    pub fn scripted(name: impl Into<Cow<'static, str>>, script: impl Into<Cow<'static, str>>) -> Self {
        Self::Scripted {
            name: name.into(),
            script: script.into(),
        }
    }

    /// Its name in the markup, empty for plain text.
    pub fn name(&self) -> &str {
        match self {
            Self::Plain => "",
            Self::Java => "java",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Json => "json",
            Self::Markdown => "markdown",
            Self::Page(name) | Self::Scripted { name, .. } => name,
        }
    }

    fn checked(&self) -> Result<&str> {
        let name = self.name();
        let valid = match self {
            Self::Page(name) | Self::Scripted { name, .. } => {
                (1..=32).contains(&name.len())
                    && name.starts_with(|first: char| first.is_ascii_lowercase())
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            }
            _ => true,
        };
        if valid {
            Ok(name)
        } else {
            Err(Error::new(
                ErrorKind::Internal,
                format!("a code editor's grammar has no name `{name}`: lower-case ASCII letters, digits and -"),
            ))
        }
    }
}

/// How an editor shows and takes its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeEditorOptions {
    /// The grammar; plain text by default.
    pub language: CodeLanguage,
    /// Whether the lines are numbered; yes by default.
    pub line_numbers: bool,
    /// Whether blocks fold; yes by default.
    pub folding: bool,
    /// Whether the user only reads the text, which the server then keeps as it is; no by default.
    pub read_only: bool,
    /// Whether the user selects the text and moves the cursor in it; yes by default. A text not selectable is read
    /// only too.
    pub selectable: bool,
    /// Whether long lines wrap; no by default.
    pub wrap: bool,
    /// The columns of a tab, 1 to 16; 4 by default.
    pub tab_size: u8,
    /// The edge, or the corner, the user resizes the editor by; its bottom edge by default, `None` for not at all.
    pub resize: Option<ResizeAxis>,
    /// Whether leaving the editor with changes not saved, or with problems shown, asks the server to save, as Ctrl+S
    /// does ([`on_save`](CodeEditor::on_save)); no by default. The changes are told against the text
    /// [last saved](CodeEditor::saved).
    pub save_on_blur: bool,
    /// What makes the editor send its state, and after how long.
    pub sends: EditorSends,
}

impl Default for CodeEditorOptions {
    fn default() -> Self {
        Self {
            language: CodeLanguage::Plain,
            line_numbers: true,
            folding: true,
            read_only: false,
            selectable: true,
            wrap: false,
            tab_size: 4,
            resize: Some(ResizeAxis::Vertical),
            save_on_blur: false,
            sends: EditorSends::default(),
        }
    }
}

impl CodeEditorOptions {
    /// The default options, in `language`.
    pub fn of(language: CodeLanguage) -> Self {
        Self {
            language,
            ..Self::default()
        }
    }

    fn takes_text(&self) -> bool {
        !self.read_only && self.selectable
    }
}

/// The options as the module reads them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sent<'a> {
    language: &'a str,
    line_numbers: bool,
    folding: bool,
    read_only: bool,
    selectable: bool,
    wrap: bool,
    tab_size: u8,
    disabled: bool,
    save_on_blur: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    sends: Option<SentSends>,
    placeholder: Option<String>,
    label: Option<String>,
    phrases: std::collections::BTreeMap<&'static str, String>,
    revision: u32,
}

/// The view as the module reads it.
#[derive(Serialize)]
struct SentView {
    ranges: Vec<[u32; 2]>,
    main: u32,
    top: u32,
    left: u32,
}

type Handler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;
type Options<S> = Arc<dyn Fn(&S) -> CodeEditorOptions + Send + Sync>;
type Saved<S> = Arc<dyn Fn(&S) -> Option<String> + Send + Sync>;
type Check<S> = Arc<dyn Fn(&S, &str) -> Vec<CodeProblem> + Send + Sync>;

/// A problem of an editor's text, which the editor underlines and lists along its bottom: where it is, in UTF-16 code
/// units as the browser counts, and the key of its message among the page's texts, with its arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeProblem {
    /// Where it starts.
    pub from: u32,
    /// Where it ends; at `from` for a place.
    pub to: u32,
    /// The key of its message.
    pub key: Cow<'static, str>,
    /// The arguments of its message.
    pub args: Args,
}

/// The problems as the module reads them, their messages in the language of the page, at most [`MOST_PROBLEMS`].
fn sent_problems(
    problems: &[CodeProblem],
    text: impl Fn(&str, &Args) -> Result<String>,
) -> Result<Vec<serde_json::Value>> {
    let mut sent = Vec::with_capacity(problems.len().min(MOST_PROBLEMS));
    for problem in problems.iter().take(MOST_PROBLEMS) {
        let from = problem.from.min(problem.to);
        sent.push(serde_json::json!([
            from,
            problem.to.max(from),
            text(&problem.key, &problem.args)?
        ]));
    }
    Ok(sent)
}

/// The text as the browser holds it, whose line breaks are one character each.
fn browser_text(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// The error of a field whose text has `problem`.
fn refusal(problem: CodeProblem) -> ValidationError {
    problem
        .args
        .iter()
        .fold(ValidationError::new(problem.key), |error, (name, value)| {
            error.with(name.to_owned(), value.clone())
        })
}

/// A code editor: a form field whose value is the text where `text` reaches, the selection, the scroll and the size
/// the user gave it where `view` reaches, drawn by CodeMirror 6 in the browser, which tells the server of them as the
/// user works; a `<textarea>` without JavaScript.
///
/// Its template's element is a `<div>`, which holds the `<textarea>` the component writes, named as the field. The
/// form posts the text; and the module sends it, with the view, a while after the user typed, selected or scrolled
/// ([`on_change`](Self::on_change)), as the focus leaves the editor ([`on_blur`](Self::on_blur)) and on Ctrl+S
/// ([`on_save`](Self::on_save)); [`sends`](CodeEditorOptions::sends) chooses among them, and the wait. The text of an
/// editor [read only](CodeEditorOptions::read_only) stays as the server has it, whatever is sent.
///
/// The browser keeps its editor while an Ajax update writes it with the same options: a text the server changes
/// shows once it [resets the view](CodeView::reset).
///
/// ```
/// use antilia_widgets::{CodeEditor, CodeEditorOptions, CodeLanguage, CodeView};
///
/// #[derive(Default)]
/// struct Sources {
///     java: String,
///     view: CodeView,
/// }
///
/// let editor = CodeEditor::new(bails::lens!(Sources => java), bails::lens!(Sources => view))
///     .options(CodeEditorOptions::of(CodeLanguage::Java))
///     .label("sources-java");
/// # let _ = editor;
/// ```
pub struct CodeEditor<S, T, V, K = Place> {
    text: T,
    view: V,
    options: Options<S>,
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
    check: Option<Check<S>>,
    required: bool,
    validators: Vec<Box<dyn Validator<String>>>,
    show_errors: bool,
    _kind: PhantomData<fn() -> K>,
}

impl<S, T, V, K> CodeEditor<S, T, V, K>
where
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = CodeView>,
{
    /// An editor of the text where `text` reaches, its view where `view` does, with the default options.
    pub fn new(text: T, view: V) -> Self {
        Self {
            text,
            view,
            options: Arc::new(|_| CodeEditorOptions::default()),
            max_length: CODE_EDITOR_MAX_LENGTH,
            label: None,
            placeholder: None,
            width: Bounds {
                min: Some(160),
                max: None,
            },
            height: Bounds {
                min: Some(64),
                max: None,
            },
            on_change: None,
            on_focus: None,
            on_blur: None,
            on_save: None,
            saved: None,
            check: None,
            required: false,
            validators: Vec::new(),
            show_errors: true,
            _kind: PhantomData,
        }
    }
}

impl<S, T, V, K> CodeEditor<S, T, V, K> {
    /// The same editor, with `options`.
    pub fn options(mut self, options: CodeEditorOptions) -> Self {
        self.options = Arc::new(move |_| options.clone());
        self
    }

    /// The same editor, with the options `options` gives for the page state: an editor whose options change writes
    /// it anew.
    pub fn options_with(mut self, options: impl Fn(&S) -> CodeEditorOptions + Send + Sync + 'static) -> Self {
        self.options = Arc::new(options);
        self
    }

    /// The same editor, which takes at most `max` characters, in place of [`CODE_EDITOR_MAX_LENGTH`]: a text that
    /// goes into the page's state may need a larger [`state_limit`](bails::AppBuilder::state_limit) too.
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

    /// The smallest and the largest width the user gives the editor, 160 pixels at least by default.
    pub fn width_between(mut self, min: u32, max: Option<u32>) -> Self {
        self.width = Bounds {
            min: Some(min.min(resizable::MOST_PIXELS)),
            max: max.map(|max| max.min(resizable::MOST_PIXELS)),
        };
        self
    }

    /// The smallest and the largest height the user gives the editor, 64 pixels at least by default.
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

    /// Runs `handler` once the focus left the editor, its text and its view in the page state.
    pub fn on_blur(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_blur = Some(Arc::new(handler));
        self
    }

    /// Runs `handler` once the user asked to save, with Ctrl+S or ⌘+S, the text and the view in the page state; and
    /// as the user leaves the editor with changes not saved, with [`save_on_blur`](CodeEditorOptions::save_on_blur).
    /// The handler that saves tells the browser with [`CodeEditorAt::saved`].
    pub fn on_save(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_save = Some(Arc::new(handler));
        self
    }

    /// The same editor, which tells whether its text has changes not saved against the text where `saved` reaches:
    /// as `data-modified` on its element, which the [`Tabs`](crate::Tabs) around it mark, and the browser keeps
    /// telling as the user types.
    pub fn saved<L>(mut self, saved: L) -> Self
    where
        L: Lens<S, Target = String> + Send + Sync + 'static,
    {
        self.saved = Some(Arc::new(move |state| saved.get(state).cloned()));
        self
    }

    /// The same editor, whose text `check` finds the problems of, as [`json_problems`] does: as it is written, and as
    /// the user leaves it or saves it, before the handlers run. The editor underlines each problem and lists it along
    /// its bottom, each a button that takes the user there, until the check finds none. The form refuses a text with
    /// problems (#1235); the handlers of the editor's own events run all the same. An empty text is not checked:
    /// [`required`](Self::required) refuses it.
    pub fn check(mut self, check: impl Fn(&S, &str) -> Vec<CodeProblem> + Send + Sync + 'static) -> Self {
        self.check = Some(Arc::new(check));
        self
    }

    /// The same editor, whose text must not be left empty, nor hold only spaces.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same editor, whose text `validator` checks too as the form is sent, after those it has, once the
    /// [check](Self::check) finds no problem. The first that fails gives the error, which the editor lists. Its most
    /// characters are the `maxlength`, when fewer than [the editor's](Self::max_length).
    pub fn validator(mut self, validator: impl Validator<String> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The same editor, which shows its problems and the errors of its form's validation in itself, as by default, or
    /// leaves them to the page's feedback panels.
    pub fn show_errors(mut self, show: bool) -> Self {
        self.show_errors = show;
        self
    }

    /// The problems the check finds in `text`, at their places in the browser's.
    fn problems_of(&self, state: &S, text: &str) -> Vec<CodeProblem> {
        match &self.check {
            Some(check) if !text.is_empty() => check(state, &browser_text(text)),
            _ => Vec::new(),
        }
    }
}

/// A code editor, as an event's handler tells the browser of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeEditorAt {
    editor: Address,
}

impl CodeEditorAt {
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

    /// Shows `problems` in the browser's editor, in place of those it shows; none takes them away.
    pub fn problems(&self, cx: &mut EventContext<'_>, problems: &[CodeProblem]) -> Result<()> {
        let sent = sent_problems(problems, |key, args| cx.text_with(key, args))?;
        cx.call_on_named(self.editor.clone(), ERRORS_CALL, move |id| {
            vec![id.into(), sent.clone().into()]
        });
        Ok(())
    }
}

/// An error of kind [`BadRequest`](ErrorKind::BadRequest) about what an event sent.
fn bad(what: impl Into<String>) -> Error {
    Error::new(ErrorKind::BadRequest, what.into())
}

/// A number an event sends, at most `most`; zero when it is not there.
fn number(cx: &EventContext<'_>, name: &str, most: u32) -> Result<u32> {
    let value = cx.param::<String>(name)?.unwrap_or_default();
    if value.is_empty() {
        return Ok(0);
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|number| *number <= most)
        .ok_or_else(|| bad(format!("a code editor has no {name} `{value}`")))
}

/// The ranges an event sends, `anchor:head` separated by commas, each within `length`.
fn ranges(cx: &EventContext<'_>, length: usize) -> Result<Vec<CodeRange>> {
    let value = cx.param::<String>("ranges")?.unwrap_or_default();
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let wrong = || bad(format!("a code editor has no selection `{value}`"));
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() > MOST_RANGES {
        return Err(wrong());
    }
    parts
        .into_iter()
        .map(|part| {
            let (anchor, head) = part.split_once(':').ok_or_else(wrong)?;
            let offset = |text: &str| {
                text.parse::<u32>()
                    .ok()
                    .filter(|offset| *offset as usize <= length)
                    .ok_or_else(wrong)
            };
            Ok(CodeRange {
                anchor: offset(anchor)?,
                head: offset(head)?,
            })
        })
        .collect()
}

impl<S, T, V, K> CodeEditor<S, T, V, K>
where
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = CodeView>,
{
    /// Takes what an event sent, the text when it is there and the editor takes it, and the view, into the page state.
    fn take(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let options = (self.options)(state);
        if let Some(text) = cx.param::<String>("text")? {
            if browser_text(&text).chars().count() > self.max_length {
                return Err(bad(format!(
                    "a code editor takes at most {} characters",
                    self.max_length
                )));
            }
            if options.takes_text() {
                self.text.write(state, text);
            }
        }
        let length = self.text.read(state, |text| units(text)).unwrap_or(0);
        let ranges = ranges(cx, length)?;
        let main = number(cx, "main", MOST_RANGES as u32)?;
        if main as usize >= ranges.len().max(1) {
            return Err(bad(format!("a code editor has no range {main}")));
        }
        let top = number(cx, "top", MOST_SCROLL)?;
        let left = number(cx, "left", MOST_SCROLL)?;
        let view = self
            .view
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the view of the code editor is not there"))?;
        view.ranges = ranges;
        view.main = main;
        view.top = top;
        view.left = left;
        cx.keep_page();
        Ok(())
    }

    fn resize(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let Some(axis) = (self.options)(state).resize else {
            return Err(bad("a code editor that is not resizable was resized"));
        };
        let size = resizable::sent(cx, axis, self.width, self.height)?;
        let view = self
            .view
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the view of the code editor is not there"))?;
        view.size = size;
        cx.keep_page();
        Ok(())
    }

    /// Shows the problems the check finds in the text, if the editor has one.
    fn check_text(&self, state: &S, cx: &mut EventContext<'_>) -> Result<()> {
        if self.check.is_some() && self.show_errors {
            let text = self.text.read(state, Clone::clone).unwrap_or_default();
            if self.required && text.trim().is_empty() {
                // What the form said of it still holds.
                return Ok(());
            }
            let problems = self.problems_of(state, &text);
            CodeEditorAt::new(cx.path().clone()).problems(cx, &problems)?;
        }
        Ok(())
    }

    /// Writes the text of `input` into `state` unless it is missing, the check finds problems or a validator refuses it.
    fn take_input(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError> {
        if !(self.options)(state).takes_text() {
            return Ok(());
        }
        let text = input.first().cloned().unwrap_or_default();
        if text.trim().is_empty() && (self.required || cx.is_required()) {
            return Err(input::required());
        }
        let problems = self.problems_of(state, &text);
        ValidationError::all(problems.into_iter().take(MOST_PROBLEMS).map(refusal))?;
        if !text.is_empty() {
            for validator in &self.validators {
                validator.validate_in(&text, cx)?;
            }
        }
        self.text.write(state, text);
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
                self.check_text(state, cx)?;
                &self.on_blur
            }
            SAVE_EVENT => {
                self.take(state, cx)?;
                self.check_text(state, cx)?;
                &self.on_save
            }
            RESIZE_EVENT => {
                self.resize(state, cx)?;
                &self.on_change
            }
            FOCUS_EVENT => {
                // The page stays as it is unless the handler says otherwise.
                cx.keep_page();
                &self.on_focus
            }
            _ => return Ok(false),
        };
        if let Some(handler) = handler {
            handler(state, cx);
        }
        Ok(true)
    }
}

impl<S, T, V, K> Component<S> for CodeEditor<S, T, V, K>
where
    S: Send + Sync,
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = CodeView>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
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
                format!("{}: a CodeEditor needs a <div> of its own", markup.location()),
            ));
        };
        let options = (self.options)(state);
        let view = self.view.get(state).cloned().unwrap_or_default();
        let enabled = cx.is_enabled();
        let text = match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self.text.read(state, Clone::clone).unwrap_or_default(),
        };
        let name = cx.field_name();
        let mut phrases = std::collections::BTreeMap::new();
        for (phrase, key) in PHRASES {
            phrases.insert(phrase, cx.text(key)?);
        }
        let sent = Sent {
            language: options.language.checked()?,
            line_numbers: options.line_numbers,
            folding: options.folding,
            read_only: options.read_only,
            selectable: options.selectable,
            wrap: options.wrap,
            tab_size: options.tab_size.clamp(1, 16),
            disabled: !enabled,
            save_on_blur: options.save_on_blur,
            sends: options.sends.sent(),
            placeholder: self.placeholder.as_deref().map(|key| cx.text(key)).transpose()?,
            label: self.label.as_deref().map(|key| cx.text(key)).transpose()?,
            phrases,
            revision: view.revision,
        };
        let json = serde_json::to_string(&sent)
            .map_err(|error| Error::internal("cannot write the options of a code editor", error))?;
        let view_json = serde_json::to_string(&SentView {
            ranges: view.ranges.iter().map(|range| [range.anchor, range.head]).collect(),
            main: view.main,
            top: view.top,
            left: view.left,
        })
        .map_err(|error| Error::internal("cannot write the view of a code editor", error))?;
        cx.set_attribute(OPTIONS_ATTRIBUTE, &json);
        cx.set_attribute(VIEW_ATTRIBUTE, &view_json);
        let key = cx.path().markup_id();
        cx.set_attribute(KEY_ATTRIBUTE, &key);
        if let Some(saved) = &self.saved {
            let saved = saved(state).unwrap_or_default();
            let modified = saved != text;
            cx.set_attribute(MODIFIED_ATTRIBUTE, if modified { "true" } else { "false" });
            if modified {
                cx.set_attribute(SAVED_ATTRIBUTE, &saved);
            }
        }
        let mut has_errors = cx.is_invalid();
        if self.show_errors {
            let problems = self.problems_of(state, &text);
            let mut errors = sent_problems(&problems, |key, args| cx.text_with(key, args))?;
            let placed = errors.len();
            let refusals = cx.feedback().messages().iter();
            for message in refusals.filter(|message| message.level() == Level::Error && message.path() == cx.path()) {
                let said = cx.message_text(message)?;
                // The form says the problems of the check too, whose places are known.
                if errors.len() < MOST_PROBLEMS && !errors[..placed].iter().any(|error| error[2] == said) {
                    errors.push(serde_json::json!([null, null, said]));
                }
            }
            if has_errors {
                cx.set_flag(REFUSED_ATTRIBUTE);
            }
            if !errors.is_empty() {
                has_errors = true;
                cx.set_attribute(ERRORS_ATTRIBUTE, &serde_json::Value::Array(errors).to_string());
            }
        }
        let required = self.required || cx.is_required();
        // The edge it resizes by is no option the module reads, yet a change of it writes the editor anew too.
        let resize = options.resize.map_or("", ResizeAxis::name);
        cx.set_attribute(bails::ajax::WIDGET_ATTRIBUTE, &version(&format!("{json}{resize}")));
        if options.read_only || !options.selectable {
            cx.append_attribute("class", "antilia-code-editor-readonly", " ");
        }
        if !options.selectable {
            cx.append_attribute("class", "antilia-code-editor-unselectable", " ");
        }
        if !enabled {
            cx.append_attribute("class", "antilia-code-editor-disabled", " ");
        }
        if let Some(axis) = options.resize {
            let label = cx.text("antilia-code-editor-resize")?;
            resizable::mark_resizable(cx, axis, self.width, self.height, view.size, &label, true);
        }
        if enabled {
            // A save, which the user asked for, veils the page (#1233).
            for event in [CHANGE_EVENT, FOCUS_EVENT, BLUR_EVENT] {
                cx.default_ajax_attributes(event, bails::ajax::AjaxAttributes::new().no_veil());
            }
            for event in [CHANGE_EVENT, FOCUS_EVENT, BLUR_EVENT, SAVE_EVENT] {
                if event == BLUR_EVENT && !options.sends.blur && self.on_blur.is_none() && self.check.is_none() {
                    continue;
                }
                let url = cx.event_url(event);
                cx.set_attribute(format!("{}{event}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
            }
        }
        let path = (cx.mode() == Mode::Development).then(|| cx.path().as_str().to_owned());
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<textarea class=\"antilia-code-editor-field\"");
        if let Some(path) = &path {
            // The tester finds the form control by its component's path.
            out.attribute("bails:path", path);
        }
        out.attribute("id", &format!("{id}-text"));
        out.attribute("name", &name);
        let bounds = self
            .validators
            .iter()
            .filter_map(|validator| validator.text_bounds().max_length);
        let most = bounds.fold(self.max_length, usize::min);
        out.attribute("maxlength", &most.to_string());
        out.attribute("spellcheck", "false");
        if let Some(label) = &sent.label {
            out.attribute("aria-label", label);
        }
        if required {
            out.attribute("aria-required", "true");
        }
        if has_errors {
            out.attribute("aria-invalid", "true");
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

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::RESIZABLE_JS.url());
        head.script(modules::CODE_EDITOR_JS.url());
        if let CodeLanguage::Scripted { script, .. } = (self.options)(state).language {
            head.script(script);
        }
        scrollbar::styles(head);
        for style in [&assets::THEMES_CSS, &assets::RESIZABLE_CSS, &assets::CODE_EDITOR_CSS] {
            head.style(style.url());
        }
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn type_name(&self) -> &'static str {
        "CodeEditor"
    }
}

impl<S, T, V, K> Field<S> for CodeEditor<S, T, V, K>
where
    S: Send + Sync,
    T: Binding<S, K, Value = String>,
    V: Lens<S, Target = CodeView>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.text.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(std::future::ready(self.take_input(input, state, cx)))
    }

    fn max_length(&self) -> Option<usize> {
        Some(self.max_length)
    }
}

/// The version of an editor's element, which changes with its options, so an update writes it anew then only.
pub(crate) fn version(json: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(json.as_bytes());
    digest[..4].iter().map(|byte| format!("{byte:02x}")).collect()
}

impl<S, T, V, K> fmt::Debug for CodeEditor<S, T, V, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodeEditor")
            .field("max_length", &self.max_length)
            .field("label", &self.label)
            .field("placeholder", &self.placeholder)
            .finish_non_exhaustive()
    }
}

/// What is wrong in a text that should be JSON (RFC 8259), whose message has the key [`key`](Self::key).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonProblem {
    /// The text ends too early.
    End,
    /// A value was expected.
    Value,
    /// A name in double quotes was expected.
    Name,
    /// `:` was expected.
    Colon,
    /// `,` or `}` was expected.
    ObjectNext,
    /// `,` or `]` was expected.
    ArrayNext,
    /// Something follows the value.
    Trailing,
    /// A character a string does not take: a control character, or an escape that is not one.
    String,
    /// A number is not written as JSON writes them.
    Number,
}

impl JsonProblem {
    /// The key of its message, which takes `$line`, `$column` and, but at the end, `$found`: `'x'`, or `U+000A` for a
    /// control character.
    pub fn key(self) -> &'static str {
        match self {
            Self::End => "antilia-json-end",
            Self::Value => "antilia-json-value",
            Self::Name => "antilia-json-name",
            Self::Colon => "antilia-json-colon",
            Self::ObjectNext => "antilia-json-object-next",
            Self::ArrayNext => "antilia-json-array-next",
            Self::Trailing => "antilia-json-trailing",
            Self::String => "antilia-json-string",
            Self::Number => "antilia-json-number",
        }
    }
}

/// What a JSON reader expects next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    Value,
    /// A name or `}`, after `{`.
    FirstName,
    /// A name, after `,`.
    Name,
    Colon,
    ObjectNext,
    /// A value or `]`, after `[`.
    FirstValue,
    ArrayNext,
    /// Nothing more but white space.
    Done,
}

/// A JSON reader that finds the first problem of a text, without recursion, however deep the text nests.
struct JsonReader<'a> {
    text: &'a str,
    at: usize,
}

impl JsonReader<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn skip_space(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\n', '\r']).len();
    }

    /// The problem at the reader's place: [`JsonProblem::End`] at the end.
    fn problem(&self, problem: JsonProblem) -> (JsonProblem, usize) {
        let problem = if self.at >= self.text.len() {
            JsonProblem::End
        } else {
            problem
        };
        (problem, self.at)
    }

    /// Reads a string, from its opening quote.
    fn string(&mut self) -> std::result::Result<(), (JsonProblem, usize)> {
        self.at += 1;
        loop {
            let Some(next) = self.peek() else {
                return Err(self.problem(JsonProblem::String));
            };
            match next {
                '"' => {
                    self.at += 1;
                    return Ok(());
                }
                '\\' => {
                    self.at += 1;
                    match self.peek() {
                        Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => self.at += 1,
                        Some('u') => {
                            self.at += 1;
                            for _ in 0..4 {
                                if !self.peek().is_some_and(|digit| digit.is_ascii_hexdigit()) {
                                    return Err(self.problem(JsonProblem::String));
                                }
                                self.at += 1;
                            }
                        }
                        _ => return Err(self.problem(JsonProblem::String)),
                    }
                }
                control if u32::from(control) < 0x20 => return Err(self.problem(JsonProblem::String)),
                other => self.at += other.len_utf8(),
            }
        }
    }

    fn digits(&mut self) -> usize {
        let rest = &self.text[self.at..];
        let count = rest.len() - rest.trim_start_matches(|digit: char| digit.is_ascii_digit()).len();
        self.at += count;
        count
    }

    /// Reads a number, from its sign or its first digit.
    fn number(&mut self) -> std::result::Result<(), (JsonProblem, usize)> {
        if self.peek() == Some('-') {
            self.at += 1;
        }
        match self.peek() {
            Some('0') => self.at += 1,
            Some('1'..='9') => {
                self.digits();
            }
            _ => return Err(self.problem(JsonProblem::Number)),
        }
        if self.peek() == Some('.') {
            self.at += 1;
            if self.digits() == 0 {
                return Err(self.problem(JsonProblem::Number));
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.at += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.at += 1;
            }
            if self.digits() == 0 {
                return Err(self.problem(JsonProblem::Number));
            }
        }
        Ok(())
    }

    /// Reads `true`, `false` or `null`.
    fn literal(&mut self) -> std::result::Result<(), (JsonProblem, usize)> {
        let rest = &self.text[self.at..];
        for word in ["true", "false", "null"] {
            if rest.starts_with(word) {
                self.at += word.len();
                return Ok(());
            }
        }
        let same = ["true", "false", "null"]
            .iter()
            .map(|word| rest.bytes().zip(word.bytes()).take_while(|(a, b)| a == b).count())
            .max()
            .unwrap_or(0);
        self.at += same;
        Err(self.problem(JsonProblem::Value))
    }

    /// The first problem of the text, and the byte where it is.
    fn read(&mut self) -> Option<(JsonProblem, usize)> {
        let mut open: Vec<u8> = Vec::new();
        let mut expect = Expect::Value;
        loop {
            self.skip_space();
            let next = self.peek();
            let mut value_ended = false;
            match expect {
                Expect::Value | Expect::FirstValue => match next {
                    Some(']') if expect == Expect::FirstValue => {
                        self.at += 1;
                        open.pop();
                        value_ended = true;
                    }
                    Some('{') => {
                        self.at += 1;
                        open.push(b'{');
                        expect = Expect::FirstName;
                    }
                    Some('[') => {
                        self.at += 1;
                        open.push(b'[');
                        expect = Expect::FirstValue;
                    }
                    Some('"') => {
                        if let Err(problem) = self.string() {
                            return Some(problem);
                        }
                        value_ended = true;
                    }
                    Some('-' | '0'..='9') => {
                        if let Err(problem) = self.number() {
                            return Some(problem);
                        }
                        value_ended = true;
                    }
                    Some('t' | 'f' | 'n') => {
                        if let Err(problem) = self.literal() {
                            return Some(problem);
                        }
                        value_ended = true;
                    }
                    _ => return Some(self.problem(JsonProblem::Value)),
                },
                Expect::FirstName | Expect::Name => match next {
                    Some('}') if expect == Expect::FirstName => {
                        self.at += 1;
                        open.pop();
                        value_ended = true;
                    }
                    Some('"') => {
                        if let Err(problem) = self.string() {
                            return Some(problem);
                        }
                        expect = Expect::Colon;
                    }
                    _ => return Some(self.problem(JsonProblem::Name)),
                },
                Expect::Colon => match next {
                    Some(':') => {
                        self.at += 1;
                        expect = Expect::Value;
                    }
                    _ => return Some(self.problem(JsonProblem::Colon)),
                },
                Expect::ObjectNext => match next {
                    Some(',') => {
                        self.at += 1;
                        expect = Expect::Name;
                    }
                    Some('}') => {
                        self.at += 1;
                        open.pop();
                        value_ended = true;
                    }
                    _ => return Some(self.problem(JsonProblem::ObjectNext)),
                },
                Expect::ArrayNext => match next {
                    Some(',') => {
                        self.at += 1;
                        expect = Expect::Value;
                    }
                    Some(']') => {
                        self.at += 1;
                        open.pop();
                        value_ended = true;
                    }
                    _ => return Some(self.problem(JsonProblem::ArrayNext)),
                },
                Expect::Done => {
                    return next.map(|_| (JsonProblem::Trailing, self.at));
                }
            }
            if value_ended {
                expect = match open.last() {
                    None => Expect::Done,
                    Some(b'{') => Expect::ObjectNext,
                    Some(_) => Expect::ArrayNext,
                };
            }
        }
    }
}

/// The problems of a text that should be JSON, as a [check](CodeEditor::check) finds them: the first one, if any, at
/// its place, with the arguments of its message.
///
/// ```
/// use antilia_widgets::code_editor::json_problems;
///
/// assert!(json_problems(r#"{ "tabSize": 4 }"#).is_empty());
/// let problems = json_problems("{ \"tabSize\": 4,\n  }");
/// assert_eq!(problems[0].key, "antilia-json-name");
/// assert_eq!((problems[0].from, problems[0].to), (18, 19));
/// ```
pub fn json_problems(text: &str) -> Vec<CodeProblem> {
    let Some((problem, at)) = (JsonReader { text, at: 0 }).read() else {
        return Vec::new();
    };
    let before = &text[..at];
    let line = before.matches('\n').count() + 1;
    let column = before[before.rfind('\n').map_or(0, |newline| newline + 1)..]
        .chars()
        .count()
        + 1;
    let from = units(before) as u32;
    let found = text[at..].chars().next();
    let mut args = Args::new().with("line", line).with("column", column);
    if let Some(found) = found.filter(|_| problem != JsonProblem::End) {
        let shown = if found.is_control() {
            format!("U+{:04X}", u32::from(found))
        } else {
            format!("'{found}'")
        };
        args = args.with("found", shown);
    }
    vec![CodeProblem {
        from,
        to: from + found.map_or(0, |found| found.len_utf16() as u32),
        key: Cow::Borrowed(problem.key()),
        args,
    }]
}
