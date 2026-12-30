//! Events sent to components, and what their handlers can do (#6, #9, #10).

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use http::request::Parts;
use serde::{Deserialize, Serialize};

use crate::ajax::Call;
use crate::announce::{Announcements, Reach};
use crate::app::base::BasePath;
use crate::app::expired::is_token_text;
use crate::app::pages::{Opening, Opens, version_url};
use crate::app::prefix::UrlPrefix;
use crate::app::push::Hub;
use crate::app::routes::Routes;
use crate::app::security;
use crate::app::{Exchange, accept_language};
use crate::client_info::ClientInfo;
use crate::cookie::Cookie;
use crate::download::{Download, Ordered};
use crate::form::{Brought, EventMessages, MessagesOf};
use crate::form::{Feedback, FileSink, Level, Message, MessageText, UploadedFiles, ValidationError};
use crate::given::{self, Gifts};
use crate::handle::{Address, Handle, Named};
use crate::push::{Audience, PageKey, Push, Pushed};
use crate::session::SessionCell;
use crate::socket::SOCKET_HEADER;
use crate::text::Scope;
use crate::visit::{AnswerVisit, AnswerVisitor, Visited};
use crate::{
    Args, ComponentPath, DataPage, Error, ErrorKind, InstanceId, Language, PageContext, Resource, Result, SessionData,
    SessionGuard, StateToken, Texts,
};

/// An event sent to a component: its name (`click`, `submit`, `change`) and the request's parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    name: String,
    params: Params,
    form: Params,
    refused: RefusedFiles,
    files: UploadedFiles,
    pending: PendingFiles,
    brought: Brought,
    sent_twice: bool,
}

/// The files of a submit the application's sinks took and have not kept yet, each with the places of its field's text
/// among the event's parameters and among those of its form. Dropped with the event, they are dropped unkept.
#[derive(Clone, Default)]
struct PendingFiles(Arc<Mutex<Vec<PendingFile>>>);

struct PendingFile {
    param: usize,
    field: usize,
    sink: Box<dyn FileSink>,
}

impl PartialEq for PendingFiles {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PendingFiles {}

impl fmt::Debug for PendingFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pending = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        f.debug_tuple("PendingFiles").field(&pending.len()).finish()
    }
}

/// Whether `name` can name an event (#1632): ASCII letters, digits, `-`, `_`, `.` and `:`, one at least.
pub(crate) fn is_event_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}

/// The files of a submit the application refused (#66), by their fields' names.
#[derive(Clone, Debug, Default, PartialEq)]
struct RefusedFiles(Vec<(String, ValidationError)>);

// A refusal's arguments are compared as they are; none is a NaN.
impl Eq for RefusedFiles {}

impl Event {
    /// An event named `name`, with the request's `params`.
    pub fn new(name: impl Into<String>, params: Params) -> Self {
        Self {
            name: name.into(),
            params,
            form: Params::new(),
            refused: RefusedFiles::default(),
            files: UploadedFiles::default(),
            pending: PendingFiles::default(),
            brought: Brought::default(),
            sent_twice: false,
        }
    }

    /// The same event, with `form`, the fields of the request's form body (#9): what [`form`](Self::form) gives.
    pub fn with_form(mut self, form: Params) -> Self {
        self.form = form;
        self
    }

    /// The same event, with the files of its submit the application refused (#66), each with its field's name.
    pub(crate) fn with_refused_files(mut self, refused: Vec<(String, ValidationError)>) -> Self {
        self.refused = RefusedFiles(refused);
        self
    }

    /// The same event, with the files its submit brought for Bails' file fields (#177), which go with it.
    pub(crate) fn with_files(mut self, files: UploadedFiles) -> Self {
        self.files = files;
        self
    }

    /// The same event, whose submit brought the files of `pending` for the application's sinks, each with the place of
    /// its field among those of the form, which are the last of the event's parameters.
    pub(crate) fn with_pending_files(mut self, pending: Vec<(usize, Box<dyn FileSink>)>) -> Self {
        let query = self.params.0.len() - self.form.0.len();
        let pending = pending.into_iter().map(|(field, sink)| PendingFile {
            param: query + field,
            field,
            sink,
        });
        self.pending = PendingFiles(Arc::new(Mutex::new(pending.collect())));
        self
    }

    /// Has the application's sinks keep the files of the submit, whose fields get the texts they give: once the page,
    /// its access and the event's component were asked, as a request refused before keeps no file.
    pub(crate) fn keep_files(&mut self) -> Result<()> {
        let pending = std::mem::take(&mut *self.pending.0.lock().unwrap_or_else(PoisonError::into_inner));
        for PendingFile { param, field, sink } in pending {
            let text = sink.finish().map_err(|error| {
                Error::new(ErrorKind::Internal, "a file of the body could not be kept").with_source(error)
            })?;
            self.form.0[field].1.clone_from(&text);
            self.params.0[param].1 = text;
        }
        Ok(())
    }

    /// The same event, whose request `brought` as much (#1584).
    pub(crate) fn with_brought(mut self, brought: Brought) -> Self {
        self.brought = brought;
        self
    }

    /// How much the request brought (#1584).
    pub(crate) fn brought(&self) -> &Brought {
        &self.brought
    }

    /// The same event, a submit of a form that was sent already (#1043).
    pub(crate) fn again(mut self) -> Self {
        self.sent_twice = true;
        self
    }

    /// Whether the event is a submit of a form that was sent already (#1043), as the server found or the client says.
    pub(crate) fn is_sent_twice(&self) -> bool {
        self.sent_twice || self.form.get(crate::ajax::SENT_TWICE_FIELD) == Some("1")
    }

    /// The files the submit brought for Bails' file fields (#177).
    pub(crate) fn files(&self) -> &UploadedFiles {
        &self.files
    }

    /// Why the application refused the file the submit brought for the field `name`, as too large
    /// ([`FileParts`](crate::form::FileParts), #66); the first, when it refused several. The form gives it to the
    /// field as its error.
    pub fn refused_file(&self, name: &str) -> Option<&ValidationError> {
        self.refused
            .0
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, error)| error)
    }

    /// The event's name: `click`, `submit`, `change`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The request's parameters: its query's and its form body's.
    pub fn params(&self) -> &Params {
        &self.params
    }

    /// The fields of the request's form body alone, without its query (#9): what a form's fields read, so a page's
    /// own query parameter, `/search?q=shoes`, is not taken for the field `q`.
    pub fn form(&self) -> &Params {
        &self.form
    }
}

/// A key pressed or let go, and the modifiers held with it (#1857), which [`EventContext::key`] gives. It shows as
/// `Ctrl+Shift+K`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeyPress<'r> {
    /// The key as the browser names it, `KeyboardEvent.key`: what it types, `k`, `K` with Shift, or its name, `Enter`,
    /// `Escape`, `ArrowUp`, `Control`.
    pub key: &'r str,
    /// Whether Ctrl was held.
    pub ctrl: bool,
    /// Whether Shift was held.
    pub shift: bool,
    /// Whether Alt, Option on a Mac, was held.
    pub alt: bool,
    /// Whether Command on a Mac, or the Windows key, was held.
    pub meta: bool,
}

impl KeyPress<'_> {
    /// Whether the key is itself a modifier, as Ctrl pressed before the key it goes with.
    pub fn is_modifier(&self) -> bool {
        matches!(self.key, "Control" | "Shift" | "Alt" | "AltGraph" | "Meta")
    }
}

impl fmt::Display for KeyPress<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name, key) in [
            (self.ctrl, "Ctrl", "Control"),
            (self.alt, "Alt", "Alt"),
            (self.shift, "Shift", "Shift"),
            (self.meta, "Meta", "Meta"),
        ] {
            if held && self.key != key {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            " " => f.write_str("Space"),
            "Control" => f.write_str("Ctrl"),
            key if key.chars().count() == 1 => write!(f, "{}", key.to_uppercase()),
            key => f.write_str(key),
        }
    }
}

/// Refuses `name` when it is Bails' own, which no handler reads as a call's parameter (#186).
fn own_param(name: &str) -> Result<()> {
    if crate::ajax::is_reserved_param(name) {
        return Err(crate::Error::new(
            crate::ErrorKind::Internal,
            format!("`{name}` is Bails' own field, which no handler reads as a parameter"),
        ));
    }
    Ok(())
}

/// `value`, the parameter `name` of a call (#186), as a `T`; a bad request when it is too long or no `T`, which says
/// what it should be, without the value.
fn parsed_param<T: std::str::FromStr>(name: &str, value: &str) -> Result<T> {
    if value.len() > crate::ajax::PARAM_VALUE_LIMIT {
        return Err(crate::Error::new(
            crate::ErrorKind::BadRequest,
            format!(
                "the parameter `{name}` has {} bytes, more than {}: a handler reads a longer one with \
                 `cx.params().get(\"{name}\")`",
                value.len(),
                crate::ajax::PARAM_VALUE_LIMIT
            ),
        ));
    }
    value.parse().map_err(|_| {
        crate::Error::new(
            crate::ErrorKind::BadRequest,
            format!("the parameter `{name}` is no {}", std::any::type_name::<T>()),
        )
    })
}

/// The parameters of a request, in their order: its query's, then its form body's. A name may repeat, as check boxes
/// do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params(Vec<(String, String)>);

impl Params {
    /// No parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a parameter after the others.
    pub fn push(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.0.push((name.into(), value.into()));
    }

    /// The first value of `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.iter().find(|(n, _)| *n == name).map(|(_, value)| value)
    }

    /// Every value of `name`, in order.
    pub fn get_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.iter().filter(move |(n, _)| *n == name).map(|(_, value)| value)
    }

    /// Every parameter, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl<N: Into<String>, V: Into<String>> FromIterator<(N, V)> for Params {
    fn from_iter<I: IntoIterator<Item = (N, V)>>(params: I) -> Self {
        Self(
            params
                .into_iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
        )
    }
}

/// What an event handler can do besides changing the state: look texts up, add feedback messages, send the browser to
/// another page, and, with Ajax, choose what to update.
///
/// # Ajax
///
/// The JavaScript client sends every event by Ajax (#18). By default the answer sends the browser to the page's new
/// version, which it loads whole, as it does without JavaScript. A handler that [adds](Self::add) components, moves the
/// [focus](Self::focus) or [calls](Self::call) a function of the client keeps the page instead: the answer holds the
/// components it added, rendered again from the changed state, and the browser puts them in place of their elements,
/// so the rest of the page, its scroll position, focus and typed input, stays as it is (#10). An Ajax behavior,
/// [`ComponentExt::on`](crate::ComponentExt::on), always keeps the page, and [`keep_page`](Self::keep_page) does so
/// with nothing added.
///
/// Without JavaScript the same handler runs, and the browser loads the page's new version: links and forms work
/// either way.
///
/// # Feedback
///
/// A handler adds messages for the page to show next, [`success`](Self::success) and its kin; a form's submit adds the
/// error messages of the input it refuses (#9).
///
/// # Calls
///
/// A handler calls the functions the page's scripts registered with the client: [`call`](Self::call) in the Ajax
/// answer, which keeps the page, and [`call_on_next_page`](Self::call_on_next_page) in whatever page the browser shows
/// next, such as a notification of what the handler did (#63).
///
/// # Downloads
///
/// A handler has the browser [download](Self::download) a file a resource answers, a component's or a mounted one,
/// without leaving the page (#179): the Ajax answer orders it, the client fetches it, and the component hears how it
/// went ([`ComponentExt::on_downloaded`](crate::ComponentExt::on_downloaded)). Without the client, the event's answer
/// is the file itself. See [`download`](crate::download).
///
/// # Push
///
/// A handler [pushes](Self::push) to other pages, of this session or of others, once the event is handled: to those
/// subscribed to a topic, to a session's, or to one page, such as its own, whose [key](Self::page_key) a background
/// task it starts can push to later (#13, [`push`](crate::push)). A handler that only pushes, and adds no component of
/// its own page, [keeps the page](Self::keep_page) as it is, so its scroll position and typed input stay: else the
/// page renders anew, as after any event that adds no component. The new version catches up on what was pushed while it
/// loaded, from the mark it was rendered with (#139).
///
/// # Announcements
///
/// A handler [announces](Self::announce) a payload of a type of the application's to the other components of the
/// page, which hear it once the handler is done, in the same request, and update themselves: a panel that saves a
/// record and a summary next to it, which knows nothing of the panel (#185, [`announce`](crate::announce)).
///
/// # What the components around give
///
/// A handler reads the values the components around its component give, and the component itself, in
/// [`Component::provide`](crate::Component::provide), as they read them while they render (#287, #230):
/// [`given`](Self::given). They are those given as the event came, before the handler changed the state; see the
/// [`given`](crate::given#in-handlers) module.
pub struct EventContext<'r> {
    parts: &'r Parts,
    routes: &'r Routes,
    path: ComponentPath,
    event: &'r Event,
    params: &'r Params,
    texts: &'r Texts,
    language: Language,
    /// The locale of the request (#244), which follows its language.
    locale: Language,
    /// Whether the handler changed the style of the session's pages (#245).
    restyled: bool,
    session: &'r SessionCell,
    /// The templates the component sits in, found on the way down to it.
    scope: Scope,
    ajax: bool,
    /// The URL of the page the event is sent to, without Bails' own parameters: what an intercept remembers (#270).
    page_url: String,
    /// The application's base path (#199), which a destination followed is below.
    base: Option<&'r BasePath>,
    /// The language the request's URLs begin with, when its path began with one (#184), which a change of the language
    /// changes.
    prefix: Option<&'r UrlPrefix>,
    redirect: Option<String>,
    /// Whether the browser closes the popup window in place of following `redirect` (#1395).
    closes_popup: bool,
    /// The page `redirect` goes to, when the handler gave its state (#1136); in a `Mutex`, as the context is `Sync` for
    /// the handlers that await, and the parameters of a page's URL need not be.
    opens: Mutex<Option<Box<dyn Opens>>>,
    /// The token of the version the event came from (#1136).
    version: Option<StateToken>,
    /// Where the browser was going, which the session remembers when the handler intercepts (#270).
    destination: Option<String>,
    keep: bool,
    updates: Vec<String>,
    /// What was asked for components by their handles (#1373).
    by_handle: ByHandle,
    /// The messages for components named by their handles (#1844): the place of each among the feedback's, and the
    /// handle, which the page's tree resolves once the event is handled.
    messages_by_handle: Vec<(usize, Sought)>,
    /// The visits asked for (#1378): the components they start below, and their visitors.
    visits: Vec<(Address, AnswerVisitor)>,
    /// The components to render when the event left messages of theirs that no panel shows (#1528).
    for_messages: Vec<(ComponentPath, MessagesOf)>,
    /// Where the components added the page lacks go (#409), all named by their paths.
    places: Vec<Placed>,
    /// The components whose elements leave the page (#1393).
    removals: Vec<Removal>,
    focus: Option<String>,
    /// The calls asked for, in order, each with whether it follows the browser to the next page it shows (#63).
    calls: Vec<(Call, bool)>,
    /// The calls made before the updates, in order (#186).
    prepended: Vec<Call>,
    /// The messages added and, after a refused submit, the input the form's fields keep (#9).
    feedback: Feedback,
    /// Whether a form refused its input, so the state goes back to what it was before the event (#9).
    rejected: bool,
    /// What the page showed before a submit sent twice (#1043).
    shown: Feedback,
    /// The depth of the form the component sits in, whose fields are named after their paths from it (#9).
    form: Option<usize>,
    /// The page instance the event is sent to (#13).
    instance: Option<InstanceId>,
    /// This server's connections, which the page's socket is one of (#1031).
    hub: Option<&'r Hub>,
    /// Whether the page said its socket is open (#1118): another server may hold it.
    said_socket: bool,
    /// What the handler pushed, which goes once the event is handled (#13).
    pushes: Vec<Pushed>,
    /// The download the handler ordered (#179).
    download: Option<Ordered>,
    /// What the handler and the listeners announced, which the listeners hear once the handler is done (#185).
    announcements: Announcements,
    /// Why the event failed, which a handler said (#186).
    failure: Option<crate::Error>,
    /// The values the components around the component it acts for give, its own included, the nearest last (#230).
    given: Gifts,
    /// The bytes the feedback may take when a form refuses its input, within the page state's limit (#379); no limit
    /// when unknown.
    room: Option<usize>,
    /// The markup of the field the event is sent to, which its update looks at the components inside it with (#946).
    field_markup: Option<crate::Markup>,
    /// The fields of the form whose button keeps the input, while its handler runs (#1383).
    sent: Option<SentInput>,
    /// How the Ajax answer is compressed, when the handler says (#768).
    compression: Option<crate::Compression>,
}

