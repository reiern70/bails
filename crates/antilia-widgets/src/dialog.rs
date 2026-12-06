//! The dialog (#63): a panel of the page shown over it, which a handler opens and closes, as Wicket's `ModalDialog`:
//! `@antilia/core`'s `ModalDialog`.
//!
//! A [`Dialog`] is a component whose element holds the dialog's content, the components of its template's body: a
//! panel of the page, rendered and updated as any other. Whether it is open is kept in the page state, in a
//! [`DialogState`] the dialog reads through a lens, so a page loaded again shows it as it was. A handler opens it with
//! [`DialogState::open`], which changes the state and adds the dialog to the Ajax answer, and closes it with
//! [`DialogState::close`]; without the client the page loads whole, with the dialog open or closed.
//!
//! In the browser, the cross of its header, Escape and, when told so, a click on the backdrop ask to close it: they
//! send the dialog's event `close`, whose answer closes it, so the state follows. Its handler, if it has one
//! ([`Dialog::on_close`]), runs then.
//!
//! The dialog writes, inside its element, the markup of Wicket's `ModalDialog` with its default theme, which the style
//! sheet of `@antilia/core` draws: the backdrop, `modal-dialog-overlay`; the dialog, `modal-dialog`; and its content,
//! `modal-dialog-content`, which holds the template's body. That body may have a header, `modal-dialog-header`, with a
//! title, `modal-dialog-title`, which names the dialog for screen readers, and a close button, `modal-dialog-close`,
//! which the dialog titles with the widget text `antilia-dialog-close` ([`WidgetTextsExt`](crate::WidgetTextsExt)),
//! «Close» in English, unless the template does; a body, `modal-dialog-body`; and a footer of buttons,
//! `modal-dialog-footer`. Any element of it with `data-modal-close` closes it as the cross does.
//!
//! ```html
//! <div bails:id="edit">
//!   <div class="modal-dialog-header">
//!     <h2 class="modal-dialog-title">Edit the person</h2>
//!     <button type="button" class="modal-dialog-close">×</button>
//!   </div>
//!   <form class="modal-dialog-body" bails:id="form">...</form>
//! </div>
//! ```
//!
//! In a look of a framework of CSS ([`Dialog::look`]), the backdrop, the dialog and its content take the look's
//! classes too, `modal-content` in Bootstrap's: [`Part::DIALOG_CONTENT`](crate::Part::DIALOG_CONTENT). The template
//! gives its own elements the look's classes it wants, `modal-dialog-header modal-header`.
//!
//! ```
//! use bails::{Link, lens};
//! use antilia_widgets::{Dialog, DialogState};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct People {
//!     edit: DialogState,
//! }
//!
//! let open = Link::new(|people: &mut People, cx| people.edit.open(cx, "edit"));
//! let edit = Dialog::new(lens!(People => edit));
//! # let _ = (open, edit);
//! ```
//!
//! # Updating an open dialog
//!
//! The dialog's element is the widget's: an update of the dialog itself leaves it as the browser shows it while it
//! stays open, as it was opened, and replaces it whole when it opens or closes. A handler that changes what an open
//! dialog shows adds the components inside it, `cx.add("edit:form")`, which are updated as anywhere else. A form in a
//! dialog shows the input it refused there so: its [`on_error`](bails::Form::on_error) handler adds the form, and the
//! dialog stays open. Its handler that saves closes the dialog and reports on the page, as with a notification
//! ([`NotifyExt::notify`](crate::NotifyExt::notify)), not in the dialog, which is gone.
//!
//! # Stacking
//!
//! Dialogs stack: one opened while another is open shows over it, each with its own panel and state. The one on top
//! has the focus, and Escape closes it alone. A dialog over another sits in the other's panel, or after it in the page.
//! Closing a dialog takes the dialogs in its panel away with it, but leaves their state as it is.

use std::fmt;

use bails::asset::Asset;
use bails::component::{child_of, for_each_child_of};
use bails::{
    BoxFuture, Child, Children, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup, Model,
    RenderContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::look::{Look, Part, WidgetLook};
use crate::{Widget, assets};

/// The event the browser sends when the user asks to close the dialog.
pub const CLOSE_EVENT: &str = "close";

/// The class of the dialog's element, as Wicket's default theme of `ModalDialog` has it.
pub const THEME_CLASS: &str = "dialog-theme-default";

/// What the page state keeps of a [`Dialog`]: whether it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogState {
    open: bool,
    /// How many times it was opened, so the browser starts it anew each time.
    opened: u32,
}

