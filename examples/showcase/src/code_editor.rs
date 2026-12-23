//! Code editor, `/code-editor`: a sample in each language, the log in a grammar of the page's own, its text, cursor,
//! selection, scroll and size kept by the server in the session and told below it, the editor's options chosen above
//! it; notes in Markdown beside their preview; files in tabs, marked while changed, asking before one with changes
//! closes; settings in JSON, checked and saved as the user leaves them.

use std::collections::BTreeMap;

use antilia_widgets::code_editor::{json_problems, line_column};
use antilia_widgets::tabs::{Closing, TabsAt};
use antilia_widgets::{
    Button as WidgetButton, ButtonExt, ButtonOptions, ButtonSize, ButtonVariant, CodeEditor, CodeEditorAt,
    CodeEditorOptions, CodeLanguage, CodeView, ConfirmDiscard, DialogState, Dropdown, MarkdownPreview, NotifyExt,
    Resizable, ResizableSize, ResizeAxis, SplitPane, SplitPanel, SplitPanelAt, SplitSize, SplitState, Tabs,
};
use bails::form::Level;
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, Form, Handle, Label, Lens, ListView,
    Page, PageContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::code_samples::{FILES, NOTES, NOTES_NAME, SAMPLES, SETTINGS, SETTINGS_NAME, Sample};
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("code_editor.html")]
struct CodeEditorView;

/// The form of the editor, which the options render again.
const EDITOR_FORM: &str = "cases:editor_case:editor_form";
const EDITOR: Handle = Handle::new();

/// What the server heard last.
const HEARD: &str = "cases:editor_case:editor_form:heard";

/// What the server knows of the sample shown.
const KNOWN: &str = "cases:editor_case:known";

/// The most characters a sample takes, so that its text, in UTF-8, fits in the page's state.
const MOST_CHARACTERS: usize = 10_000;

/// How the editor resizes, in the order of the drop-down.
const RESIZES: [&str; 4] = ["vertical", "horizontal", "both", "none"];

/// The editor of the notes, which the preview follows.
const NOTES_EDITOR: Handle = Handle::new();

/// The editor and the preview, side by side.
const NOTES_SPLIT: Handle = Handle::new();

/// The preview, written anew when it comes in step or out of it.
const PREVIEW: &str = "cases:notes_case:notes_form:split:panel:second";

/// The button that hides or shows the preview.
const TOGGLE_PREVIEW: &str = "cases:notes_case:notes_form:toggle_preview";

/// What happened to the notes.
const NOTES_STATUS: &str = "cases:notes_case:notes_status";

/// The tabs of the files.
const FILES_TABS: Handle = Handle::new();

/// The editor of each file: the one beside the button that saves it.
const FILE_EDITOR: Handle = Handle::new();

/// What happened to the files.
const FILES_STATUS: &str = "cases:files_case:files_status";

/// The dialog that asks before a file with changes closes.
const CLOSING_DIALOG: &str = "cases:files_case:closing_dialog";

/// The form of the settings, which the check boxes render again.
const JSON_FORM: &str = "cases:json_case:json_form";

/// The editor of the settings.
const JSON_EDITOR: Handle = Handle::new();

/// What happened to the settings.
const JSON_STATUS: &str = "cases:json_case:json_form:json_status";

/// The notes in Markdown as the user left them, kept in the session, and how they show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptNotes {
    /// Their text.
    pub text: String,
    /// The text they were last saved with.
    pub saved: String,
    /// What their editor showed.
    pub view: CodeView,
    /// The height the user gave the editor and the preview.
    pub size: ResizableSize,
    /// Where the divider between them is, and which of them is hidden.
    pub split: SplitState,
    /// Whether the preview keeps in step with the editor.
    pub in_step: bool,
}

impl Default for KeptNotes {
    fn default() -> Self {
        Self {
            text: NOTES.to_owned(),
            saved: NOTES.to_owned(),
            view: CodeView::default(),
            size: ResizableSize::default(),
            split: SplitState::default(),
            in_step: false,
        }
    }
}