/// The fields of a form whose button keeps the input (#1383).
pub(crate) struct SentInput {
    /// The form's path.
    pub(crate) form: ComponentPath,
    /// The component a path is looked up from before those around the button (#1527).
    pub(crate) first: Option<ComponentPath>,
    pub(crate) fields: Vec<SentField>,
}

pub(crate) struct SentField {
    pub(crate) path: ComponentPath,
    /// The name of its form control.
    pub(crate) name: String,
    /// Whether a handler may read it: not when it was sent more than it takes.
    pub(crate) readable: bool,
    /// Whether the field shows its input again: not a password's.
    pub(crate) keeps_input: bool,
    /// Whether the form took the input into the state.
    pub(crate) taken: bool,
}

impl SentInput {
    /// The path `path` names for the button at `button`: from the component around it, or the nearest one around that
    /// has a field there, up to the form.
    pub(crate) fn find(&self, button: &ComponentPath, path: &str) -> Option<ComponentPath> {
        let relative = ComponentPath::parse(path).ok().filter(|path| !path.is_root())?;
        let around = button
            .ancestors()
            .skip(1)
            .take_while(|around| around.is_within(&self.form));
        self.first
            .clone()
            .into_iter()
            .chain(around)
            .chain([self.form.clone()])
            .find_map(|mut found| {
                for segment in relative.segments() {
                    found.push(segment).ok()?;
                }
                self.fields
                    .iter()
                    .any(|field| field.path.is_within(&found))
                    .then_some(found)
            })
    }
}

/// A handler holds the context while it awaits, so it is `Send` and `Sync`.
const _: fn() = || {
    fn shared<T: Send + Sync>() {}
    shared::<EventContext<'_>>();
};

/// A version of a page of the session's (#1136), which [`EventContext::page_reference`] gives and
/// [`EventContext::redirect_back_to`] goes back to. Kept in another page's state or in the session, never in a URL: it
/// names the version as the page's own URL does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageReference {
    /// The page's URL without Bails' own parameters.
    url: String,
    /// The token of its state.
    version: Option<String>,
}

/// The component a context acted for, which it acts for again once a listener heard an announcement (#185).
pub(crate) struct Acting {
    path: ComponentPath,
    scope: Scope,
    form: Option<usize>,
    given: Gifts,
}

/// The component a context acted for before it [entered](EventContext::enter) a part of a form, for
/// [`leave`](EventContext::leave).
pub(crate) struct Entered {
    path: ComponentPath,
    scope: Scope,
    /// What was given around it, when the part entered has its own (#230).
    given: Option<Gifts>,
}

/// Where a component the page may lack goes (#409): into the element of one, before that of another.
pub(crate) struct Placed {
    pub(crate) component: Spot,
    pub(crate) into: Spot,
    pub(crate) before: Option<Spot>,
}

/// A component, or the one at the path `inner` below it (#1524).
#[derive(Clone)]
pub(crate) struct Spot {
    pub(crate) component: Address,
    pub(crate) inner: Option<String>,
}

impl From<Address> for Spot {
    fn from(component: Address) -> Self {
        Self { component, inner: None }
    }
}

/// The path `inner` below `path`, which is empty for the page's root.
fn below(path: &str, inner: &str) -> String {
    if path.is_empty() {
        inner.to_owned()
    } else {
        format!("{path}{}{inner}", ComponentPath::SEPARATOR)
    }
}

impl Placed {
    /// Whether it names a component by a handle (#1374).
    fn by_handle(&self) -> bool {
        [Some(&self.component), Some(&self.into), self.before.as_ref()]
            .into_iter()
            .flatten()
            .any(|spot| matches!(spot.component, Address::Handle(_)))
    }
}

/// A component whose element leaves the page (#1393).
pub(crate) struct Removal {
    /// It, or the one it is below. A handle is looked for on the page the event came from, which still had it.
    pub(crate) component: Address,
    /// The path below `component` of the one meant, in place of its own.
    pub(crate) inner: Option<String>,
    /// The component that asks, to which a handle's nearest are meant.
    pub(crate) from: ComponentPath,
    /// Whether a handle no component carried is left out, as an Ajax listener's; else it is an error.
    pub(crate) lenient: bool,
}

/// What a handler asked the Ajax answer for by [handles](Handle) (#1373), which the tree of the page, as the event
/// leaves it, resolves.
#[derive(Default)]
pub(crate) struct ByHandle {
    /// The components to render, or those at a path below them (#1377).
    pub(crate) updates: Vec<(Sought, Option<String>)>,
    pub(crate) focus: Option<Sought>,
    /// The places at least one component of is named by a handle, each with the path of the component that asks.
    pub(crate) places: Vec<(Placed, ComponentPath)>,
    pub(crate) calls: Vec<CallOn>,
}

impl ByHandle {
    pub(crate) fn is_empty(&self) -> bool {
        self.updates.is_empty() && self.focus.is_none() && self.places.is_empty() && self.calls.is_empty()
    }
}

/// What a handler that keeps the page asked the Ajax answer for (#10): the paths of the components to render again,
/// as the handler gave them, the component to focus and the functions to call, before the updates and after.
pub(crate) struct Requested {
    pub(crate) updates: Vec<String>,
    /// What was asked for components by their handles (#1373).
    pub(crate) by_handle: ByHandle,
    /// The visits of the new version's components (#1378).
    pub(crate) visits: Vec<(Address, AnswerVisitor)>,
    /// The components to render when the event left messages of theirs that no panel shows (#1528).
    pub(crate) for_messages: Vec<(ComponentPath, MessagesOf)>,
    /// Where the components the page lacks go (#409), all named by their paths.
    pub(crate) places: Vec<Placed>,
    /// The components whose elements leave the page (#1393).
    pub(crate) removals: Vec<Removal>,
    pub(crate) focus: Option<String>,
    pub(crate) prepended: Vec<Call>,
    pub(crate) calls: Vec<Call>,
}

/// A handle, and the component that asks for what carries it, whose nearest are meant.
#[derive(Clone)]
pub(crate) struct Sought {
    pub(crate) handle: Handle,
    pub(crate) from: ComponentPath,
}

/// A call of [`EventContext::call_on`] for a component named by its handle.
pub(crate) struct CallOn {
    pub(crate) sought: Sought,
    /// The path below it of the component whose element is meant, in place of its own.
    pub(crate) inner: Option<String>,
    /// How many of the handler's other calls come before it.
    pub(crate) at: usize,
    pub(crate) name: String,
    pub(crate) args: Arguments,
}

/// What makes the arguments of a call of the id of an element.
type Arguments = Box<dyn Fn(&str) -> Vec<serde_json::Value> + Send + Sync>;

impl<'r> EventContext<'r> {
    pub(crate) fn new(
        exchange: &'r Exchange,
        routes: &'r Routes,
        path: ComponentPath,
        event: &'r Event,
        texts: &'r Texts,
    ) -> Self {
        Self {
            parts: &exchange.parts,
            routes,
            path,
            event,
            params: event.params(),
            texts,
            language: exchange.language.clone(),
            locale: exchange.locale.clone(),
            restyled: false,
            session: &exchange.session,
            scope: Scope::default(),
            ajax: exchange.ajax,
            page_url: exchange.page_url(),
            base: exchange.base_path.as_ref(),
            prefix: exchange.prefix.as_ref(),
            redirect: None,
            closes_popup: false,
            opens: Mutex::new(None),
            version: None,
            destination: None,
            keep: false,
            updates: Vec::new(),
            by_handle: ByHandle::default(),
            messages_by_handle: Vec::new(),
            visits: Vec::new(),
            for_messages: Vec::new(),
            places: Vec::new(),
            removals: Vec::new(),
            focus: None,
            calls: Vec::new(),
            prepended: Vec::new(),
            feedback: Feedback::new(),
            rejected: false,
            shown: Feedback::new(),
            form: None,
            instance: None,
            hub: None,
            said_socket: false,
            pushes: Vec::new(),
            download: None,
            compression: None,
            announcements: Announcements::default(),
            failure: None,
            given: Gifts::new(),
            room: None,
            field_markup: None,
            sent: None,
        }
    }

    /// The context of an event sent to the page `instance` (#13), whose connection is one of `hub`'s, or, as the page
    /// says when the application takes `sockets`, a socket open to another server (#1118).
    pub(crate) fn for_page(mut self, instance: InstanceId, hub: &'r Hub, sockets: bool) -> Self {
        self.said_socket = sockets && self.parts.headers.get(SOCKET_HEADER).is_some_and(|value| value == "1");
        self.instance = Some(instance);
        self.hub = Some(hub);
        self
    }

    /// The same context, of an event that came from the version of token `version` (#1136).
    pub(crate) fn of_version(mut self, version: StateToken) -> Self {
        self.version = Some(version);
        self
    }

    /// The same context, whose feedback may take `room` bytes when a form refuses its input (#379).
    pub(crate) fn with_room(mut self, room: usize) -> Self {
        self.room = Some(room);
        self
    }

    /// The same context, of a submit sent twice, on a page that shows `shown` (#1043).
    pub(crate) fn with_shown(mut self, shown: Feedback) -> Self {
        self.shown = shown;
        self
    }

    /// Keeps the errors the page shows for the form at `form` and what is in it, and gives the input kept with them;
    /// `None` when there are none (#1043).
    pub(crate) fn keep_errors(&mut self, form: &ComponentPath) -> Option<Vec<(ComponentPath, Vec<String>)>> {
        let shown = std::mem::take(&mut self.shown);
        let errors = shown.errors_in(form);
        if errors.is_empty() {
            return None;
        }
        for error in errors {
            self.feedback.push(error);
        }
        Some(shown.into_input())
    }

    /// The bytes the feedback may take when a form refuses its input (#379); `None` for no limit.
    pub(crate) fn room(&self) -> Option<usize> {
        self.room
    }

    /// The event is sent to a field whose element is `markup` (#946).
    pub(crate) fn set_field_markup(&mut self, markup: &crate::Markup) {
        self.field_markup = Some(markup.inside());
    }

    pub(crate) fn take_field_markup(&mut self) -> Option<crate::Markup> {
        self.field_markup.take()
    }

