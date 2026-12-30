//! The request being answered, from anywhere in its code (#187): its language, its session, the application's texts and
//! values, and what it reached, the page, the route, the component and the event, read without a context passed down
//! every layer, as Wicket's `RequestCycle.get()`, `Session.get()` and `Application.get()`.
//!
//! ```
//! use bails::current;
//! # #[derive(Default, serde::Serialize, serde::Deserialize)]
//! # struct Visit { user: Option<String> }
//!
//! /// Deep in a service a handler calls, which takes no context: the application's greeting in the request's language,
//! /// with the user's name once they logged in.
//! fn greeting() -> String {
//!     let Some(request) = current::request() else {
//!         return "Hello".to_owned();
//!     };
//!     let hello = request.text("hello").unwrap_or_else(|_| "Hello".to_owned());
//!     match request.session::<Visit>().ok().and_then(|visit| visit.user.clone()) {
//!         Some(user) => format!("{hello} {user}"),
//!         None => hello,
//!     }
//! }
//!
//! // Outside a request there is none.
//! assert!(current::request().is_none());
//! assert_eq!(greeting(), "Hello");
//! ```
//!
//! The contexts a page, a handler, a component and a resource are given stay the way to reach the request, and the
//! only way to change it: the session, the state and what the answer brings change through them alone, so a change is
//! never hidden in a service, and the rules that undo a refused or failed request's changes (#163, #176) hold. What is
//! read here is the same request's, for the code the contexts do not reach, such as code moved from Wicket (#35).
//!
//! # Where it is set
//!
//! For every request the application answers for its pages and their events, its resources and its error pages: over
//! HTTP, and over a page's socket (#14), where each event is a request of its own, the events that bring pushes to an
//! [`on_topic`](crate::ComponentExt::on_topic) handler (#13) among them. A download's URL (#179) reads as the resource
//! it serves. Bails' own paths, its assets, the pushes' stream and the socket's upgrade, run no code of the
//! application's, and have none. Outside a request, every function of this module gives `None`, and never panics.
//!
//! # Not a thread local
//!
//! A request's future may move to another thread at each `.await`, so a thread local set when it starts is not the
//! request's after the first. The request's future carries it instead: Bails sets it on the thread around each poll of
//! that future, and takes it away after, also when the poll panics. A future the request awaits sees it; a task the
//! request spawns, with `tokio::spawn` or `spawn_blocking`, is not part of the request's future, and does not, so it
//! never reaches a task that outlives the request by mistake. To carry it there on purpose, wrap the task's future with
//! [`scope`]:
//!
//! ```
//! # async fn spawned() {
//! use bails::current;
//!
//! let language = tokio::spawn(current::scope(async { current::language() })).await;
//! # }
//! ```
//!
//! A task so carried that outlives its request reads what the request had when it ended.
//!
//! # The partial page answer
//!
//! While an Ajax event is handled, [`target`] gives what its answer holds, as Wicket's `AjaxRequestTarget` found
//! through the `RequestCycle` (#781): components to [update](CurrentTarget::update), the
//! [focus](CurrentTarget::focus) and [calls](CurrentTarget::call) of the functions the page's scripts registered. The
//! same for the event an [`on_topic`](crate::ComponentExt::on_topic) handler hears, and for the [hooks](crate::hooks)
//! that run after an event. In a full page request, and once the answer is written, there is none. What is asked
//! through it goes with what the [`EventContext`](crate::EventContext) or the
//! [`HookContext`](crate::hooks::HookContext) asked for, after it.
//!
//! # What it does not give
//!
//! Only what a listener or a log may see: never the request's URL, whose query holds the page's state token and a
//! link's key, nor the session's id, nor the credentials of its headers ([`CurrentRequest::header`]), nor the values
//! of a page's state.

use std::cell::RefCell;
use std::fmt;
use std::future::{Future, poll_fn};
use std::ops::Deref;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};

