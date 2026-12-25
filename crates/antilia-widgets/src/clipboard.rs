//! The copy-to-clipboard button (#61), rendered on the server (#229): it needs nothing of the server once the page has
//! it.
//!
//! # What the server writes
//!
//! The template's element, usually a `<button type="button">`, with its body, as the template wrote it, and:
//!
//! - `data-antilia-copy`, the text to copy, which the module reads as the element is clicked;
//! - `data-antilia-copy-on="dblclick"` when a double click copies it ([`CopyOn::DoubleClick`]);
//! - `data-antilia-copied`, what screen readers read once the text is copied: [`ClipboardOptions::copied`], else the
//!   widgets' text `antilia-clipboard-copied` in the page's language, else `Copied`;
//! - `data-antilia-host-class`, the classes the element takes while it shows its check mark, of
//!   [the look around it](crate::Look::around);
//! - as its last child, a `<template>` of the check mark, a `<span>` hidden from screen readers with its SVG, and of
//!   the status, the `<span role="status">` that reads the text copied, each with the look's classes.
//!
//! # In the browser
//!
//! The module of Advanced Widgets' `@antilia/rendered`, `modules/clipboard.js` with Bails' adapter, listens to the
//! document's clicks and double clicks: the element's event copies its `data-antilia-copy` with `navigator.clipboard`,
//! or, where the page is not served securely, through a hidden `<textarea>`; then shows the check mark in place of its
//! label, keeping its width, for a second and a half, and puts the text of `data-antilia-copied` in the one status of
//! the page, which it adds to the `<body>` as it starts. A double click leaves nothing selected. Nothing is started for an element an Ajax answer brings: the
//! document's listeners find it.
//!
//! # Without the client
//!
//! A browser that runs no script cannot copy: `@antilia/rendered`'s style sheet `server/clipboard.css` hides the
//! element, but one copied by a double click, where `@media (scripting: none)` holds.

