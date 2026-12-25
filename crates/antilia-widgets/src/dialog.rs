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
//! those of its [size](Dialog::size). So do the elements of the template, and of the templates of the components in it,
//! with the classes above: a `modal-dialog-header` is written `modal-dialog-header modal-header` in Bootstrap's (#1202).
//!
//! ```
//! use bails::{ComponentExt, Handle, Link, lens};
//! use antilia_widgets::{Dialog, DialogState};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct People {
//!     edit: DialogState,
//! }
//!
//! let dialog = Handle::new();
//! let open = Link::new(move |people: &mut People, cx| people.edit.open(cx, &dialog));
//! let edit = Dialog::new(lens!(People => edit)).labelled_by("edit-title").handle(dialog);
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
//! starts anew. A handler that changes what an open dialog shows adds the components inside it, `cx.add(&form)`,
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
//! A dialog shows in the browser's [top layer](Dialog::top_layer), over everything of the page, also a dialog in a
//! tab's panel; of two there, the last opened is on top.
//!
//! # Asking before closing
//!
//! A dialog that [asks the server first](Dialog::closing) stays shown when the user asks to close it, and sends its
//! event `closing`, with whether the browser saw changes in it: a field the user changed, or an element whose
//! `data-modified` says so. Its handler closes it, asks first, or leaves it open. One that
//! [confirms](Dialog::confirm_discard) asks over changes in a [`ConfirmDiscard`] of its own, written after its backdrop:
//! Keep leaves it open, Discard closes both. A dialog without a title is [named](Dialog::named) by its `aria-label`.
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
use std::sync::{Arc, OnceLock};

use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::components::LabelValue;
use bails::markup::StaticElement;
use bails::{
    BoxFuture, Child, Children, ClassRules, Component, ComponentPath, Constant, Error, ErrorKind, Event, EventContext,
    Head, Label, Lens, Markup, Model, Named, RenderContext, Result, Template, Text, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::look::{Look, Part, WidgetLook};
use crate::shared::Shared;
use crate::{assets, modules};

/// The event the browser sends when the user asks to close the dialog.
pub const CLOSE_EVENT: &str = "close";

/// The event the browser sends when the user asks to close a dialog that [asks the server first](Dialog::closing),
/// with the [`MODIFIED_FIELD`].
pub const CLOSING_EVENT: &str = "closing";

/// The field of the [`CLOSING_EVENT`] that says whether the browser saw changes in the dialog: `true` or `false`.
pub const MODIFIED_FIELD: &str = "modified";

/// The event of the button Discard of a [`ConfirmDiscard`], or of the one a dialog that
/// [confirms](Dialog::confirm_discard) asks in.
pub const DISCARD_EVENT: &str = "discard";

/// The id of the [`ConfirmDiscard`] a dialog that [confirms](Dialog::confirm_discard) writes after its backdrop.
const ASK: &str = "confirm-discard";

/// The class of the dialog's element, as Wicket's default theme of `ModalDialog` has it.
pub const THEME_CLASS: &str = "dialog-theme-default";

/// The attribute of the dialog's element, which the module finds it by: how many times it was opened, so the browser
/// starts it anew each time.
const HOST: &str = "data-antilia-dialog";

/// The class of the dialog's title, which names it.
const TITLE: &str = "modal-dialog-title";

/// The class of the dialog's cross.
const CROSS: &str = "modal-dialog-close";

/// The classes of the dialog's parts a template writes, and the part of the look each is (#1202).
const PARTS: [(&str, Part); 5] = [
    ("modal-dialog-header", Part::DIALOG_HEADER),
    (TITLE, Part::DIALOG_TITLE),
    (CROSS, Part::DIALOG_CLOSE),
    ("modal-dialog-body", Part::DIALOG_BODY),
    ("modal-dialog-footer", Part::DIALOG_FOOTER),
];

/// The classes of [`PARTS`].
const PART_CLASSES: &[&str] = &[PARTS[0].0, PARTS[1].0, PARTS[2].0, PARTS[3].0, PARTS[4].0];

/// The classes the look around adds to the dialog's part of the class `class`.
fn part_classes(cx: &RenderContext<'_>, class: &str) -> String {
    PARTS
        .iter()
        .find(|(name, _)| *name == class)
        .map(|(_, part)| Look::around(cx).added_classes(&[*part]))
        .unwrap_or_default()
}

/// What the page state keeps of a [`Dialog`]: whether it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogState {
    open: bool,
    /// How many times it was opened, so the browser starts it anew each time.
    opened: u32,
    /// The dialog it asks in before it closes over changes, once it asked ([`Dialog::confirm_discard`]).
    asking: Option<Box<DialogState>>,
}