use http::header::{AUTHORIZATION, COOKIE, PROXY_AUTHORIZATION};
use http::{HeaderName, HeaderValue};

use crate::access::{AccessContext, Answers, Requested, Target};
use crate::ajax::Call;
use crate::app::{Exchange, Inner};
use crate::handle::{Address, Handle, Named};
use crate::resource::{STATE_HEADER, TOKEN_HEADER};
use crate::session::SessionGuard;
use crate::text;
use crate::{Args, ComponentPath, DataPage, Language, Mode, Resource, Result, SessionData, Texts};

thread_local! {
    /// The request whose future is being polled on this thread.
    static CURRENT: RefCell<Option<Arc<Scope>>> = const { RefCell::new(None) };
}

/// A request being answered, as the scope of its future holds it.
pub(crate) struct Scope {
    app: Arc<Inner>,
    pub(crate) exchange: Exchange,
    /// What it reached, for the log of a panic (#156) and for [`CurrentRequest`]: none when nothing is mounted at its
    /// path.
    pub(crate) answering: Option<Answering>,
    /// What the access rule answered for its components' needs (#160), kept for the request alone.
    answers: Answers,
    configured: crate::configure::Configured,
    loaded: crate::load::Loaded,
    /// The messages it showed (#1160).
    told: crate::form::Told,
    /// The style of the session's pages when the request started (#245).
    style: Option<crate::Style>,
    /// What [`target`] queued for the Ajax answer (#781): none outside an Ajax event, and once the answer is written.
    target: Mutex<Option<Queued>>,
}

/// The most a request queues through [`target`] (#781), updates, calls and focus together: more are dropped.
const MAX_QUEUED: usize = 1024;

/// What code run for an Ajax event queued for its answer through [`target`] (#781).
#[derive(Debug, Default)]
pub(crate) struct Queued {
    pub(crate) updates: Vec<Address>,
    pub(crate) focus: Option<Address>,
    pub(crate) calls: Vec<Call>,
}

impl Queued {
    fn len(&self) -> usize {
        self.updates.len() + self.calls.len() + usize::from(self.focus.is_some())
    }
}

impl Scope {
    pub(crate) fn new(app: Arc<Inner>, exchange: Exchange, answering: Option<Answering>) -> Arc<Self> {
        let style = exchange
            .session
            .borrow()
            .ok()
            .and_then(|session| session.style().cloned());
        Arc::new(Self {
            app,
            exchange,
            answering,
            answers: Answers::default(),
            configured: crate::configure::Configured::default(),
            loaded: crate::load::Loaded::default(),
            told: crate::form::Told::default(),
            style,
            target: Mutex::new(None),
        })
    }

    /// Opens the partial page answer of an Ajax event (#781), which [`target`] gives from now on.
    pub(crate) fn open_target(&self) {
        *self.target.lock().unwrap_or_else(PoisonError::into_inner) = Some(Queued::default());
    }

    /// What was queued through [`target`] so far, taken; it stays open when `close` is false.
    pub(crate) fn take_target(&self, close: bool) -> Queued {
        let mut target = self.target.lock().unwrap_or_else(PoisonError::into_inner);
        if close {
            target.take().unwrap_or_default()
        } else {
            target.as_mut().map(std::mem::take).unwrap_or_default()
        }
    }

