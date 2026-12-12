//! A feature of the page's own (#559): a Tiptap extension a script of the page registers, the HTML it writes, which
//! the policy keeps, and its tool.

use super::clean::{HtmlPolicy, Values};

/// A feature of the page's own, in an editor of HTML: an extension of Tiptap's a script of the page registers by
/// [`name`](Self::name) in `window.antiliaRichTextExtensions`, the elements and the attributes of the HTML it writes,
/// which the [policy](super::RichTextPolicy::extensions) keeps, and its tool, at the end of the toolbar.
///
/// The script registers a function the editor's module calls for each editor that has the feature, with Tiptap's
/// kit (`Mark`, `Node`, `Extension`, `mergeAttributes`, `Plugin` and `PluginKey`) and a `send(value)` firing the
/// editor's [event of the page's own](super::RichTextEditor::on_extension_event) with `value` as JSON; it answers the
/// extension of Tiptap's, and, for a tool, `run(editor)` and, if it shows pressed, `active(editor)`. An editor waits to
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
    tool: Option<(&'static str, &'static str)>,
}

impl RichTextExtension {
    /// The feature the page's script registers as `name`: a letter, then letters and digits, 32 at most.
    ///
    /// # Panics
    ///
    /// When `name` is not such a name.
    pub fn new(name: &'static str) -> Self {
        let mut bytes = name.bytes();
        assert!(
            name.len() <= 32
                && bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic())
                && bytes.all(|byte| byte.is_ascii_alphanumeric()),
            "the name of a feature of the page's own is a letter, then letters and digits, 32 at most: {name:?}"
        );
        Self {
            name,
            elements: Vec::new(),
            attributes: Vec::new(),
            tool: None,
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

    /// The same feature, with a tool at the end of the toolbar, named by the text `text` and drawn by `icon`, the
    /// elements of an SVG of 24 by 24 drawn by strokes, as the editor's own tools are.
    pub fn tool(mut self, text: &'static str, icon: &'static str) -> Self {
        self.tool = Some((text, icon));
        self
    }

    /// Its name.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Its tool: the key of its text, and its icon.
    pub(super) fn tool_of(&self) -> Option<(&'static str, &'static str)> {
        self.tool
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