impl DialogState {
    /// A state open from the start, for a dialog or a floating panel a page shows at once.
    pub fn shown() -> Self {
        Self {
            open: true,
            opened: 1,
            asking: None,
        }
    }

    /// Whether the dialog is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the dialog `dialog`, its path, such as `edit`, or its [`Handle`](bails::Handle) (#1377), and adds it to
    /// the Ajax answer, which shows it with what it holds rendered from the state as the handler leaves it. A dialog
    /// open already opens anew, as for another person.
    pub fn open(&mut self, cx: &mut EventContext<'_>, dialog: impl Named) {
        self.open = true;
        self.opened = self.opened.wrapping_add(1);
        cx.add_named(dialog);
    }

    /// Closes the dialog `dialog`, as [`open`](Self::open) names it, and adds it to the Ajax answer, which takes what
    /// it showed away, and the dialog it asked in ([`Dialog::confirm_discard`]) with it.
    pub fn close(&mut self, cx: &mut EventContext<'_>, dialog: impl Named) {
        self.open = false;
        if let Some(asking) = &mut self.asking {
            asking.open = false;
        }
        cx.add_named(dialog);
    }
}

/// The state of the dialog a [`DialogState`] asks in, made as it first asks.
#[derive(Clone, Copy)]
struct Asking;

impl Lens<DialogState> for Asking {
    type Target = DialogState;

    fn get<'s>(&self, state: &'s DialogState) -> Option<&'s DialogState> {
        state.asking.as_deref()
    }

    fn get_mut<'s>(&self, state: &'s mut DialogState) -> Option<&'s mut DialogState> {
        Some(state.asking.get_or_insert_with(Box::default))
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
    top_layer: bool,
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
            top_layer: true,
        }
    }
}

/// A handler of the dialog's closing.
type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// A check of a close the user asked for, which refuses it with `false`.
type Check<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) -> bool + Send + Sync>;

/// A handler of the close the user asked for in a dialog that asks the server first.
type OnClosing<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>, Closing) + Send + Sync>;

/// The text that names a dialog without a title.
type Name<S> = Box<dyn Fn(&S, &RenderContext<'_>) -> Result<String> + Send + Sync>;

/// The close the user asked for in a dialog that [asks the server first](Dialog::closing), as its handler hears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Closing {
    /// Whether the browser saw changes in the dialog: a field the user changed, or an element whose `data-modified`
    /// says so.
    pub modified: bool,
}

/// What the button Discard of a confirm does to a dialog.
enum Discard<S> {
    /// Nothing: it has no such button, or the button is another dialog's.
    No,
    /// The dialog is the confirm ([`ConfirmDiscard`]): it closes, and the handler runs.
    Closes(Option<Handler<S>>),
    /// The dialog asks in the confirm it holds ([`Dialog::confirm_discard`]): both close, and its handler runs.
    Asks(Box<dyn Asker<S>>),
}

/// The confirm a dialog asks in, whose texts it sets.
trait Asker<S>: Component<S> {
    /// Sets the confirm's title.
    fn set_title(&mut self, title: Box<dyn Component<S>>);

    /// Sets the confirm's message.
    fn set_message(&mut self, message: Box<dyn Component<S>>);
}

/// The texts of the confirm a dialog asks in, set before it asks in one.
struct AskTexts<S> {
    title: Option<Box<dyn Component<S>>>,
    message: Option<Box<dyn Component<S>>>,
}

/// What a dialog that has a button Discard gives the components inside it, for the button to find it.
struct Discarding;