/// The settings in JSON as the user left them, kept in the session, and how they are saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptSettings {
    /// Their text.
    pub text: String,
    /// The text they were last saved with.
    pub saved: String,
    /// What their editor showed.
    pub view: CodeView,
    /// Whether leaving the editor saves them.
    pub save_on_blur: bool,
    /// Whether the user only reads them.
    pub read_only: bool,
}

impl Default for KeptSettings {
    fn default() -> Self {
        Self {
            text: SETTINGS.to_owned(),
            saved: SETTINGS.to_owned(),
            view: CodeView::default(),
            save_on_blur: true,
            read_only: false,
        }
    }
}

/// A file open in a tab: the key of its sample, its text, the text it was last saved with, what its editor shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenFile {
    /// The key of its sample, the key of its tab.
    pub key: String,
    /// Its text.
    pub text: String,
    /// The text it was last saved with.
    pub saved: String,
    /// What its editor shows.
    pub view: CodeView,
}

/// What happened to the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotesSaid {
    /// They were saved.
    Saved,
    /// The preview was hidden.
    PreviewHidden,
    /// The editor was hidden.
    EditorHidden,
    /// The one hidden was shown again.
    BothShown,
}

/// What happened to a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilesSaid {
    /// It was saved.
    Saved(String),
    /// It was closed.
    Closed(String),
}

/// What happened to the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JsonSaid {
    /// They were saved, well formed.
    Saved,
    /// They were not saved: their JSON has an error.
    Invalid,
}

/// A sample as the user left it, kept in the session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptSample {
    /// Its text.
    pub text: String,
    /// The text it was last saved with.
    pub saved: String,
    /// What its editor showed.
    pub view: CodeView,
}

/// The samples the user changed, by the key of their language.
pub type KeptSamples = BTreeMap<String, KeptSample>;

/// What the server heard last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Heard {
    /// The editor took the focus.
    Focus,
    /// The focus left it.
    Blur,
    /// The user saved the sample.
    Save,
}

/// The page's state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CodeEditorDemo {
    /// The frame's.
    pub frame: Frame,
    /// The case chosen.
    pub case: String,
    /// The key of the language chosen.
    pub language: String,
    /// The key of the language of the sample in the editor.
    pub shown: String,
    /// How the editor resizes: `vertical`, `horizontal`, `both` or `none`.
    pub resize: String,
    /// Whether the lines are numbered.
    pub line_numbers: bool,
    /// Whether the text is read only.
    pub read_only: bool,
    /// Whether the text is selectable.
    pub selectable: bool,
    /// Whether long lines wrap.
    pub wrap: bool,
    /// The text of the sample shown.
    pub text: String,
    /// What its editor shows.
    pub view: CodeView,
    /// The text it was last saved with.
    pub saved: String,
    /// What the server heard last.
    pub heard: Option<Heard>,
    /// The notes in Markdown, and how they show.
    pub notes: KeptNotes,
    /// What happened to the notes.
    pub notes_said: Option<NotesSaid>,
    /// Which of the notes' editor and preview was hidden when the page last told.
    pub notes_hidden: Option<SplitPane>,
    /// The files open in tabs.
    pub files: Vec<OpenFile>,
    /// The key of the file chosen.
    pub file: String,
    /// What happened to the files.
    pub files_said: Option<FilesSaid>,
    /// The key of the file the dialog asks about.
    pub asked: String,
    /// The dialog that asks before a file with changes closes.
    pub closing_dialog: DialogState,
    /// The settings in JSON, and how they are saved.
    pub settings: KeptSettings,
    /// What happened to the settings.
    pub json_said: Option<JsonSaid>,
}