    fn target_open(&self) -> bool {
        self.target.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// Queues with `queue`, unless the answer is written or the request queued [`MAX_QUEUED`] already.
    fn queue(&self, queue: impl FnOnce(&mut Queued)) {
        let mut target = self.target.lock().unwrap_or_else(PoisonError::into_inner);
        match target.as_mut() {
            Some(queued) if queued.len() < MAX_QUEUED => queue(queued),
            Some(_) => tracing::warn!(max = MAX_QUEUED, "the partial page answer is full: dropped (#781)"),
            None => tracing::debug!("the partial page answer is written already: dropped (#781)"),
        }
    }

    /// What the access rule answered for the request's components' needs (#160).
    pub(crate) fn answers(&self) -> &Answers {
        &self.answers
    }

    pub(crate) fn configured(&self) -> &crate::configure::Configured {
        &self.configured
    }

    /// The application's configure listeners (#1589).
    pub(crate) fn configure_listeners(&self) -> &[crate::lifecycle::Named<dyn crate::lifecycle::ConfigureListener>] {
        &self.app.configure_listeners
    }

    pub(crate) fn told(&self) -> &crate::form::Told {
        &self.told
    }

    /// How the application runs.
    pub(crate) fn mode(&self) -> Mode {
        self.app.mode
    }

    pub(crate) fn loaded(&self) -> &crate::load::Loaded {
        &self.loaded
    }

    /// The application, and what its access rule reads of the request (#160).
    pub(crate) fn access_context(&self) -> (&Inner, AccessContext<'_>) {
        let answering = self.answering.as_ref();
        let target = answering.and_then(|answering| answering.target);
        let requested = answering
            .and_then(|answering| answering.requested)
            .unwrap_or(Requested::Visit);
        let route = answering.map_or("", |answering| &*answering.route);
        let sign_in = target.is_some_and(|target| !target.resource && self.app.access.is_sign_in_page(target.type_id));
        let cx = AccessContext::new(&self.exchange, target, route, requested, sign_in);
        (&self.app, cx)
    }
}

/// What a request reached, by its names only: never its session, its state, its cookies or the values of its query and
/// form. The log of a panic (#156) and [`CurrentRequest`] read it.
pub(crate) struct Answering {
    /// The type of the page, for a page's request.
    pub(crate) page: Option<&'static str>,
    /// The page or the resource, for the access rule (#160).
    pub(crate) target: Option<Target>,
    /// The kind of request, for the access rule (#160): none for one of a page that is none of its kinds.
    pub(crate) requested: Option<Requested>,
    /// The path the page or the resource is mounted at, as written: `/customers/{id}`.
    pub(crate) route: Arc<str>,
    /// The component an event or a resource of a component is for: `form:save`.
    pub(crate) component: Option<ComponentPath>,
    /// The event: `submit`.
    pub(crate) event: Option<String>,
    /// The resource: the name of a component's, or the type of a mounted one.
    pub(crate) resource: Option<String>,
}

/// Runs `future` with the request of `scope` as the current one, or with none: set on the thread around each of its
/// polls, and put back as it was after, also when the poll panics.
pub(crate) async fn scoped<F: Future>(scope: Option<Arc<Scope>>, future: F) -> F::Output {
    let mut future = pin!(future);
    let mut scope = scope;
    poll_fn(|cx| {
        let _entered = Entered::enter(&mut scope);
        future.as_mut().poll(cx)
    })
    .await
}

/// Runs `work` with no request as the current one, as a document rendered outside a page does (#1124).
pub(crate) fn outside<T>(work: impl FnOnce() -> T) -> T {
    let mut none = None;
    let _entered = Entered::enter(&mut none);
    work()
}

/// A scope set on the thread, which puts back the one before when it is dropped.
struct Entered<'a> {
    /// The scope set, while it is out; the one before, while it is in.
    kept: &'a mut Option<Arc<Scope>>,
}

impl<'a> Entered<'a> {
    fn enter(kept: &'a mut Option<Arc<Scope>>) -> Self {
        swap(kept);
        Self { kept }
    }
}

impl Drop for Entered<'_> {
    fn drop(&mut self) {
        swap(self.kept);
    }
}

/// Swaps `kept` with the thread's scope; nothing once the thread is ending.
fn swap(kept: &mut Option<Arc<Scope>>) {
    let _ = CURRENT.try_with(|current| std::mem::swap(&mut *current.borrow_mut(), kept));
}

