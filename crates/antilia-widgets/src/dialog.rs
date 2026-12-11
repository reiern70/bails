//! The dialog (#63, #229): a panel of the page shown over it, which a handler opens and closes, as Wicket's
//! `ModalDialog`. The server writes it in the markup of Advanced Widgets' dialog, whose style sheets, themes and looks
//! draw it as they are; the module `dialog.js`, Advanced Widgets' `@antilia/rendered` with Bails' adapter (#400), keeps
//! the focus in it, closes it by Escape, its cross and its backdrop, and moves and folds it by its header.
//!
//! A [`Dialog`] is a component whose element holds the dialog's content, the components of its template's body: a
//! panel of the page, rendered and updated as any other. Whether it is open is kept in the page state, in a
//! [`DialogState`] the dialog reads through a lens, so a page loaded again shows it as it was. A handler opens it with
//! [`DialogState::open`], which changes the state and adds the dialog to the Ajax answer, and closes it with
//! [`DialogState::close`].
//!
//! The dialog writes, inside its element, the markup of Wicket's `ModalDialog` with its default theme, which the style
//! sheet of Advanced Widgets draws: the backdrop, `modal-dialog-overlay`; the dialog, `modal-dialog`; and its content,
//! `modal-dialog-content`, which holds the template's body. That body may have a header, `modal-dialog-header`, with a
//! title, `modal-dialog-title`, which names the dialog for screen readers, and a close button, `modal-dialog-close`,
//! which the module titles with the widget text `antilia-dialog-close` ([`WidgetTextsExt`](crate::WidgetTextsExt)),
//! «Close» in English, unless the template does; a body, `modal-dialog-body`; and a footer of buttons,
//! `modal-dialog-footer`. Any element of it with `data-modal-close` closes it as the cross does.
//!
//! ```html
//! <div bails:id="edit">
//!   <div class="modal-dialog-header">
//!     <h2 id="edit-title" class="modal-dialog-title">Edit the person</h2>
//!     <button type="button" class="modal-dialog-close">×</button>
//!   </div>
//!   <form class="modal-dialog-body" bails:id="form">...</form>
//! </div>
//! ```
//!
//! In a look of a framework of CSS ([`Dialog::look`]), the backdrop, the dialog and its content take the look's
//! classes too, `modal-content` in Bootstrap's: [`Part::DIALOG_CONTENT`](crate::Part::DIALOG_CONTENT), and the dialog
//! those of its [size](Dialog::size). The template gives its own elements the look's classes it wants,
//! `modal-dialog-header modal-header`.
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
//! let edit = Dialog::new(lens!(People => edit)).labelled_by("edit-title");
//! # let _ = (open, edit);
//! ```
//!
//! # In the browser
//!
//! While it is open, the server writes the dialog a `dialog` that is `aria-modal="true"`, named by its title's `id`
//! ([`labelled_by`](Dialog::labelled_by)), which takes the focus itself when it
//! [keeps it](Dialog::trap_focus), with the classes of its size and of what its header does; its element says what the
//! browser does, and the URL of its event `close`. The module `dialog.js`:
//!
//! - gives a dialog that opens the focus, on its first field, when it keeps it; the dialog on top keeps it: Tab and
//!   Shift+Tab go round its elements, and the focus that leaves it comes back. As it closes, by the user or by the
//!   server, the focus goes back to the element that had it when the dialog opened;
//! - closes the dialog on top by Escape, [when it says so](Dialog::close_on_escape), by its cross and by a click on its
//!   backdrop, [when it says so](Dialog::close_on_click), at once, and sends its event `close`, whose answer writes it
//!   closed; its handler, if it has one ([`Dialog::on_close`]), runs then. Escape that an element in the dialog took,
//!   as a menu's to close its submenu, leaves it open;
//! - moves it by dragging its header, inside the window, and folds it to its header by a double click on it
//!   ([`draggable`](Dialog::draggable), [`foldable`](Dialog::foldable));
//! - sets its [width](Dialog::width), checked, titles its cross, and names it by its title's text when the server did
//!   not name it.
//!
//! It writes no markup of its own: it sets attributes and classes of the server's elements, and the dialog's position
//! and width, and runs under the page's Content Security Policy (#183). It does not keep the page from scrolling under
//! the dialog, as Advanced Widgets' does not.
//!
//! # Updates
//!
//! The dialog is updated as any component: an update of the dialog, or of a component around it, writes it as the
//! state says, and the module keeps where the user moved it, whether it is folded, and the focus; a dialog opened anew
//! starts anew. A handler that changes what an open dialog shows adds the components inside it, `cx.add("edit:form")`,
//! or the dialog. A form in a dialog shows the input it refused there so: its [`on_error`](bails::Form::on_error)
//! handler adds the form, and the dialog stays open. Its handler that saves closes the dialog and reports on the page,
//! as with a notification ([`NotifyExt::notify`](crate::NotifyExt::notify)), not in the dialog, which is gone. A close
//! the server refuses, as that of a dialog disabled since it was rendered or one its [`can_close`](Dialog::can_close)
//! refuses, leaves the dialog as the server rendered it: it shows again, with the focus in it.
//!
//! # Stacking
//!
//! Dialogs stack: one opened while another is open shows over it, each with its own panel and state. The one on top
//! has the focus, and Escape closes it alone. A dialog over another sits in the other's panel, or after it in the page.
//! Closing a dialog takes the dialogs in its panel away with it, but leaves their state as it is.
//!
//! # Without the client
//!
//! The page loads whole, with the dialog open or closed as its state says, drawn over the page; its forms post and its
//! links are followed as anywhere without the client (#131, #142), so a [`Link`](bails::Link) of its template that
//! closes it closes it, as does a [`DialogClose`] cross, `<a bails:id="close">×</a>`, whose `href` is its event
//! `close`'s (#327). A `<button>` cross, Escape and its backdrop need the module, as do its width, moving and folding.
//!
//! A body its template puts into a `div.antilia-scrollbar` scrolls in Advanced Widgets' scroll bars
//! ([`Scrollbar`](crate::Scrollbar)).