impl Framed for CodeEditorDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl CodeEditorDemo {
    /// The sample shown.
    fn sample(&self) -> &'static Sample {
        Sample::of(&self.shown)
    }

    /// The editor's options, as the controls say.
    fn options(&self) -> CodeEditorOptions {
        CodeEditorOptions {
            line_numbers: self.line_numbers,
            read_only: self.read_only,
            selectable: self.selectable,
            wrap: self.wrap,
            resize: match self.resize.as_str() {
                "horizontal" => Some(ResizeAxis::Horizontal),
                "both" => Some(ResizeAxis::Both),
                "none" => None,
                _ => Some(ResizeAxis::Vertical),
            },
            ..CodeEditorOptions::of(self.sample().language.clone())
        }
    }

    /// Takes the sample of the language `key` from the session, or as the page starts it.
    fn show(&mut self, key: &str, kept: &KeptSamples) {
        let sample = Sample::of(key);
        let kept = kept.get(sample.key).cloned().unwrap_or_else(|| KeptSample {
            text: sample.text.to_owned(),
            saved: sample.text.to_owned(),
            view: CodeView::default(),
        });
        sample.key.clone_into(&mut self.shown);
        self.saved = kept.saved;
        self.text = kept.text;
        self.view = kept.view;
    }

    /// What the server heard last, in words.
    fn heard(&self) -> String {
        let key = match self.heard {
            None => return text("code-editor-start"),
            Some(Heard::Focus) => "code-editor-heard-focus",
            Some(Heard::Blur) => "code-editor-heard-blur",
            Some(Heard::Save) => "code-editor-heard-save",
        };
        text_with(key, &Args::new().with("name", self.sample().name))
    }

    /// What the server knows of the sample shown, in words: its lines, where the cursor is, what is selected, the
    /// size of the editor and whether all is saved.
    fn known(&self) -> String {
        let (line, column) = line_column(&self.text, self.view.main_range().head);
        let lines = if self.text.is_empty() {
            0
        } else {
            self.text.split('\n').count()
        };
        let size = self.view.size;
        let size = if size.width.is_none() && size.height.is_none() {
            text("code-editor-size-of-page")
        } else {
            let pixels = |value: Option<u32>| value.map_or_else(|| "auto".to_owned(), |value| value.to_string());
            text_with(
                "code-editor-size-given",
                &Args::new()
                    .with("width", pixels(size.width))
                    .with("height", pixels(size.height)),
            )
        };
        let args = Args::new()
            .with("name", self.sample().name)
            .with("lines", lines)
            .with("line", line)
            .with("column", column)
            .with("selected", self.view.selected())
            .with("size", size)
            .with(
                "saved",
                text(if self.text != self.saved {
                    "code-editor-unsaved"
                } else {
                    "code-editor-all-saved"
                }),
            );
        text_with("code-editor-known", &args)
    }
}

/// The text of the file `0`.
struct FileText(String);

impl Lens<CodeEditorDemo> for FileText {
    type Target = String;

    fn get<'s>(&self, state: &'s CodeEditorDemo) -> Option<&'s String> {
        state.open_file(&self.0).map(|file| &file.text)
    }

    fn get_mut<'s>(&self, state: &'s mut CodeEditorDemo) -> Option<&'s mut String> {
        state.open_file_mut(&self.0).map(|file| &mut file.text)
    }
}

/// The text the file `0` was last saved with.
struct FileSaved(String);

impl Lens<CodeEditorDemo> for FileSaved {
    type Target = String;

    fn get<'s>(&self, state: &'s CodeEditorDemo) -> Option<&'s String> {
        state.open_file(&self.0).map(|file| &file.saved)
    }

    fn get_mut<'s>(&self, state: &'s mut CodeEditorDemo) -> Option<&'s mut String> {
        state.open_file_mut(&self.0).map(|file| &mut file.saved)
    }
}

/// What the editor of the file `0` shows.
struct FileView(String);

impl Lens<CodeEditorDemo> for FileView {
    type Target = CodeView;

    fn get<'s>(&self, state: &'s CodeEditorDemo) -> Option<&'s CodeView> {
        state.open_file(&self.0).map(|file| &file.view)
    }

    fn get_mut<'s>(&self, state: &'s mut CodeEditorDemo) -> Option<&'s mut CodeView> {
        state.open_file_mut(&self.0).map(|file| &mut file.view)
    }
}