/// The thread's scope; `None` when there is none.
fn held() -> Option<Arc<Scope>> {
    CURRENT
        .try_with(|current| current.try_borrow().ok()?.clone())
        .ok()
        .flatten()
}

/// Reads the thread's scope with `read`; `None` when there is none.
fn with<T>(read: impl FnOnce(&Scope) -> Option<T>) -> Option<T> {
    CURRENT
        .try_with(|current| current.try_borrow().ok()?.as_deref().and_then(read))
        .ok()
        .flatten()
}

/// The request being answered, as its scope holds it; `None` outside a request.
pub(crate) fn answered() -> Option<Arc<Scope>> {
    held()
}

/// The request being answered; `None` outside a request. See the [module](self).
pub fn request() -> Option<CurrentRequest> {
    held().map(CurrentRequest)
}

/// The language the request is answered in, as [`CurrentRequest::language`] gives it; `None` outside a request.
pub fn language() -> Option<Language> {
    with(|scope| Some(scope.exchange.language.clone()))
}

/// The locale the request writes its numbers and dates in (#244), as [`CurrentRequest::locale`] gives it; `None`
/// outside a request.
pub fn locale() -> Option<Language> {
    with(|scope| Some(scope.exchange.locale.clone()))
}

/// The style of the request's session's pages when it started (#245); `None` outside a request, or without one.
pub fn style() -> Option<crate::Style> {
    with(|scope| scope.style.clone())
}

/// How the server slows the request's session down (#419), as it is now; `None` outside a request, and while a handler
/// holds the session's guard.
pub fn slowdown() -> Option<crate::slowdown::Slowdown> {
    with(|scope| scope.exchange.session.borrow().ok().map(|session| session.slowdown()))
}

/// How the application runs; `None` outside a request.
pub fn mode() -> Option<Mode> {
    with(|scope| Some(scope.app.mode))
}

/// How often an application in development looks at the files of its templates and assets (#255), for a request of
/// one; `None` outside a request, and for one of an application in production.
pub(crate) fn development_poll() -> Option<std::time::Duration> {
    with(|scope| (scope.app.mode == Mode::Development).then_some(scope.app.poll_interval))
}

/// A copy of the value of type `T` in the request's extensions, as [`CurrentRequest::extension`] finds it: what
/// [`AppBuilder::extension`](crate::AppBuilder::extension) puts into every request, such as a database pool, or what a
/// `tower` layer put there. `None` outside a request, or when there is none.
pub fn extension<T: Clone + Send + Sync + 'static>() -> Option<T> {
    with(|scope| scope.exchange.parts.extensions.get::<T>().cloned())
}

/// The partial page answer of the Ajax event being handled (#781); `None` outside one, in a full page request, and once
/// the answer is written. See [The partial page answer](self#the-partial-page-answer).
///
/// ```
/// use bails::{Handle, current};
///
/// const CHART: Handle = Handle::new();
///
/// /// A service a handler calls, which takes no context: the chart it changed shows the change.
/// fn refreshed(chart: &Handle) {
///     if let Some(target) = current::target() {
///         target.update(chart);
///         target.call("sales.changed", Vec::new());
///     }
/// }
///
/// assert!(current::target().is_none());
/// refreshed(&CHART);
/// ```
pub fn target() -> Option<CurrentTarget> {
    held().filter(|scope| scope.target_open()).map(CurrentTarget)
}

/// The partial page answer of the Ajax event being handled, which [`target`] gives (#781). Clones are cheap, and share
/// the answer.
#[derive(Clone)]
pub struct CurrentTarget(Arc<Scope>);

impl CurrentTarget {
    /// Renders the component that carries `component` again in the answer, as
    /// [`EventContext::add`](crate::EventContext::add) does (#1374).
    pub fn update(&self, component: &Handle) {
        let address = component.address();
        self.0.queue(|queued| queued.updates.push(address));
    }