use std::fmt;
use std::sync::OnceLock;

use bails::component::{child_of, for_each_child_of};
use bails::markup::StaticElement;
use bails::{
    BoxFuture, Child, Children, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup, Model,
    RenderContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::look::{Look, Part, WidgetLook};
use crate::{assets, modules};

/// The event the browser sends when the user asks to close the dialog.
pub const CLOSE_EVENT: &str = "close";

/// The class of the dialog's element, as Wicket's default theme of `ModalDialog` has it.
pub const THEME_CLASS: &str = "dialog-theme-default";

/// The attribute of the dialog's element, which the module finds it by: how many times it was opened, so the browser
/// starts it anew each time.
const HOST: &str = "data-antilia-dialog";

/// The class of the dialog's title, which names it.
const TITLE: &str = "modal-dialog-title";

/// The class of the dialog's cross.
const CROSS: &str = "modal-dialog-close";

/// What the page state keeps of a [`Dialog`]: whether it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogState {
    open: bool,
    /// How many times it was opened, so the browser starts it anew each time.
    opened: u32,
}

impl DialogState {
    /// A state open from the start, for a dialog or a floating panel a page shows at once.
    pub fn shown() -> Self {
        Self { open: true, opened: 1 }
    }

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

impl DialogSize {
    /// The part of the look the dialog of this size takes.
    fn part(self) -> Part {
        match self {
            Self::Small => Part::DIALOG_SMALL,
            Self::Medium => Part::DIALOG_MEDIUM,
            Self::Large => Part::DIALOG_LARGE,
        }
    }
}

/// How a [`Dialog`] behaves in the browser.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Options {
    close_on_escape: bool,
    close_on_click: bool,
    trap_focus: bool,
    draggable: bool,
    foldable: bool,
    size: Option<DialogSize>,
    width: Option<String>,
    labelled_by: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            close_on_escape: true,
            close_on_click: false,
            trap_focus: true,
            draggable: true,
            foldable: true,
            size: None,
            width: None,
            labelled_by: None,
        }
    }
}

/// A handler of the dialog's closing.
type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// A check of a close the user asked for, which refuses it with `false`.
type Check<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) -> bool + Send + Sync>;

