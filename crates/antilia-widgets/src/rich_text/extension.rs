//! A feature of the page's own (#559, #1228): the Tiptap extensions a script of the page registers, the HTML and the
//! JSON they write, which the policy keeps, its options and its tools.

use serde_json::Value;

use super::clean::{HtmlPolicy, Values};

/// What a tool of a feature of the page's own is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToolKind {
    Toggle,
    Action,
    Menu,
}

/// A tool of a [feature of the page's own](RichTextExtension), by the name its script gives it, which
/// [`RichTextTool::Own`](super::RichTextTool::Own) places in the toolbar.
///
/// ```
/// use antilia_widgets::rich_text::{RichTextExtension, RichTextExtensionTool, RichTextTool};
///
/// let variables = RichTextExtension::new("variables")
///     .with_tool(RichTextExtensionTool::menu("variable", "variable-tool"))
///     .with_tool(RichTextExtensionTool::action("today", "today-tool").shortcut("Mod-Shift-D"));
/// let toolbar = vec![vec![RichTextTool::Bold, RichTextTool::Own("variable")]];
/// # let _ = (variables, toolbar);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextExtensionTool {
    pub(super) name: &'static str,
    pub(super) text: &'static str,
    pub(super) kind: ToolKind,
    pub(super) icon: Option<&'static str>,
    pub(super) shortcut: Option<&'static str>,
}

impl RichTextExtensionTool {
    fn new(name: &'static str, text: &'static str, kind: ToolKind) -> Self {
        assert!(
            is_name(name),
            "the name of a tool of the page's own is a letter, then letters and digits, 32 at most: {name:?}"
        );
        Self {
            name,
            text,
            kind,
            icon: None,
            shortcut: None,
        }
    }

    /// A tool turning a format on and off, named by the text `text`.
    ///
    /// # Panics
    ///
    /// When `name` is not a letter, then letters and digits, 32 at most; so do the others.
    pub fn toggle(name: &'static str, text: &'static str) -> Self {
        Self::new(name, text, ToolKind::Toggle)
    }

    /// A tool doing something, named by the text `text`.
    pub fn action(name: &'static str, text: &'static str) -> Self {
        Self::new(name, text, ToolKind::Action)
    }

    /// A tool opening a menu of the items its script answers, named by the text `text`.
    pub fn menu(name: &'static str, text: &'static str) -> Self {
        Self::new(name, text, ToolKind::Menu)
    }

    /// The same tool, drawn by `icon`, the elements of an SVG of 24 by 24 drawn by strokes, in place of its text.
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same tool, whose title shows the keys `shortcut`, `Mod-Shift-K`, which the feature's extension binds.
    pub fn shortcut(mut self, shortcut: &'static str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }
}

/// A node or a mark of the editor's document as JSON, and its attributes.
#[derive(Clone, Debug)]
struct Written {
    name: &'static str,
    mark: bool,
    attributes: Vec<(&'static str, Values)>,
}

fn is_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 32
        && bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic())
        && bytes.all(|byte| byte.is_ascii_alphanumeric())
}

/// A feature of the page's own: the extensions of Tiptap's a script of the page registers by [`name`](Self::name) in
/// `window.antiliaRichTextExtensions`; the elements and the attributes of the HTML it writes, or the nodes and the
/// marks of the JSON, which the [policy](super::RichTextPolicy::extensions) keeps; and its tools, where the toolbar
/// [names them](super::RichTextTool::Own), else at its end. An editor of Markdown has it once told
/// [so](Self::in_markdown). One of the name of a built-in feature, `bold`, replaces it and its tools.
///
/// The script registers a function the editor's module calls for each editor that has the feature, with Tiptap's
/// kit (`Mark`, `Node`, `Extension`, `mergeAttributes`, `Plugin`, `PluginKey`, `Decoration` and `DecorationSet`), the
/// editor's `format`, `features` and `headingLevels`, the feature's [`options`](Self::options), and a `send(name,
/// value)` firing the editor's [event of the page's own](super::RichTextEditor::on_extension_event) with `value` as
/// JSON; it answers `extension`, one of Tiptap's or a list, and `tools`, by their names: `run(editor)`,
/// `active(editor)`, `enabled(editor)` and, for a menu, `items(editor)`, a list of `{ label, run(editor),
/// checked(editor), enabled(editor) }`. The tool of the feature's own name may be answered beside `extension`. A
/// script may also register extensions of Tiptap's as they are, in place of the function. An editor waits to
/// be drawn until each of its features is registered; the script dispatches `antilia-rich-text-extensions` on the
/// document once it registered one.
///
/// ```js
/// window.antiliaRichTextExtensions ??= new Map();
/// window.antiliaRichTextExtensions.set("kbd", (kit) => ({
///     extension: kit.Mark.create({
///         name: "kbd",
///         parseHTML: () => [{ tag: "kbd" }],
///         renderHTML: ({ HTMLAttributes }) => ["kbd", kit.mergeAttributes(HTMLAttributes), 0],
///     }),
///     run: (editor) => editor.chain().focus().toggleMark("kbd").run(),
///     active: (editor) => editor.isActive("kbd"),
/// }));
/// document.dispatchEvent(new Event("antilia-rich-text-extensions"));
/// ```
///
/// ```
/// use antilia_widgets::rich_text::RichTextExtension;
///
/// let kbd = RichTextExtension::new("kbd")
///     .elements(&["kbd"])
///     .tool("kbd-tool", r#"<rect x="2" y="6" width="20" height="12" rx="2"/>"#);
/// assert_eq!(kbd.name(), "kbd");
/// ```
#[derive(Clone, Debug)]
pub struct RichTextExtension {
    name: &'static str,
    elements: Vec<&'static str>,
    attributes: Vec<(&'static str, Values, Vec<&'static str>)>,
    written: Vec<Written>,
    tools: Vec<RichTextExtensionTool>,
    options: Option<Value>,
    in_markdown: bool,
}