    /// Renders the component at `path` again in the answer, as [`EventContext::add_path`](crate::EventContext::add_path)
    /// does (#1784).
    pub fn update_path(&self, path: impl AsRef<str>) {
        let address = path.as_ref().address();
        self.0.queue(|queued| queued.updates.push(address));
    }

    /// Calls the function registered with the client under `name` with `args` once the answer is applied, as
    /// [`EventContext::call`](crate::EventContext::call) does.
    pub fn call(&self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        let call = Call {
            name: name.into(),
            args,
        };
        self.0.queue(|queued| queued.calls.push(call));
    }

    /// Moves the focus to the element of the component that carries `component`, as
    /// [`EventContext::focus`](crate::EventContext::focus) does (#1374): the last one asked for wins.
    pub fn focus(&self, component: &Handle) {
        let address = component.address();
        self.0.queue(|queued| queued.focus = Some(address));
    }

    /// Moves the focus to the element of the component at `path`, as
    /// [`EventContext::focus_path`](crate::EventContext::focus_path) does (#1784).
    pub fn focus_path(&self, path: impl AsRef<str>) {
        let address = path.as_ref().address();
        self.0.queue(|queued| queued.focus = Some(address));
    }
}

impl fmt::Debug for CurrentTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("CurrentTarget").finish_non_exhaustive()
    }
}

/// Runs `future` with the current request, or with none outside a request, as its current one: for a task the request
/// spawns on purpose, which does not see it otherwise. See [Not a thread local](self#not-a-thread-local).
pub fn scope<F: Future>(future: F) -> impl Future<Output = F::Output> {
    scoped(held(), future)
}

/// The request being answered, which [`request`] gives: what code the request runs can read of it without a context.
/// Clones are cheap, and share the request.
#[derive(Clone)]
pub struct CurrentRequest(Arc<Scope>);

/// Whether `name` is one of the headers that carry credentials, which [`CurrentRequest::header`] never gives, as a log
/// must never hold them.
pub(crate) fn is_credential(name: &HeaderName) -> bool {
    name == COOKIE
        || name == AUTHORIZATION
        || name == PROXY_AUTHORIZATION
        || name.as_str().eq_ignore_ascii_case(TOKEN_HEADER)
        || name.as_str().eq_ignore_ascii_case(STATE_HEADER)
}

impl CurrentRequest {
    fn exchange(&self) -> &Exchange {
        &self.0.exchange
    }

    /// The language the request is answered in: the one the user chose, kept in the application's language cookie
    /// (#224) or in the session, or else the one its `Accept-Language` asks for (#11, #28), as the contexts give it.
    pub fn language(&self) -> &Language {
        &self.exchange().language
    }

    /// The locale the request writes its numbers and dates in (#244): its [language](Self::language), with the region
    /// the user chose or the browser asks for, `es-PA` where the language is `es`. See [`format`](crate::format).
    pub fn locale(&self) -> &Language {
        &self.exchange().locale
    }

    /// The application that answers the request, for what it does beyond it, as
    /// [`App::end_session`](crate::App::end_session) (#1876).
    pub fn app(&self) -> crate::App {
        crate::App::of(Arc::clone(&self.0.app))
    }

    /// The key of the request's session, as [`PageContext::session_key`](crate::PageContext::session_key) gives it
    /// (#1876): `None` when the request brings no session and makes none.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) while a guard or a view of the session lives.
    pub fn session_key(&self) -> Result<Option<crate::SessionKey>> {
        self.exchange().session.key_beside_guards()
    }

    /// How the application runs.
    pub fn mode(&self) -> Mode {
        self.0.app.mode
    }

    /// The application's text `key`, in the request's language (#11), as a mounted [`Resource`] finds it: not a
    /// component's, which its context finds.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when there is no such text, or it needs arguments.
    pub fn text(&self, key: &str) -> Result<String> {
        self.exchange().texts.find(
            &self.exchange().language,
            &self.exchange().locale,
            &text::Scope::default(),
            &ComponentPath::root(),
            key,
            None,
        )
    }