/// A dialog over the page, whose content is its template's body, open while its [`DialogState`] says so; see
/// [the module](self).
pub struct Dialog<S, L, C = ()> {
    state: L,
    children: C,
    options: Options,
    can_close: Option<Check<S>>,
    on_close: Option<Handler<S>>,
    look: WidgetLook<S>,
    /// The title in the static start of the body of the markup at an address, found at its first render (#437).
    title: OnceLock<(usize, Option<StaticElement>)>,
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
            options: Options::default(),
            can_close: None,
            on_close: None,
            look: WidgetLook::default(),
            title: OnceLock::new(),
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
            can_close: self.can_close,
            on_close: self.on_close,
            look: self.look,
            title: self.title,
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
    /// over the width of its size. It is a number and one of the units `px`, `%`, `rem`, `em`, `vw` and `ch`; the
    /// browser takes no other. Its module sets it, so without JavaScript the dialog has the width of its size, or fits
    /// its content.
    pub fn width(mut self, width: impl Into<String>) -> Self {
        self.options.width = Some(width.into());
        self
    }

    /// The same dialog, named for screen readers by the element of its template whose `id` is `id`, its title:
    /// `<h2 id="edit-title" class="modal-dialog-title">`. Without it, the dialog is named by its title,
    /// `.modal-dialog-title`, when the template wrote it before any component (#437): by its `id`, else by
    /// `<dialog's id>-title`, which the dialog writes on it; else the module names it by its title's text.
    pub fn labelled_by(mut self, id: impl Into<String>) -> Self {
        self.options.labelled_by = Some(id.into());
        self
    }