/// A dialog over the page, whose content is its template's body, open while its [`DialogState`] says so; see
/// [the module](self).
pub struct Dialog<S, L, C = ()> {
    state: Shared<L>,
    children: C,
    options: Options,
    can_close: Option<Check<S>>,
    on_close: Option<Handler<S>>,
    closing: Option<OnClosing<S>>,
    discard: Discard<S>,
    name: Option<Name<S>>,
    ask_texts: AskTexts<S>,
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
            state: Shared(Arc::new(state)),
            children: (),
            options: Options::default(),
            can_close: None,
            on_close: None,
            closing: None,
            discard: Discard::No,
            name: None,
            ask_texts: AskTexts {
                title: None,
                message: None,
            },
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
            closing: self.closing,
            discard: self.discard,
            name: self.name,
            ask_texts: self.ask_texts,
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

    /// The same dialog, shown in the browser's top layer when `top`, the default, as a `popover="manual"` backdrop, so
    /// that no element of the page covers or clips it, as a tab's panel would (#513, #1201); the last opened on top.
    /// Without the module, or with `false`, it shows where the page's `z-index` places it.
    pub fn top_layer(mut self, top: bool) -> Self {
        self.options.top_layer = top;
        self
    }

    /// The same dialog, named by `name` (`aria-label`) for a dialog without a title (#513): text, or a [`Text`] in
    /// the page's language.
    pub fn named<M>(mut self, name: M) -> Self
    where
        M: Model<S> + Send + Sync + 'static,
        M::Value: LabelValue,
    {
        self.name = Some(Box::new(move |state: &S, cx: &RenderContext<'_>| {
            name.get(state).into_label(cx)
        }));
        self
    }

    /// The same dialog, whose close the user asks for in the browser, by Escape, its cross, a closer or its backdrop,
    /// goes to `closing` first (#513), with whether the browser saw changes in it ([`Closing`]): the handler closes
    /// it with [`DialogState::close`], asks first, or leaves it open. Its [`can_close`](Self::can_close) and
    /// [`on_close`](Self::on_close) are not asked then.
    pub fn closing(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>, Closing) + Send + Sync + 'static) -> Self {
        self.closing = Some(Box::new(handler));
        if matches!(self.discard, Discard::Asks(_)) {
            self.discard = Discard::No;
        }
        self
    }

    /// The same dialog, asking before it closes over changes (#513): the close the user asks for in the browser,
    /// when the browser saw changes in it, opens a [`ConfirmDiscard`] of its own, after its backdrop, whose Keep
    /// leaves it open and whose Discard closes it; without changes, it closes as it would. Either way, its
    /// [`can_close`](Self::can_close) is asked and its [`on_close`](Self::on_close) runs.
    pub fn confirm_discard(mut self) -> Self
    where
        S: Send + Sync + 'static,
        L: Lens<S, Target = DialogState> + 'static,
    {
        let mut confirm = ConfirmDiscard::new(self.state.clone().then(Asking));
        confirm.dialog.discard = Discard::No;
        if let Some(title) = self.ask_texts.title.take() {
            confirm.set_title(title);
        }
        if let Some(message) = self.ask_texts.message.take() {
            confirm.set_message(message);
        }
        self.discard = Discard::Asks(Box::new(confirm));
        self.closing = None;
        self
    }

    /// The same dialog, whose [confirm](Self::confirm_discard) has the title `title`, as
    /// [`ConfirmDiscard::title`]'s; before or after `confirm_discard`.
    pub fn discard_title<M>(mut self, title: M) -> Self
    where
        M: Model<S> + Send + Sync + 'static,
        M::Value: LabelValue,
    {
        let title: Box<dyn Component<S>> = Box::new(Label::new(title));
        match &mut self.discard {
            Discard::Asks(confirm) => confirm.set_title(title),
            _ => self.ask_texts.title = Some(title),
        }
        self
    }

    /// The same dialog, whose [confirm](Self::confirm_discard) has the message `message`, as
    /// [`ConfirmDiscard::message`]'s; before or after `confirm_discard`.
    pub fn discard_message<M>(mut self, message: M) -> Self
    where
        M: Model<S> + Send + Sync + 'static,
        M::Value: LabelValue,
    {
        let message: Box<dyn Component<S>> = Box::new(Label::new(message));
        match &mut self.discard {
            Discard::Asks(confirm) => confirm.set_message(message),
            _ => self.ask_texts.message = Some(message),
        }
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

impl<S, L, C> Dialog<S, L, C>
where
    S: Send + Sync,
    L: Lens<S, Target = DialogState>,
    C: Children<S>,
{
    /// Renders the dialog into the element of `tag`, its content the body of `body`: the same markup, but a
    /// [`ConfirmDiscard`]'s own.
    fn render_in(&self, tag: &Markup, body: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let confirm = match &self.discard {
            Discard::Asks(confirm) => Some(&**confirm),
            _ => None,
        };
        let drawn = Drawn {
            dialog: self.state.get(state).cloned().unwrap_or_default(),
            options: &self.options,
            asks: self.closing.is_some() || confirm.is_some(),
            title: &|| self.title(body),
            name: self.name.as_ref(),
            look: &self.look,
            children: &self.children,
            confirm,
        };
        drawn.render(tag, body, state, cx)
    }

    /// The component `id` of the dialog's content in `body`, or the confirm it asks in, while it is open.
    fn child_in<'a>(&'a self, body: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        if !self.is_open(state) {
            return None;
        }
        match &self.discard {
            Discard::Asks(confirm) if id == ASK => Some(Child::borrowed(&**confirm, confirm_markup())),
            _ => child_of(body, &self.children, id),
        }
    }

    /// The components of the dialog's content in `body`, then the confirm it asks in, while it is open.
    fn for_each_child_in(
        &self,
        body: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if self.is_open(state) {
            self.for_each_held_in(body, visit)
        } else {
            Ok(())
        }
    }

    /// As [`for_each_child_in`](Self::for_each_child_in), while it is closed (#1714).
    fn for_each_closed_child_in(
        &self,
        body: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if self.is_open(state) {
            Ok(())
        } else {
            self.for_each_held_in(body, visit)
        }
    }

    fn for_each_held_in(&self, body: &Markup, visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>) -> Result<()> {
        for_each_child_of(body, &self.children, visit)?;
        if let Discard::Asks(confirm) = &self.discard {
            visit(ASK, Child::borrowed(&**confirm, confirm_markup()))?;
        }
        Ok(())
    }

    /// The user asked to close the dialog in the browser: it closes, unless its check refuses, and its handler runs. A
    /// dialog closed already changes nothing, as after Escape pressed twice.
    fn close_asked(&self, state: &mut S, cx: &mut EventContext<'_>) {
        if !self.is_open(state) || self.can_close.as_ref().is_some_and(|check| !check(state, cx)) {
            cx.keep_page();
        } else if let Some(dialog) = self.state.get_mut(state) {
            let path = cx.path().to_string();
            dialog.close(cx, path);
            if let Some(handler) = &self.on_close {
                handler(state, cx);
            }
        }
    }

    /// The user asked to close a dialog that asks the server first: its handler decides, or it asks in its confirm
    /// when the browser saw changes in it.
    fn on_closing(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) {
        cx.keep_page();
        if !self.is_open(state) {
            return;
        }
        let modified = event.form().get(MODIFIED_FIELD) == Some("true");
        if let Some(handler) = &self.closing {
            handler(state, cx, Closing { modified });
        } else if !modified {
            self.close_asked(state, cx);
        } else if let Some(dialog) = self.state.get_mut(state) {
            let path = format!("{}{}{ASK}", cx.path(), ComponentPath::SEPARATOR);
            if let Some(asking) = Asking.get_mut(dialog) {
                asking.open(cx, path);
            }
        }
    }

    /// The user chose Discard: the confirm closes, and its handler runs; or the dialog that asked in it closes.
    fn on_discard(&self, state: &mut S, cx: &mut EventContext<'_>) {
        cx.keep_page();
        if !self.is_open(state) {
            return;
        }
        match &self.discard {
            Discard::No => {}
            Discard::Closes(handler) => {
                if let Some(dialog) = self.state.get_mut(state) {
                    let path = cx.path().to_string();
                    dialog.close(cx, path);
                }
                if let Some(handler) = handler {
                    handler(state, cx);
                }
            }
            Discard::Asks(_) => {
                if let Some(asking) = self
                    .state
                    .get_mut(state)
                    .and_then(|dialog| dialog.asking.as_deref_mut())
                {
                    asking.open = false;
                }
                self.close_asked(state, cx);
                if self.is_open(state) {
                    cx.add_child(ASK);
                }
            }
        }
    }
}