    /// The application's text `key` with its arguments, `{ $count }` in Fluent; see [`text`](Self::text).
    pub fn text_with(&self, key: &str, args: &Args) -> Result<String> {
        self.exchange().texts.find(
            &self.exchange().language,
            &self.exchange().locale,
            &text::Scope::default(),
            &ComponentPath::root(),
            key,
            Some(args),
        )
    }

    /// The application's texts the request answers with, to read one in another language than the request's, as an
    /// email's in its reader's (#1868): see [`Texts::text_in`].
    pub fn texts(&self) -> &Texts {
        &self.exchange().texts
    }

    /// The session's data, to read: `S` is the type given with
    /// [`AppBuilder::session`](crate::AppBuilder::session), as the contexts read it. To change it, a handler uses its
    /// context.
    ///
    /// The view holds the session while it lives, as a context's guard does, so it cannot be kept across an `.await`.
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when the application's session data is not an `S`, or
    /// a guard of it lives still, a context's or another view.
    pub fn session<S: SessionData>(&self) -> Result<SessionView<'_, S>> {
        self.exchange().session.data().map(SessionView::new)
    }

    /// The request's header `name`, as `accept-language` or `User-Agent`: the first, when it has several. Never those
    /// that carry credentials, which a log must not hold: `Cookie`, `Authorization`, `Proxy-Authorization`, and Bails'
    /// own tokens, `Bails-Token` and `Bails-State`; a header of the application's that carries one is read through
    /// the contexts.
    pub fn header(&self, name: &str) -> Option<&HeaderValue> {
        let name = HeaderName::from_bytes(name.as_bytes()).ok()?;
        if is_credential(&name) {
            return None;
        }
        self.exchange().parts.headers.get(name)
    }

    /// The request's headers, but those that carry credentials, as [`header`](Self::header) gives them: what a log of
    /// the request may write.
    pub fn headers(&self) -> impl Iterator<Item = (&HeaderName, &HeaderValue)> {
        self.exchange()
            .parts
            .headers
            .iter()
            .filter(|(name, _)| !is_credential(name))
    }

    /// The value of type `T` in the request's extensions: what
    /// [`AppBuilder::extension`](crate::AppBuilder::extension) puts into every request, such as a database pool, or
    /// what a `tower` layer put there, as [`PageContext::extension`](crate::PageContext::extension) finds it.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.exchange().parts.extensions.get::<T>()
    }

    /// The type of the page the request is for, as Rust names it; `None` for a resource, or when nothing is mounted at
    /// its path.
    pub fn page(&self) -> Option<&'static str> {
        self.0.answering.as_ref()?.page
    }

    /// The path the page or the resource the request is for is mounted at, as written: `/customers/{id}`, never with
    /// the request's values; `None` when nothing is mounted at its path.
    pub fn route(&self) -> Option<&str> {
        self.0.answering.as_ref().map(|answering| &*answering.route)
    }

    /// The component the request's event or resource is for: `form:save`. `None` for a visit, or a mounted resource.
    pub fn component(&self) -> Option<&ComponentPath> {
        self.0.answering.as_ref()?.component.as_ref()
    }

    /// The event the request sends, `click` or `submit`; `None` when it sends none.
    pub fn event(&self) -> Option<&str> {
        self.0.answering.as_ref()?.event.as_deref()
    }

    /// The resource the request is for: the name of a component's, or the type of a mounted one; `None` for a page's
    /// visit or event.
    pub fn resource(&self) -> Option<&str> {
        self.0.answering.as_ref()?.resource.as_deref()
    }

    /// Whether the request is an Ajax one, from the client or over a page's socket.
    pub fn is_ajax(&self) -> bool {
        self.exchange().ajax
    }

    /// The bookmarkable URL of page `P` with `params`, as [`App::url_of`](crate::App::url_of) writes it.
    pub fn url_of<P: DataPage>(&self, params: &P::Params) -> Result<String> {
        self.0.app.routes.url_of::<P>(params)
    }

    /// The full URL of `url` (#475), a path such as `url_of` and `url_of_resource` write, with the scheme, the host and
    /// the port the browsers reach the application at, [`AppBuilder::public_origin`](crate::AppBuilder::public_origin)
    /// or the request's: `https://example.com/files/countries.json`, as Wicket's `UrlRenderer.renderFullUrl`. A full
    /// URL already, or anything that is no path, is given as it is; so is a path when the request has no host.
    pub fn full_url(&self, url: &str) -> String {
        crate::origin::full_url(&self.exchange().parts.extensions, url)
    }

    /// The URL of resource `R` with `params`, as [`App::url_of_resource`](crate::App::url_of_resource) writes it.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.0.app.routes.url_of_resource::<R>(params)
    }
}