    /// The same dialog, whose backdrop, dialog and content take the classes of the look `look` gives from the page's
    /// state, as those of the widgets inside the element of a [`Styled`](crate::Styled) one, and gives it to the
    /// widgets inside it. Without it, they take [the look around it](Look::around) (#301).
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }

    /// The same dialog, asking `check` before a close the user asked for in the browser (#328): refused with `false`,
    /// the dialog stays open, the module shows it again with the focus where it was, and the answer writes what
    /// `check` added, as a question in a dialog over it. As Advanced Widgets' `canClose`.
    pub fn can_close(mut self, check: impl Fn(&mut S, &mut EventContext<'_>) -> bool + Send + Sync + 'static) -> Self {
        self.can_close = Some(Box::new(check));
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

impl<S, L, C> Dialog<S, L, C> {
    /// The title, `.modal-dialog-title`, that the template of `markup` wrote in the static start of its body (#437).
    fn title(&self, markup: &Markup) -> Option<StaticElement> {
        let address = std::ptr::from_ref(markup) as usize;
        match self.title.get_or_init(|| (address, markup.static_element(TITLE))) {
            (found, title) if *found == address => title.clone(),
            _ => markup.static_element(TITLE),
        }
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
        let options = &self.options;
        cx.append_attribute("class", THEME_CLASS, " ");
        cx.set_attribute(HOST, &dialog.opened.to_string());
        if cx.is_enabled() {
            let url = cx.event_url(CLOSE_EVENT);
            cx.set_attribute(format!("{}{CLOSE_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        if dialog.open {
            for (flag, on) in [
                ("data-close-on-escape", options.close_on_escape),
                ("data-close-on-click", options.close_on_click),
                ("data-trap-focus", options.trap_focus),
            ] {
                if on {
                    cx.set_flag(flag);
                }
            }
            if let Some(width) = &options.width {
                cx.set_attribute("data-width", width);
            }
            let label = cx.text("antilia-dialog-close").unwrap_or_else(|_| "Close".to_owned());
            cx.set_attribute("data-close-label", &label);
        }
        // Named by its title (#437): the id the template gave it, else one the dialog writes on it.
        let (labelled_by, title) = match (&options.labelled_by, dialog.open) {
            (Some(id), _) => (Some(id.clone()), None),
            (None, true) => match self.title(markup) {
                Some(title) => match title.id() {
                    Some(id) if !id.is_empty() && !id.contains('&') => (Some(id.to_owned()), None),
                    Some(_) => (None, None),
                    None => match cx.markup_id(markup) {
                        Some(id) => (Some(format!("{id}-title")), Some(title)),
                        None => (None, None),
                    },
                },
                None => (None, None),
            },
            (None, false) => (None, None),
        };
        cx.open_tag(markup);
        if dialog.open {
            let look = self.look.get(state, cx);
            let mut class = match options.size {
                Some(size) => look.classes(&[Part::DIALOG, size.part()]),
                None => look.classes(&[Part::DIALOG]),
            };
            for (name, on) in [
                ("modal-dialog-draggable", options.draggable),
                ("modal-dialog-foldable", options.foldable),
                ("modal-dialog-sized", options.size.is_some() || options.width.is_some()),
            ] {
                if on {
                    class.push(' ');
                    class.push_str(name);
                }
            }
            let out = cx.out();
            out.markup("<div");
            out.attribute("class", &look.classes(&[Part::DIALOG_OVERLAY]));
            out.markup("><div");
            out.attribute("class", &class);
            out.markup(" role=\"dialog\" aria-modal=\"true\"");
            if options.trap_focus {
                out.markup(" tabindex=\"0\"");
            }
            if let Some(id) = &labelled_by {
                out.attribute("aria-labelledby", id);
            }
            out.markup("><div");
            out.attribute("class", &look.classes(&[Part::DIALOG_CONTENT]));
            out.markup(">");
            match (&title, &labelled_by) {
                (Some(title), Some(id)) => {
                    cx.render_body_with_attribute(markup, &self.children, state, title, ("id", id))?;
                }
                _ => cx.render_body(markup, &self.children, state)?,
            }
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

    /// The user asked to close the dialog in the browser: it closes, unless its check refuses, and its handler runs. A
    /// dialog closed already changes nothing, as after Escape pressed twice.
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
            if !self.is_open(state) || self.can_close.as_ref().is_some_and(|check| !check(state, cx)) {
                cx.keep_page();
            } else if let Some(dialog) = self.state.get_mut(state) {
                let path = cx.path().to_string();
                dialog.close(cx, path);
                if let Some(handler) = &self.on_close {
                    handler(state, cx);
                }
            }
            Ok(())
        };
        Box::pin(std::future::ready(result))
    }

    /// Gives the widgets inside it its own look, if it has one (#301), and its closers their dialog (#327).
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
        given.give(Around);
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::DIALOG_JS.url());
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::DIALOG_CSS] {
            head.style(style.url());
        }
        crate::scrollbar::styles(head);
        Ok(())
    }
}

/// What a [`Dialog`] gives the components inside it, for a [`DialogClose`] to find it.
struct Around;

/// The cross of the [`Dialog`] around it, an `<a class="modal-dialog-close">` that closes it without JavaScript too
/// (#327): `<a bails:id="close">×</a>`.
#[derive(Clone, Copy, Debug, Default)]
pub struct DialogClose;

impl DialogClose {
    /// A cross for the dialog around it.
    pub fn new() -> Self {
        Self
    }
}

impl<S> Component<S> for DialogClose {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let element = markup.element().filter(|element| element.is("a"));
        let dialog = cx.giver::<Around>();
        let (Some(element), Some(dialog)) = (element, dialog) else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a DialogClose needs an <a> inside a Dialog, at {}", markup.location()),
            ));
        };
        let classes = element.attribute("class").unwrap_or_default();
        if !classes.split_ascii_whitespace().any(|class| class == CROSS) {
            cx.append_attribute("class", CROSS, " ");
        }
        if cx.is_enabled() {
            let url = cx.link_url_at(&dialog, CLOSE_EVENT);
            cx.set_attribute("href", &url);
        } else {
            cx.remove_attribute("href");
            cx.set_attribute("aria-disabled", "true");
        }
        let label = cx.text("antilia-dialog-close").unwrap_or_else(|_| "Close".to_owned());
        for name in ["title", "aria-label"] {
            let written = element.attribute(name).is_some()
                || element
                    .messages()
                    .iter()
                    .any(|text| text.name().eq_ignore_ascii_case(name));
            if !written {
                cx.set_attribute(name, &label);
            }
        }
        cx.render_element(markup, &(), state)
    }
}

impl<S, L, C> fmt::Debug for Dialog<S, L, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dialog")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}