    /// The path of the component the event was sent to; while a form's button runs its handler, the button's (#9).
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }

    /// The name the form control of the component the event was sent to has, which the browser sends its value
    /// under: its path from the form it sits in, `name` of `form:name`, from the outermost one in a form inside another
    /// (#142); its whole path outside a form (#9). A `change`
    /// of a field brings its value under it in [`params`](Self::params), as
    /// [`RenderContext::field_name`](crate::RenderContext::field_name) named it.
    pub fn field_name(&self) -> String {
        let segments: Vec<&str> = self.path.segments().skip(self.form.unwrap_or(0)).collect();
        segments.join(":")
    }

    /// The depth of the path the field names start from: the outermost form's, the page's without one.
    pub(crate) fn names_from(&self) -> usize {
        self.form.unwrap_or(0)
    }

    /// The component the event is sent to sits in a form at `depth`, as the dispatch finds on its way down; gives
    /// the depth of the outermost one, which names the fields (#142).
    pub(crate) fn in_form(&mut self, depth: usize) -> usize {
        *self.form.get_or_insert(depth)
    }

    /// The name of the event: `click`, `submit`, `input`, a script's. A behavior that answers several events
    /// ([`ComponentExt::on`](crate::ComponentExt::on), #186) tells by it which came.
    pub fn event(&self) -> &'r str {
        self.event.name()
    }

    /// The id of the child whose event the component's element took through its
    /// [child selector](crate::ajax::AjaxAttributes::child_selector) (#186), as one behavior on a list takes the clicks
    /// of its rows: the [`CHILD_FIELD`](crate::ajax::CHILD_FIELD) the client sends, empty for a child without an id.
    /// `None` when the event brought none: without the client, or without a child selector.
    ///
    /// It comes from the browser, which could send any: take it as the user's input, and look the row up among those
    /// the user may act on, as any parameter. A child that is a component has its
    /// [markup id](ComponentPath::markup_id), `bails-` and its path, when its element carries it: give the rows
    /// [`with_markup_id`](crate::ComponentExt::with_markup_id) (#140).
    pub fn child(&self) -> Option<&'r str> {
        self.event.form().get(crate::ajax::CHILD_FIELD)
    }

    /// The key of a `keydown`, `keyup` or `keypress`, with the modifiers held (#1857). `None` for another event, for one
    /// a script fired, and without the client.
    ///
    /// ```
    /// use bails::{Component, ComponentExt, EventContext, TextField, lens};
    ///
    /// struct Shortcut {
    ///     keys: String,
    /// }
    ///
    /// fn field() -> impl Component<Shortcut> {
    ///     TextField::new(lens!(Shortcut => keys)).on("keydown", |shortcut: &mut Shortcut, cx: &mut EventContext<'_>| {
    ///         if let Some(pressed) = cx.key().filter(|pressed| !pressed.is_modifier()) {
    ///             // «Ctrl+Shift+K»
    ///             shortcut.keys = pressed.to_string();
    ///             cx.add_self();
    ///         }
    ///     })
    /// }
    /// # field();
    /// ```
    ///
    /// Every key pressed sends a call; [`AjaxAttributes`](crate::ajax::AjaxAttributes) throttle them, and keep the
    /// browser from its own answer to the key. It comes from the browser, which could send any: take it as the user's
    /// input. A key longer than [`KEY_LIMIT`](crate::ajax::KEY_LIMIT) bytes or with control characters is none. A test
    /// sends the fields [`KEY_FIELD`](crate::ajax::KEY_FIELD) and [`MODIFIERS_FIELD`](crate::ajax::MODIFIERS_FIELD).
    pub fn key(&self) -> Option<KeyPress<'r>> {
        let form = self.event.form();
        let key = form.get(crate::ajax::KEY_FIELD)?;
        if key.is_empty() || key.len() > crate::ajax::KEY_LIMIT || key.chars().any(char::is_control) {
            return None;
        }
        let held = form.get(crate::ajax::MODIFIERS_FIELD).unwrap_or_default();
        let held = |name: &str| held.split(' ').any(|held| held == name);
        Some(KeyPress {
            key,
            ctrl: held("ctrl"),
            shift: held("shift"),
            alt: held("alt"),
            meta: held("meta"),
        })
    }

    /// The id of the element that had the focus when the browser sent the call, as Wicket's
    /// `AjaxRequestTarget.getLastFocusedElementId` (#1164): the [`FOCUS_FIELD`](crate::ajax::FOCUS_FIELD) the client
    /// sends. `None` without the client, and when nothing with an id had the focus. A component's element has its
    /// [markup id](ComponentPath::markup_id) when it carries it ([`with_markup_id`](crate::ComponentExt::with_markup_id)).
    ///
    /// It comes from the browser, which could send any: take it as the user's input. One that is no id, with spaces or
    /// control characters, or is longer than [`FOCUS_ID_LIMIT`](crate::ajax::FOCUS_ID_LIMIT) is none.
    pub fn focused(&self) -> Option<&'r str> {
        self.event.form().get(crate::ajax::FOCUS_FIELD).filter(|id| {
            !id.is_empty()
                && id.len() <= crate::ajax::FOCUS_ID_LIMIT
                && !id.chars().any(|c| c.is_whitespace() || c.is_control())
        })
    }

    /// The parameter `name` of the call (#186), as a `T`: the first of the request's body, where those of an element's
    /// attributes ([`AjaxAttributes::param`](crate::ajax::AjaxAttributes::param)) and of the page script's functions
    /// ([`dynamic_params`](crate::ajax::AjaxAttributes::dynamic_params)) go, after the event's own fields. `None`
    /// when the call brought none: without the JavaScript client, which sends none, the handler does without.
    ///
    /// It comes from the browser, which could send any: take it as the user's input, and look a record up among those
    /// the user may act on, as any parameter.
    ///
    /// ```
    /// use bails::EventContext;
    ///
    /// fn row(cx: &EventContext<'_>) -> bails::Result<Option<u32>> {
    ///     cx.param::<u32>("row")
    /// }
    /// ```
    ///
    /// A longer value, such as a WebRTC description a script sends with `Bails.fire`, is read with
    /// [`params`](Self::params), which only the request's body limit bounds (#1863); those of the page's own query come
    /// first there. The handler sets a limit of its own:
    ///
    /// ```
    /// use bails::{Error, ErrorKind, EventContext, Result};
    ///
    /// fn description<'r>(cx: &EventContext<'r>) -> Result<&'r str> {
    ///     cx.params()
    ///         .get("data")
    ///         .filter(|data| data.len() <= 64 * 1024)
    ///         .ok_or_else(|| Error::new(ErrorKind::BadRequest, "no description, or one too long"))
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// An error of kind [`BadRequest`](crate::ErrorKind::BadRequest) when its value is longer than
    /// [`PARAM_VALUE_LIMIT`](crate::ajax::PARAM_VALUE_LIMIT) bytes or is no `T`, and of kind
    /// [`Internal`](crate::ErrorKind::Internal) when `name` is [Bails' own](crate::ajax::is_reserved_param), which Bails
    /// reads from its places alone: the child's id is [`child`](Self::child).
    pub fn param<T: std::str::FromStr>(&self, name: &str) -> Result<Option<T>> {
        own_param(name)?;
        self.event
            .form()
            .get(name)
            .map(|value| parsed_param(name, value))
            .transpose()
    }

    /// The event fails with `error` once the handler is done (#186), as when the request itself was wrong: the answer
    /// is the error's, a 400 for one of kind [`BadRequest`](crate::ErrorKind::BadRequest), the state stays as it was
    /// before the event, nothing it asked for is done, and the page shows the error as after any failed request. As
    /// every failure's, the answer tells the error's details only in [`Mode::Development`](crate::Mode::Development);
    /// in production, the status's reason alone, `Bad Request`, and the log has them. The first failure counts. As for
    /// a parameter that is no number:
    ///
    /// ```
    /// use bails::EventContext;
    ///
    /// fn picked(rows: &mut Vec<u32>, cx: &mut EventContext<'_>) {
    ///     match cx.param::<u32>("row") {
    ///         Ok(Some(row)) => rows.push(row),
    ///         Ok(None) => {}
    ///         Err(error) => cx.fail(error),
    ///     }
    /// }
    /// ```
    pub fn fail(&mut self, error: crate::Error) {
        self.failure.get_or_insert(error);
    }

    /// Every value of the parameter `name` of the call (#186), in order, each as a `T`, as [`param`](Self::param) reads
    /// the first: a function of the page's script that gives a list sends each of its values under the name. None when
    /// the call brought none.
    ///
    /// # Errors
    ///
    /// As [`param`](Self::param), when one of them is too long or no `T`.
    pub fn param_values<T: std::str::FromStr>(&self, name: &str) -> Result<Vec<T>> {
        own_param(name)?;
        self.event
            .form()
            .get_all(name)
            .map(|value| parsed_param(name, value))
            .collect()
    }

    /// The request's parameters, its query's and its form body's, as the event brought them: a `change` or `input`
    /// event of a form control brings the control's name and value (`docs/ajax-protocol.md`). Bails' own fields,
    /// `bails-state` and `bails-token`, are among them.
    pub fn params(&self) -> &'r Params {
        self.params
    }

    /// The language of the request (#11).
    /// What the field at `path` was sent, as it was sent, while the handler of a button that
    /// [keeps the input](crate::Button::keep_input) runs, as Wicket's `getInput` (#1383): nothing was checked. The
    /// first of its values; `None` when it was sent none, as an unchecked check box, when the form has no such field,
    /// visible and enabled, when it was sent more than the field takes, and in every other handler.
    ///
    /// The path is looked up from the component the button sits in, then from those around it up to the form: in a
    /// row, `quantity` is the row's own.
    ///
    /// ```
    /// use bails::{Button, EventContext};
    ///
    /// # struct Person { hint: String }
    /// let look_up = Button::new(|person: &mut Person, cx: &mut EventContext<'_>| {
    ///     person.hint = format!("Looked up {}", cx.input("zip").unwrap_or("nothing"));
    /// })
    /// .keep_input();
    /// # fn of<C: bails::Component<Person>>(_: C) {}
    /// # of(look_up);
    /// ```
    pub fn input(&self, path: &str) -> Option<&'r str> {
        self.inputs(path).into_iter().next()
    }

    /// Every value the field at `path` was sent, as [`input`](Self::input) gives the first: a choice of several sends
    /// one for each.
    pub fn inputs(&self, path: &str) -> Vec<&'r str> {
        let event = self.event;
        let field = self.sent.as_ref().and_then(|sent| {
            let path = sent.find(&self.path, path)?;
            sent.fields.iter().find(|field| field.path == path && field.readable)
        });
        field.map_or_else(Vec::new, |field| {
            event
                .form()
                .iter()
                .filter(|(name, _)| *name == field.name)
                .map(|(_, value)| value)
                .collect()
        })
    }

    /// Drops the input of the field at `path`, or of every field in the component there, while the handler of a button
    /// that [keeps the input](crate::Button::keep_input) runs, as Wicket's `clearInput` (#1383): the field shows its
    /// value again, as one the handler wrote. The path is looked up as [`input`](Self::input)'s.
    pub fn clear_input(&mut self, path: &str) {
        if let Some(sent) = &mut self.sent
            && let Some(path) = sent.find(&self.path, path)
        {
            sent.fields.retain(|field| !field.path.is_within(&path));
        }
    }

    /// Has [`input`](Self::input), [`inputs`](Self::inputs) and [`clear_input`](Self::clear_input) look a path up from
    /// the component at `around` first, a path from the page's root, while the handler of a button that keeps the input
    /// runs: for a component whose button sits apart from the fields it is about, as a wizard's from its step (#1527).
    pub fn look_up_input_from(&mut self, around: ComponentPath) {
        if let Some(sent) = &mut self.sent {
            sent.first = Some(around);
        }
    }

    /// The input the form's fields are to show again once the handler of a button that
    /// [keeps the input](crate::Button::keep_input) ran, by their paths: without the fields the form took or whose input
    /// was [cleared](Self::clear_input), and with no values for a password, and for input longer than its field takes.
    /// For a component that keeps it itself while the fields are not shown, and gives it back with
    /// [`RenderContext::show_input`](crate::RenderContext::show_input) (#1527). Empty in every other handler.
    pub fn kept_inputs(&self) -> Vec<(ComponentPath, Vec<String>)> {
        let fields = self.sent.iter().flat_map(|sent| &sent.fields);
        fields
            .filter(|field| !field.taken)
            .map(|field| {
                let values = if field.readable && field.keeps_input {
                    self.event.form().get_all(&field.name).map(str::to_owned).collect()
                } else {
                    Vec::new()
                };
                (field.path.clone(), values)
            })
            .collect()
    }

    /// The handler that runs next may read and drop the input of the fields of `sent` (#1383).
    pub(crate) fn set_sent(&mut self, sent: SentInput) {
        self.sent = Some(sent);
    }

    /// The fields whose input the handler left.
    pub(crate) fn take_sent(&mut self) -> Vec<SentField> {
        self.sent.take().map(|sent| sent.fields).unwrap_or_default()
    }

    /// The form's fields show `input`, the values they were sent, by their paths, though the form took the event
    /// (#1383).
    pub(crate) fn show_sent(&mut self, input: Vec<(ComponentPath, Vec<String>)>) {
        self.feedback.set_input(input);
    }

    /// The language of the request (#11): the one the user chose, kept in the session, or else the one its
    /// `Accept-Language` asks for (#28).
    pub fn language(&self) -> &Language {
        &self.language
    }

    /// The locale the request writes its numbers and dates in (#244): its [language](Self::language), which [`set_language`](Self::set_language) changes, with the region
    /// the user chose or the browser asks for, `es-PA` where the language is `es`. See [`format`](crate::format).
    pub fn locale(&self) -> &Language {
        &self.locale
    }

    /// Sets `cookie` on the answer, should the request succeed or redirect (#239); in place of one of the same name,
    /// domain and path the request set before. See [`cookie`](crate::cookie) for its defaults and its rules.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when the cookie breaks one of the rules, or the answer
    /// sets [`MAX_COOKIES`](crate::cookie::MAX_COOKIES) already.
    pub fn set_cookie(&mut self, cookie: Cookie) -> Result<()> {
        self.session.cookies().set(&cookie)
    }

    /// Removes the cookie `name` of the whole site, or of the application's base path (#199), the host's own;
    /// [`set_cookie`](Self::set_cookie) with a [`Cookie::removal`] removes one set with a path or a domain.
    pub fn remove_cookie(&mut self, name: &str) -> Result<()> {
        self.set_cookie(Cookie::removal(name))
    }

    /// The value of the cookie `name` the request brings; the first, when it brings several
    /// ([`cookie::values`](crate::cookie::values)).
    pub fn cookie(&self, name: &str) -> Option<&'r str> {
        crate::cookie::value(&self.parts.headers, name)
    }

    /// Keeps `style` in the session as the style of its pages (#245), whose forms they render in; the page renders anew
    /// in it. `None` forgets it.
    pub fn set_style(&mut self, style: Option<crate::Style>) {
        let mut session = self.session.lock();
        self.restyled |= session.style() != style.as_ref();
        session.set_style(style);
    }

    /// The style of the session's pages (#245).
    pub fn style(&self) -> Option<crate::Style> {
        self.session.lock().style().cloned()
    }

    /// Keeps in the session how the server slows it down (#419): see [`slowdown`](crate::slowdown).
    pub fn set_slowdown(&mut self, slowdown: crate::slowdown::Slowdown) {
        self.session.lock().set_slowdown(slowdown);
    }

    /// How the server slows the session down (#419).
    pub fn slowdown(&self) -> crate::slowdown::Slowdown {
        self.session.lock().slowdown()
    }

    /// Whether the handler changed the style of the session's pages.
    pub(crate) fn restyled(&self) -> bool {
        self.restyled
    }

    /// Keeps `language` in the session as the one the user chose, for this request's texts from now on and for the
    /// next requests' (#28); `None` forgets the choice, so the request's `Accept-Language` chooses again. A language
    /// the application does not speak counts as no choice, until it does.
    ///
    /// In an application that keeps the choice in a cookie too
    /// ([`AppBuilder::language_cookie`](crate::AppBuilder::language_cookie), #224), the answer writes the cookie with
    /// the application's language that `language` matches, `es` for `es-PA`, or removes it when there is none.
    ///
    /// In a request whose path began with a language
    /// ([`AppBuilder::language_prefix`](crate::AppBuilder::language_prefix), #184), the URLs Bails writes from now on
    /// begin with the language chosen, the new version's too, so the browser goes on in it.
    pub fn set_language(&mut self, language: Option<Language>) {
        self.language = self.texts.choose(language.as_ref(), accept_language(self.parts));
        self.locale = self.language.locale(language.as_ref(), accept_language(self.parts));
        // The URLs written from now on begin with the new language, when the request's began with one (#184).
        if let Some(prefix) = self.prefix {
            prefix.set(self.language.clone());
        }
        let spoken = language.as_ref().and_then(|language| self.texts.speaks(language));
        if let Err(error) = self.session.cookies().keep_language(spoken.as_ref()) {
            self.fail(error);
        }
        self.session.lock().set_language(language);
    }

    /// The session's data, to read and to change: the user's own, kept across the pages of the visit (#28). `S` is
    /// the type given with [`AppBuilder::session`](crate::AppBuilder::session); a session starts with its default.
    ///
    /// ```
    /// # use bails::{EventContext, Result};
    /// # #[derive(Default, serde::Serialize, serde::Deserialize)]
    /// # struct Visit { visits: u32 }
    /// # fn visit(cx: &mut EventContext<'_>) -> Result<()> {
    /// cx.session::<Visit>()?.visits += 1;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// The guard holds the session while it lives, so it cannot be kept across an `.await`. An error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the application's session data is not an `S`.
    pub fn session<S: SessionData>(&mut self) -> Result<SessionGuard<'_, S>> {
        self.session.data()
    }

    /// What the browser told of itself, its time zone, languages and screen (#186), kept in the session since a page
    /// asked with [`ComponentExt::on_client_info`](crate::ComponentExt::on_client_info): in that component's handler,
    /// what the browser just sent. `None` until a page asked. See [`client_info`](crate::client_info).
    pub fn client_info(&self) -> Option<ClientInfo> {
        self.session.lock().client_info().cloned()
    }

    /// Reads what the browser told of itself from the event's fields, and keeps it in the session (#186).
    pub(crate) fn keep_client_info(&mut self) {
        let client = ClientInfo::from_fields(self.params);
        self.session.lock().set_client_info(client);
    }

    /// Gives the session a new id, keeping its data: at login, against session fixation (#28). The old id's cookie
    /// then finds nothing, and its pages' states expire; the request token changes with the id. So the browser goes on
    /// to a page: the one [`redirect`](Self::redirect) names, or the next version of this page, kept under the new id.
    pub fn renew_session(&mut self) {
        self.session.lock().renew();
    }

    /// Gives the session a new id, keeping its data, as [`renew_session`](Self::renew_session) does, at the login of
    /// `user`, the application's id of the user who logged in (#578), the same at each of their logins: with
    /// [`AppBuilder::resumable_pages`](crate::AppBuilder::resumable_pages), the pages that `user`'s sessions left as
    /// they ended on their own come to this one, under the URLs they had, and this one's stay for `user` in turn once
    /// it ends on its own. The state store keeps a keyed hash of `user`, never `user` itself. Without resumable pages,
    /// it is [`renew_session`](Self::renew_session).
    pub fn renew_session_for(&mut self, user: &str) {
        self.session.lock().renew_for(user);
    }

    /// Keeps `user`, the application's id of who logged in, signed in after the session ends (#1127): the browser gets a
    /// cookie with which the application's [`SignInStore`](crate::SignInStore) signs them in again. The event fails
    /// when the application has none. [`end_session`](Self::end_session) forgets it.
    pub fn stay_signed_in(&mut self, user: &str) {
        self.session.lock().stay_signed_in(user);
    }

    /// Forgets the sign-in the browser kept, at the login of a user who does not stay signed in: it may be another's.
    pub(crate) fn forget_sign_in(&mut self) {
        self.session.lock().forget_sign_in();
    }

    /// Ends the session: at logout (#28). Its data, the language the user chose and its pages' states go, and the
    /// browser gets a new id, with which it goes on to a page, as after [`renew_session`](Self::renew_session). What
    /// the handler puts into the session after this is kept under the new id.
    /// A language kept in the application's [language cookie](crate::AppBuilder::language_cookie) stays: it is the
    /// browser's, not the session's.
    pub fn end_session(&mut self) {
        self.session.lock().end();
        let kept = self.session.cookies().chosen_language();
        self.language = self.texts.choose(kept.as_ref(), accept_language(self.parts));
        self.locale = self.language.locale(kept.as_ref(), accept_language(self.parts));
    }

    /// The text `key` for the component the event was sent to, in the request's language (#11), as
    /// [`RenderContext::text`](crate::RenderContext::text) finds it while rendering.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when there is no such text, or it needs arguments.
    pub fn text(&self, key: &str) -> Result<String> {
        self.own_text(key, None)
    }

    /// The text `key` with its arguments, `{ $count }` in Fluent; see [`text`](Self::text).
    pub fn text_with(&self, key: &str, args: &Args) -> Result<String> {
        self.own_text(key, Some(args))
    }

    /// The application's texts, to read one in another language than the request's, as an email's in its reader's
    /// (#1868): see [`Texts::text_in`].
    pub fn texts(&self) -> &Texts {
        self.texts
    }

    fn own_text(&self, key: &str, args: Option<&Args>) -> Result<String> {
        let (language, locale) = self.texts.of_component(self.given(), &self.language, &self.locale);
        self.texts.find(&language, locale, &self.scope, &self.path, key, args)
    }

    /// The text of `message` in the request's language (#361), as
    /// [`RenderContext::message_text`](crate::RenderContext::message_text) gives it while rendering.
    pub fn message_text(&self, message: &Message) -> Result<String> {
        let (language, locale) = self.texts.of_component(self.given(), &self.language, &self.locale);
        message.text_in(self.texts, &language, locale)
    }

    /// `message` as one the component the event was sent to adds; `None`, and the event fails, when its text is missing.
    fn asked(&mut self, message: Message) -> Option<Message> {
        if message.text().plain().is_some() {
            return Some(message);
        }
        let message = message.asked_by(&self.path, &self.scope);
        match self.message_text(&message) {
            Ok(wording) => Some(message.worded(wording)),
            Err(error) => {
                self.fail(error);
                None
            }
        }
    }

    /// Adds `message`, which Bails made itself (#1087).
    pub(crate) fn push_message(&mut self, message: Message) {
        self.feedback.push(message);
    }

    /// Keeps the messages Bails made itself as their wordings alone (#379).
    pub(crate) fn word_built_in(&mut self) {
        self.feedback.word_built_in();
    }

    /// Adds a message of `level` for the component the event was sent to, as [`message_for`](Self::message_for).
    pub fn message(&mut self, level: Level, text: impl Into<MessageText>) {
        let path = self.path.clone();
        self.message_for(path, level, text);
    }

    /// Adds a message of `level` for `component`, which the page shows next, in its
    /// [`FeedbackPanel`](crate::form::FeedbackPanel)s (#9): the page that renders after this event, and that version
    /// of the page when it is shown again. The messages do not go with [`redirect`](Self::redirect) to another page.
    ///
    /// `text` is a string, or a [`Text`](crate::Text), which shows in the language of each render (#361):
    /// `cx.success(Text::new("thanks").with("name", name))`. It is looked up among the texts of the component the event
    /// was sent to, as [`text`](Self::text) looks it up, whichever component the message is about; the event fails when
    /// it is missing.
    ///
    /// `component` is the [`Handle`] it carries (#1844), as a message that only the handler finds, «Wrong password.»,
    /// goes to its field with `cx.message_for(&PASSWORD, Level::Error, "Wrong password.")`; or, where there is no
    /// handle to give, its path from the page's root. The handle is looked for on the page as the event leaves it: of
    /// several components that carry it, the one nearest to the component whose event runs is meant. The event fails
    /// with an error of kind [`Internal`](ErrorKind::Internal) when none carries it, or two are as near.
    pub fn message_for(&mut self, component: impl Named, level: Level, text: impl Into<MessageText>) {
        let (path, handle) = match component.address() {
            Address::Handle(handle) => (self.path.clone(), Some(handle)),
            Address::Path(path) => match ComponentPath::parse(&path) {
                Ok(path) => (path, None),
                Err(error) => return self.fail(Error::new(ErrorKind::Internal, error.to_string())),
            },
        };
        if let Some(message) = self.asked(Message::new(path, level, text)) {
            if let Some(handle) = handle {
                let sought = self.sought(handle);
                self.messages_by_handle.push((self.feedback.messages().len(), sought));
            }
            self.feedback.push(message);
        }
    }

    /// Adds an information message for the component the event was sent to: [`message`](Self::message) with
    /// [`Level::Info`].
    pub fn info(&mut self, text: impl Into<MessageText>) {
        self.message(Level::Info, text);
    }

    /// Adds a message of success, such as "Saved.", for the component the event was sent to.
    pub fn success(&mut self, text: impl Into<MessageText>) {
        self.message(Level::Success, text);
    }

    /// Adds a warning for the component the event was sent to.
    pub fn warning(&mut self, text: impl Into<MessageText>) {
        self.message(Level::Warning, text);
    }

    /// Adds an error message for the component the event was sent to.
    pub fn error(&mut self, text: impl Into<MessageText>) {
        self.message(Level::Error, text);
    }

    /// Leaves `value` under `key` for the components the Ajax answer renders, which read it from their feedback with
    /// [`Feedback::left_for_answer`] (#405): what one of them shows once, written on the server, as a notification
    /// whose text is markup the application vouches for. Only that answer has it: not the page's next version, which
    /// the browser loads when the event keeps no page or comes without the client, nor the page a
    /// [`redirect`](Self::redirect) names, nor the version shown again.
    pub fn leave_for_answer(&mut self, key: impl Into<String>, value: serde_json::Value) {
        self.feedback.leave(key.into(), value);
    }

    /// Adds a message of `level` for the next page the browser shows, wherever the event takes it (#278), as a
    /// handler says what it did, "Saved.", before it sends the browser on: kept in the session until a page renders it
    /// in a [`FeedbackPanel`](crate::form::FeedbackPanel), or in a component that
    /// [takes it](crate::RenderContext::next_page_messages), then gone. It survives a
    /// [`redirect`](Self::redirect), a login, a logout and the post/redirect/get of a form sent without the client;
    /// the Ajax answer that [keeps the page](Self::keep_page) renders it in the components it updates that show it,
    /// such as the feedback panels the application's [Ajax listeners](crate::AjaxRequestListener) add. It is about no
    /// component: its path is the page's.
    ///
    /// A page without such a panel leaves it for the next one, and [`Mode::Development`](crate::Mode::Development) warns
    /// of it (#1865): the `Notifications` of Bails Widgets show what their own `cx.notify(…)` sends.
    pub fn message_on_next_page(&mut self, level: Level, text: impl Into<MessageText>) {
        let Some(message) = self.asked(Message::new(ComponentPath::root(), level, text)) else {
            return;
        };
        match message.for_next_page() {
            Ok(value) => self.leave_for_next_page(crate::form::NEXT_PAGE_MESSAGES, value),
            Err(error) => self.fail(crate::Error::internal("a message for the next page", error)),
        }
    }

    /// Leaves `value` under `key` for the next page the browser shows, wherever the event takes it (#278): kept in the
    /// session, as [`message_on_next_page`](Self::message_on_next_page)'s messages are, until a component of a page
    /// takes it while it renders, with [`RenderContext::left_for_next_page`](crate::RenderContext::left_for_next_page),
    /// or until its [`load`](DataPage::load) does, with [`PageContext::left_for_next_page`], then gone. A layer shows its own messages so, written on the server, with or without the client. A session keeps
    /// 64 of them at most, the newest.
    pub fn leave_for_next_page(&mut self, key: impl Into<String>, value: serde_json::Value) {
        self.session.lock().keep_for_next_page(key.into(), value);
    }

    /// Whether the Ajax answer keeps the page, as [`keep_page`](Self::keep_page), [`add`](Self::add) and an Ajax
    /// behavior ask (#278).
    pub fn keeps_page(&self) -> bool {
        self.keep
    }

    /// The messages added so far while handling the event, in order.
    pub fn messages(&self) -> &[Message] {
        self.feedback.messages()
    }

    /// Whether the event came by Ajax, so the answer can update components instead of the whole page (#10).
    pub fn is_ajax(&self) -> bool {
        self.ajax
    }

    /// Renders the component that carries `component` again in the Ajax answer, from the state as the handler leaves it,
    /// and [keeps the page](Self::keep_page) (#10, #1373): `cx.add(&greeting)`. Without Ajax the whole page renders
    /// anyway.
    ///
    /// - It is found wherever it is: of several that carry the handle, those nearest to the component whose event runs,
    ///   each of them when they are equally near.
    /// - A component within another one added renders with it, once.
    /// - A row of a list that is gone when the answer loads the page's data, as another user deleted it after the
    ///   handler named it, is left out (#1866), by [`insert_inside`](Self::insert_inside) too.
    /// - A component the handler hid renders as its placeholder, so a later update can show it again. One that is
    ///   not on the page, because a component around it is hidden, is left out.
    /// - The component must write an element of its own, which its update replaces: a [`ListView`](crate::ListView)
    ///   or a [`RepeatingView`](crate::RepeatingView) writes only its items, so update a
    ///   [`Container`](crate::Container) around it.
    ///
    /// No component carrying the handle, or one that writes no element of its own, is an error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the answer is written.
    ///
    /// A path does not compile here (#1784). [`add_self`](Self::add_self), [`add_child`](Self::add_child) and
    /// [`add_beside`](Self::add_beside) name a component by where it is from the running one,
    /// [`add_page`](Self::add_page) is the whole page, and [`add_path`](Self::add_path) takes a path:
    ///
    /// ```compile_fail
    /// # use bails::EventContext;
    /// fn save(cx: &mut EventContext<'_>) {
    ///     cx.add("form:name");
    /// }
    /// ```
    pub fn add(&mut self, component: &Handle) {
        self.add_named(component);
    }

    /// [Adds](Self::add) the component at `inner` below the one that carries `component`, as the row of a list of one's
    /// own: `cx.add_inside(&orders, "rows:12")` (#1377).
    pub fn add_inside(&mut self, component: &Handle, inner: impl AsRef<str>) {
        self.add_named_inside(component, inner);
    }

    /// [Adds](Self::add) the component at `path`, such as `form:name`, for the few places that have only a path: one
    /// made from [`path`](Self::path) or [`around`](Self::around), or one a caller gives (#1784). Prefer
    /// [`add`](Self::add): nothing checks a path when the crate compiles, so it fails only when the event runs, once a
    /// component is renamed or moved. See [when a path is right](Handle#when-a-path-is-right).
    ///
    /// The page's root, the empty path, is [the whole page](Self::add_page). A path that is malformed, names no
    /// component or names one that writes no element of its own is an error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the answer is written.
    pub fn add_path(&mut self, path: impl AsRef<str>) {
        self.adds(Address::Path(path.as_ref().to_owned()), None);
    }

    /// [Adds](Self::add_path) the component at `inner` below the one at `path`, as
    /// [`add_inside`](Self::add_inside) does below a handle (#1784).
    pub fn add_path_inside(&mut self, path: impl AsRef<str>, inner: impl AsRef<str>) {
        self.adds(Address::Path(path.as_ref().to_owned()), Some(inner.as_ref().to_owned()));
    }

    /// The Ajax answer is the whole page: the browser loads the page's new version, and the answer holds nothing else
    /// (#1784). It [keeps the page](Self::keep_page).
    pub fn add_page(&mut self) {
        self.add_path("");
    }

    /// [Adds](Self::add) the component a widget's caller named, by a handle or by a path.
    #[doc(hidden)]
    pub fn add_named(&mut self, component: impl Named) {
        self.adds(component.address(), None);
    }

    /// [Adds](Self::add_inside) the component at `inner` below the one a widget's caller named.
    #[doc(hidden)]
    pub fn add_named_inside(&mut self, component: impl Named, inner: impl AsRef<str>) {
        self.adds(component.address(), Some(inner.as_ref().to_owned()));
    }

    fn adds(&mut self, component: Address, inner: Option<String>) {
        self.keep = true;
        match component {
            Address::Path(path) => self.updates.push(match inner {
                Some(inner) => below(&path, &inner),
                None => path,
            }),
            Address::Handle(handle) => self.by_handle.updates.push((self.sought(handle), inner)),
        }
    }

    /// `handle`, which the component whose event runs asks for.
    fn sought(&self, handle: Handle) -> Sought {
        Sought {
            handle,
            from: self.path.clone(),
        }
    }

    /// [Adds](Self::add) the component whose event runs, or that hears what was announced, wherever it is:
    /// `cx.add_self()`.
    pub fn add_self(&mut self) {
        self.add_path(self.path.clone());
    }

    /// [Adds](Self::add) the component at `inner` below the one whose event runs, its child or one deeper: in a dialog's
    /// own handler, `cx.add_child("confirm")` adds its confirm (#1748).
    ///
    /// It is that one and no other, where a [`Handle`] means the nearest components that carry it.
    pub fn add_child(&mut self, inner: impl AsRef<str>) {
        self.add_path_inside(self.path.clone(), inner);
    }

    /// [Adds](Self::add) the component `id` beside the one whose event runs, another child of the same parent: in the
    /// handler of a row's field, `cx.add_beside("error")` adds the row's message (#1748).
    ///
    /// The page's root has none beside it, so there the event fails.
    pub fn add_beside(&mut self, id: impl AsRef<str>) {
        match self.path.parent() {
            Some(parent) => self.add_path_inside(parent, id),
            None => self.fail(crate::Error::new(
                crate::ErrorKind::Internal,
                format!("no component `{}` is beside the page's root", id.as_ref()),
            )),
        }
    }

    /// The component around the one whose event runs that has it in its child `id`: that child is the running component
    /// or is around it (#1748). So a part of a widget, however deep, names the widget by the child it is in, as
    /// [`ComponentPath::around`]:
    ///
    /// ```
    /// use bails::{Button, EventContext};
    ///
    /// // In the form `form` of a widget: updates the whole widget, or its child `summary` alone.
    /// let apply = Button::new(|_: &mut (), cx: &mut EventContext<'_>| {
    ///     let widget = cx.around("form");
    ///     cx.add_path(&widget);
    /// });
    /// let check = Button::new(|_: &mut (), cx: &mut EventContext<'_>| {
    ///     let widget = cx.around("form");
    ///     cx.add_path_inside(&widget, "summary");
    /// });
    /// ```
    ///
    /// When it is in no child `id`, the event fails with an error of kind [`Internal`](crate::ErrorKind::Internal), and
    /// this gives the running component's own path.
    pub fn around(&mut self, id: &str) -> ComponentPath {
        match self.path.around(id) {
            Some(around) => around,
            None => {
                self.fail(crate::Error::new(
                    crate::ErrorKind::Internal,
                    format!("the component at `{}` is in no child `{id}`", self.path),
                ));
                self.path.clone()
            }
        }
    }

    /// [Adds](Self::add_self) the component whose event runs, or that hears what was announced, only when the event left
    /// messages it shows: when some of those `messages` gives of the event's are shown by no visible
    /// [`FeedbackPanel`](crate::FeedbackPanel) the Ajax answer renders (#1528), as
    /// [`RenderContext::messages_no_panel_shows`](crate::RenderContext::messages_no_panel_shows) tells while it renders.
    ///
    /// ```
    /// use bails::form::EventMessages;
    /// use bails::{AjaxAnswer, ComponentExt, Label};
    ///
    /// # struct Shop;
    /// let status = Label::new(|_: &Shop| "")
    ///     .with_markup_id()
    ///     .on_announce(|_: &AjaxAnswer, _: &mut Shop, cx| {
    ///         cx.add_self_for_messages(|left: &EventMessages<'_>| Ok(left.messages().to_vec()));
    ///     });
    /// ```
    ///
    /// It is decided once the handler, the listeners of announcements and the application's Ajax listeners are done,
    /// so the panels they add count, whatever their order. It does not [keep the page](Self::keep_page) by itself. A
    /// component the answer renders only for it knows by
    /// [`RenderContext::is_added_for_messages`](crate::RenderContext::is_added_for_messages).
    pub fn add_self_for_messages(
        &mut self,
        messages: impl Fn(&EventMessages<'_>) -> Result<Vec<Message>> + Send + Sync + 'static,
    ) {
        self.for_messages.push((self.path.clone(), Box::new(messages)));
    }

    /// [Adds](Self::add) the component that carries `component`, whose element the page may not have yet, as one the
    /// handler just made (#409): the browser puts it into the element of the component that carries `into`, before that
    /// of the one that carries `before`, or at its end; one it has is replaced.
    ///
    /// The elements are found by their [markup ids](ComponentPath::markup_id), which their components write, or the
    /// components around them write for them. Every row of a list carries the same handles, so a new row is put in with
    /// [`insert_inside`](Self::insert_inside).
    pub fn insert(&mut self, component: &Handle, into: &Handle, before: Option<&Handle>) {
        self.place(
            component.address().into(),
            into.address().into(),
            before.map(|before| before.address().into()),
        );
    }

    /// [`insert`](Self::insert) of the component at `inner` below the one that carries `component`, as the row of a list
    /// of one's own, into the element of the one at `into` below it, or its own:
    /// `cx.insert_inside(&orders, "rows:12", None, None)` (#1524). `before` is a path below `component` too.
    pub fn insert_inside(
        &mut self,
        component: &Handle,
        inner: impl AsRef<str>,
        into: Option<&str>,
        before: Option<&str>,
    ) {
        self.insert_named_inside(component, inner, into, before);
    }

    /// [`insert`](Self::insert) of the component at `path` into the element of the one at `into`, for the few places
    /// that have only paths, as [`add_path`](Self::add_path) (#1784). A malformed path is an error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the answer is written.
    pub fn insert_path(&mut self, path: impl AsRef<str>, into: impl AsRef<str>, before: Option<&str>) {
        self.place(
            path.as_ref().address().into(),
            into.as_ref().address().into(),
            before.map(|before| before.address().into()),
        );
    }

    /// [`insert_inside`](Self::insert_inside) of the component a widget's caller named, by a handle or by a path.
    #[doc(hidden)]
    pub fn insert_named_inside(
        &mut self,
        component: impl Named,
        inner: impl AsRef<str>,
        into: Option<&str>,
        before: Option<&str>,
    ) {
        let component = component.address();
        let spot = |inner: Option<&str>| Spot {
            component: component.clone(),
            inner: inner.map(str::to_owned),
        };
        self.place(
            spot(Some(inner.as_ref())),
            spot(into),
            before.map(|before| spot(Some(before))),
        );
    }

    fn place(&mut self, component: Spot, into: Spot, before: Option<Spot>) {
        self.adds(component.component.clone(), component.inner.clone());
        let placed = Placed {
            component,
            into,
            before,
        };
        if placed.by_handle() {
            self.by_handle.places.push((placed, self.path.clone()));
        } else {
            self.places.push(placed);
        }
    }

    /// Takes the element of the component that carries `component` out of the page, once the state has lost it, without
    /// rendering what is around it (#1393), and [keeps the page](Self::keep_page) (#10): Wicket's
    /// `AjaxListPanel.delete`. It is the one that carried it on the page the event came from: of several, those nearest
    /// to the component whose event runs, as a row's own link means its row. An element the page lacks is skipped.
    ///
    /// ```
    /// # use bails::{EventContext, Handle};
    /// # struct Inbox { messages: Vec<u32> }
    /// const MESSAGE: Handle = Handle::new();
    ///
    /// // In the link of the message's row, which carries the handle.
    /// fn delete(inbox: &mut Inbox, key: u32, cx: &mut EventContext<'_>) {
    ///     inbox.messages.retain(|message| *message != key);
    ///     cx.remove(&MESSAGE);
    /// }
    /// ```
    ///
    /// - An answer that renders the component too, by itself or within another, keeps it.
    /// - One that is still in the state leaves the page until a render brings it back, which development warns of.
    /// - When a form refuses its input, the state goes back, so nothing leaves the page.
    /// - The focus moves on to what is beside the element when it was in it, unless [`focus`](Self::focus) moves it.
    ///
    /// The page's root and a handle no component carried are errors of kind [`Internal`](crate::ErrorKind::Internal)
    /// when the answer is written.
    pub fn remove(&mut self, component: &Handle) {
        self.removes(component.address(), None);
    }

    /// [Removes](Self::remove) the component at `inner` below `component`, as the row of a list of one's own:
    /// `cx.remove_inside(&orders, "rows:12")` (#1393).
    pub fn remove_inside(&mut self, component: &Handle, inner: impl AsRef<str>) {
        self.remove_named_inside(component, inner);
    }

    /// [Removes](Self::remove) the component at `path`, for the few places that have only a path, as
    /// [`add_path`](Self::add_path) (#1784): the element with the [markup id](ComponentPath::markup_id) of the path. A
    /// malformed path and the page's root are errors of kind [`Internal`](crate::ErrorKind::Internal) when the answer is
    /// written.
    pub fn remove_path(&mut self, path: impl AsRef<str>) {
        self.removes(path.as_ref().address(), None);
    }

    /// [Removes](Self::remove_inside) the component at `inner` below the one a widget's caller named, by a handle or by
    /// a path.
    #[doc(hidden)]
    pub fn remove_named_inside(&mut self, component: impl Named, inner: impl AsRef<str>) {
        self.removes(component.address(), Some(inner.as_ref().to_owned()));
    }

    fn removes(&mut self, component: Address, inner: Option<String>) {
        self.keep = true;
        self.removals.push(Removal {
            component,
            inner,
            from: self.path.clone(),
            lenient: false,
        });
    }

    /// Compresses the Ajax answer to the event as `compression` says (#768), in place of what the page or the
    /// application says; see [`compression`](crate::compression).
    pub fn compression(&mut self, compression: crate::Compression) {
        self.compression = Some(compression);
    }

    /// Moves the focus to the element of the component that carries `component` once an Ajax answer is applied, and
    /// [keeps the page](Self::keep_page) (#10, #1373). The component is found as for [`add`](Self::add), but two equally
    /// near are an error. The focus stays where it is when the page does not show the component. Of a widget around a form
    /// control, as a drop-down's, the control gets it (#1843).
    pub fn focus(&mut self, component: &Handle) {
        self.focus_named(component);
    }

    /// Moves the [focus](Self::focus) to the element of the component at `path`, for the few places that have only a
    /// path, as [`add_path`](Self::add_path) (#1784). A path that is malformed or names no component is an error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the answer is written.
    pub fn focus_path(&mut self, path: impl AsRef<str>) {
        self.focus_named(path.as_ref());
    }

    /// Moves the [focus](Self::focus) to the component a widget's caller named, by a handle or by a path.
    #[doc(hidden)]
    pub fn focus_named(&mut self, component: impl Named) {
        self.keep = true;
        match component.address() {
            Address::Path(path) => (self.focus, self.by_handle.focus) = (Some(path), None),
            Address::Handle(handle) => (self.focus, self.by_handle.focus) = (None, Some(self.sought(handle))),
        }
    }

    /// Has `visitor` visit the components below the one that carries `from`, to [add](crate::AnswerVisit::add) some of them to the Ajax
    /// answer, as Wicket's `visitChildren` (#1378): each before those inside it, hidden ones too, in the order of the
    /// markup. Then the answer [keeps the page](Self::keep_page) (#10). See the [`visit`](crate::visit) module.
    ///
    /// ```no_run
    /// # use bails::{EventContext, Handle};
    /// # fn handler(form: Handle, cx: &mut EventContext<'_>) {
    /// // The first field the user has to fill.
    /// cx.visit_children(&form, |found, visit| {
    ///     if found.is_field() && found.is_required() {
    ///         visit.focus();
    ///         visit.stop();
    ///     }
    /// });
    /// # }
    /// ```
    ///
    /// The nearest component that carries `from` is meant, as for [`add`](Self::add).
    /// [`visit_children_path`](Self::visit_children_path) visits the whole page.
    /// `visitor` sees the components the state builds once the handler, and those that hear what it announced, are
    /// done; so it runs later, owns what it needs, and gives nothing back to the handler. It runs as the Ajax answer
    /// is made, after the components added by the handler: not when the browser loads the page anew, as for an event
    /// without JavaScript or after a redirect.
    ///
    /// No component that carries `from` is an error of kind [`Internal`](crate::ErrorKind::Internal) when the answer is
    /// written.
    pub fn visit_children(
        &mut self,
        from: &Handle,
        visitor: impl FnMut(&Visited<'_>, &mut AnswerVisit<'_>) + Send + Sync + 'static,
    ) {
        self.keep = true;
        self.visits.push((from.address(), Box::new(visitor)));
    }

    /// [`visit_children`](Self::visit_children) of the component at `path` (#1784): `""`, the page's root, visits the
    /// whole page, and `cx.path().clone()` what is inside the component whose event runs. No component at `path` is an
    /// error of kind [`Internal`](crate::ErrorKind::Internal) when the answer is written.
    pub fn visit_children_path(
        &mut self,
        path: impl AsRef<str>,
        visitor: impl FnMut(&Visited<'_>, &mut AnswerVisit<'_>) + Send + Sync + 'static,
    ) {
        self.keep = true;
        self.visits.push((path.as_ref().address(), Box::new(visitor)));
    }

    /// Calls the function the application registered with the JavaScript client under `name`
    /// (`Bails.register(name, fn)`), with `args`, once an Ajax answer is applied, and
    /// [keeps the page](Self::keep_page) (#10, #18). The calls go in the order they were asked for, and the page's next
    /// request once the promises they return, if any, are settled (#1604). The server never sends JavaScript to run,
    /// which a strict Content Security Policy would block.
    pub fn call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.keep = true;
        let call = Call {
            name: name.into(),
            args,
        };
        self.calls.push((call, false));
    }

    /// Calls the function the application registered with the JavaScript client under `name`, as [`call`](Self::call)
    /// does, with the arguments `args` makes of the id of `component`'s element (#1377), as a widget's module finds the
    /// widget by it. The component has its markup id, as one with a [`Handle`] does.
    ///
    /// ```
    /// use bails::{EventContext, Handle};
    /// use serde_json::json;
    ///
    /// fn redraw(chart: &Handle, cx: &mut EventContext<'_>) {
    ///     cx.call_on(chart, "chart.redraw", |id| vec![json!({ "id": id })]);
    /// }
    /// ```
    ///
    /// Of several components that carry a handle, as near to the component whose event runs, the function is called
    /// for each. A handle no component carries is an error, as for [`add`](Self::add).
    pub fn call_on(
        &mut self,
        component: &Handle,
        name: impl Into<String>,
        args: impl Fn(&str) -> Vec<serde_json::Value> + Send + Sync + 'static,
    ) {
        self.call_on_named(component, name, args);
    }

    /// [`call_on`](Self::call_on) with the id of the element of the component at `path`, for the few places that have
    /// only a path, as [`add_path`](Self::add_path) (#1784).
    pub fn call_on_path(
        &mut self,
        path: impl AsRef<str>,
        name: impl Into<String>,
        args: impl Fn(&str) -> Vec<serde_json::Value> + Send + Sync + 'static,
    ) {
        self.call_on_named(path.as_ref(), name, args);
    }

    /// [`call_on`](Self::call_on) for the component a widget's caller named, by a handle or by a path.
    #[doc(hidden)]
    pub fn call_on_named(
        &mut self,
        component: impl Named,
        name: impl Into<String>,
        args: impl Fn(&str) -> Vec<serde_json::Value> + Send + Sync + 'static,
    ) {
        self.calls_on(component.address(), None, name.into(), Box::new(args));
    }

    /// [`call_on`](Self::call_on) with the id of the element of the component at `inner` below `component`, as
    /// [`add_inside`](Self::add_inside) adds it: `cx.call_on_inside(&orders, "rows:12", "flash", |id| vec![json!(id)])`
    /// (#1377).
    pub fn call_on_inside(
        &mut self,
        component: &Handle,
        inner: impl AsRef<str>,
        name: impl Into<String>,
        args: impl Fn(&str) -> Vec<serde_json::Value> + Send + Sync + 'static,
    ) {
        self.call_on_named_inside(component, inner, name, args);
    }

    /// [`call_on_inside`](Self::call_on_inside) for the component a widget's caller named, by a handle or by a path.
    #[doc(hidden)]
    pub fn call_on_named_inside(
        &mut self,
        component: impl Named,
        inner: impl AsRef<str>,
        name: impl Into<String>,
        args: impl Fn(&str) -> Vec<serde_json::Value> + Send + Sync + 'static,
    ) {
        let inner = inner.as_ref().to_owned();
        self.calls_on(component.address(), Some(inner), name.into(), Box::new(args));
    }

    fn calls_on(&mut self, component: Address, inner: Option<String>, name: String, args: Arguments) {
        match component {
            Address::Path(path) => {
                let path = match inner {
                    Some(inner) => below(&path, &inner),
                    None => path,
                };
                self.call(name, args(&[ComponentPath::MARKUP_ID_PREFIX, &path].concat()));
            }
            Address::Handle(handle) => {
                self.keep = true;
                let call = CallOn {
                    sought: self.sought(handle),
                    inner,
                    at: self.calls.len(),
                    name,
                    args,
                };
                self.by_handle.calls.push(call);
            }
        }
    }

    /// Calls the function the application registered with the JavaScript client under `name` with `args` before the
    /// Ajax answer's updates are applied, once the scripts they need have loaded, and [keeps the page](Self::keep_page)
    /// (#186), as Wicket's `prependJavaScript`: the elements the updates replace are still in the page, so the function
    /// can read them, as where a list was scrolled to, or let them go, as with an animation that has to start before
    /// they leave. When the function returns a promise, as `element.animate(…).finished`, the client waits for it, at
    /// most the request's timeout, before the next call and the updates (#1604), as Wicket's `suspendCall` has it wait.
    /// The calls go in the order they were asked for, before those of [`call`](Self::call). They never
    /// follow the browser to another page: a handler that sends it elsewhere makes none.
    pub fn prepend_call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.keep = true;
        self.prepended.push(Call {
            name: name.into(),
            args,
        });
    }

    /// Calls the function registered with the JavaScript client under `name` with `args` in the next page the browser
    /// shows, wherever the event takes it (#63): a notification that says what the handler did, which must not get
    /// lost when the browser goes on to another page.
    ///
    /// - When the Ajax answer keeps the page, the answer makes the call, as [`call`](Self::call) does, in the order
    ///   the calls were asked for.
    /// - Otherwise the call is kept in the session, and made by the next page the browser loads, once it has loaded
    ///   (`docs/ajax-protocol.md`): the page [`redirect`](Self::redirect) names, or this page's new version, after a
    ///   submit without the client, a login, a logout or a change of the language.
    ///
    /// It does not keep the page itself: a handler that adds no components still sends the browser to the page's new
    /// version, which makes the call. The page that makes it must have the script that registers the function. A page
    /// makes the calls kept for it once: loaded again, it makes none.
    pub fn call_on_next_page(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        let call = Call {
            name: name.into(),
            args,
        };
        self.calls.push((call, true));
    }

    /// Answers an Ajax event by updating the current page, with the components [added](Self::add) and no others,
    /// instead of sending the browser to the page's new version (#10). The browser still gets the new version's
    /// state and URL, so a reload shows the changed state. An Ajax behavior,
    /// [`ComponentExt::on`](crate::ComponentExt::on), keeps the page before its handler runs.
    ///
    /// Without Ajax it changes nothing: the browser loads the page's new version.
    pub fn keep_page(&mut self) {
        self.keep = true;
    }

    /// Has the browser download the file `download`'s resource answers, without leaving the page (#179), and
    /// [keeps the page](Self::keep_page): the Ajax answer orders it once its updates and calls are applied, the client
    /// fetches it at a one-time URL as [`DownloadMode`](crate::DownloadMode) says, and the component the event was sent
    /// to hears how it went, through [`ComponentExt::on_downloaded`](crate::ComponentExt::on_downloaded) and
    /// [`on_download_failed`](crate::ComponentExt::on_download_failed). A second call orders its download in place of
    /// the first's. See [`download`](crate::download).
    ///
    /// ```
    /// # use bails::{Download, EventContext, Handle, Result};
    /// /// The table of the orders, which has the resource.
    /// const ORDERS: Handle = Handle::new();
    ///
    /// fn export(cx: &mut EventContext<'_>) -> Result<()> {
    ///     cx.download(Download::resource(&ORDERS, "csv").param("year", "2026"))
    /// }
    /// ```
    ///
    /// Without the client the event's answer is the resource's own, as an attachment: the browser saves the file and
    /// stays on the page. A handler that [redirects](Self::redirect), or after which the whole page renders anew, as
    /// after a login, a logout or a change of the language, orders no download.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when the component's path is malformed, the resource's
    /// name is not one, a parameter has one of Bails' own names, or a mounted resource is not mounted or its parameters
    /// do not fit its path.
    pub fn download(&mut self, download: Download) -> Result<()> {
        let ordered = download.order(self.routes, self.path.clone())?;
        self.keep = true;
        self.download = Some(ordered);
        Ok(())
    }

    /// Sends the browser to page `P` with `params` once the event is handled, instead of rendering this page again:
    /// a fresh visit to its bookmarkable URL. The changes the handler made to this page's state are not kept, and
    /// neither are the components it added.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when `P` is not mounted or `params` do not fit its
    /// path.
    pub fn redirect<P: DataPage>(&mut self, params: P::Params) -> Result<()> {
        self.redirect = Some(self.routes.url_of::<P>(&params)?);
        self.closes_popup = false;
        self.opens = Mutex::new(None);
        self.destination = None;
        Ok(())
    }

    /// Closes the popup window the page is in once the event is handled (#1395), as Wicket's `PopupCloseLink`: a form's
    /// submit handler calls it once it saved, so a refused form stays open. A window no script opened, and a browser
    /// without the client, goes to page `P` with `params` instead, as [`redirect`](Self::redirect) does. The last of the
    /// calls that close the window or send the browser away counts.
    ///
    /// ```
    /// # use bails::{EventContext, Result};
    /// # struct OrdersPage;
    /// # impl bails::Page for OrdersPage {
    /// #     type Params = ();
    /// #     type State = ();
    /// #     async fn init(_: (), _: &bails::PageContext<'_>) -> Result<()> { Ok(()) }
    /// #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
    /// # }
    /// fn saved(cx: &mut EventContext<'_>) -> Result<()> {
    ///     cx.close_popup::<OrdersPage>(())
    /// }
    /// ```
    ///
    /// An error as [`redirect`](Self::redirect)'s.
    pub fn close_popup<P: DataPage>(&mut self, params: P::Params) -> Result<()> {
        self.redirect::<P>(params)?;
        self.closes_popup = true;
        Ok(())
    }

    /// Sends the browser to page `P` as [`redirect`](Self::redirect) does, to the place within it that `fragment` names
    /// (#1385), as the `id` of an element: `payment` for `/orders/7#payment`. It is percent-encoded here; an empty one
    /// is none.
    pub fn redirect_to_fragment<P: DataPage>(&mut self, params: P::Params, fragment: &str) -> Result<()> {
        self.redirect::<P>(params)?;
        self.redirect = self
            .redirect
            .take()
            .map(|url| crate::app::routes::with_fragment(url, fragment));
        Ok(())
    }

    /// Sends the browser to page `P` as [`redirect`](Self::redirect) does, with the `state` it shows in place of the one
    /// its `init` makes (#1136), as Wicket's `setResponsePage(page)`: what does not go into a URL, as an order not saved
    /// yet or the [page to go back to](Self::page_reference). `params` are its URL's: the page starts again from them
    /// once the state is gone, as it does for someone the URL is sent to.
    ///
    /// ```
    /// # use bails::{EventContext, PageReference, Result};
    /// # #[derive(serde::Serialize, serde::Deserialize)]
    /// # struct Edit { name: String, back: Option<PageReference> }
    /// # struct EditPage;
    /// # impl bails::Page for EditPage {
    /// #     type Params = ();
    /// #     type State = Edit;
    /// #     async fn init(_: (), _: &bails::PageContext<'_>) -> Result<Edit> {
    /// #         Ok(Edit { name: String::new(), back: None })
    /// #     }
    /// #     fn build(_: &Edit) -> Box<dyn bails::Component<Edit>> { unimplemented!() }
    /// # }
    /// fn edit(name: &str, cx: &mut EventContext<'_>) -> Result<()> {
    ///     let back = Some(cx.page_reference());
    ///     cx.redirect_with_state::<EditPage>((), Edit { name: name.to_owned(), back })
    /// }
    ///
    /// fn save(edit: &Edit, cx: &mut EventContext<'_>) -> Result<()> {
    ///     match &edit.back {
    ///         Some(back) => cx.redirect_back_to(back),
    ///         None => cx.redirect_home().map(|_| ()),
    ///     }
    /// }
    /// ```
    ///
    /// The page is a new one, of the session: its listeners hear it [made](crate::lifecycle::PageListener::making), and
    /// the [access rules](crate::access) are asked as it is shown, as for any version. Should its data not load, the
    /// event fails.
    ///
    /// An error as [`redirect`](Self::redirect)'s.
    pub fn redirect_with_state<P: DataPage>(&mut self, params: P::Params, state: P::State) -> Result<()> {
        self.redirect = Some(self.routes.url_of::<P>(&params)?);
        self.closes_popup = false;
        self.opens = Mutex::new(Some(Box::new(Opening::<P> { params, state })));
        self.destination = None;
        Ok(())
    }

    /// A reference to this page as the event found it (#1136), as Wicket's `getPageReference`: another page keeps it in
    /// its state, and [goes back](Self::redirect_back_to) to this one, with its search and its open rows. What the
    /// handler changes is not in it.
    pub fn page_reference(&self) -> PageReference {
        PageReference {
            url: self.page_url.clone(),
            version: self.version.as_ref().map(|version| version.as_str().to_owned()),
        }
    }

    /// Sends the browser back to the page of `reference` once the event is handled (#1136): the version it names, shown
    /// again with its data loaded anew, as by the back button, and the [access rules](crate::access) asked again. The
    /// version is the session's alone; once it is gone, as it is after [`renew_session`](Self::renew_session), the
    /// request is answered as [`ExpiredPages`](crate::ExpiredPages) says.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal), and the browser goes nowhere, for a reference that is
    /// not to a page of the application's, as one read from what a request brought may be.
    pub fn redirect_back_to(&mut self, reference: &PageReference) -> Result<()> {
        let PageReference { url, version } = reference;
        let fits = security::is_destination_under(url, self.base)
            && !url.contains('#')
            && version.as_deref().is_none_or(is_token_text);
        if !fits {
            return Err(Error::new(
                ErrorKind::Internal,
                "the page reference is not to a page of the application's",
            ));
        }
        self.redirect = Some(match version {
            Some(version) => version_url(self.ajax, url, version),
            None => url.clone(),
        });
        self.closes_popup = false;
        self.opens = Mutex::new(None);
        self.destination = None;
        Ok(())
    }

    /// Sends the browser to the application's [home page](crate::AppBuilder::home) once the event is handled (#184), as
    /// [`redirect`](Self::redirect) does: `false`, with nothing done, when the application has none. A sign-in form's
    /// handler goes there when nothing was remembered of where the user was going:
    ///
    /// ```
    /// # use bails::{EventContext, Result};
    /// fn signed_in(cx: &mut EventContext<'_>) -> Result<()> {
    ///     cx.renew_session();
    ///     if !cx.continue_to_destination() {
    ///         cx.redirect_home()?;
    ///     }
    ///     Ok(())
    /// }
    /// ```
    ///
    /// An error when a [URL listener](crate::lifecycle::UrlListener) fails while it maps the home page's URL.
    pub fn redirect_home(&mut self) -> Result<bool> {
        let Some(home) = self.routes.home_url()? else {
            return Ok(false);
        };
        self.redirect = Some(home);
        self.closes_popup = false;
        self.opens = Mutex::new(None);
        self.destination = None;
        Ok(true)
    }

    /// Sends the browser to `url`, another site's, once the event is handled (#372), as Wicket's
    /// `RedirectToUrlException`: a payment provider's hosted form, an identity provider's sign-in. Its origin is one the
    /// application allows with [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins), so a URL taken
    /// from the request never sends the browser to a site the application did not name: no open redirect. As
    /// [`redirect`](Self::redirect) does, Bails answers with a `303 See Other`, or the Ajax answer that says so, and
    /// the changes the handler made to this page's state are not kept; the calls kept for the next page are dropped, as
    /// the browser leaves the application. The other site gets no `Referer`, so this page's URL stays here.
    ///
    /// ```
    /// # use bails::{EventContext, Result};
    /// # struct Order { checkout_url: String }
    /// /// The order's payment, on the provider's form, `https://pay.example/checkout/…`.
    /// fn pay(order: &Order, cx: &mut EventContext<'_>) -> Result<()> {
    ///     cx.redirect_to_site(&order.checkout_url)
    /// }
    /// ```
    ///
    /// The URL is parsed as the browser parses it, and goes as it was parsed, written anew: written whole,
    /// `https://…`, `http://…` too in [development](crate::Mode::Development), of an allowed origin, scheme, host and
    /// port, whole, without credentials, and of at most 8 KiB. The URL listeners do not map it (#181), and it gets no
    /// base path and no language: it is not a URL Bails writes.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal), and the browser goes nowhere, for any other URL: a
    /// relative one, `//…` or `/\…`, one of another scheme, `javascript:`, one with credentials, one of another origin,
    /// or one too long. A mistake of the handler's, as the URL it sends the browser to is the application's to check.
    pub fn redirect_to_site(&mut self, url: &str) -> Result<()> {
        self.redirect = Some(self.routes.site(url)?);
        self.closes_popup = false;
        self.opens = Mutex::new(None);
        self.destination = None;
        Ok(())
    }

    /// The URL of the application's [home page](crate::AppBuilder::home) (#184), as the URL listeners map it (#181);
    /// `None` when the application has none. An error when a URL listener fails.
    pub fn home_url(&self) -> Result<Option<String>> {
        self.routes.home_url()
    }

    /// Sends the browser to page `P` with `params`, as [`redirect`](Self::redirect) does, and remembers in the session
    /// that it was going to this page, so `P` sends it back once it is done with it, with
    /// [`continue_to_destination`](Self::continue_to_destination) (#270): a handler that finds the user must sign in
    /// first. What is remembered is this page's URL, without Bails' own parameters, never the event's; nothing when
    /// `P` is this page. See [intercepts](crate::lifecycle#intercepts).
    ///
    /// ```
    /// # use bails::{EventContext, Result};
    /// # #[derive(Default, serde::Serialize, serde::Deserialize)]
    /// # struct Visit { user: Option<String> }
    /// # struct LoginPage;
    /// # impl bails::Page for LoginPage {
    /// #     type Params = ();
    /// #     type State = ();
    /// #     async fn init(_: (), _: &bails::PageContext<'_>) -> Result<()> { Ok(()) }
    /// #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
    /// # }
    /// fn order(cx: &mut EventContext<'_>) -> Result<()> {
    ///     if cx.session::<Visit>()?.user.is_none() {
    ///         return cx.intercept::<LoginPage>(());
    ///     }
    ///     // …
    ///     Ok(())
    /// }
    /// ```
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when `P` is not mounted or `params` do not fit its
    /// path.
    pub fn intercept<P: DataPage>(&mut self, params: P::Params) -> Result<()> {
        let url = self.routes.url_of::<P>(&params)?;
        self.destination = security::destination(&self.page_url, &url);
        self.redirect = Some(url);
        self.closes_popup = false;
        self.opens = Mutex::new(None);
        Ok(())
    }

    /// Sends the browser on to where it was going when an intercept sent it to this page (#270), once the event is
    /// handled, as [`redirect`](Self::redirect) does, and forgets it: `false`, with nothing done, when nothing is
    /// remembered, so the handler sends the browser to a page of its own. A login form's handler calls it once the
    /// user signed in, after [`renew_session`](Self::renew_session). See [intercepts](crate::lifecycle#intercepts).
    ///
    /// What the session remembers is checked again before it is followed, and dropped when it is not a path of the
    /// application's; it is dropped too when it is this page, so a page never sends the browser on to itself.
    pub fn continue_to_destination(&mut self) -> bool {
        let Some(destination) = self.session.lock().take_destination(self.base) else {
            return false;
        };
        if security::path_of(&destination) == security::path_of(&self.page_url) {
            tracing::debug!("the destination is the page that would send the browser on to it, so it is dropped");
            return false;
        }
        self.redirect = Some(destination);
        self.closes_popup = false;
        self.opens = Mutex::new(None);
        self.destination = None;
        true
    }

    /// Forgets where the browser was going when an intercept sent it here (#270), as a login page does when the user
    /// leaves it. See [intercepts](crate::lifecycle#intercepts).
    pub fn clear_destination(&mut self) {
        self.session.lock().clear_destination();
    }

    /// Pushes `push` to the pages of `to` that have a connection open, on every server, once the event is handled (#13):
    /// a [`TopicOf`](crate::push::TopicOf) or a [`Topic`](crate::push::Topic), a [`SessionKey`](crate::SessionKey), such as this
    /// session's, [`PageContext::session_key`], or a [`PageKey`], such as this page's, [`page_key`](Self::page_key).
    /// Pushes to this page reach it too, besides the answer to this event, but those of
    /// [`push_to_others`](Self::push_to_others). A handler whose form refused its input
    /// pushes nothing, and neither does one that fails.
    ///
    /// ```
    /// # use bails::EventContext;
    /// # use bails::push::{Push, TopicOf};
    /// #[derive(serde::Serialize)]
    /// struct Added {
    ///     name: String,
    /// }
    ///
    /// const PEOPLE: TopicOf<Added> = TopicOf::new("people");
    ///
    /// # fn added(cx: &mut EventContext<'_>) -> bails::Result<()> {
    /// cx.push(PEOPLE, Push::new().fire_of(PEOPLE, &Added { name: "Bob".to_owned() })?);
    /// # Ok(())
    /// # }
    /// ```
    pub fn push(&mut self, to: impl Into<Audience>, push: Push) {
        self.pushes.push(Pushed::new(to.into(), push));
    }

    /// Pushes `push` as [`push`](Self::push) does, but not to the page the event is sent to (#1879), which shows already
    /// what it did, or is about to go to another.
    ///
    /// ```
    /// # use bails::EventContext;
    /// # use bails::push::{Push, TopicOf};
    /// const ROOM: TopicOf<()> = TopicOf::new("room");
    ///
    /// # fn left(cx: &mut EventContext<'_>) -> bails::Result<()> {
    /// cx.push_to_others(ROOM, Push::new().fire_of(ROOM, &())?);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// When the context is not of an event sent to a page, as in a test that makes one of its own.
    pub fn push_to_others(&mut self, to: impl Into<Audience>, push: Push) {
        let pushed = Pushed::new(to.into(), push).but(self.page_key());
        self.pushes.push(pushed);
    }

    /// Announces `payload` to the whole page (#185): the application's listeners, then every component of the page
    /// that listens for a `T`, as [`ComponentExt::on_announce`](crate::ComponentExt::on_announce) does, hears it once
    /// the handler is done, in the same request; [`announce_to`](Self::announce_to) with [`Reach::Page`]. The
    /// [module](crate::announce) says in which order, and what a listener can do.
    ///
    /// ```
    /// # use bails::EventContext;
    /// struct Saved {
    ///     id: u64,
    /// }
    ///
    /// # fn saved(cx: &mut EventContext<'_>) {
    /// cx.announce(Saved { id: 42 });
    /// # }
    /// ```
    pub fn announce<T: Send + Sync + 'static>(&mut self, payload: T) {
        self.announce_to(Reach::Page, payload);
    }

    /// Announces `payload` to the components `reach` names (#185): the page, the components around the one the
    /// context acts for, those inside it, or those at a path or that carry a handle. See [`announce`](Self::announce).
    pub fn announce_to<T: Send + Sync + 'static>(&mut self, reach: Reach, payload: T) {
        self.announcements.push(reach, payload, &self.path);
    }

    /// The key of the page the event is sent to (#13), for a background task that pushes to it later, such as the
    /// progress of the work the handler starts.
    ///
    /// # Panics
    ///
    /// When the context is not of an event sent to a page, as in a test that makes one of its own.
    pub fn page_key(&self) -> PageKey {
        let instance = self.instance.expect("the event is sent to a page");
        self.session.page_key(instance)
    }

    /// Whether the page the event is sent to has an open WebSocket, which brings it what is pushed to it (#1031),
    /// however the event itself came: an event sent by Ajax while the socket is open finds it too, also when the socket
    /// is open to another server of the application, which the page's client tells with the event (#1118). `false` for
    /// a page connected by server-sent events. The browser can claim a socket its page does not have, so it says where
    /// a push goes, never what the user may do.
    pub fn has_open_socket(&self) -> bool {
        match (self.hub, self.instance) {
            (Some(hub), Some(instance)) => self.said_socket || hub.has_socket(&self.session.page_key(instance)),
            _ => false,
        }
    }

    /// The full URL of `url` (#475), a path such as `url_of` and `url_of_resource` write, with the scheme, the host and
    /// the port the browsers reach the application at, [`AppBuilder::public_origin`](crate::AppBuilder::public_origin)
    /// or the request's: `https://example.com/files/countries.json`, as Wicket's `UrlRenderer.renderFullUrl`. A full
    /// URL already, or anything that is no path, is given as it is; so is a path when the request has no host.
    pub fn full_url(&self, url: &str) -> String {
        crate::origin::full_url(&self.parts.extensions, url)
    }

    /// The URL of resource `R` with `params` (#26), as [`App::url_of_resource`](crate::App::url_of_resource) gives it.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when `R` is not mounted or `params` do not fit its
    /// path.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.routes.url_of_resource::<R>(params)
    }

    /// The address to count the client's attempts by (#1874), for an [`AttemptLimit`](crate::sign_in::AttemptLimit) or
    /// a [`SignInLimit`](crate::sign_in::SignInLimit): the [`ClientAddress`](crate::app::ClientAddress), or the
    /// [`PeerAddress`](crate::app::PeerAddress), its proxy's, when the proxies do not say the client's for certain;
    /// `None` when the server gives neither.
    pub fn counted_address(&self) -> Option<std::net::IpAddr> {
        self.extension::<crate::app::ClientAddress>()
            .map(|client| client.0)
            .or_else(|| self.extension::<crate::app::PeerAddress>().map(|peer| peer.0.ip()))
    }

    /// A value the application put into the request's extensions, such as a database pool added with a `tower`
    /// layer; `None` when there is none of type `T`.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'r T> {
        self.parts.extensions.get::<T>()
    }

    /// What a page's [`load`](DataPage::load) can see of this request, the same request: its headers and extensions,
    /// its language and its session. For a [`DataProvider`](crate::data::DataProvider) that finds the row an event is
    /// about (#62).
    pub fn page_context(&self) -> PageContext<'_> {
        PageContext::of(self.parts, self.session, (&self.language, &self.locale))
            .with_routes(self.routes)
            .with_texts(self.texts, None)
            .of_page(self.instance)
    }

    /// The value of type `T` the nearest component around the one the event is sent to gives, or that component itself
    /// gives, in [`Component::provide`](crate::Component::provide) (#230): what it read while it rendered, as the
    /// event came. `None` when none does. While a form's button runs its handler, or a form inside the submitted one
    /// runs its, the values given around the button, or that form; while a listener hears an announcement (#185),
    /// around the listener. See the [`given`](crate::given#in-handlers) module.
    ///
    /// ```
    /// use bails::{EventContext, Link};
    ///
    /// /// The unit the lengths inside a component are shown in, which it gives them.
    /// struct Unit(&'static str);
    ///
    /// struct Board {
    ///     added: Vec<String>,
    /// }
    ///
    /// // A link that adds a length in the unit the components around it give, in metres without one.
    /// let add = Link::new(|board: &mut Board, cx: &mut EventContext<'_>| {
    ///     let unit = cx.given::<Unit>().map_or("m", |unit| unit.0);
    ///     board.added.push(format!("1 {unit}"));
    /// });
    /// # let _ = add;
    /// ```
    pub fn given<T: std::any::Any>(&self) -> Option<&T> {
        given::nearest(&self.given)
    }

    /// Where the dispatch keeps the values the components on its way down give (#230).
    pub(crate) fn given_mut(&mut self) -> &mut Gifts {
        &mut self.given
    }

    /// The values given around the component the context acts for, for a form to keep those of its parts (#230).
    pub(crate) fn gifts(&self) -> &Gifts {
        &self.given
    }

    /// The templates the component sits in, which the dispatch finds on its way down.
    pub(crate) fn scope_mut(&mut self) -> &mut Scope {
        &mut self.scope
    }

    /// The templates the component sits in.
    pub(crate) fn scope(&self) -> &Scope {
        &self.scope
    }

    /// Acts for the component at `path`, which sits in the templates of `scope`, such as a form's field or button
    /// (#9), and, when `given` is some, is given those values (#230); gives back what the context acted for before, for
    /// [`leave`](Self::leave).
    pub(crate) fn enter(&mut self, path: ComponentPath, scope: Scope, given: Option<Gifts>) -> Entered {
        Entered {
            path: std::mem::replace(&mut self.path, path),
            scope: std::mem::replace(&mut self.scope, scope),
            given: given.map(|given| std::mem::replace(&mut self.given, given)),
        }
    }

    /// Acts again for the component [`enter`](Self::enter) gave back.
    pub(crate) fn leave(&mut self, entered: Entered) {
        self.path = entered.path;
        self.scope = entered.scope;
        if let Some(given) = entered.given {
            self.given = given;
        }
    }

    /// Acts for the listener at `path` (#185), which sits in the templates of `scope` and, when `form` is some, in a
    /// form at that depth, the outermost, and is given `given` (#230); gives back what the context acted for before,
    /// for [`act_again`](Self::act_again).
    pub(crate) fn act_for(&mut self, path: ComponentPath, scope: Scope, form: Option<usize>, given: Gifts) -> Acting {
        Acting {
            path: std::mem::replace(&mut self.path, path),
            scope: std::mem::replace(&mut self.scope, scope),
            form: std::mem::replace(&mut self.form, form),
            given: std::mem::replace(&mut self.given, given),
        }
    }

    /// Acts again for the component [`act_for`](Self::act_for) gave back.
    pub(crate) fn act_again(&mut self, acting: Acting) {
        self.path = acting.path;
        self.scope = acting.scope;
        self.form = acting.form;
        self.given = acting.given;
    }

    /// What the handler and the listeners announced (#185).
    pub(crate) fn announcements(&mut self) -> &mut Announcements {
        &mut self.announcements
    }

    /// A form refused its input: the state goes back to what it was before the event, and the form's fields keep
    /// `input`, the values they were sent, by their paths (#9).
    pub(crate) fn reject(&mut self, input: Vec<(ComponentPath, Vec<String>)>) {
        self.rejected = true;
        self.feedback.set_input(input);
    }

    /// Whether a form refused its input, so the state must go back to what it was before the event.
    pub(crate) fn is_rejected(&self) -> bool {
        self.rejected
    }

    /// Whether the handler kept the page, and sent the browser nowhere else: so far, its Ajax answer updates
    /// components.
    pub(crate) fn updates_components(&self) -> bool {
        self.keep && self.redirect.is_none()
    }

    /// Whether a message waits for the component that carries a handle (#1844).
    pub(crate) fn has_messages_by_handle(&self) -> bool {
        !self.messages_by_handle.is_empty()
    }

    /// Gives each message for a handle the path `find` finds of it (#1844).
    pub(crate) fn place_messages(&mut self, find: impl Fn(&Sought) -> Result<ComponentPath>) -> Result<()> {
        for (at, sought) in std::mem::take(&mut self.messages_by_handle) {
            self.feedback.move_message(at, find(&sought)?);
        }
        Ok(())
    }

    /// The messages added and the input kept, which the page shows next.
    pub(crate) fn take_feedback(&mut self) -> Feedback {
        std::mem::take(&mut self.feedback)
    }

    /// Why the event failed, when a handler said it did (#186).
    pub(crate) fn take_failure(&mut self) -> Option<crate::Error> {
        self.failure.take()
    }

    /// Where [`redirect`](Self::redirect) sends the browser, if it was called.
    pub(crate) fn take_redirect(&mut self) -> Option<String> {
        self.redirect.take()
    }

    /// Whether [`close_popup`](Self::close_popup) was the last to send the browser away.
    pub(crate) fn closes_popup(&self) -> bool {
        self.closes_popup
    }

    /// The page [`redirect_with_state`](Self::redirect_with_state) opens, if it was the last to send the browser away.
    pub(crate) fn take_opens(&mut self) -> Option<Box<dyn Opens>> {
        std::mem::take(&mut self.opens)
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the browser was going, which the session remembers once the handler's [`intercept`](Self::intercept)
    /// sends it on (#270).
    pub(crate) fn take_destination(&mut self) -> Option<String> {
        self.destination.take()
    }

    /// The calls the components' presence hooks made (#766): the Ajax answer makes them when it keeps the page.
    pub(crate) fn hooks_called(&mut self, calls: Vec<Call>) {
        self.calls.extend(calls.into_iter().map(|call| (call, false)));
    }

    /// Adds what was queued through [`current::target`](crate::current::target) (#781), after what the handler asked.
    pub(crate) fn targeted(&mut self, queued: crate::current::Queued) {
        for component in queued.updates {
            self.add_named(component);
        }
        for call in queued.calls {
            self.call(call.name, call.args);
        }
        if let Some(component) = queued.focus {
            self.focus_named(component);
        }
    }

    /// What the Ajax answer is to hold, when the handler keeps the page.
    pub(crate) fn take_requested(&mut self) -> Option<Requested> {
        self.keep.then(|| Requested {
            updates: std::mem::take(&mut self.updates),
            by_handle: std::mem::take(&mut self.by_handle),
            visits: std::mem::take(&mut self.visits),
            for_messages: std::mem::take(&mut self.for_messages),
            places: std::mem::take(&mut self.places),
            removals: std::mem::take(&mut self.removals),
            focus: self.focus.take(),
            prepended: std::mem::take(&mut self.prepended),
            calls: std::mem::take(&mut self.calls)
                .into_iter()
                .map(|(call, _)| call)
                .collect(),
        })
    }

    /// How the handler asked the Ajax answer to be compressed (#768).
    pub(crate) fn compression_asked(&self) -> Option<crate::Compression> {
        self.compression
    }

    /// The download the handler ordered (#179).
    pub(crate) fn take_download(&mut self) -> Option<Ordered> {
        self.download.take()
    }

    /// What the handler pushed, which goes once the event is handled (#13).
    pub(crate) fn take_pushes(&mut self) -> Vec<Pushed> {
        std::mem::take(&mut self.pushes)
    }

    /// The calls that follow the browser to the next page it shows, which the session keeps when the answer does not
    /// make them (#63).
    pub(crate) fn kept_calls(&self) -> Vec<Call> {
        self.calls
            .iter()
            .filter(|(_, kept)| *kept)
            .map(|(call, _)| call.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_keep_their_order_and_repeated_names() {
        let params: Params = [("tag", "a"), ("name", "Ana"), ("tag", "b")].into_iter().collect();

        assert_eq!(params.get("name"), Some("Ana"));
        assert_eq!(params.get("tag"), Some("a"));
        assert_eq!(params.get_all("tag").collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(params.get("missing"), None);
        assert_eq!(params.len(), 3);
    }

    #[test]
    fn an_event_has_a_name_and_the_params() {
        let mut params = Params::new();
        params.push("name", "Ana");
        let event = Event::new("submit", params);

        assert_eq!(event.name(), "submit");
        assert_eq!(event.params().get("name"), Some("Ana"));
    }
}
