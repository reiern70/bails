//! The application's listeners of its Ajax answers (#152), as Wicket's `AjaxRequestTarget.IListener`s: what runs around
//! every answer that updates a page, whatever page and component it is for.
//!
//! An [`AjaxRequestListener`] is added with
//! [`AppBuilder::ajax_request_listener`](crate::AppBuilder::ajax_request_listener). Its
//! [`on_before_respond`](AjaxRequestListener::on_before_respond) sees what the event's handler asked the answer for and
//! adds to it, as the page's feedback panel, which then shows the messages of every event, or a status line; its
//! [`on_after_respond`](AjaxRequestListener::on_after_respond) sees the answer as it goes, and adds calls to it.
//!
//! ```
//! use bails::{AjaxAnswerContext, App};
//!
//! let app = App::builder()
//!     // Every answer that updates a page also updates its feedback panel, on the pages that have one there.
//!     .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| cx.add("feedback"))
//!     .build();
//! ```
//!
//! # When they run
//!
//! For every answer that keeps the page and updates it (#10), once the handler ran, whether the event came by Ajax,
//! over the page's WebSocket (#14) or from a topic a push fired (#13): the event of a push is sent as any other. Not
//! for an answer that sends the browser elsewhere or loads the page anew: a [redirect](crate::EventContext::redirect),
//! a handler that adds nothing, an event without JavaScript, the page rendered anew after a login, a logout or a change
//! of the language; nor for a component's resource (#27) or a push the application wrote itself ([`Push::answer`]).
//!
//! The listeners run in the order they were added, each
//! [`on_before_respond`](AjaxRequestListener::on_before_respond) before the components render, then each
//! [`on_after_respond`](AjaxRequestListener::on_after_respond). A listener that panics behaves as a handler that panics
//! (#156).
//!
//! Wicket's listeners have a third method, `updateAjaxAttributes`, which changes the attributes of every Ajax behavior.
//! Bails' Ajax attributes are the event's URL alone, so there is nothing such a method could change yet: it comes with
//! attributes that need it, such as throttling or channels. A page's script that subscribes to the client's topics sees
//! every call, with its element and event (`docs/ajax-protocol.md`).
//!
//! [`Push::answer`]: crate::push::Push::answer

use std::any::{Any, TypeId};

use crate::ajax::{AjaxResponse, Call};
use crate::app::updates::Wanted;
use crate::form::Message;
use crate::{ComponentPath, DataPage, Error, ErrorKind, PageContext, Result};

/// A listener of the application's Ajax answers: see [the module](self).
///
/// A closure `Fn(&mut AjaxAnswerContext<'_>)` is one, whose call is its [`on_before_respond`](Self::on_before_respond).
pub trait AjaxRequestListener: Send + Sync + 'static {
    /// Runs once the event's handler kept the page, before the components render: `cx` tells what the answer updates
    /// and adds to it, as the handler would. Does nothing by default.
    fn on_before_respond(&self, cx: &mut AjaxAnswerContext<'_>) {
        let _ = cx;
    }

    /// Runs once the answer is written, before it goes: `answer` is the page's new state token and URL, the components
    /// rendered, the scripts and style sheets they ask for, the focus and the calls, those kept for the next page the
    /// browser shows first (#63). The listener adds to its [`calls`](AjaxResponse::calls), as Wicket's `onAfterRespond`
    /// adds JavaScript; it leaves the state token, the URL and the push mark (#139) as they are. Does nothing by
    /// default.
    fn on_after_respond(&self, cx: &AjaxAnswerContext<'_>, answer: &mut AjaxResponse) {
        let _ = (cx, answer);
    }
}

impl<F> AjaxRequestListener for F
where
    F: Fn(&mut AjaxAnswerContext<'_>) + Send + Sync + 'static,
{
    fn on_before_respond(&self, cx: &mut AjaxAnswerContext<'_>) {
        self(cx);
    }
}

/// What an [`AjaxRequestListener`] sees of an Ajax answer, and adds to it: the event, the page, its state and the
/// request, and the components the answer updates, the focus and the calls.
pub struct AjaxAnswerContext<'r> {
    page: PageContext<'r>,
    page_type: TypeId,
    state: &'r (dyn Any + Send + Sync),
    event: &'r str,
    path: &'r ComponentPath,
    messages: &'r [Message],
    wanted: Wanted,
    /// The first path a listener gave that is malformed, or the page's root.
    error: Option<Error>,
}

