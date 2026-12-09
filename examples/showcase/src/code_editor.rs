//! Code editor, `/code-editor`: a sample in each language, the log in a grammar of the page's own, its text, cursor,
//! selection, scroll and size kept by the server in the session and told below it, the editor's options chosen above
//! it.

use std::collections::BTreeMap;

use antilia_widgets::code_editor::line_column;
use antilia_widgets::{CodeEditor, CodeEditorOptions, CodeView, Dropdown, ResizeAxis, Tabs};
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, EventContext, Form, Label, Page, PageContext, Result,
    template,
};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::code_samples::{SAMPLES, Sample};
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("code_editor.html")]
struct CodeEditorView;

/// The form of the editor, which the options render again.
const EDITOR_FORM: &str = "cases:editor_case:editor_form";

/// What the server heard last.
const HEARD: &str = "cases:editor_case:editor_form:heard";

/// What the server knows of the sample shown.
const KNOWN: &str = "cases:editor_case:known";

/// The most characters a sample takes, so that its text, in UTF-8, fits in the page's state.
const MOST_CHARACTERS: usize = 10_000;

/// How the editor resizes, in the order of the drop-down.
const RESIZES: [&str; 4] = ["vertical", "horizontal", "both", "none"];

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
    /// Whether it has changes not saved.
    pub modified: bool,
    /// What the server heard last.
    pub heard: Option<Heard>,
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
        self.modified = kept.text != kept.saved;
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
                text(if self.modified {
                    "code-editor-unsaved"
                } else {
                    "code-editor-all-saved"
                }),
            );
        text_with("code-editor-known", &args)
    }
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
        state.modified = entry.text != entry.saved;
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
        state.modified = false;
    }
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
        let mut state = CodeEditorDemo {
            frame: Frame::of(cx),
            language: SAMPLES[0].key.to_owned(),
            resize: RESIZES[0].to_owned(),
            line_numbers: true,
            selectable: true,
            ..CodeEditorDemo::default()
        };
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
                            .on_save(save),
                            save: Button::new(save),
                            heard: Label::new(CodeEditorDemo::heard).with_markup_id(),
                        })
                        .with_markup_id(),
                        known: Label::new(CodeEditorDemo::known).with_markup_id(),
                    }),
                }),
        })
    }
}