/// What a [`Dialog`] renders, without the types of its lens and its children, so that a program compiles it once for the
/// state (#1256).
struct Drawn<'a, S> {
    dialog: DialogState,
    options: &'a Options,
    /// Whether the server is asked before it closes.
    asks: bool,
    title: &'a dyn Fn() -> Option<StaticElement>,
    name: Option<&'a Name<S>>,
    look: &'a WidgetLook<S>,
    children: &'a dyn Children<S>,
    confirm: Option<&'a dyn Asker<S>>,
}

impl<S> Drawn<'_, S> {
    fn render(&self, tag: &Markup, body: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !tag.has_body() {
            let name = tag.element().map_or("", |element| element.name());
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a Dialog needs an element with a body, but <{name}> at {} has none",
                    tag.location()
                ),
            ));
        }
        let Self {
            dialog, options, asks, ..
        } = self;
        self.look.mark(state, cx);
        cx.append_attribute("class", THEME_CLASS, " ");
        cx.set_attribute(HOST, &dialog.opened.to_string());
        if cx.is_enabled() {
            let events: &[&str] = if *asks {
                &[CLOSE_EVENT, CLOSING_EVENT]
            } else {
                &[CLOSE_EVENT]
            };
            for event in events {
                let url = cx.event_url(event);
                cx.set_attribute(format!("{}{event}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
            }
        }
        if dialog.open {
            for (flag, on) in [
                ("data-close-on-escape", options.close_on_escape),
                ("data-close-on-click", options.close_on_click),
                ("data-trap-focus", options.trap_focus),
                ("data-close-on-request", *asks),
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
            (None, true) => match (self.title)() {
                Some(title) => match title.id() {
                    Some(id) if !id.is_empty() && !id.contains('&') => (Some(id.to_owned()), None),
                    Some(_) => (None, None),
                    None => match cx.markup_id(tag) {
                        Some(id) => (Some(format!("{id}-title")), Some(title)),
                        None => (None, None),
                    },
                },
                None => (None, None),
            },
            (None, false) => (None, None),
        };
        let name = match (self.name, dialog.open) {
            (Some(name), true) => Some(name(state, cx)?),
            _ => None,
        };
        cx.open_tag(tag);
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
            if options.top_layer {
                out.markup(" popover=\"manual\"");
            }
            out.markup("><div");
            out.attribute("class", &class);
            out.markup(" role=\"dialog\" aria-modal=\"true\"");
            if options.trap_focus {
                out.markup(" tabindex=\"0\"");
            }
            if let Some(id) = &labelled_by {
                out.attribute("aria-labelledby", id);
            }
            if let Some(name) = &name {
                out.attribute("aria-label", name);
            }
            out.markup("><div");
            out.attribute("class", &look.classes(&[Part::DIALOG_CONTENT]));
            out.markup(">");
            match (&title, &labelled_by) {
                (Some(title), Some(id)) => {
                    cx.render_body_with_attribute(body, self.children, state, title, ("id", id))?;
                }
                _ => cx.render_body(body, self.children, state)?,
            }
            cx.out().markup("</div></div></div>");
            if let Some(confirm) = self.confirm {
                cx.render_child(ASK, confirm, confirm_markup(), state)?;
            }
        }
        cx.close_tag(tag);
        Ok(())
    }
}