impl<'r> AjaxAnswerContext<'r> {
    /// The context of the answer to `event`, sent to the component at `path` of page `P`, whose `state` it renders,
    /// with the event's feedback `messages`, which asked for `wanted`.
    pub(crate) fn new<P: DataPage>(
        page: PageContext<'r>,
        state: &'r P::State,
        event: &'r str,
        path: &'r ComponentPath,
        messages: &'r [Message],
        wanted: Wanted,
    ) -> Self {
        Self {
            page,
            page_type: TypeId::of::<P>(),
            state,
            event,
            path,
            messages,
            wanted,
            error: None,
        }
    }

    /// What the answer is to hold, once every listener added to it; the first path a listener gave that is malformed,
    /// or the page's root, is an error of kind [`Internal`](ErrorKind::Internal).
    pub(crate) fn take_wanted(&mut self) -> Result<Wanted> {
        match self.error.take() {
            Some(error) => Err(error),
            None => Ok(std::mem::take(&mut self.wanted)),
        }
    }

    /// The name of the event the answer is to: `click`, `submit`, `change`, or a script's, or `push` for the topic a
    /// push fired (#13).
    pub fn event(&self) -> &'r str {
        self.event
    }

    /// The path of the component the event was sent to.
    pub fn path(&self) -> &'r ComponentPath {
        self.path
    }

    /// Whether the page is a `P`.
    pub fn is_page<P: DataPage>(&self) -> bool {
        self.page_type == TypeId::of::<P>()
    }

    /// The page's state, as the handler left it, when it is a `T`: the state of the page `P` whose `P::State` is `T`.
    pub fn state<T: 'static>(&self) -> Option<&'r T> {
        let state: &'r dyn Any = self.state;
        state.downcast_ref()
    }

    /// The feedback messages of the event, in order: those its handler added, and the errors of the input a form
    /// refused (#9). The page shows them in its feedback panels.
    pub fn messages(&self) -> &'r [Message] {
        self.messages
    }

    /// What the listener can see of the request: its headers and extensions, its language and its session.
    pub fn page_context(&self) -> PageContext<'r> {
        self.page
    }

    /// The paths of the components the answer updates so far, as the handler and the listeners before added them, none
    /// within another one, in the order they came: Wicket's map of the components added.
    pub fn updates(&self) -> impl Iterator<Item = &ComponentPath> {
        self.wanted.updates()
    }

    /// Renders the component at `path` in the answer too, as [`EventContext::add`](crate::EventContext::add) does, from
    /// the state the handler left. A component within another one the answer updates renders with it, once.
    ///
    /// The answer leaves it out when the page has no component there, as a page without the feedback panel others
    /// have: a listener serves every page. A path that is malformed or is the page's root, which a listener cannot ask
    /// for, or a component that writes no element of its own is an error of kind [`Internal`](ErrorKind::Internal)
    /// when the answer is written.
    pub fn add(&mut self, path: impl AsRef<str>) {
        let path = path.as_ref();
        match self.read(path) {
            Some(path) if path.is_root() => self.fail(Error::new(
                ErrorKind::Internal,
                "an Ajax listener added the page's root, but the whole page cannot be an Ajax answer's update",
            )),
            Some(path) => self.wanted.add(path, true),
            None => {}
        }
    }

    /// Moves the focus to the element of the component at `path` once the answer is applied, in place of where the
    /// handler or a listener before moved it, as [`EventContext::focus`](crate::EventContext::focus) does. The focus
    /// stays where it is when the page has no component there or does not show it. A malformed path is an error of
    /// kind [`Internal`](ErrorKind::Internal) when the answer is written.
    pub fn focus(&mut self, path: impl AsRef<str>) {
        if let Some(path) = self.read(path.as_ref()) {
            self.wanted.focus(path, true);
        }
    }

    /// Calls the function registered with the JavaScript client under `name` with `args` once the answer is applied,
    /// after the handler's calls and those of the listeners before, as
    /// [`EventContext::call`](crate::EventContext::call) does.
    pub fn call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.wanted.call(Call {
            name: name.into(),
            args,
        });
    }

    fn read(&mut self, path: &str) -> Option<ComponentPath> {
        match ComponentPath::parse(path) {
            Ok(path) => Some(path),
            Err(error) => {
                self.fail(Error::new(
                    ErrorKind::Internal,
                    format!("an Ajax listener added `{path}`: {error}"),
                ));
                None
            }
        }
    }

    fn fail(&mut self, error: Error) {
        self.error.get_or_insert(error);
    }
}