impl CodeEditorDemo {
    fn open_file(&self, key: &str) -> Option<&OpenFile> {
        self.files.iter().find(|file| file.key == key)
    }

    fn open_file_mut(&mut self, key: &str) -> Option<&mut OpenFile> {
        self.files.iter_mut().find(|file| file.key == key)
    }

    /// Whether the preview of the notes shows.
    fn preview_shown(&self) -> bool {
        self.notes.split.collapsed != Some(SplitPane::Second)
    }

    /// What happened to the notes, in words.
    fn notes_status(&self) -> String {
        let key = match self.notes_said {
            None => "code-editor-notes-start",
            Some(NotesSaid::Saved) => "code-editor-saved",
            Some(NotesSaid::PreviewHidden) => "code-editor-preview-hidden",
            Some(NotesSaid::EditorHidden) => "code-editor-editor-hidden",
            Some(NotesSaid::BothShown) => "code-editor-both-shown",
        };
        text_with(key, &Args::new().with("name", NOTES_NAME))
    }

    /// What happened to the files, in words.
    fn files_status(&self) -> String {
        match &self.files_said {
            None => text("code-editor-files-start"),
            Some(FilesSaid::Saved(key)) => text_with("code-editor-saved", &Args::new().with("name", file_name(key))),
            Some(FilesSaid::Closed(key)) => text_with("code-editor-closed", &Args::new().with("name", file_name(key))),
        }
    }

    /// What happened to the settings, in words.
    fn json_status(&self) -> String {
        let key = match self.json_said {
            None => "code-editor-json-start",
            Some(JsonSaid::Saved) => "code-editor-json-saved",
            Some(JsonSaid::Invalid) => "code-editor-json-invalid",
        };
        text_with(key, &Args::new().with("name", SETTINGS_NAME))
    }

    /// The options of the settings' editor, as the check boxes say.
    fn settings_options(&self) -> CodeEditorOptions {
        CodeEditorOptions {
            read_only: self.settings.read_only,
            save_on_blur: self.settings.save_on_blur,
            ..CodeEditorOptions::of(CodeLanguage::Json)
        }
    }
}

/// A small main button, its text the template's.
fn small_primary() -> ButtonOptions {
    ButtonOptions::default()
        .variant(ButtonVariant::Primary)
        .size(ButtonSize::Small)
}

/// The name of the file of the sample `key`.
fn file_name(key: &str) -> String {
    Sample::of(key).name.to_owned()
}

/// Keeps the notes in the session as the user left them.
fn keep_notes(state: &CodeEditorDemo, cx: &mut EventContext<'_>) {
    if let Ok(mut kept) = cx.session::<Kept>() {
        kept.notes = Some(state.notes.clone());
    }
}

/// Saves the notes, telling the editor and saying so.
fn save_notes(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    state.notes.saved.clone_from(&state.notes.text);
    keep_notes(state, cx);
    CodeEditorAt::new(&NOTES_EDITOR).saved(cx, &state.notes.saved);
    state.notes_said = Some(NotesSaid::Saved);
    cx.add(NOTES_STATUS);
}

/// Hides the preview, giving the editor all the room, or shows it again, in the browser: both stay as they are.
fn toggle_preview(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    state.notes.split.collapsed = state.preview_shown().then_some(SplitPane::Second);
    SplitPanelAt::new(&NOTES_SPLIT).collapse(cx, state.notes.split.collapsed);
    notes_split(state, state.notes.split, cx);
}

/// Keeps how the editor and the preview share the room, and says so when one of them was hidden or shown again.
fn notes_split(state: &mut CodeEditorDemo, split: SplitState, cx: &mut EventContext<'_>) {
    keep_notes(state, cx);
    if state.notes_hidden == split.collapsed {
        return;
    }
    state.notes_hidden = split.collapsed;
    state.notes_said = Some(match split.collapsed {
        Some(SplitPane::First) => NotesSaid::EditorHidden,
        Some(SplitPane::Second) => NotesSaid::PreviewHidden,
        None => NotesSaid::BothShown,
    });
    cx.add(TOGGLE_PREVIEW);
    cx.add(NOTES_STATUS);
}

