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
//! use bails::{AjaxAnswerContext, App, ComponentExt, FeedbackPanel, Handle};
//!
//! /// The feedback panel of the page, wherever the page has it (#1374).
//! static FEEDBACK: Handle = Handle::new();
//!
//! # fn of<C: bails::Component<()>>(_: C) {}
//! // In each page's `build`.
//! let feedback = FeedbackPanel::new().handle(FEEDBACK);
//! # of(feedback);
//!
//! let app = App::builder()
//!     // Every answer that updates a page also updates its feedback panel, on the pages that have one.
//!     .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| cx.add(&FEEDBACK))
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
//! # The attributes of every call
//!
//! A listener's third method, [`update_ajax_attributes`](AjaxRequestListener::update_ajax_attributes), as Wicket's
//! `updateAjaxAttributes`, runs while a page renders, for each event of each element that sends one, and changes the
//! [attributes](AjaxAttributes) of its calls (#186): a channel, a throttle, a timeout for every call of the application,
//! or of a page, or of an event. It sees those the component set
//! ([`ComponentExt::ajax_attributes`](crate::ComponentExt::ajax_attributes)), and the listeners run in the order they
//! were added, so the last one's word stands.
//!
//! ```
//! use std::time::Duration;
//!
//! use bails::ajax::AjaxAttributes;
//! use bails::{AjaxAttributesContext, AjaxRequestListener, App};
//!
//! /// Every call waits 10 seconds for its answer, unless its component chose otherwise.
//! struct Timeouts;
//!
//! impl AjaxRequestListener for Timeouts {
//!     fn update_ajax_attributes(&self, _cx: &AjaxAttributesContext<'_>, attributes: &mut AjaxAttributes) {
//!         attributes.timeout.get_or_insert(Duration::from_secs(10));
//!     }
//! }
//!
//! let app = App::builder().ajax_request_listener(Timeouts).build();
//! ```
//!
//! [`Push::answer`]: crate::push::Push::answer

use std::any::{Any, TypeId};

use crate::ajax::{AjaxAttributes, AjaxResponse, Call};
use crate::app::updates::Wanted;
use crate::event::Removal;
use crate::form::Message;
use crate::handle::{Address, Handle, Named};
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
    /// browser shows first (#63). The listener adds to its [`append`](AjaxResponse::append), and to those made before the
    /// updates, its [`prepend`](AjaxResponse::prepend) (#186), as Wicket's `onAfterRespond` adds JavaScript; it leaves
    /// the state token, the URL and the push mark (#139) as they are. A [`redirect`](AjaxResponse::redirect) it sets is
    /// checked as any redirect is (#374): another site's goes only to an origin the application lists, as it was
    /// parsed, and any other makes the answer an error of kind [`Internal`](crate::ErrorKind::Internal). Does nothing
    /// by default.
    fn on_after_respond(&self, cx: &AjaxAnswerContext<'_>, answer: &mut AjaxResponse) {
        let _ = (cx, answer);
    }

    /// Runs while a page renders, for each event of each element that sends one, whatever component writes it, a
    /// [`Link`](crate::Link)'s click, a form's submit or a behavior's event, with the attributes of its calls as the
    /// component set them (#186): the listener changes them, as Wicket's `updateAjaxAttributes`. The element gets the
    /// attributes that are not the client's default ([`AJAX_ATTRIBUTE`](crate::ajax::AJAX_ATTRIBUTE)). Does nothing by
    /// default.
    ///
    /// It runs once for each event of each element of every page rendered, and of every component an Ajax answer
    /// renders, so it is quick: it reads the event, the path and the request, and loads nothing.
    fn update_ajax_attributes(&self, cx: &AjaxAttributesContext<'_>, attributes: &mut AjaxAttributes) {
        let _ = (cx, attributes);
    }
}

/// What an [`AjaxRequestListener`] sees of an event whose Ajax attributes it changes (#186): the event, the component
/// that sends it, and the request the page renders for.
pub struct AjaxAttributesContext<'r> {
    pub(crate) path: &'r ComponentPath,
    pub(crate) event: &'r str,
    pub(crate) page: Option<&'r PageContext<'r>>,
}

impl<'r> AjaxAttributesContext<'r> {
    /// The event's name: `click`, `submit`, `input`, or a script's, as `action`.
    pub fn event(&self) -> &'r str {
        self.event
    }

    /// The path of the component whose element sends the event.
    pub fn path(&self) -> &'r ComponentPath {
        self.path
    }

    /// What the listener can see of the request the page renders for: its headers and extensions, its language and
    /// its session; `None` outside an application, as in tests of components.
    pub fn page_context(&self) -> Option<&'r PageContext<'r>> {
        self.page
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
    carriers: &'r Carriers<'r>,
    /// The first path a listener gave that is malformed, or the page's root.
    error: Option<Error>,
}

/// Finds the paths of the page's components that carry a handle (#1374).
pub(crate) type Carriers<'r> = dyn Fn(Handle, &ComponentPath) -> Result<Vec<ComponentPath>> + Send + Sync + 'r;