impl<S, L, C> Component<S> for Dialog<S, L, C>
where
    S: Send + Sync,
    L: Lens<S, Target = DialogState>,
    C: Children<S>,
{
    fn is_deaf(&self) -> bool {
        <C as bails::Children<S>>::all_deaf()
            && match &self.discard {
                Discard::Asks(confirm) => confirm.is_deaf(),
                _ => true,
            }
    }

    fn is_loadless(&self) -> bool {
        <C as bails::Children<S>>::all_loadless()
            && match &self.discard {
                Discard::Asks(confirm) => confirm.is_loadless(),
                _ => true,
            }
    }

    fn is_handleless(&self) -> bool {
        <C as bails::Children<S>>::all_handleless()
            && match &self.discard {
                Discard::Asks(confirm) => confirm.is_handleless(),
                _ => true,
            }
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.render_in(markup, markup, state, cx)
    }

    /// Opening and closing the dialog renders it again (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    /// The components of the dialog's content, while it is open.
    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.child_in(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.for_each_child_in(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.for_each_closed_child_in(markup, state, visit)
    }

    /// The user asked to close the dialog in the browser, asked the server first ([`closing`](Dialog::closing)), or
    /// chose Discard in a confirm.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = match event.name() {
            CLOSE_EVENT => {
                self.close_asked(state, cx);
                Ok(())
            }
            CLOSING_EVENT if self.closing.is_some() || matches!(self.discard, Discard::Asks(_)) => {
                self.on_closing(event, state, cx);
                Ok(())
            }
            DISCARD_EVENT if !matches!(self.discard, Discard::No) => {
                self.on_discard(state, cx);
                Ok(())
            }
            name => Err(Error::new(
                ErrorKind::NotFound,
                format!("a Dialog takes no `{name}` events"),
            )),
        };
        Box::pin(std::future::ready(result))
    }

    /// Gives the widgets inside it its own look, if it has one (#301), its template's parts their classes of the look
    /// (#1202), its closers their dialog (#327), and the
    /// button Discard of a confirm the dialog it closes (#513).
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
        given.give(ClassRules::new(PART_CLASSES, part_classes));
        given.give(Around);
        if !matches!(self.discard, Discard::No) {
            given.give(Discarding);
        }
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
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