/// Saves the file `key`, telling its editor and saying so.
fn save_file(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>, key: &str) {
    let Some(file) = state.open_file_mut(key) else {
        return;
    };
    file.saved.clone_from(&file.text);
    let saved = file.saved.clone();
    CodeEditorAt::new(&FILE_EDITOR).saved(cx, &saved);
    state.files_said = Some(FilesSaid::Saved(key.to_owned()));
    cx.add(FILES_STATUS);
}

/// Closes a file, but one with changes, which the dialog asks about first.
fn closing_file(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>, closing: Closing<'_>) {
    let Some(file) = state.open_file(closing.tab) else {
        return;
    };
    if closing.modified || file.text != file.saved {
        closing.tab.clone_into(&mut state.asked);
        state.closing_dialog.open(cx, CLOSING_DIALOG);
        return;
    }
    state.files.retain(|file| file.key != closing.tab);
    state.files_said = Some(FilesSaid::Closed(closing.tab.to_owned()));
    cx.add(FILES_STATUS);
}

/// Closes the file the dialog asked about, its changes lost.
fn discard_file(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    let asked = std::mem::take(&mut state.asked);
    if state.open_file(&asked).is_none() {
        return;
    }
    state.files.retain(|file| file.key != asked);
    TabsAt::new(&FILES_TABS).remove(cx, &asked);
    state.files_said = Some(FilesSaid::Closed(asked));
    cx.add(FILES_STATUS);
}

/// Keeps the settings in the session as the user left them.
fn keep_settings(state: &CodeEditorDemo, cx: &mut EventContext<'_>) {
    if let Ok(mut kept) = cx.session::<Kept>() {
        kept.settings = Some(state.settings.clone());
    }
}

/// Saves the settings when their JSON is well formed, telling the editor and saying so; else says why not, in the
/// editor and in a notification.
fn save_settings(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    let problems = json_problems(&state.settings.text);
    if problems.is_empty() {
        state.settings.saved.clone_from(&state.settings.text);
        CodeEditorAt::new(&JSON_EDITOR).saved(cx, &state.settings.saved);
        state.json_said = Some(JsonSaid::Saved);
    } else {
        let problem = &problems[0];
        let told = text_with(&problem.key, &problem.args);
        cx.notify(
            Level::Error,
            text_with(
                "code-editor-json-error",
                &Args::new().with("name", SETTINGS_NAME).with("error", told),
            ),
        );
        state.json_said = Some(JsonSaid::Invalid);
    }
    let _ = CodeEditorAt::new(&JSON_EDITOR).problems(cx, &problems);
    keep_settings(state, cx);
    cx.add(JSON_STATUS);
}

/// Keeps a check box of the settings, rendering the editor again with its new options.
fn settings_chosen(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    keep_settings(state, cx);
    cx.add(JSON_FORM);
}

/// Keeps the sample shown in the session as the user left it, and whether it has changes not saved.
fn keep(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    if let Ok(mut kept) = cx.session::<Kept>() {
        let sample = state.sample();
        let entry = kept.samples.entry(sample.key.to_owned()).or_insert_with(|| KeptSample {
            saved: sample.text.to_owned(),
            ..KeptSample::default()
        });
        entry.text.clone_from(&state.text);
        entry.view = state.view.clone();
        state.saved.clone_from(&entry.saved);
    }
}

/// Keeps the sample shown, says what the server heard and what it knows.
fn hear(state: &mut CodeEditorDemo, heard: Heard, cx: &mut EventContext<'_>) {
    keep(state, cx);
    state.heard = Some(heard);
    cx.add(HEARD);
    cx.add(KNOWN);
}

/// Saves the sample shown, saying so.
fn save(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    keep(state, cx);
    if let Ok(mut kept) = cx.session::<Kept>()
        && let Some(entry) = kept.samples.get_mut(state.sample().key)
    {
        entry.saved.clone_from(&entry.text);
        state.saved.clone_from(&entry.saved);
    }
    CodeEditorAt::new(&EDITOR).saved(cx, &state.saved);
    hear(state, Heard::Save, cx);
}