impl DialogState {
    /// Whether the dialog is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the dialog at `path`, such as `edit`, and adds it to the Ajax answer, which shows it with what it holds
    /// rendered from the state as the handler leaves it. A dialog open already opens anew, as for another person.
    pub fn open(&mut self, cx: &mut EventContext<'_>, path: impl AsRef<str>) {
        self.open = true;
        self.opened = self.opened.wrapping_add(1);
        cx.add(path);
    }

    /// Closes the dialog at `path` and adds it to the Ajax answer, which takes what it showed away.
    pub fn close(&mut self, cx: &mut EventContext<'_>, path: impl AsRef<str>) {
        self.open = false;
        cx.add(path);
    }
}

/// The size of a [`Dialog`]; without one, it fits its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DialogSize {
    /// Small.
    Small,
    /// Medium.
    Medium,
    /// Large.
    Large,
}

/// The options of a [`Dialog`], as the browser side reads them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogOptions {
    /// Whether the dialog is open.
    pub open: bool,
    /// Whether Escape asks to close it.
    pub close_on_escape: bool,
    /// Whether a click on the backdrop asks to close it.
    pub close_on_click: bool,
    /// Whether it keeps the focus while open.
    pub trap_focus: bool,
    /// Whether dragging its header moves it.
    pub draggable: bool,
    /// Whether a double click on its header folds it to the header.
    pub foldable: bool,
    /// Its size; it fits its content when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<DialogSize>,
    /// Its width, a CSS length such as `40em`, never wider than the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    /// The title of its close button, unless the template gives one; written while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_label: Option<String>,
}

impl Default for DialogOptions {
    fn default() -> Self {
        Self {
            open: false,
            close_on_escape: true,
            close_on_click: false,
            trap_focus: true,
            draggable: true,
            foldable: true,
            size: None,
            width: None,
            close_label: None,
        }
    }
}

/// The widget of [`Dialog`]s.
struct Modal;

impl Widget for Modal {
    const NAME: &'static str = "dialog";
    type Options = DialogOptions;

    fn script() -> &'static Asset {
        &assets::DIALOG_JS
    }

    fn styles() -> Vec<&'static Asset> {
        vec![&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::DIALOG_CSS]
    }
}

/// A handler of the dialog's closing.
type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// A dialog over the page, whose content is its template's body, open while its [`DialogState`] says so; see
/// [the module](self).
pub struct Dialog<S, L, C = ()> {
    state: L,
    children: C,
    options: DialogOptions,
    on_close: Option<Handler<S>>,
    look: WidgetLook<S>,
}

impl<S, L> Dialog<S, L>
where
    L: Lens<S, Target = DialogState>,
{
    /// A dialog, open while the [`DialogState`] that `state` points at says so: `lens!(People => edit)`. Escape and
    /// its close button ask to close it, a click on the backdrop does not; it keeps the focus while open; its header
    /// moves it and folds it; it fits its content.
    pub fn new(state: L) -> Self {
        Self {
            state,
            children: (),
            options: DialogOptions::default(),
            on_close: None,
            look: WidgetLook::default(),
        }
    }
}

impl<S, L, C> Dialog<S, L, C> {
    /// The same dialog, holding the components of `children`, as the `#[template]` macro writes them.
    pub fn with_children<D>(self, children: D) -> Dialog<S, L, D> {
        Dialog {
            state: self.state,
            children,
            options: self.options,
            on_close: self.on_close,
            look: self.look,
        }
    }

    /// The same dialog, with Escape asking to close it when `close` is `true`, the default.
    pub fn close_on_escape(mut self, close: bool) -> Self {
        self.options.close_on_escape = close;
        self
    }

    /// The same dialog, with a click on the backdrop asking to close it when `close` is `true`; it does not by default.
    pub fn close_on_click(mut self, close: bool) -> Self {
        self.options.close_on_click = close;
        self
    }

    /// The same dialog, keeping the focus while open when `trap` is `true`, the default.
    pub fn trap_focus(mut self, trap: bool) -> Self {
        self.options.trap_focus = trap;
        self
    }

    /// The same dialog, moved by dragging its header when `draggable` is `true`, the default.
    pub fn draggable(mut self, draggable: bool) -> Self {
        self.options.draggable = draggable;
        self
    }

    /// The same dialog, folded to its header by a double click on it when `foldable` is `true`, the default.
    pub fn foldable(mut self, foldable: bool) -> Self {
        self.options.foldable = foldable;
        self
    }