#[bails::template("dialog_confirm.html")]
struct ConfirmView;

/// The markup of a [`ConfirmDiscard`]: its title, its message, Keep and Discard.
fn confirm_markup() -> &'static Markup {
    ConfirmView::<()>::markup()
        .find("confirm")
        .expect("dialog_confirm.html has the confirm")
}

/// The components of a [`ConfirmDiscard`].
type ConfirmChildren<S> =
    confirm_view::Confirm<Box<dyn Component<S>>, Box<dyn Component<S>>, Box<dyn Component<S>>, DiscardButton<S>>;

/// A small dialog that asks whether to discard changes not saved (#513), as Advanced Widgets' confirm of a dialog or a
/// tab closed over changes: its title, its message, and two buttons, Keep, which closes it, and Discard, which closes
/// it and runs [its handler](Self::on_discard). Its element is any element of the page, `<div bails:id="confirm"></div>`,
/// which it writes its own markup into; a handler opens it with [`DialogState::open`], as a tab's
/// [`closing`](crate::tabs::Tabs::closing) does when the browser saw changes in it. A [`Dialog`] that
/// [confirms](Dialog::confirm_discard) asks in one of its own.
///
/// It is shown in the browser's [top layer](Dialog::top_layer), over the dialog or the tab that asked.
///
/// ```
/// use antilia_widgets::{ConfirmDiscard, DialogState};
/// use bails::lens;
///
/// #[derive(Default)]
/// struct Editor {
///     confirm: DialogState,
///     text: String,
/// }
///
/// let confirm = ConfirmDiscard::new(lens!(Editor => confirm))
///     .on_discard(|editor: &mut Editor, _cx| editor.text.clear());
/// # fn of<C: bails::Component<Editor>>(_: C) {}
/// # of(confirm);
/// ```
pub struct ConfirmDiscard<S, L> {
    dialog: Dialog<S, L, ConfirmChildren<S>>,
}