impl fmt::Debug for CurrentRequest {
    /// The names of what the request reached, and nothing of its own.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CurrentRequest")
            .field("page", &self.page())
            .field("route", &self.route())
            .field("component", &self.component().map(ToString::to_string))
            .field("event", &self.event())
            .field("resource", &self.resource())
            .field("language", self.language())
            .finish_non_exhaustive()
    }
}

/// The session's data, to read, which [`CurrentRequest::session`] gives. It holds the session while it lives, so it
/// cannot be kept across an `.await`.
pub struct SessionView<'a, S>(SessionGuard<'a, S>);

impl<'a, S> SessionView<'a, S> {
    pub(crate) fn new(guard: SessionGuard<'a, S>) -> Self {
        Self(guard)
    }
}

impl<S: SessionData> Deref for SessionView<'_, S> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.0
    }
}

impl<S: SessionData + fmt::Debug> fmt::Debug for SessionView<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::pin::Pin;
    use std::task::{Context, Poll, Waker};

    use http::Request;

    use super::*;
    use crate::App;

    #[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
    struct Visit {
        user: Option<String>,
    }

    /// A request for a page mounted at `route`, with `headers`.
    fn scope(route: &str, headers: &[(&str, &str)]) -> Arc<Scope> {
        let mut request = Request::new(());
        for (name, value) in headers {
            request.headers_mut().append(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        let (parts, ()) = request.into_parts();
        let answering = Answering {
            page: Some("Shop"),
            target: None,
            requested: Some(Requested::Event),
            route: Arc::from(route),
            component: Some("form:save".parse().unwrap()),
            event: Some("submit".to_owned()),
            resource: None,
        };
        Scope::new(
            Arc::clone(App::builder().build().inner()),
            Exchange::for_tests::<Visit>(parts),
            Some(answering),
        )
    }

    /// The route of the current request.
    fn route() -> Option<String> {
        request().and_then(|request| request.route().map(str::to_owned))
    }

    /// Polls `future` once.
    fn poll_once<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
        future.poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn outside_a_request_nothing_is_current() {
        assert!(request().is_none());
        assert!(language().is_none());
        assert!(mode().is_none());
        assert!(extension::<String>().is_none());
    }

    #[tokio::test]
    async fn a_request_is_current_while_its_future_is_polled_and_a_nested_one_while_it_is() {
        let outer = scope("/shop", &[]);
        let seen = scoped(Some(outer), async {
            let before = route();
            let inner = scoped(Some(scope("/files/{name}", &[])), async {
                tokio::task::yield_now().await;
                route()
            })
            .await;
            tokio::task::yield_now().await;
            (before, inner, route())
        })
        .await;
        assert_eq!(
            seen,
            (
                Some("/shop".to_owned()),
                Some("/files/{name}".to_owned()),
                Some("/shop".to_owned())
            )
        );
        assert!(request().is_none(), "none once the request's future is done");
    }

    #[test]
    fn a_panic_in_a_poll_leaves_the_current_request_as_it_was() {
        let mut outer = pin!(scoped(Some(scope("/shop", &[])), async {
            let mut inner = pin!(scoped(Some(scope("/files/{name}", &[])), async {
                assert_eq!(route().as_deref(), Some("/files/{name}"));
                panic!("the inner request fails");
            }));
            let caught = catch_unwind(AssertUnwindSafe(|| poll_once(inner.as_mut())));
            assert!(caught.is_err());
            route()
        }));
        assert_eq!(poll_once(outer.as_mut()), Poll::Ready(Some("/shop".to_owned())));

        let mut failing = pin!(scoped(Some(scope("/shop", &[])), async { panic!("the request fails") }));
        assert!(catch_unwind(AssertUnwindSafe(|| poll_once(failing.as_mut()))).is_err());
        assert!(request().is_none(), "none after a panic outside every request");
    }

    #[tokio::test]
    async fn a_spawned_task_has_no_current_request_unless_it_is_carried_on_purpose() {
        let (spawned, carried) = scoped(Some(scope("/shop", &[])), async {
            let spawned = tokio::spawn(async { route() }).await.unwrap();
            let carried = tokio::spawn(super::scope(async {
                tokio::task::yield_now().await;
                route()
            }))
            .await
            .unwrap();
            (spawned, carried)
        })
        .await;
        assert_eq!(spawned, None);
        assert_eq!(carried.as_deref(), Some("/shop"));
        assert_eq!(
            super::scope(async { route() }).await,
            None,
            "outside a request it carries none"
        );
    }

    #[test]
    fn the_headers_that_carry_credentials_are_never_given() {
        let scope = scope(
            "/shop",
            &[
                ("cookie", "bails-session=secret"),
                ("authorization", "Bearer secret"),
                ("proxy-authorization", "Basic secret"),
                ("bails-token", "secret"),
                ("bails-state", "secret"),
                ("accept-language", "es"),
                ("user-agent", "tests"),
            ],
        );
        let request = CurrentRequest(scope);
        for name in [
            "cookie",
            "Cookie",
            "authorization",
            "Proxy-Authorization",
            "bails-token",
            "Bails-State",
        ] {
            assert_eq!(request.header(name), None, "{name}");
        }
        assert_eq!(request.header("Accept-Language").unwrap(), "es");
        let names: Vec<&str> = request.headers().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["accept-language", "user-agent"]);
        assert!(!format!("{request:?}").contains("secret"));
    }

    #[test]
    fn the_session_is_read_but_not_while_a_guard_of_it_lives() {
        let scope = scope("/shop", &[]);
        let request = CurrentRequest(Arc::clone(&scope));
        scope.exchange.session.data::<Visit>().unwrap().user = Some("ana".to_owned());
        assert_eq!(request.session::<Visit>().unwrap().user.as_deref(), Some("ana"));

        let guard = scope.exchange.session.data::<Visit>().unwrap();
        assert!(request.session::<Visit>().is_err(), "a context's guard lives");
        drop(guard);
        let view = request.session::<Visit>().unwrap();
        assert!(request.session::<Visit>().is_err(), "another view lives");
        drop(view);
        assert!(request.session::<String>().is_err(), "not the application's type");
    }

    #[test]
    fn what_was_reached_is_named() {
        let request = CurrentRequest(scope("/shop/{id}", &[]));
        assert_eq!(request.page(), Some("Shop"));
        assert_eq!(request.route(), Some("/shop/{id}"));
        assert_eq!(
            request.component().map(ToString::to_string).as_deref(),
            Some("form:save")
        );
        assert_eq!(request.event(), Some("submit"));
        assert_eq!(request.resource(), None);
        assert_eq!(request.language().to_string(), "en");
        assert!(!request.is_ajax());
    }
}