/// Shows the sample of the language chosen, keeping the one shown, and renders the editor again with the options.
fn chosen(state: &mut CodeEditorDemo, cx: &mut EventContext<'_>) {
    if state.language != state.shown {
        keep(state, cx);
        let kept = cx
            .session::<Kept>()
            .map(|kept| kept.samples.clone())
            .unwrap_or_default();
        let language = state.language.clone();
        state.show(&language, &kept);
        state.heard = None;
    }
    cx.add(EDITOR_FORM);
    cx.add(KNOWN);
}

/// The page.
pub struct CodeEditorPage;

impl Page for CodeEditorPage {
    type Params = ();
    type State = CodeEditorDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<CodeEditorDemo> {
        let kept = cx
            .session::<Kept>()
            .map(|kept| kept.samples.clone())
            .unwrap_or_default();
        let (notes, settings) = cx
            .session::<Kept>()
            .map(|kept| (kept.notes.clone(), kept.settings.clone()))
            .unwrap_or_default();
        let mut state = CodeEditorDemo {
            frame: Frame::of(cx),
            language: SAMPLES[0].key.to_owned(),
            resize: RESIZES[0].to_owned(),
            line_numbers: true,
            selectable: true,
            notes: notes.unwrap_or_default(),
            files: FILES
                .iter()
                .map(|key| {
                    let text = Sample::of(key).text.to_owned();
                    OpenFile {
                        key: (*key).to_owned(),
                        saved: text.clone(),
                        text,
                        view: CodeView::default(),
                    }
                })
                .collect(),
            file: FILES[0].to_owned(),
            settings: settings.unwrap_or_default(),
            ..CodeEditorDemo::default()
        };
        state.notes_hidden = state.notes.split.collapsed;
        state.show(SAMPLES[0].key, &kept);
        Ok(state)
    }