impl RichTextExtension {
    /// The feature the page's script registers as `name`: a letter, then letters and digits, 32 at most.
    ///
    /// # Panics
    ///
    /// When `name` is not such a name.
    pub fn new(name: &'static str) -> Self {
        assert!(
            is_name(name),
            "the name of a feature of the page's own is a letter, then letters and digits, 32 at most: {name:?}"
        );
        Self {
            name,
            elements: Vec::new(),
            attributes: Vec::new(),
            written: Vec::new(),
            tools: Vec::new(),
            options: None,
            in_markdown: false,
        }
    }

    /// The same feature, whose HTML holds the elements `names`, lowercase, which the policy keeps.
    pub fn elements(mut self, names: &[&'static str]) -> Self {
        self.elements.extend(names);
        self
    }

    /// The same feature, whose HTML holds `attribute` with `values` on `elements`, which the policy keeps.
    pub fn attribute(mut self, attribute: &'static str, values: Values, elements: &[&'static str]) -> Self {
        self.attributes.push((attribute, values, elements.to_vec()));
        self
    }

    /// The same feature, whose document as JSON holds the nodes `name` with `attributes`, which the policy keeps: a
    /// text, a number or a boolean the values allow, written as text.
    pub fn node(self, name: &'static str, attributes: Vec<(&'static str, Values)>) -> Self {
        self.writes(name, false, attributes)
    }

    /// The same feature, whose document as JSON holds the marks `name` with `attributes`, as [`node`](Self::node).
    pub fn mark(self, name: &'static str, attributes: Vec<(&'static str, Values)>) -> Self {
        self.writes(name, true, attributes)
    }

    fn writes(mut self, name: &'static str, mark: bool, attributes: Vec<(&'static str, Values)>) -> Self {
        self.written.push(Written { name, mark, attributes });
        self
    }

    /// The same feature, which an editor of Markdown has too: its extension writes itself in Markdown, or nothing.
    pub fn in_markdown(mut self) -> Self {
        self.in_markdown = true;
        self
    }

    /// The same feature, whose script gets `options` for the editor, as `options` of its kit.
    pub fn options(mut self, options: Value) -> Self {
        self.options = Some(options);
        self
    }

    /// The same feature, with a toggle of its own name, named by the text `text` and drawn by `icon`, the elements of
    /// an SVG of 24 by 24 drawn by strokes, as the editor's own tools are.
    pub fn tool(self, text: &'static str, icon: &'static str) -> Self {
        let name = self.name;
        self.with_tool(RichTextExtensionTool::toggle(name, text).icon(icon))
    }

    /// The same feature, with `tool` too.
    pub fn with_tool(mut self, tool: RichTextExtensionTool) -> Self {
        self.tools.push(tool);
        self
    }

    /// Its name.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Its tools.
    pub(super) fn tools(&self) -> &[RichTextExtensionTool] {
        &self.tools
    }

    /// The options its script gets.
    pub(super) fn options_of(&self) -> Option<&Value> {
        self.options.as_ref()
    }

    /// Whether an editor of Markdown has it.
    pub(super) fn is_in_markdown(&self) -> bool {
        self.in_markdown
    }

    /// Whether its document as JSON holds nodes `kind`.
    pub(super) fn holds_node(&self, kind: &str) -> bool {
        self.written.iter().any(|written| !written.mark && written.name == kind)
    }

    /// Whether its document as JSON holds marks `kind`.
    pub(super) fn holds_mark(&self, kind: &str) -> bool {
        self.written.iter().any(|written| written.mark && written.name == kind)
    }

    /// Whether the attribute `name` of its node or mark `kind` may be `value`, `None` for one it does not write.
    pub(super) fn allows(&self, kind: &str, name: &str, value: &Value, other_sites: bool) -> Option<bool> {
        let (_, values) = self
            .written
            .iter()
            .filter(|written| written.name == kind)
            .flat_map(|written| &written.attributes)
            .find(|(attribute, _)| *attribute == name)?;
        Some(match value {
            Value::String(text) => values.allow(text, other_sites),
            Value::Number(number) => values.allow(&number.to_string(), other_sites),
            Value::Bool(on) => values.allow(if *on { "true" } else { "false" }, other_sites),
            _ => false,
        })
    }

    /// `policy`, keeping its HTML too.
    pub(super) fn allow(&self, policy: HtmlPolicy) -> HtmlPolicy {
        self.attributes.iter().fold(
            policy.allow_elements(&self.elements),
            |policy, (attribute, values, elements)| policy.allow_attribute(attribute, values.clone(), elements),
        )
    }
}

/// Features of the page's own are one when they have one name, as the page's script registers them.
impl PartialEq for RichTextExtension {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for RichTextExtension {}
