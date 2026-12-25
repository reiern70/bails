//! Advanced Widgets' preview of Markdown (#421): the text of a [`CodeEditor`](crate::CodeEditor), or the server's, as a
//! page shows it, rendered in the browser by the code editor's module, element by element, never parsing HTML.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use bails::handle::Address;
use bails::markup::ElementKind;
use bails::{Component, ComponentPath, Error, ErrorKind, Head, Markup, Named, RenderContext, Result};
use serde::Serialize;

use crate::code_editor::version;
use crate::{assets, modules};

/// The attribute the module finds a preview by, its options as JSON.
const OPTIONS_ATTRIBUTE: &str = "data-antilia-markdown-preview";

type Text<S> = Arc<dyn Fn(&S) -> String + Send + Sync>;
type Flag<S> = Arc<dyn Fn(&S) -> bool + Send + Sync>;

/// What a preview shows.
enum Source<S> {
    /// The text of the editor at this path, as the user types it.
    Editor(Address),
    /// The server's text.
    Text(Text<S>),
}

/// The options as the module reads them.
#[derive(Serialize)]
struct Sent<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    editor: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    step: bool,
    placeholder: String,
    #[serde(rename = "otherSites", skip_serializing_if = "std::ops::Not::not")]
    other_sites: bool,
}

/// A preview of Markdown: the text as a page shows it, with GitHub's tables, task lists and strikethrough, its fenced
/// code highlighted by the grammars of the code editor, in the colors of the theme it is in.
///
/// Following an editor, it shows the editor's text and renders it again in the browser, a frame after each change,
/// without asking the server; [in step](Self::in_step) with it, it scrolls, as the user moves the cursor, types or
/// scrolls the editor, to the part matching the place in the editor, but while either is hidden. Given the server's
/// text instead, it shows that.
///
/// The module renders the text with the grammar of the editor, an element at a time: HTML in the text shows as text,
/// links go to addresses of the application, web and mail ones, opening in a new tab but those to places in the page,
/// and pictures come from the application or from `data:` addresses, those of
/// [other sites](Self::images_from_other_sites) only when allowed. So it shows safely what anyone wrote, under the
/// page's Content Security Policy. Without JavaScript it is empty.
///
/// Its template's element is a `<div>`, a region of the page named by its [label](Self::label), which takes the focus
/// so that the keys scroll it; the page gives it a height to scroll.
///
/// ```
/// use antilia_widgets::MarkdownPreview;
///
/// struct Notes {
///     in_step: bool,
/// }
///
/// let preview = MarkdownPreview::following("form:editor").in_step(|notes: &Notes| notes.in_step);
/// # let _ = preview;
/// ```
pub struct MarkdownPreview<S> {
    source: Source<S>,
    step: Flag<S>,
    label: Option<Cow<'static, str>>,
    placeholder: Option<Cow<'static, str>>,
    other_sites: bool,
}

impl<S> MarkdownPreview<S> {
    /// A preview of the text of `editor`, a [`CodeEditor`](crate::CodeEditor) in the same page, named by its path,
    /// `form:editor`, or its [`Handle`](bails::Handle) (#1377).
    pub fn following(editor: impl Named) -> Self {
        Self::of_source(Source::Editor(editor.address()))
    }

    /// A preview of the text `text` gives for the page state.
    pub fn of(text: impl Fn(&S) -> String + Send + Sync + 'static) -> Self {
        Self::of_source(Source::Text(Arc::new(text)))
    }

    fn of_source(source: Source<S>) -> Self {
        Self {
            source,
            step: Arc::new(|_| false),
            label: None,
            placeholder: None,
            other_sites: false,
        }
    }

    /// The same preview, in step with its editor while `step` gives `true`; a change writes it anew.
    pub fn in_step(mut self, step: impl Fn(&S) -> bool + Send + Sync + 'static) -> Self {
        self.step = Arc::new(step);
        self
    }

    /// The key of the preview's name, among the page's texts; else the widget text `antilia-markdown-preview-label`,
    /// "Preview".
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The key of what the preview says while the text is empty, among the page's texts; else the widget text
    /// `antilia-markdown-preview-placeholder`, "Nothing to preview".
    pub fn placeholder(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(key.into());
        self
    }

    /// Shows images from other sites too, else their alternative text; the page's `img-src` must allow them (#1237).
    pub fn images_from_other_sites(mut self, allowed: bool) -> Self {
        self.other_sites = allowed;
        self
    }
}

impl<S> Component<S> for MarkdownPreview<S>
where
    S: Send + Sync,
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let own = markup
            .element()
            .is_some_and(|element| markup.has_tag() && element.kind() != ElementKind::Void && element.name() == "div");
        if !own {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("{}: a MarkdownPreview needs a <div> of its own", markup.location()),
            ));
        }
        let editor = match &self.source {
            Source::Editor(Address::Handle(handle)) => Some(cx.id_of(handle)?),
            Source::Editor(Address::Path(path)) => Some(
                ComponentPath::parse(path)
                    .map_err(|error| {
                        Error::new(
                            ErrorKind::Internal,
                            format!("a MarkdownPreview follows no editor at `{path}`: {error}"),
                        )
                    })?
                    .markup_id(),
            ),
            Source::Text(_) => None,
        };
        let text = match &self.source {
            Source::Text(text) => Some(text(state)),
            Source::Editor(_) => None,
        };
        let placeholder = cx.text(
            self.placeholder
                .as_deref()
                .unwrap_or("antilia-markdown-preview-placeholder"),
        )?;
        let label = cx.text(self.label.as_deref().unwrap_or("antilia-markdown-preview-label"))?;
        let json = serde_json::to_string(&Sent {
            editor: editor.as_deref(),
            text,
            step: (self.step)(state),
            placeholder,
            other_sites: self.other_sites,
        })
        .map_err(|error| Error::internal("cannot write the options of a preview of Markdown", error))?;
        cx.set_attribute(OPTIONS_ATTRIBUTE, &json);
        cx.set_attribute(bails::ajax::WIDGET_ATTRIBUTE, &version(&json));
        cx.append_attribute("class", "antilia-markdown-preview", " ");
        cx.set_attribute("role", "region");
        cx.set_attribute("aria-label", &label);
        cx.set_attribute("tabindex", "0");
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::CODE_EDITOR_JS.url());
        for style in [&assets::THEMES_CSS, &assets::CODE_EDITOR_CSS] {
            head.style(style.url());
        }
        Ok(())
    }

    fn type_name(&self) -> &'static str {
        "MarkdownPreview"
    }
}

impl<S> fmt::Debug for MarkdownPreview<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let source: &dyn fmt::Debug = match &self.source {
            Source::Editor(editor) => editor,
            Source::Text(_) => &"text",
        };
        f.debug_struct("MarkdownPreview")
            .field("source", source)
            .field("label", &self.label)
            .field("placeholder", &self.placeholder)
            .field("other_sites", &self.other_sites)
            .finish_non_exhaustive()
    }
}