    fn build(state: &CodeEditorDemo) -> Box<dyn Component<CodeEditorDemo>> {
        Box::new(CodeEditorView {
            layout: demo(state.frame.notifications, Demo::shown_by("code_editor.rs")),
            cases: Tabs::new("case", bails::lens!(CodeEditorDemo => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(code_editor_view::Cases {
                    editor_case: Container::new(code_editor_view::cases::EditorCase {
                        controls: Form::new(code_editor_view::cases::editor_case::Controls {
                            language: Dropdown::new(bails::lens!(CodeEditorDemo => language), |_: &CodeEditorDemo| {
                                SAMPLES.iter().map(|sample| sample.key.to_owned()).collect()
                            })
                            .renderer((
                                |key: &String| key.clone(),
                                |key: &String| text(&format!("code-editor-language-{key}")),
                            ))
                            .required()
                            .on_update("change", chosen),
                            resize: Dropdown::new(bails::lens!(CodeEditorDemo => resize), |_: &CodeEditorDemo| {
                                RESIZES.map(str::to_owned).to_vec()
                            })
                            .renderer((
                                |key: &String| key.clone(),
                                |key: &String| text(&format!("code-editor-resize-{key}")),
                            ))
                            .required()
                            .on_update("change", chosen),
                            line_numbers: CheckBox::new(bails::lens!(CodeEditorDemo => line_numbers))
                                .on_update("change", chosen),
                            read_only: CheckBox::new(bails::lens!(CodeEditorDemo => read_only))
                                .on_update("change", chosen),
                            selectable: CheckBox::new(bails::lens!(CodeEditorDemo => selectable))
                                .on_update("change", chosen),
                            wrap: CheckBox::new(bails::lens!(CodeEditorDemo => wrap)).on_update("change", chosen),
                        }),
                        editor_form: Form::new(code_editor_view::cases::editor_case::EditorForm {
                            name: Label::new(|state: &CodeEditorDemo| state.sample().name.to_owned()),
                            editor: CodeEditor::new(
                                bails::lens!(CodeEditorDemo => text),
                                bails::lens!(CodeEditorDemo => view),
                            )
                            .options_with(CodeEditorDemo::options)
                            .saved(bails::lens!(CodeEditorDemo => saved))
                            .max_length(MOST_CHARACTERS)
                            .on_change(|state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                keep(state, cx);
                                cx.add(KNOWN);
                            })
                            .on_focus(|state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                hear(state, Heard::Focus, cx);
                            })
                            .on_blur(|state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                hear(state, Heard::Blur, cx);
                            })
                            .on_save(save)
                            .handle(EDITOR),
                            save: Button::new(save).drawn_as_button(|_: &CodeEditorDemo| small_primary()),
                            heard: Label::new(CodeEditorDemo::heard).with_markup_id(),
                        })
                        .with_markup_id(),
                        known: Label::new(CodeEditorDemo::known).with_markup_id(),
                    }),
                    notes_case: Container::new(code_editor_view::cases::NotesCase {
                        notes_form: Form::new(code_editor_view::cases::notes_case::NotesForm {
                            notes_name: Label::new(|_: &CodeEditorDemo| NOTES_NAME.to_owned()),
                            save: Button::new(save_notes).drawn_as_button(|_: &CodeEditorDemo| small_primary()),
                            toggle_preview: WidgetButton::new(|state: &CodeEditorDemo| {
                                let label = text(if state.preview_shown() {
                                    "code-editor-hide-preview"
                                } else {
                                    "code-editor-show-preview"
                                });
                                ButtonOptions::new(label)
                                    .variant(ButtonVariant::Secondary)
                                    .size(ButtonSize::Small)
                            })
                            .set_attribute("aria-expanded", |state: &CodeEditorDemo| {
                                Some(if state.preview_shown() { "true" } else { "false" }.to_owned())
                            })
                            .on("click", toggle_preview)
                            .with_markup_id(),
                            in_step: CheckBox::new(bails::lens!(CodeEditorDemo => notes.in_step)).on_update(
                                "change",
                                |state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                    keep_notes(state, cx);
                                    cx.add(PREVIEW);
                                },
                            ),
                            split: Resizable::new(
                                Container::new(code_editor_view::cases::notes_case::notes_form::Split {
                                    panel: SplitPanel::new(bails::lens!(CodeEditorDemo => notes.split))
                                        .collapsible(true)
                                        .min(SplitSize::Percent(20.0))
                                        .min_second(SplitSize::Percent(20.0))
                                        .on_split(notes_split)
                                        .with_children(code_editor_view::cases::notes_case::notes_form::split::Panel {
                                            first: CodeEditor::new(
                                                bails::lens!(CodeEditorDemo => notes.text),
                                                bails::lens!(CodeEditorDemo => notes.view),
                                            )
                                            .options(CodeEditorOptions {
                                                wrap: true,
                                                resize: None,
                                                ..CodeEditorOptions::of(CodeLanguage::Markdown)
                                            })
                                            .max_length(MOST_CHARACTERS)
                                            .label("code-editor-notes-label")
                                            .saved(bails::lens!(CodeEditorDemo => notes.saved))
                                            .on_change(|state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                                keep_notes(state, cx);
                                            })
                                            .on_save(save_notes)
                                            .handle(NOTES_EDITOR),
                                            second: MarkdownPreview::following(&NOTES_EDITOR)
                                                .in_step(|state: &CodeEditorDemo| state.notes.in_step),
                                        })
                                        .handle(NOTES_SPLIT),
                                }),
                                ResizeAxis::Vertical,
                                bails::lens!(CodeEditorDemo => notes.size),
                            )
                            .min_height(160)
                            .on_resize(
                                |state: &mut CodeEditorDemo, _: ResizableSize, cx: &mut EventContext<'_>| {
                                    keep_notes(state, cx);
                                },
                            ),
                        }),
                        notes_status: Label::new(CodeEditorDemo::notes_status).with_markup_id(),
                    }),
                    files_case: Container::new(code_editor_view::cases::FilesCase {
                        files: Tabs::new("file", bails::lens!(CodeEditorDemo => file))
                            .listed("file")
                            .title(|state: &CodeEditorDemo, key| state.open_file(key).map(|_| file_name(key)))
                            .closing(|_: &CodeEditorDemo, _| true, closing_file)
                            .with_children(code_editor_view::cases::files_case::Files {
                                file: ListView::new(
                                    |state: &CodeEditorDemo| {
                                        state.files.iter().map(|file| file.key.clone()).collect::<Vec<_>>()
                                    },
                                    |key: String| code_editor_view::cases::files_case::files::File {
                                        form: Form::new(code_editor_view::cases::files_case::files::file::Form {
                                            editor: CodeEditor::new(FileText(key.clone()), FileView(key.clone()))
                                                .options(CodeEditorOptions::of(Sample::of(&key).language.clone()))
                                                .max_length(MOST_CHARACTERS)
                                                .label(format!("code-editor-file-{key}"))
                                                .saved(FileSaved(key.clone()))
                                                .on_save({
                                                    let key = key.clone();
                                                    move |state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                                        save_file(state, cx, &key);
                                                    }
                                                })
                                                .handle(FILE_EDITOR),
                                            save: Button::new(
                                                move |state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                                    save_file(state, cx, &key);
                                                },
                                            )
                                            .drawn_as_button(|_: &CodeEditorDemo| small_primary()),
                                        }),
                                    },
                                ),
                            })
                            .handle(FILES_TABS),
                        files_status: Label::new(CodeEditorDemo::files_status).with_markup_id(),
                        closing_dialog: ConfirmDiscard::new(bails::lens!(CodeEditorDemo => closing_dialog))
                            .title(|state: &CodeEditorDemo| {
                                text_with(
                                    "code-editor-close-modified-title",
                                    &Args::new().with("name", file_name(&state.asked)),
                                )
                            })
                            .message(|state: &CodeEditorDemo| {
                                text_with(
                                    "code-editor-close-modified",
                                    &Args::new().with("name", file_name(&state.asked)),
                                )
                            })
                            .on_discard(discard_file)
                            .on_keep(|state: &mut CodeEditorDemo, _| state.asked.clear()),
                    }),
                    json_case: Container::new(code_editor_view::cases::JsonCase {
                        json_controls: Form::new(code_editor_view::cases::json_case::JsonControls {
                            save_on_blur: CheckBox::new(bails::lens!(CodeEditorDemo => settings.save_on_blur))
                                .on_update("change", settings_chosen),
                            read_only: CheckBox::new(bails::lens!(CodeEditorDemo => settings.read_only))
                                .on_update("change", settings_chosen),
                        }),
                        json_form: Form::new(code_editor_view::cases::json_case::JsonForm {
                            name: Label::new(|_: &CodeEditorDemo| SETTINGS_NAME.to_owned()),
                            editor: CodeEditor::new(
                                bails::lens!(CodeEditorDemo => settings.text),
                                bails::lens!(CodeEditorDemo => settings.view),
                            )
                            .options_with(CodeEditorDemo::settings_options)
                            .max_length(MOST_CHARACTERS)
                            .saved(bails::lens!(CodeEditorDemo => settings.saved))
                            .check(|_: &CodeEditorDemo, text: &str| json_problems(text))
                            .on_change(|state: &mut CodeEditorDemo, cx: &mut EventContext<'_>| {
                                keep_settings(state, cx);
                            })
                            .on_save(save_settings)
                            .handle(JSON_EDITOR),
                            save: Button::new(save_settings)
                                .on_error(|_: &mut CodeEditorDemo, cx| {
                                    cx.add(JSON_FORM);
                                    cx.add("notifications");
                                })
                                .drawn_as_button(|_: &CodeEditorDemo| small_primary()),
                            json_status: Label::new(CodeEditorDemo::json_status).with_markup_id(),
                        })
                        .with_markup_id(),
                    }),
                }),
        })
    }
}