impl<S, L> ConfirmDiscard<S, L>
where
    S: 'static,
    L: Lens<S, Target = DialogState>,
{
    /// A confirm, open while the [`DialogState`] that `state` points at says so, with the widget texts
    /// `antilia-dialog-discard-title`, «Discard the changes?», and `antilia-dialog-discard-message` in English.
    pub fn new(state: L) -> Self {
        let text = |key: &'static str| -> Box<dyn Component<S>> { Box::new(Label::new(Constant(Text::new(key)))) };
        let children = confirm_view::Confirm {
            title: text("antilia-dialog-discard-title"),
            message: text("antilia-dialog-discard-message"),
            keep: text("antilia-dialog-keep"),
            discard: DiscardButton {
                children: confirm_view::confirm::Discard {
                    label: text("antilia-dialog-discard"),
                },
            },
        };
        let mut dialog = Dialog::new(state)
            .with_children(children)
            .size(DialogSize::Small)
            .foldable(false);
        dialog.discard = Discard::Closes(None);
        Self { dialog }
    }

    /// The same confirm, with the title `title`: text, or a [`Text`] in the page's language, read from the state,
    /// `Discard the changes of { $tab }?`.
    pub fn title<M>(mut self, title: M) -> Self
    where
        M: Model<S> + Send + Sync + 'static,
        M::Value: LabelValue,
    {
        self.dialog.children.title = Box::new(Label::new(title));
        self
    }

    /// The same confirm, with the message `message`, as [`title`](Self::title).
    pub fn message<M>(mut self, message: M) -> Self
    where
        M: Model<S> + Send + Sync + 'static,
        M::Value: LabelValue,
    {
        self.dialog.children.message = Box::new(Label::new(message));
        self
    }

    /// The same confirm, whose buttons say `keep` and `discard`.
    pub(crate) fn buttons(mut self, keep: String, discard: String) -> Self {
        self.dialog.children.keep = Box::new(Label::new(Constant(keep)));
        self.dialog.children.discard.children.label = Box::new(Label::new(Constant(discard)));
        self
    }

    /// The same confirm, running `handler` when the user chose Discard, once the confirm is closed in the state.
    pub fn on_discard(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.dialog.discard = Discard::Closes(Some(Box::new(handler)));
        self
    }

    /// The same confirm, running `handler` when the user chose Keep, or closed it by Escape or its cross, once it is
    /// closed in the state.
    pub fn on_keep(self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        Self {
            dialog: self.dialog.on_close(handler),
        }
    }
}

impl<S, L> Component<S> for ConfirmDiscard<S, L>
where
    S: Send + Sync,
    L: Lens<S, Target = DialogState>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.dialog.render_in(markup, confirm_markup(), state, cx)
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, _markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.dialog.child_in(confirm_markup(), state, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.dialog.for_each_child_in(confirm_markup(), state, visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(confirm_markup())
    }

    fn for_each_closed_child(
        &self,
        _markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.dialog.for_each_closed_child_in(confirm_markup(), state, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.dialog.on_event(event, state, cx)
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.dialog.provide(state, given);
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.dialog.head(state, head)?;
        head.style(assets::BUTTON_CSS.url());
        Ok(())
    }
}

impl<S, L> Asker<S> for ConfirmDiscard<S, L>
where
    S: Send + Sync,
    L: Lens<S, Target = DialogState>,
{
    fn set_title(&mut self, title: Box<dyn Component<S>>) {
        self.dialog.children.title = title;
    }

    fn set_message(&mut self, message: Box<dyn Component<S>>) {
        self.dialog.children.message = message;
    }
}

impl<S, L> fmt::Debug for ConfirmDiscard<S, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfirmDiscard").finish_non_exhaustive()
    }
}

/// The button Discard of a [`ConfirmDiscard`], which sends its event to the dialog around it that has one: the
/// confirm, or the dialog that asked in it.
struct DiscardButton<S> {
    children: confirm_view::confirm::Discard<Box<dyn Component<S>>>,
}

impl<S> WithChildren for DiscardButton<S> {
    type Children = confirm_view::confirm::Discard<Box<dyn Component<S>>>;
}

impl<S> Component<S> for DiscardButton<S> {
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
        let Some(dialog) = cx.giver::<Discarding>() else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a Discard needs a dialog that discards, at {}", markup.location()),
            ));
        };
        if cx.is_enabled() {
            let url = cx.event_url_at(&dialog, DISCARD_EVENT);
            cx.set_attribute(format!("{}click", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        } else {
            cx.set_attribute("aria-disabled", "true");
        }
        cx.render_element(markup, &self.children, state)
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
}