impl<'r> AjaxAnswerContext<'r> {
    /// The context of the answer to `event`, sent to the component at `path` of page `P`, whose `state` it renders,
    /// with the event's feedback `messages`, which asked for `wanted`; `carriers` finds the components of the page that
    /// carry a handle.
    pub(crate) fn new<P: DataPage>(
        page: PageContext<'r>,
        state: &'r P::State,
        event: &'r str,
        path: &'r ComponentPath,
        messages: &'r [Message],
        wanted: Wanted,
        carriers: &'r Carriers<'r>,
    ) -> Self {
        Self {
            page,
            page_type: TypeId::of::<P>(),
            state,
            event,
            path,
            messages,
            wanted,
            carriers,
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

    /// The messages kept for the next page the browser shows (#278), oldest first, those the event's handler added
    /// with [`EventContext::message_on_next_page`](crate::EventContext::message_on_next_page) as well: the answer
    /// shows them in the feedback panels it renders that show them, so a listener adds those when there are any. They
    /// stay kept until a component renders them.
    pub fn next_page_messages(&self) -> Vec<Message> {
        Message::of_next_page(self.left_for_next_page(crate::form::NEXT_PAGE_MESSAGES))
    }

    /// The values kept under `key` for the next page the browser shows (#278), oldest first, those the event's handler
    /// left with [`EventContext::leave_for_next_page`](crate::EventContext::leave_for_next_page) as well. They stay kept
    /// until a component renders them.
    pub fn left_for_next_page(&self, key: &str) -> Vec<serde_json::Value> {
        self.page.peek_next_page(key)
    }

    /// The text of `message` in the request's language (#361), as
    /// [`RenderContext::message_text`](crate::RenderContext::message_text) gives it while rendering.
    pub fn message_text(&self, message: &Message) -> Result<String> {
        self.page.message_text(message)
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

    /// Renders the component that carries `component` in the answer too, as
    /// [`EventContext::add`](crate::EventContext::add) does, from the state the handler left (#1374). A component within
    /// another one the answer updates renders with it, once.
    ///
    /// It is found wherever the page has it: of several, those nearest to the component the event was sent to. The
    /// answer leaves it out when none carries it, as on a page without the feedback panel others have: a listener serves
    /// every page. The page's tree is built and walked from there outwards to find it, for each handle.
    ///
    /// The page's root, which a listener cannot ask for, or a component that writes no element of its own is an error of
    /// kind [`Internal`](ErrorKind::Internal) when the answer is written.
    pub fn add(&mut self, component: &Handle) {
        let paths = self.find(*component, |carriers, path| component.nearest(carriers, path));
        self.want(paths);
    }

    /// [Adds](Self::add) the component at `path`, for a listener that has only a path (#1784), as one of
    /// [`updates`](Self::updates). Prefer [`add`](Self::add): nothing checks a path when the crate compiles.
    ///
    /// The answer leaves it out when the page has no component there. A path that is malformed or is the page's root is
    /// an error of kind [`Internal`](ErrorKind::Internal) when the answer is written.
    pub fn add_path(&mut self, path: impl AsRef<str>) {
        let path = self.read(path.as_ref());
        self.want(path);
    }

    fn want(&mut self, paths: impl IntoIterator<Item = ComponentPath>) {
        for path in paths {
            if path.is_root() {
                self.fail(Error::new(
                    ErrorKind::Internal,
                    "an Ajax listener added the page's root, but the whole page cannot be an Ajax answer's update",
                ));
            } else {
                self.wanted.add(path, true);
            }
        }
    }

    /// Moves the focus to the element of the component that carries `component` once the answer is applied, in place of
    /// where the handler or a listener before moved it, as [`EventContext::focus`](crate::EventContext::focus) does
    /// (#1374). The component is found as for [`add`](Self::add); two equally near are an error. The focus stays where it
    /// is when no component carries it or the page does not show it.
    pub fn focus(&mut self, component: &Handle) {
        let path = self
            .find(*component, |carriers, path| Ok(vec![component.one(carriers, path)?]))
            .pop();
        if let Some(path) = path {
            self.wanted.focus(path, true);
        }
    }

    /// Moves the [focus](Self::focus) to the element of the component at `path`, for a listener that has only a path
    /// (#1784). A malformed path is an error of kind [`Internal`](ErrorKind::Internal) when the answer is written.
    pub fn focus_path(&mut self, path: impl AsRef<str>) {
        if let Some(path) = self.read(path.as_ref()) {
            self.wanted.focus(path, true);
        }
    }

    /// Takes the element of the component that carries `component` out of the page (#1393), as
    /// [`EventContext::remove`](crate::EventContext::remove) does. It is the one that carried it on the page the event
    /// came from: of several, those nearest to the component the event was sent to. The answer leaves it out when none
    /// did. The page's root is an error of kind [`Internal`](ErrorKind::Internal) when the answer is written.
    pub fn remove(&mut self, component: &Handle) {
        self.removes(component.address());
    }

    /// [Removes](Self::remove) the component at `path`, for a listener that has only a path (#1784). A malformed path or
    /// the page's root is an error of kind [`Internal`](ErrorKind::Internal) when the answer is written.
    pub fn remove_path(&mut self, path: impl AsRef<str>) {
        self.removes(path.as_ref().address());
    }

    fn removes(&mut self, component: Address) {
        self.wanted.removing(Removal {
            component,
            inner: None,
            from: self.path.clone(),
            lenient: true,
        });
    }

    /// The paths `choose` takes among those of the components that carry `handle`, given the path of the component the
    /// event was sent to; none when no component does.
    fn find(
        &mut self,
        handle: Handle,
        choose: impl FnOnce(&[ComponentPath], &ComponentPath) -> Result<Vec<ComponentPath>>,
    ) -> Vec<ComponentPath> {
        let found = (self.carriers)(handle, self.path).and_then(|carriers| match carriers.is_empty() {
            true => Ok(carriers),
            false => choose(&carriers, self.path),
        });
        found.unwrap_or_else(|error| {
            self.fail(error);
            Vec::new()
        })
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

    /// Calls the function registered with the JavaScript client under `name` with `args` before the answer's updates
    /// are applied (#186), after the handler's and those of the listeners before, as
    /// [`EventContext::prepend_call`](crate::EventContext::prepend_call) does.
    pub fn prepend_call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.wanted.prepend(Call {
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