use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::markup::ElementKind;
use bails::{
    Child, Children, Component, Error, ErrorKind, EventContext, Head, Markup, Model, RenderContext, Result,
    WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::look::{Look, Part};
use crate::{assets, modules};

/// The function of the module that copies a text an answer sends.
const COPY_CALL: &str = "antilia.clipboard.copy";

/// The check mark: a path in a box of 24 by 24, drawn in the text's color.
const CHECK_MARK: &str = concat!(
    r#"<svg viewBox="0 0 24 24"><path d="M4 12l5 5L20 6" fill="none" stroke="currentColor" stroke-width="3" "#,
    r#"stroke-linecap="round" stroke-linejoin="round"></path></svg>"#,
);

/// A component whose element copies a text to the clipboard when it is clicked, or double-clicked, and then shows a
/// check mark in place of its label, keeping its width, and tells screen readers. Its element is usually a
/// `<button type="button">`, and holds the components of its children, as a [`Container`](bails::Container)'s does.
///
/// ```
/// use antilia_widgets::{Clipboard, ClipboardOptions, CopyOn};
///
/// struct Order {
///     number: String,
/// }
///
/// let copy = Clipboard::copying(|order: &Order| order.number.clone());
/// let cell = Clipboard::new(|order: &Order| ClipboardOptions::new(order.number.clone()).on(CopyOn::DoubleClick));
/// # let _ = (copy, cell);
/// ```
pub struct Clipboard<M = (), C = ()> {
    options: M,
    children: C,
}

impl Clipboard {
    /// The longest text [`copy`](Self::copy) sends, in UTF-16 code units, as the browser counts them.
    pub const MAX_TEXT: usize = 64 * 1024;

    /// Copies `text` to the clipboard once the Ajax answer is applied, without a check mark: a text the server makes on
    /// the click, as a link or a token. The page needs the module, which a [`Clipboard`] or [`copying`] asks for, and
    /// the browser may refuse a copy that comes long after the user's action. A text longer than
    /// [`MAX_TEXT`](Self::MAX_TEXT) is not copied: the event [fails](EventContext::fail), with an error of
    /// kind [`Internal`](ErrorKind::Internal).
    ///
    /// ```
    /// use antilia_widgets::Clipboard;
    /// use bails::{EventContext, Link};
    ///
    /// let share = Link::new(|token: &mut String, cx: &mut EventContext<'_>| {
    ///     Clipboard::copy(cx, format!("https://example.com/shared/{token}"));
    /// });
    /// # let _ = share;
    /// ```
    pub fn copy(cx: &mut EventContext<'_>, text: impl Into<String>) {
        let text = text.into();
        let length = text.encode_utf16().count();
        if length > Self::MAX_TEXT {
            let most = Self::MAX_TEXT;
            cx.fail(Error::new(
                ErrorKind::Internal,
                format!("a text of {length} characters is not copied, more than {most}"),
            ));
            return;
        }
        cx.call(COPY_CALL, vec![serde_json::json!({ "text": text })]);
    }

    /// A component whose element copies the text `text` reads from the page state, when it is clicked.
    pub fn copying<S, M>(text: M) -> Clipboard<impl Model<S, Value = ClipboardOptions>>
    where
        M: Model<S, Value = String>,
    {
        Clipboard::new(move |state: &S| ClipboardOptions::new(text.get(state)))
    }

    /// A component whose element copies as the options `options` reads from the page state say: a closure
    /// `|state: &S| ClipboardOptions`, or a [`Constant`](bails::Constant).
    pub fn new<M>(options: M) -> Clipboard<M> {
        Clipboard { options, children: () }
    }
}

impl<M, C> Clipboard<M, C> {
    /// The same component, whose element holds the components of `children`, as the `#[template]` macro writes them.
    pub fn with_children<D>(self, children: D) -> Clipboard<M, D> {
        Clipboard {
            options: self.options,
            children,
        }
    }
}

impl<M, C> WithChildren for Clipboard<M, C> {
    type Children = C;
}

impl<S, M, C> Component<S> for Clipboard<M, C>
where
    M: Model<S, Value = ClipboardOptions>,
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let holds = markup
            .element()
            .is_some_and(|element| matches!(element.kind(), ElementKind::Normal | ElementKind::SelfClosing));
        if !holds {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a Clipboard's element holds its check mark, as a <button> does, not an <input>",
                    markup.location()
                ),
            ));
        }
        let options = self.options.get(state);
        let copied = match options.copied {
            Some(copied) => copied,
            None => cx
                .text("antilia-clipboard-copied")
                .unwrap_or_else(|_| "Copied".to_owned()),
        };
        let look = Look::around(cx);
        cx.set_attribute("data-antilia-copy", &options.text);
        if options.on == CopyOn::DoubleClick {
            cx.set_attribute("data-antilia-copy-on", "dblclick");
        }
        cx.set_attribute("data-antilia-copied", &copied);
        cx.set_attribute("data-antilia-host-class", &look.classes(&[Part::CLIPBOARD_HOST]));
        cx.open_tag(markup);
        cx.render_body(markup, &self.children, state)?;
        let out = cx.out();
        out.markup("<template><span");
        out.attribute("class", &look.classes(&[Part::CLIPBOARD_COPIED]));
        out.markup(r#" aria-hidden="true">"#);
        out.markup(CHECK_MARK);
        out.markup("</span><span");
        out.attribute("class", &look.classes(&[Part::CLIPBOARD_STATUS]));
        out.markup(r#" role="status"></span></template>"#);
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        copying(head);
        Ok(())
    }
}

/// Asks for the module and the style sheets that copy any element with `data-antilia-copy`: what a page asks for
/// whose cells of a table's template copy, without a [`Clipboard`] of its own.
pub fn copying(head: &mut Head<'_>) {
    head.script(modules::CLIPBOARD_JS.url());
    for style in [
        &assets::THEMES_CSS,
        &assets::LOOK_CSS,
        &assets::CLIPBOARD_CSS,
        &assets::SERVER_CLIPBOARD_CSS,
    ] {
        head.style(style.url());
    }
}

impl<M, C> std::fmt::Debug for Clipboard<M, C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clipboard").finish_non_exhaustive()
    }
}

/// The options of a [`Clipboard`], which the server reads: none is written into the page as such.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardOptions {
    /// The text to copy.
    pub text: String,
    /// The event that copies it.
    pub on: CopyOn,
    /// What screen readers read once the text is copied, in the page's language: when `None`, the text
    /// `antilia-clipboard-copied` of the application's, or else `Copied`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied: Option<String>,
}

impl ClipboardOptions {
    /// Copies `text` when the element is clicked.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            on: CopyOn::Click,
            copied: None,
        }
    }

    /// The same options, copying on `on`.
    pub fn on(mut self, on: CopyOn) -> Self {
        self.on = on;
        self
    }

    /// The same options, with `text` read to screen readers once the text is copied.
    pub fn copied(mut self, text: impl Into<String>) -> Self {
        self.copied = Some(text.into());
        self
    }
}

/// The event that makes a [`Clipboard`] copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CopyOn {
    /// A click, `click`.
    #[default]
    #[serde(rename = "click")]
    Click,
    /// A double click, `dblclick`: for an element whose click does something else, as a table's cell.
    #[serde(rename = "dblclick")]
    DoubleClick,
}