    /// The same dialog, of `size`.
    pub fn size(mut self, size: DialogSize) -> Self {
        self.options.size = Some(size);
        self
    }

    /// The same dialog, `width` wide, a CSS length such as `40em` or `600px`, never wider than the window; it wins
    /// over the width of its size.
    pub fn width(mut self, width: impl Into<String>) -> Self {
        self.options.width = Some(width.into());
        self
    }

    /// The same dialog, whose backdrop, dialog and content take the classes of the look `look` gives from the page's
    /// state, as those of the widgets inside the element of a [`Styled`](crate::Styled) one, and gives it to the
    /// widgets inside it. Without it, they take [the look around it](Look::around) (#301).
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }

    /// The same dialog, running `handler` when the user closed it in the browser, once it is closed in the state.
    pub fn on_close(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }
}

impl<S, L, C> Dialog<S, L, C>
where
    L: Lens<S, Target = DialogState>,
{
    /// Whether the dialog is open in `state`; not when the state has no place for it.
    fn is_open(&self, state: &S) -> bool {
        self.state.get(state).is_some_and(DialogState::is_open)
    }
}

impl<S, L, C> WithChildren for Dialog<S, L, C> {
    type Children = C;
}

impl<S, L, C> Component<S> for Dialog<S, L, C>
where
    S: Send + Sync,
    L: Lens<S, Target = DialogState>,
    C: Children<S>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() {
            let name = markup.element().map_or("", |element| element.name());
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a Dialog needs an element with a body, but <{name}> at {} has none",
                    markup.location()
                ),
            ));
        }
        let dialog = self.state.get(state).cloned().unwrap_or_default();
        let options = DialogOptions {
            open: dialog.open,
            close_label: dialog
                .open
                .then(|| cx.text("antilia-dialog-close").unwrap_or_else(|_| "Close".to_owned())),
            ..self.options.clone()
        };
        cx.append_attribute("class", THEME_CLASS, " ");
        if cx.is_enabled() {
            let url = cx.event_url(CLOSE_EVENT);
            cx.set_attribute(format!("{}{CLOSE_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        crate::mark_versioned::<Modal>(cx, &options, &dialog.opened.to_string())?;
        cx.open_tag(markup);
        if dialog.open {
            let look = self.look.get(state, cx);
            let out = cx.out();
            out.markup("<div");
            out.attribute("class", &look.classes(&[Part::DIALOG_OVERLAY]));
            out.markup("><div");
            out.attribute("class", &look.classes(&[Part::DIALOG]));
            out.markup(" role=\"dialog\" aria-modal=\"true\"><div");
            out.attribute("class", &look.classes(&[Part::DIALOG_CONTENT]));
            out.markup(">");
            cx.render_body(markup, &self.children, state)?;
            cx.out().markup("</div></div></div>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    /// Opening and closing the dialog renders it again (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    /// The components of the dialog's content, while it is open.
    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if !self.is_open(state) {
            return None;
        }
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if !self.is_open(state) {
            return Ok(());
        }
        for_each_child_of(markup, &self.children, visit)
    }

    /// The user asked to close the dialog in the browser: it closes, and its handler runs. A dialog closed already
    /// changes nothing, as after Escape pressed twice.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = if event.name() != CLOSE_EVENT {
            Err(Error::new(
                ErrorKind::NotFound,
                format!("a Dialog takes no `{}` events", event.name()),
            ))
        } else {
            match self.state.get_mut(state).filter(|dialog| dialog.is_open()) {
                Some(dialog) => {
                    let path = cx.path().to_string();
                    dialog.close(cx, path);
                    if let Some(handler) = &self.on_close {
                        handler(state, cx);
                    }
                }
                None => cx.keep_page(),
            }
            Ok(())
        };
        Box::pin(std::future::ready(result))
    }

    /// Gives the widgets inside it its own look, if it has one (#301).
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<Modal>(head);
        Ok(())
    }
}

impl<S, L, C> fmt::Debug for Dialog<S, L, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dialog")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_are_written_as_the_browser_side_reads_them() {
        assert_eq!(
            serde_json::to_string(&DialogOptions::default()).unwrap(),
            r#"{"open":false,"closeOnEscape":true,"closeOnClick":false,"trapFocus":true,"draggable":true,"foldable":true}"#
        );
        let options = DialogOptions {
            open: true,
            size: Some(DialogSize::Large),
            width: Some("40em".into()),
            ..DialogOptions::default()
        };
        assert!(
            serde_json::to_string(&options)
                .unwrap()
                .ends_with(r#""size":"large","width":"40em"}"#)
        );
    }
}
