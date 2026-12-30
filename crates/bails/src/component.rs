//! Components and the per-request tree (#3), rendered from the templates of #2.
//!
//! A page's tree is built from its state for one request ([`Page::build`](crate::Page::build)) and dropped after it.
//! A component holds no reference to the state and no pointer to its parent: it reads the state through models and
//! lenses (#4) when it renders, and its handler changes the state when an event comes. Its
//! [`ComponentPath`] is known while the tree is walked: in [`RenderContext::path`] while rendering, and in
//! [`EventContext::path`](crate::EventContext::path) while handling an event.
//!
//! Each component renders into the [`Markup`] of its `bails:id` in a template: its element, as the template wrote it,
//! and what the element holds. So a component can also be rendered alone, for an Ajax update (#10): the walk that
//! finds it by path ([`Component::child`]) also finds its markup, the templates it sits in, for its texts (#11), and
//! whether a component around it is disabled.
//!
//! A component that writes an element of its own gives it an `id` where one is needed (#140): the template's, when it
//! wrote one, else the [markup id](ComponentPath::markup_id) of its path, on the components that
//! [have one](Component::has_markup_id), forms and fields, and those whose render asks for it. So Ajax can update
//! them, and the elements of the others carry no id.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::ready;
use std::sync::{Mutex, PoisonError};

use bails_template::html::Syntax;
use bails_template::template::CAPTION_TYPES;

use crate::ajax::{
    AJAX_ATTRIBUTE, AjaxAttributes, EVENT_ATTRIBUTE_PREFIX, FREQUENT_THROTTLE, LISTENS_ATTRIBUTE, Throttle,
    is_frequent, is_heard_by_name,
};
use crate::app::document::Outside;
use crate::app::panics;
use crate::app::routes::{Route, Routes};
use crate::class_rules::ClassRules;
use crate::code_urls::runs_code;
use crate::form::{Feedback, FeedbackPanel, FormLimits, FormPart, FormRules, MessageText, PagePanels, no_panel_shows};
use crate::given::{self, Gifts, Given};
use crate::handle::Address;
use crate::html::{escape, escape_owned};
use crate::html_attributes::{self, HtmlAttributes};
use crate::lifecycle::{ComponentInfo, ComponentListener, ComponentTag, Named, tell_components};
pub use crate::markup::Markup;
use crate::markup::{
    Control, Element, ElementKind, Enclosure, HeadPart, HeadPlace, LabelFor, Message, MessageAttribute, Node,
    PageAttribute, StaticElement, TemplateInfo,
};
use crate::push::Topic;
use crate::recording::Recording;
use crate::text::Scope;
use crate::{
    AjaxAttributesContext, AjaxRequestListener, Announcement, Answer, Args, BoxFuture, ComponentPath, DataPage, Error,
    ErrorKind, Event, EventContext, Handle, Head, HeadItem, HtmlWriter, Language, Mode, PageContext, Params, Resource,
    ResourceBody, ResourceContext, Result, Texts, TrustedHtml,
};

/// A piece of a page that renders HTML and may answer events.
///
/// `S` is the state of the page the component belongs to (#5). Only [`render`](Self::render) has no default: a leaf
/// without events implements just that. Components with children implement [`child`](Self::child) and
/// [`for_each_child`](Self::for_each_child), so the tree can be walked by path (events, Ajax updates) and as a whole
/// (forms, feedback).
pub trait Component<S>: Send + Sync {
    /// Writes the component's HTML into `cx`: the element of its `markup`, with the changes of its attribute
    /// behaviors, and its body.
    ///
    /// Parents call it through [`RenderContext::render_child`], which keeps the path and skips invisible components.
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()>;

    /// Whether the component is shown. An invisible component renders nothing (or a placeholder, see
    /// [`placeholder`](Self::placeholder)), and neither it nor its children get events.
    fn is_visible(&self, state: &S) -> bool {
        let _ = state;
        true
    }

    /// Whether the component takes events. A disabled component still renders, marked as disabled, but neither it
    /// nor its children get events.
    fn is_enabled(&self, state: &S) -> bool {
        let _ = state;
        true
    }

    /// Whether the component, a field, must be filled now by a rule of the state, besides its own `required()`
    /// (#1155): see [`ComponentExt::required_when`](crate::ComponentExt::required_when).
    fn is_required(&self, state: &S) -> bool {
        let _ = state;
        false
    }

    /// What names the component, a field, in its messages and in an empty `bails:for`, besides its text `label` (#1382):
    /// see [`ComponentExt::label`](crate::ComponentExt::label).
    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        let _ = state;
        None
    }

    /// What the component's `event` submits a form with (#1154): see
    /// [`ComponentExt::submit_on`](crate::ComponentExt::submit_on). `None`, the default, when it submits none.
    fn form_submitter(&self, event: &str) -> Option<crate::form::FormSubmitter<'_, S>> {
        let _ = event;
        None
    }

    /// The configure step (#765), once per component per request tree, after `is_visible` and `is_enabled`.
    fn configure(&self, state: &S, configure: &mut crate::configure::Configure) {
        let _ = (state, configure);
    }

    /// Declares what it loads for the request, before the render, when it will render (#769).
    fn loaders(&self, state: &S, loads: &mut crate::load::Loads<'_>) {
        let _ = (state, loads);
    }

    /// Whether it has [`presence`](Self::presence) hooks (#766): only such components are tracked from version to
    /// version, so a list of many rows that hear nothing costs nothing. A component that overrides `presence` says
    /// `true`.
    fn hears_presence(&self) -> bool {
        false
    }

    /// The rows it renders itself whose presence it hears, keyed by their ids (#782): see
    /// [`RowPresence`](crate::hooks::RowPresence). Such a component also [hears its presence](Self::hears_presence).
    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<S>> {
        None
    }

    /// Whether no component of this type, nor one below it, ever hears its presence or its rows', whatever the state
    /// (#842): what a list asks of the type of its rows, whose rows it then need not build to ask them.
    ///
    /// The default, `false`, does not know. The components of Bails that hear nothing say `true`, as do a template's
    /// structs whose components all do, a [`Container`](crate::Container) and a [`ListView`](crate::ListView) whose
    /// children do, and a [`Decorated`](crate::Decorated) without presence hooks around one that does. A type that says
    /// `true` never hears, or its hooks are missed.
    fn deaf() -> bool
    where
        Self: Sized,
    {
        false
    }

    /// Whether neither this component nor one below it hears its presence or its rows' (#842): the walks that find the
    /// components that hear their presence then skip it, and build nothing below it, as a list's rows. The default,
    /// `false`, walks it; a component that answers `true` never hears, nor do those below it.
    fn is_deaf(&self) -> bool {
        false
    }

    /// Whether no component of this type, nor one below it, ever declares [`loaders`](Self::loaders), whatever the
    /// state (#1655): what a list asks of the type of its rows, as [`deaf`](Self::deaf).
    ///
    /// The default, `false`, does not know. A type that says `true` never declares any, or what it declares is not
    /// loaded.
    fn loadless() -> bool
    where
        Self: Sized,
    {
        false
    }

    /// Whether neither this component nor one below it declares [`loaders`](Self::loaders) (#1655): the walk that asks
    /// for them before the render then skips it, and builds nothing below it, as a list's rows. The default, `false`,
    /// walks it.
    fn is_loadless(&self) -> bool {
        false
    }

    /// Whether no component of this type, nor one below it, ever [carries](Self::carries) a [`Handle`], whatever the
    /// state (#1747): what a list asks of the type of its rows, as [`deaf`](Self::deaf).
    ///
    /// The default, `false`, does not know. A type that says `true` never carries any, or it is not found by them.
    fn handleless() -> bool
    where
        Self: Sized,
    {
        false
    }

    /// Whether neither this component nor one below it [carries](Self::carries) a [`Handle`] (#1747): the walks that
    /// find the components that carry one then skip it, and build nothing below it, as a list's rows. The default,
    /// `false`, walks it.
    fn is_handleless(&self) -> bool {
        false
    }

    /// The component was initialized, removed or readded (#766): see [`hooks`](crate::hooks).
    fn presence(&self, state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        let _ = (state, presence, cx);
    }

    /// Runs before and after the component renders, while it is visible (#766).
    fn rendering(&self, state: &S, stage: crate::hooks::Stage, cx: &mut RenderContext<'_>) {
        let _ = (state, stage, cx);
    }

    /// Whether the component, while invisible, renders a placeholder with its id, so an Ajax update can show it later
    /// (#10).
    fn placeholder(&self) -> bool {
        false
    }

    /// Whether the component is a [lazy panel](crate::LazyPanel), whose unloaded fields a submit leaves alone (#779).
    fn is_lazy(&self) -> bool {
        false
    }

    /// Whether the component's element carries its markup id, `id="bails-<path>"`, so an Ajax answer can update it, the
    /// client can focus it, or another element can point at it (#140): one that renders a
    /// [placeholder](Self::placeholder), the default, or one declared with
    /// [`with_markup_id`](crate::ComponentExt::with_markup_id). Forms and fields, and a component whose render asks for
    /// its [markup id](RenderContext::markup_id) before it writes its tag, carry it too, and the elements of the
    /// others carry none: a page writes only the ids it needs. Components that wrap another, as
    /// [`Decorated`](crate::Decorated) does, give what the wrapped one gives, or more.
    fn has_markup_id(&self) -> bool {
        self.placeholder()
    }

    /// Whether the component carries `handle` (#1373): see [`ComponentExt::handle`](crate::ComponentExt::handle).
    /// Components that wrap another give what the wrapped one gives, or more.
    fn carries(&self, handle: crate::Handle) -> bool {
        let _ = handle;
        false
    }

    /// How many timers the component's element may have (#1442), whether they run or not: the timers added to the
    /// component are numbered after them, as their [events](crate::ajax::timer_event) are. Components that wrap another
    /// give what the wrapped one gives, or more.
    fn timers(&self) -> usize {
        0
    }

    /// The id a `bails:for` that names the component writes (#316), and that an Ajax answer which focuses it names
    /// (#1843), `id` being that of its element: `id` itself by default; that of the control, for a component that draws one inside its element. Components that wrap another
    /// give what the wrapped one gives.
    fn control_id(&self, id: String) -> String {
        id
    }

    /// The child with the given `bails:id` (or list key), with the markup it renders into, or `None` when there is
    /// no such child. `markup` is this component's own.
    ///
    /// A child may be built for the call, such as a list's row, so it comes by value or by reference. It does not
    /// borrow the state, so a handler can change the state while the child is held.
    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let _ = (markup, state, id);
        None
    }

    /// The children with the given ids, each of which comes once, in their order: what [`child`](Self::child) gives for
    /// each, as the default asks it. A list finds them all in one pass over its items, and a component that hands
    /// `child` on to another one hands this on too, so that an answer that updates many rows does not walk the list
    /// once per row (#1012).
    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        each_found(ids, &mut |id| self.child(markup, state, id))
    }

    /// Calls `visit` with each child and its id, in the order of the markup, and stops at the first error.
    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let _ = (markup, state, visit);
        Ok(())
    }

    /// Calls `visit` with each child it holds back while it is closed, as a dialog, which
    /// [`for_each_child`](Self::for_each_child) leaves out (#1714): a handler that updates one of them by its
    /// [`Handle`] is told from one whose handle nothing carries. Components that wrap another give what
    /// the wrapped one gives. The default gives none.
    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let _ = (markup, state, visit);
        Ok(())
    }

    /// The ids its children can have, those a state leaves out or a closed dialog holds back too, or `None`, the
    /// default, when the component does not know: a list, whose rows have the keys the state gives, or a boxed
    /// component, which may be another one in another state. `bails-test` reads it to tell a component the page does
    /// not show from one it cannot have (#1737). A component that holds [`Children`] gives [`child_ids_of`] its markup,
    /// one without any gives an empty list, and components that wrap another give what the wrapped one gives.
    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        let _ = markup;
        None
    }

    /// Handles an event sent to this component: a link's click (#3, #6), a form's submit (#9), an Ajax behavior's
    /// event (#10). The handler may change the state; `cx` holds what it can do besides.
    ///
    /// The caller has checked that the component and its ancestors are visible and enabled. The default answers
    /// that the component takes no events.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let _ = (state, cx);
        Box::pin(ready(Err(no_such_event(event))))
    }

    /// Lets the component hear an announcement another component made (#185, [`announce`](crate::announce)): it calls
    /// [`Announcement::hear`] once for each type of payload it listens for, with the handler that runs when the
    /// payload is of that type. The default hears nothing; [`ComponentExt::on_announce`](crate::ComponentExt::on_announce)
    /// adds a listener to any component.
    ///
    /// Bails calls it for each component the announcement may reach, also only to ask whether the component hears it,
    /// when the handlers do not run; it has checked that the component and those around it are visible and enabled.
    /// A component that holds another one at its own path, as [`Decorated`](crate::Decorated) does, lets that one
    /// hear too; one that holds others leaves theirs to them, since each is asked in turn.
    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        let _ = announcement;
    }

    /// Answers a request for this component's resource `name` (#27): a data table's rows, an auto-complete's choices,
    /// an infinite list's next items, an upload, an export's download. It comes to the URL that
    /// [`RenderContext::resource_url`] writes, the page's URL with the version of its state and the component's path:
    /// `/customers/42?s=7f3a.4&r=orders.rows`. `params` are the request's: its query's, then its form body's. It gives
    /// the same answers as a mounted [`Resource`]: bytes, JSON, a download.
    ///
    /// By `GET` it reads the state and changes nothing: what it changes is not kept. By `POST`, as an upload, it may
    /// change the state, which is stored as the page's next version. The caller has checked that the component and
    /// its ancestors are visible and enabled, that the request brings the page's session, and, for a `POST`, that it
    /// comes from the page's own site with the session's request token. The default answers that the component has no
    /// such resource; [`ComponentExt::with_resource`](crate::ComponentExt::with_resource) adds one to any component.
    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        let _ = (params, state, cx);
        Box::pin(ready(Err(no_such_resource(name))))
    }

    /// How this component's resource `name` takes the body of a `POST` (#178): whole, up to the application's
    /// [body limit](crate::AppBuilder::body_limit), by default; or [streamed](ResourceBody::streamed), with a limit of
    /// its own, for an upload, which [`on_resource`](Self::on_resource) takes with
    /// [`ResourceContext::body_stream`]. See [`request_body`](crate::request_body).
    ///
    /// Asked once the request was checked, as `on_resource` says: the body is read, or its stream opened, only then.
    /// A streamed body needs a request that brings the session's request token in the
    /// [`Bails-Token`](crate::resource::TOKEN_HEADER) header and the page's state in the query, as the URL
    /// [`RenderContext::resource_url`] writes has it; else it is refused. A component that holds others at its own path,
    /// as [`Decorated`](crate::Decorated) does, asks them for the names it does not answer itself.
    fn resource_body(&self, name: &str) -> ResourceBody {
        let _ = name;
        ResourceBody::whole()
    }

    /// Asks `head` for the scripts and style sheets the component needs in the page's `<head>` (#60): an ES module
    /// with [`Head::script`], a style sheet with [`Head::style`], each by its URL. Called for each component the page
    /// renders, and for each one an Ajax answer renders (#10), whose answer brings them; a hidden component brings
    /// nothing. The page has each URL once, however many components ask for it. The default asks for nothing.
    ///
    /// A component that wraps another, as [`Decorated`](crate::Decorated) does, asks for what the wrapped one asks
    /// for; one that holds others leaves theirs to them, since each is asked as it renders.
    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        let _ = (state, head);
        Ok(())
    }

    /// What the component is to a form (#9): a form, a field it reads, or a button that submits it. `None`, the
    /// default, for the rest.
    ///
    /// A `submit` sent to a form is processed by Bails: it walks the form's visible and enabled children, and asks
    /// this of each; see the [`form`](crate::form) module. When the form took the input, the event goes on to the
    /// form's [`on_event`](Self::on_event), where an Ajax behavior for `submit` answers it. Components that wrap
    /// another, as [`Decorated`](crate::Decorated) does, give what the wrapped one gives.
    fn form_part(&self) -> Option<FormPart<'_, S>> {
        None
    }

    /// The [`FeedbackPanel`] the component is, which a [fenced](FeedbackPanel::fenced) one around it leaves its messages
    /// to (#949). `None`, the default, for the rest. Components that wrap another, as [`Decorated`](crate::Decorated)
    /// does, give what the wrapped one gives.
    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        None
    }

    /// The name of the component's type, which a [`ComponentListener`] reads
    /// (#181): `std::any::type_name` of it, the default. Components that wrap another, as
    /// [`Decorated`](crate::Decorated) does, give the wrapped one's.
    fn type_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    /// Gives values to the component and to the components inside it, which read them with
    /// [`RenderContext::given`] while they render (#287), and with [`EventContext::given`](crate::EventContext::given)
    /// and [`ResourceContext::given`](crate::ResourceContext::given) in their handlers (#230): each of a type of its
    /// own, `given.give(Unit("cm"))`. See the [`given`] module. The default gives nothing.
    ///
    /// It is asked before the component renders, when it is visible, and by an Ajax update (#10) of a component inside
    /// it, on the way down to it, once, from the page's root down; what it gives holds until the component has
    /// rendered. It is asked so too on the way down to the component an event or a request is sent to, itself or one
    /// inside it, never when the component is hidden or disabled. So it must be pure: what it gives comes from `state`
    /// alone, and it changes nothing, as it runs whenever a render or a request goes through the component. The values
    /// live for one render, or one event, and are never stored.
    ///
    /// A component that wraps another, as [`Decorated`](crate::Decorated) does, gives what the wrapped one gives.
    fn provide(&self, state: &S, given: &mut Given<'_>) {
        let _ = (state, given);
    }
}

pub(crate) fn no_such_event(event: &Event) -> Error {
    Error::new(
        ErrorKind::NotFound,
        format!("the component takes no `{}` events", event.name()),
    )
}

pub(crate) fn no_such_resource(name: &str) -> Error {
    Error::new(ErrorKind::NotFound, format!("the component has no resource `{name}`"))
}

/// The components that fill the nested `bails:id`s of an element, found by id.
///
/// The `#[template]` macro (#2) writes a struct for each element with nested ids, with one field per id, and
/// implements this trait for it. Components whose element holds others, such as [`Container`](crate::Container),
/// take such a struct.
pub trait Children<S>: Send + Sync {
    /// The component for the nested `bails:id` `id`.
    fn get(&self, id: &str) -> Option<&dyn Component<S>>;

    /// Whether this is the struct of a template or a fragment, which renders its own markup alone (#1850), which the
    /// `#[template]` macro tells.
    #[doc(hidden)]
    fn is_template(&self) -> bool {
        false
    }

    /// Whether all its components are of [deaf](Component::deaf) types (#842), which the `#[template]` macro tells.
    /// The default, `false`, does not know.
    fn all_deaf() -> bool
    where
        Self: Sized,
    {
        false
    }

    /// Whether each of its components [is deaf](Component::is_deaf), whatever their types (#1655), which the
    /// `#[template]` macro tells too: a data table knows it only of itself. The default asks their types alone.
    fn are_deaf(&self) -> bool
    where
        Self: Sized,
    {
        Self::all_deaf()
    }

    /// Whether all its components are of [loadless](Component::loadless) types (#1655), which the `#[template]` macro
    /// tells. The default, `false`, does not know.
    fn all_loadless() -> bool
    where
        Self: Sized,
    {
        false
    }

    /// Whether all its components are of [handleless](Component::handleless) types (#1747), which the `#[template]`
    /// macro tells. The default, `false`, does not know.
    fn all_handleless() -> bool
    where
        Self: Sized,
    {
        false
    }
}

/// What `find` gives for each of `ids`: compiled once for a state, not for each component that has
/// [`find_children`](Component::find_children) by default (#1256).
fn each_found<'a, S>(ids: &[&str], find: &mut dyn FnMut(&str) -> Option<Child<'a, S>>) -> Vec<Option<Child<'a, S>>> {
    ids.iter().map(|id| find(id)).collect()
}

/// No children, for elements without nested ids.
impl<S> Children<S> for () {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        let _ = id;
        None
    }

    fn all_deaf() -> bool {
        true
    }

    fn all_loadless() -> bool {
        true
    }

    fn all_handleless() -> bool {
        true
    }
}

/// The components that fill the nested `bails:id`s of an element, each as a `T`, with its id: what a component asks
/// for that needs more of its children than [`Children`] gives, a `&dyn Component`. The data table of Advanced
/// Widgets asks for its columns as columns, to know the keys they sort the rows by (#151).
///
/// The `#[template]` macro (#2) implements it, besides [`Children`], for the struct it writes for each element with
/// nested ids, for every `T` that each of its fields borrows as ([`Borrow`](std::borrow::Borrow)), its own type first
/// of all: a struct whose fields are all `Column<R>`s gives them as `Column<R>`s, and one whose fields are of
/// different types gives them as no type of theirs. It does not for a template's own struct.
///
/// ```
/// use bails::{EachChild, template};
///
/// // <form bails:id="form"><input bails:id="name">
/// //   <bails:container bails:id="buttons"><button bails:id="save">Save</button></bails:container></form>
/// #[template("tests/templates/form.html")]
/// struct FormView;
///
/// let form = form_view::Form {
///     name: "Ana".to_owned(),
///     buttons: "Save".to_owned(),
/// };
/// let mut children = Vec::new();
/// EachChild::<str>::each_child(&form, &mut |id, child| children.push((id, child.to_owned())));
/// assert_eq!(children, [("name", "Ana".to_owned()), ("buttons", "Save".to_owned())]);
/// ```
///
/// A struct whose fields are of different types gives them as none of their types:
///
/// ```compile_fail
/// # use bails::{EachChild, template};
/// # #[template("tests/templates/form.html")]
/// # struct FormView;
/// let form = form_view::Form {
///     name: "Ana".to_owned(),
///     buttons: 7,
/// };
/// EachChild::<String>::each_child(&form, &mut |_, _| {});
/// ```
///
/// And a template's own struct does not visit its children:
///
/// ```compile_fail
/// # use bails::{EachChild, template};
/// # #[template("tests/templates/form.html")]
/// # struct FormView;
/// let view = FormView { form: "Ana".to_owned() };
/// EachChild::<String>::each_child(&view, &mut |_, _| {});
/// ```
pub trait EachChild<T: ?Sized> {
    /// Calls `visit` with the id and the component of each nested `bails:id`, in the order of the markup.
    fn each_child<'a>(&'a self, visit: &mut dyn FnMut(&'static str, &'a T));
}

/// No children, for elements without nested ids.
impl<T: ?Sized> EachChild<T> for () {
    fn each_child<'a>(&'a self, visit: &mut dyn FnMut(&'static str, &'a T)) {
        let _ = visit;
    }
}

/// A component whose element holds other components, and the type of the struct that holds them.
///
/// The code the `#[template]` macro writes asks for it where an element has nested ids, so a component that would
/// not render them, such as a label, does not compile there.
///
/// A function that returns `impl Component<S>` hides it, so its component goes into no such element: it returns
/// `impl Component<S> + WithChildren<Children: ChildrenOf<…>>`, with the element's struct in [`ChildrenOf`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not say that it renders the components inside its element",
    label = "goes at an element with nested `bails:id`s, but does not say that it renders them",
    note = "a function that returns `impl Component<S>` hides them: have it return \
            `impl Component<S> + WithChildren<Children: ChildrenOf<…>>`, with the struct of the element"
)]
pub trait WithChildren {
    /// The struct of the children, written by the `#[template]` macro.
    type Children;
}

/// The struct the `#[template]` macro wrote for an element with nested ids, whatever the types of its components are
/// (#1852): `page_view::Rooms<…>` is `ChildrenOf<page_view::Rooms>`. The macro asks for it where an element has nested
/// ids, so a function gives back a part of a page without spelling out the type of each component in it, however deep
/// they are nested. The components inside an element, as those of a list's row, are `impl Children<S> + ChildrenOf<…>`;
/// a component with its nested ones, as a form or a dialog, is
/// `impl Component<S> + WithChildren<Children: ChildrenOf<…>>`.
///
/// ```
/// use bails::{
///     Button, Children, ChildrenOf, Component, Container, Form, TextField, WithChildren, lens, template,
/// };
///
/// # #[derive(Default)]
/// struct Person {
///     name: String,
/// }
///
/// // <form bails:id="form"><input bails:id="name">
/// //   <bails:container bails:id="buttons"><button bails:id="save">Save</button></bails:container></form>
/// #[template("tests/templates/form.html")]
/// struct FormView;
///
/// fn buttons() -> impl Children<Person> + ChildrenOf<form_view::form::Buttons> {
///     form_view::form::Buttons {
///         save: Button::new(|_: &mut Person, _| {}),
///     }
/// }
///
/// fn form() -> impl Component<Person> + WithChildren<Children: ChildrenOf<form_view::Form>> {
///     Form::new(form_view::Form {
///         name: TextField::new(lens!(Person => name)),
///         buttons: Container::new(buttons()),
///     })
/// }
///
/// fn page() -> Box<dyn Component<Person>> {
///     Box::new(FormView { form: form() })
/// }
/// # page();
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not the struct of the components inside that element",
    label = "not `{T}`, the struct of that element",
    note = "a function that gives them back says so in its type: `impl Children<S> + ChildrenOf<{T}>`, or \
            `impl Component<S> + WithChildren<Children: ChildrenOf<{T}>>` for the component of the element"
)]
pub trait ChildrenOf<T> {}

/// A struct written by the `#[template]` macro for a template file: it renders the template, filling its ids with its
/// fields. Used as a component, it is a page's root or a panel: placed at an element of another template, it renders
/// its template inside that element.
///
/// The macro writes one for each `<bails:fragment>` of the file too (#157), which renders the fragment's markup inside
/// the element it is placed at, as a panel renders its template.
pub trait Template {
    /// The template, or the fragment.
    fn markup() -> &'static Markup;
}

/// A struct written by the `#[template]` macro for a template file with a `<bails:border>` (#943): it is no component
/// alone, but what a [`Border`](crate::Border) renders around the markup written inside its element.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not the struct of a border",
    label = "not a border's struct",
    note = "a `Border` takes the struct `#[template]` writes for a file that holds a `<bails:border>` with a \
            `<bails:body/>`"
)]
pub trait BorderTemplate {
    /// The border.
    fn markup() -> &'static Markup;
}

impl<S, T> Component<S> for T
where
    T: Template + Children<S>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        render_template(self, T::markup(), markup, state, cx)
    }

    fn deaf() -> bool {
        <T as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <T as Children<S>>::are_deaf(self)
    }

    fn loadless() -> bool {
        <T as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <T as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <T as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <T as Children<S>>::all_handleless()
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(T::markup(), self, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(T::markup(), self, visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(T::markup())
    }
}

/// Renders `children`, whose template's root is `root`, into the element of `markup`.
fn render_template<S>(
    children: &dyn Children<S>,
    root: &'static Markup,
    markup: &Markup,
    state: &S,
    cx: &mut RenderContext<'_>,
) -> Result<()> {
    if !markup.has_body() {
        let name = markup.element().map_or("", |element| element.name());
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "a panel needs an element with a body, but <{name}> at {} has none",
                markup.location()
            ),
        ));
    }
    // In development, the template as its files are now (#255).
    let template = cx.template_root(root)?;
    cx.open_tag(markup);
    cx.render_body(template, children, state)?;
    cx.close_tag(markup);
    Ok(())
}

/// A template's component in a variation (#245): it renders its template's form named in it,
/// `card.variation-compact.html`, and the components inside it render their own templates' forms named in it, but for
/// one in a variation of its own and those inside that one (#452).
pub struct Varied<T> {
    variation: crate::Variation,
    inner: T,
}

impl<T> Varied<T> {
    /// `inner` in `variation`.
    pub fn new(variation: crate::Variation, inner: T) -> Self {
        Self { variation, inner }
    }

    /// Its variation.
    pub fn variation(&self) -> &crate::Variation {
        &self.variation
    }

    /// The component in it.
    pub fn inner(&self) -> &T {
        &self.inner
    }
}

impl<S, T> Component<S> for Varied<T>
where
    T: Template + Children<S> + Component<S>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let _chosen = crate::markup::varying(&self.variation);
        render_template(&self.inner, T::markup(), markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.inner.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.inner.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.inner.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        self.inner.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<crate::form::FormSubmitter<'_, S>> {
        self.inner.form_submitter(event)
    }

    fn configure(&self, state: &S, configure: &mut crate::configure::Configure) {
        self.inner.configure(state, configure);
    }

    fn loaders(&self, state: &S, loads: &mut crate::load::Loads<'_>) {
        self.inner.loaders(state, loads);
    }

    fn hears_presence(&self) -> bool {
        self.inner.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<S>> {
        self.inner.row_presence()
    }

    fn deaf() -> bool {
        <T as Component<S>>::deaf()
    }

    fn is_deaf(&self) -> bool {
        self.inner.is_deaf()
    }

    fn loadless() -> bool {
        <T as Component<S>>::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.inner.is_loadless()
    }

    fn handleless() -> bool {
        <T as Component<S>>::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.inner.is_handleless()
    }

    fn presence(&self, state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        self.inner.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: crate::hooks::Stage, cx: &mut crate::RenderContext<'_>) {
        self.inner.rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.inner.placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.inner.is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        self.inner.has_markup_id()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.inner.carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner.timers()
    }

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        let _chosen = crate::markup::varying(&self.variation);
        let child = child_of(T::markup(), &self.inner, id)?;
        Some(crate::page::Held::varying(child, self.variation.clone()))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let _chosen = crate::markup::varying(&self.variation);
        for_each_child_of(T::markup(), &self.inner, visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        let _chosen = crate::markup::varying(&self.variation);
        child_ids_of(T::markup())
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.inner.on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.inner.on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.inner.on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        self.inner.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.inner.head(state, head)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        self.inner.feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.inner.provide(state, given);
    }
}

/// A component chosen while the tree is built, such as one fragment or another for a slot (#157): it is the component it
/// holds, for every method of [`Component`].
///
/// ```
/// use bails::{Component, Label};
///
/// struct Row {
///     editing: bool,
/// }
///
/// fn cell(row: &Row) -> Box<dyn Component<Row>> {
///     if row.editing {
///         Box::new(Label::new(|_: &Row| "editing"))
///     } else {
///         Box::new(Label::new(|_: &Row| "shown"))
///     }
/// }
/// # let _ = cell(&Row { editing: true });
/// ```
impl<S> Component<S> for Box<dyn Component<S> + '_> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        (**self).render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        (**self).is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        (**self).is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        (**self).is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        (**self).field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<crate::form::FormSubmitter<'_, S>> {
        (**self).form_submitter(event)
    }

    fn configure(&self, state: &S, configure: &mut crate::configure::Configure) {
        (**self).configure(state, configure);
    }

    fn loaders(&self, state: &S, loads: &mut crate::load::Loads<'_>) {
        (**self).loaders(state, loads);
    }

    fn hears_presence(&self) -> bool {
        (**self).hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<S>> {
        (**self).row_presence()
    }

    /// What it holds is known only when the tree is built: [`is_deaf`](Component::is_deaf) asks it.
    fn deaf() -> bool {
        false
    }

    fn is_deaf(&self) -> bool {
        (**self).is_deaf()
    }

    fn loadless() -> bool {
        false
    }

    fn is_loadless(&self) -> bool {
        (**self).is_loadless()
    }

    fn handleless() -> bool {
        false
    }

    fn is_handleless(&self) -> bool {
        (**self).is_handleless()
    }

    fn presence(&self, state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        (**self).presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: crate::hooks::Stage, cx: &mut crate::RenderContext<'_>) {
        (**self).rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        (**self).placeholder()
    }

    fn is_lazy(&self) -> bool {
        (**self).is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        (**self).has_markup_id()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        (**self).carries(handle)
    }

    fn timers(&self) -> usize {
        (**self).timers()
    }

    fn control_id(&self, id: String) -> String {
        (**self).control_id(id)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        (**self).child(markup, state, id)
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        (**self).find_children(markup, state, ids)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        (**self).for_each_child(markup, state, visit)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        (**self).for_each_closed_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        // What builds the box may put another component there in another state, so those of this one are not all (#1737).
        let _ = markup;
        None
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        (**self).on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        (**self).on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        (**self).on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        (**self).resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        (**self).head(state, head)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        (**self).form_part()
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        (**self).feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        (**self).type_name()
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        (**self).provide(state, given);
    }
}

/// The child `id` of `children`, with its markup among `markup`'s: [`Component::child`] for components that hold
/// [`Children`].
pub fn child_of<'a, S>(markup: &'a Markup, children: &'a dyn Children<S>, id: &str) -> Option<Child<'a, S>> {
    let child_markup = markup.find(id)?;
    children
        .get(id)
        .map(|component| Child::borrowed(component, child_markup))
}

/// Visits the children of `children` in the order of `markup`: [`Component::for_each_child`] for components that hold
/// [`Children`].
pub fn for_each_child_of<S>(
    markup: &Markup,
    children: &dyn Children<S>,
    visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
) -> Result<()> {
    for child_markup in markup.children() {
        if let Some(component) = children.get(child_markup.id()) {
            visit(child_markup.id(), Child::borrowed(component, child_markup))?;
        }
    }
    Ok(())
}

/// The ids of the components nested in `markup`: [`Component::child_ids`] for components that hold [`Children`].
pub fn child_ids_of(markup: &Markup) -> Option<Vec<&'static str>> {
    Some(markup.children().map(Markup::id).collect())
}

/// Whether the page shows the child of `parent` whose markup is `child`, as far as enclosures say (#158): every
/// enclosure it sits in shows, its child being there and visible. A walk of the components (an event's, a form's, an
/// announcement's, a resource's, an Ajax answer's) leaves out what a hidden enclosure holds, as it leaves out what a
/// hidden component holds; whether the child itself is visible is the walk's to ask.
///
/// An item of a repeater renders into its repeater's own markup, which sits in the enclosures the repeater does: they
/// show, since the repeater does.
pub(crate) fn shown<S>(
    parent: &dyn Component<S>,
    parent_path: &str,
    parent_markup: &Markup,
    child: &Markup,
    state: &S,
) -> bool {
    if std::ptr::eq(parent_markup, child) {
        return true;
    }
    let mut enclosure = child.enclosure();
    while let Some(around) = enclosure {
        if !shows(parent, parent_path, parent_markup, around, state) {
            return false;
        }
        enclosure = around.outer();
    }
    true
}

/// Whether `enclosure`, at the level of `parent`, whose markup is `markup`, shows: its child is there and visible, and
/// so is every component on the way to it (#158).
pub(crate) fn shows<S>(
    parent: &dyn Component<S>,
    parent_path: &str,
    markup: &Markup,
    enclosure: &Enclosure,
    state: &S,
) -> bool {
    let Some((first, rest)) = enclosure.child().split_first() else {
        return false;
    };
    crate::configure::asking(markup, parent_path, || parent.child(markup, state, first))
        .and_then(|child| path_shows(None, child, &below(parent_path, first), rest, state))
        .unwrap_or(false)
}

/// The path of the child `id` of the component at `parent`, as text.
pub(crate) fn below(parent: &str, id: &str) -> String {
    if parent.is_empty() {
        id.to_owned()
    } else {
        format!("{parent}{}{id}", ComponentPath::SEPARATOR)
    }
}

/// Whether `child` is visible, and the components at `rest` below it; `None` when one of them is not there, below
/// components that are visible.
fn path_shows<S>(
    local: Option<&std::cell::RefCell<crate::configure::Local>>,
    child: Child<'_, S>,
    path: &str,
    rest: &[&str],
    state: &S,
) -> Option<bool> {
    if !crate::configure::configured_in(local, child.component(), path, state).is_visible() {
        return Some(false);
    }
    match rest.split_first() {
        None => Some(true),
        Some((id, rest)) => {
            let next = crate::configure::asking(child.markup(), path, || {
                child.component().child(child.markup(), state, id)
            })?;
            path_shows(local, next, &below(path, id), rest, state)
        }
    }
}

/// The control of `child`, or of the component at `rest` below it, for a `bails:for` (#316): `Some(None)` while the
/// page shows no element of it, and `None` when one of the components is not there. `enabled` says whether the
/// components around it are.
fn control_at<S>(
    (local, feedback, rules): (
        Option<&std::cell::RefCell<crate::configure::Local>>,
        &Feedback,
        Option<&FormRules>,
    ),
    child: Child<'_, S>,
    path: &str,
    rest: &[&str],
    state: &S,
    enabled: bool,
) -> Option<Option<Control>> {
    let component = child.component();
    let configured = crate::configure::configured_in(local, component, path, state);
    let visible = configured.is_visible();
    let enabled = enabled && configured.is_enabled();
    let Some((id, rest)) = rest.split_first() else {
        // A placeholder keeps the component's place, so its label is right once an Ajax answer shows it.
        return Some(
            (visible || component.placeholder())
                .then(|| control_of(component, child.markup(), path, state, enabled, feedback, rules)),
        );
    };
    if !visible {
        return Some(None);
    }
    let next = crate::configure::asking(child.markup(), path, || component.child(child.markup(), state, id))?;
    if !shown(component, path, child.markup(), next.markup(), state) {
        return Some(None);
    }
    control_at((local, feedback, rules), next, &below(path, id), rest, state, enabled)
}

/// The own [label](Component::field_label) of `child`, or of the component at `rest` below it, `scope` going down to it
/// (#1382), and the template it is written in; `None` when one of the components is not there.
pub(crate) fn own_label<S>(
    child: Child<'_, S>,
    path: &str,
    rest: &[&str],
    state: &S,
    scope: &mut Scope,
) -> Option<(Option<MessageText>, Option<&'static TemplateInfo>)> {
    let component = child.component();
    let Some((id, rest)) = rest.split_first() else {
        return Some((component.field_label(state), child.markup().template()));
    };
    let next = crate::configure::asking(child.markup(), path, || component.child(child.markup(), state, id))?;
    scope.down(child.markup(), next.markup());
    own_label(next, &below(path, id), rest, state, scope)
}

/// The control of `component`, at `path`, for the labels that name it (#316), with the classes its state gives them
/// (#1158): `enabled` says whether it and the components around it are.
fn control_of<S>(
    component: &(impl Component<S> + ?Sized),
    markup: &Markup,
    path: &str,
    state: &S,
    enabled: bool,
    feedback: &Feedback,
    rules: Option<&FormRules>,
) -> Control {
    use crate::form::{DISABLED_CLASS, INVALID_CLASS, Level, REQUIRED_CLASS};

    let own = markup.element().and_then(|element| element.attribute("id"));
    let id = component.control_id(own.map_or_else(|| [ComponentPath::MARKUP_ID_PREFIX, path].concat(), unescape));
    let part = component.form_part();
    let required = component.is_required(state)
        || matches!(&part, Some(FormPart::Field(field)) if field.always_required())
        || rules.is_some_and(|rules| rules.require(component, state));
    let within = |inner: &str| {
        inner
            .strip_prefix(path)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
    };
    let invalid = !matches!(part, Some(FormPart::Form(_)))
        && feedback
            .messages()
            .iter()
            .any(|message| message.level() == Level::Error && within(message.path().as_str()));
    let classes = [
        (required, REQUIRED_CLASS),
        (invalid, INVALID_CLASS),
        (!enabled, DISABLED_CLASS),
    ];
    let classes: Vec<&str> = classes.iter().filter(|(is, _)| *is).map(|(_, class)| *class).collect();
    Control {
        id,
        class: classes.join(" "),
    }
}

/// Whether `body` holds a `bails:for`, at its level (#316).
fn holds_label(body: &[Node]) -> bool {
    body.iter().any(|node| match node {
        Node::LabelFor(_) | Node::LabelText(_) | Node::LabelName(_) => true,
        Node::Child(child) => child.element().is_some_and(|element| element.label_for().is_some()),
        Node::Enclosure(inner) => {
            inner.element().is_some_and(|element| element.label_for().is_some()) || holds_label(inner.body())
        }
        _ => false,
    })
}

/// A child component, with the markup it renders into; see [`Component::child`].
pub struct Child<'a, S> {
    component: ChildComponent<'a, S>,
    markup: &'a Markup,
}

enum ChildComponent<'a, S> {
    Borrowed(&'a dyn Component<S>),
    Owned(Box<dyn Component<S> + 'a>),
}

impl<'a, S> Child<'a, S> {
    /// A child the parent holds.
    pub fn borrowed(component: &'a dyn Component<S>, markup: &'a Markup) -> Self {
        Self {
            component: ChildComponent::Borrowed(component),
            markup,
        }
    }

    /// A child built for the call, such as a list's row.
    pub fn owned(component: Box<dyn Component<S> + 'a>, markup: &'a Markup) -> Self {
        Self {
            component: ChildComponent::Owned(component),
            markup,
        }
    }

    /// The component.
    pub fn component(&self) -> &dyn Component<S> {
        match &self.component {
            ChildComponent::Borrowed(component) => *component,
            ChildComponent::Owned(component) => component.as_ref(),
        }
    }

    /// The markup the component renders into.
    pub fn markup(&self) -> &'a Markup {
        self.markup
    }
}

/// The children of a component that an enclosure holds, which [`RenderContext::render_enclosure_update`] renders
/// alone (#158): asked of the component, as an Ajax answer's walk asks for them.
struct Held<'a, S> {
    children: Vec<(&'static str, Child<'a, S>)>,
}

impl<S> Default for Held<'_, S> {
    fn default() -> Self {
        Self { children: Vec::new() }
    }
}

impl<'a, S> Held<'a, S> {
    /// Asks `holder`, whose markup is `markup`, for the children whose ids are in `body`, inside its enclosures too.
    fn collect(
        &mut self,
        body: &'static [Node],
        holder: &'a dyn Component<S>,
        at: &str,
        markup: &'a Markup,
        state: &S,
    ) {
        for node in body {
            match node {
                Node::Child(child) => {
                    if let Some(found) =
                        crate::configure::asking(markup, at, || holder.child(markup, state, child.id()))
                    {
                        self.children.push((child.id(), found));
                    }
                }
                Node::Enclosure(inner) => self.collect(inner.body(), holder, at, markup, state),
                Node::Text(_)
                | Node::Message(_)
                | Node::MessageAttribute(_)
                | Node::PathAttribute(_)
                | Node::PageAttribute(_)
                | Node::LabelFor(_)
                | Node::LabelText(_)
                | Node::LabelName(_)
                | Node::Nonce
                | Node::Body
                | Node::HeadItems(_) => {}
            }
        }
    }
}

impl<S> Children<S> for Held<'_, S> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        self.children
            .iter()
            .find(|(held, _)| *held == id)
            .map(|(_, child)| child.component())
    }
}

/// Builds the URL that sends an event to a component. The request layer (#6) provides it, since the URLs are its
/// business; tests of components can provide their own.
pub trait EventUrls: Send + Sync {
    /// The URL that sends `event` (`click`, `submit`, `change`) to the component at `path`.
    fn event_url(&self, path: &ComponentPath, event: &str) -> String;

    /// The URL a link follows to send `event` to the component at `path` without the JavaScript client (#131): in a
    /// page, a `GET` of its URL with the version of its state and the event with the key that lets it go on that page
    /// in this session, `/counter?s=7f3a.4&e=increment.click~<key>`. A long state token, as one that holds the state, is left
    /// out, for the client to add (#999). By default the [event URL](Self::event_url), which tests of
    /// components can read.
    fn link_url(&self, path: &ComponentPath, event: &str) -> String {
        self.event_url(path, event)
    }

    /// The session's request token against cross-site requests, masked with the answer's pad (#210), which a form
    /// writes into a hidden input for a post without the JavaScript client (#131); `None` by default, outside a page,
    /// as in tests of components.
    fn request_token(&self) -> Option<&str> {
        None
    }

    /// The URL of the resource `name` of the component at `path` (#27): in a page, its URL with the version of its
    /// state and `r=<path>.<name>`. By default `?r=<path>.<name>`, which tests of components can read.
    fn resource_url(&self, path: &ComponentPath, name: &str) -> String {
        format!("?r={path}.{name}")
    }

    /// The [resource URL](Self::resource_url) of a resource that the client alone asks for, with the page's state as it
    /// asks: a long state token is left out (#1014). By default the resource URL.
    fn client_resource_url(&self, path: &ComponentPath, name: &str) -> String {
        self.resource_url(path, name)
    }

    /// The [resource URL](Self::resource_url) for the `href` of a link: a long state token is left blank, `s=` at its
    /// end, for the client to fill in as the browser is about to follow it (#1014). By default the resource URL.
    fn resource_link_url(&self, path: &ComponentPath, name: &str) -> String {
        self.resource_url(path, name)
    }

    /// The token of the version of the page's state being rendered, which each event changes (#63); `None` by
    /// default, outside a page, as in tests of components.
    fn state_token(&self) -> Option<&str> {
        None
    }

    /// The state token the events of the render being made bring (#176): the version's, with the render's id, signed
    /// for the session, which the server spends at the render's first event, so it counts once. The version's by
    /// default.
    fn event_state_token(&self) -> Option<&str> {
        self.state_token()
    }

    /// Whether what is rendered may write the URLs of events (#1529): `true` by default; `false` in a stateless page and
    /// outside a page.
    fn takes_events(&self) -> bool {
        true
    }

    /// The URL of the page being rendered without Bails' own parameters (#65): the URL of the parameters its state
    /// gives ([`Page::params`](crate::Page::params)), or else the one it was opened with. Empty by default, outside a
    /// page, as in tests of components: a link to it with a query of its own, `?tab=billing`, reads as one to the page
    /// it is in.
    fn page_url(&self) -> &str {
        ""
    }

    /// The grant that lets the file field whose control is named `control` bring files within `limits`, as its field
    /// writes them (#177): signed for the page and its session, so Bails refuses a file past them as its bytes come.
    /// `None` by default, outside a page, as in tests of components: the field's files then go to the application's
    /// [`FileParts`](crate::form::FileParts).
    fn file_grant(&self, control: &str, limits: &str) -> Option<String> {
        let _ = (control, limits);
        None
    }

    /// The [file grant](Self::file_grant) for the component at `path`, for an error to name it. By default the file grant.
    fn file_grant_at(&self, path: &ComponentPath, control: &str, limits: &str) -> Option<String> {
        let _ = path;
        self.file_grant(control, limits)
    }

    /// The grant that lets the events of the form at `form`, and of what is inside it, bring as much as `limits`, as
    /// the form writes them (#1584): signed for the page's mount and its session. `None` by default, outside a page.
    fn form_grant(&self, form: &str, limits: &str) -> Option<String> {
        let _ = (form, limits);
        None
    }

    /// The token of the page's subscription to `topic` (#13), which the element of a component subscribed to it holds
    /// in its [`PUSH_ATTRIBUTE`](crate::push::PUSH_ATTRIBUTE): signed for the page and its session. `None` by default,
    /// outside a page, as in tests of components.
    fn push_token(&self, topic: &Topic) -> Option<String> {
        let _ = topic;
        None
    }

    /// The [push token](Self::push_token) for the component at `path`, for an error to name it. By default the push
    /// token.
    fn push_token_at(&self, path: &ComponentPath, topic: &Topic) -> Option<String> {
        let _ = path;
        self.push_token(topic)
    }
}

/// What a component renders into: the [`HtmlWriter`], the path of the component being rendered, the [`Mode`], the
/// URLs of events and of mounted resources (#26), the texts in the request's language (#11), the feedback of the
/// event before: its messages and the input a form refused (#9), and the [`Head`] its components ask for (#60).
///
/// Later issues add what they need, each through a pull request of its own.
pub struct RenderContext<'r> {
    path: ComponentPath,
    /// The configure answers of a render outside a request (#765).
    configured: std::cell::RefCell<crate::configure::Local>,
    mode: Mode,
    urls: &'r dyn EventUrls,
    out: HtmlWriter,
    enabled: bool,
    /// Whether a rule of the state requires the component being rendered (#1155).
    required: bool,
    changes: Vec<AttributeChange>,
    /// The handles the component being rendered carries, in [`Mode::Development`], for the next element opened (#1376).
    carried: Vec<Handle>,
    /// What goes before the body of the next element opened (#1028).
    lead: String,
    /// What the state makes of the tags of the next element opened (#1141).
    shape: Option<Shape>,
    /// The elements open whose tags the state changed (#1141), the outermost first, each by its markup's
    /// [address](address) and the depth of its component.
    shaped: Vec<(usize, usize, Shape)>,
    /// Whether something needs the id of the component being rendered, so its element cannot be left out (#1141).
    id_needed: Cell<bool>,
    /// The `for` of the component's element whose markup has this address, as its `bails:for` says (#316).
    label: Option<(usize, Control)>,
    /// In an Ajax update, the classes of the labels of each control rendered that a `bails:for` names, by the
    /// control's id (#1158); `None` in a page.
    labels: Option<BTreeMap<String, String>>,
    texts: &'r Texts,
    language: Language,
    /// The templates the component being rendered sits in, for its texts.
    scope: Scope,
    /// The address of the markup of the component being rendered, which tells a repeater's items: they render into
    /// their repeater's own markup.
    markup: usize,
    /// Where the application's pages and resources are mounted; none outside an application.
    routes: Option<&'r Routes>,
    /// How a document outside a page writes its URLs (#1124); none in a page.
    outside: Option<&'r Outside<'r>>,
    /// Whether it renders a document of XML (#1591).
    xml: bool,
    /// The depth of the first element written, or placeholder, and its `id`, when it has one (#140): an Ajax update
    /// (#10) checks that it is the updated component's own, and that the page can find it.
    first: Option<(usize, Option<String>)>,
    /// Whether the element of the component being rendered writes its markup id (#140): as the component says
    /// ([`Component::has_markup_id`]), a form or a field, or one that asked for it before its tag. A component a
    /// context renders directly, not as a child, writes it.
    id_wanted: Cell<bool>,
    /// Whether the component being rendered wrote its start tag.
    tag_written: bool,
    /// Whether the component being rendered asked for its markup id after it wrote its tag without one (#140).
    late_id: Cell<bool>,
    feedback: &'r Feedback,
    /// The page's feedback panels, which a fenced one leaves messages to (#949); none outside an application.
    panels: Option<&'r dyn PagePanels>,
    /// The depth of the outermost form around the component being rendered, whose fields, and those of the forms
    /// inside it, are named after their paths from it (#9), as in Wicket: the browser posts them together (#142).
    form: Option<usize>,
    /// The depth of the innermost form around the component being rendered, when it is inside another one (#142).
    inner_form: Option<usize>,
    /// The depth of the innermost form around the component being rendered, and what its events may bring (#1584), when
    /// that form or one around it has limits of its own.
    limits: LimitsAround,
    /// The forms being rendered, the outermost first, which take `multipart/form-data` when a control in them takes
    /// files (#124).
    forms: Vec<FormTag>,
    /// The default buttons of the forms being rendered that name one, the outermost first (#947).
    default_buttons: Vec<DefaultButton>,
    /// The scripts and style sheets the components rendered asked for (#60).
    head: Head<'r>,
    /// The input the fields at these paths show in place of their values, unless a form refused theirs (#65).
    shown: Vec<(ComponentPath, Vec<String>)>,
    /// The request the page renders for; none outside an application.
    page: Option<PageContext<'r>>,
    /// The style of the session's pages (#245).
    style: Option<crate::Style>,
    /// The nonce of the answer's Content-Security-Policy (#183), when a whole page renders under one.
    nonce: Option<&'r str>,
    /// The Ajax attributes of the events of the next element opened (#186), each event's in the order they came.
    ajax: Vec<(Cow<'static, str>, AjaxAttributes)>,
    /// The events of the next element opened that the client listens for by their names (#1605).
    listens: Vec<Cow<'static, str>>,
    /// The application's listeners, which change the Ajax attributes of every event (#186).
    listeners: &'r [Box<dyn AjaxRequestListener>],
    /// The application's listeners of its components' rendering (#181).
    components: &'r [Named<dyn ComponentListener>],
    /// Whether the panics of the component listeners go to the hook before Bails' too (#156).
    forward_panics: bool,
    /// The type of the component being rendered, for the component listeners (#181).
    component: &'static str,
    /// The first problem met writing a start tag, which [`open_tag`](Self::open_tag) cannot return: a change a component
    /// listener made that Bails refused, in [`Mode::Development`] (#181), or a text of a `bails:message-…` that is not
    /// there (#242). The render fails with it.
    refused: Option<Error>,
    /// The paths of the components on the way to the child of each enclosure being rendered (#158): it found them
    /// visible, so they render without being asked again, and the enclosure shows exactly when they do.
    enclosed: Vec<ComponentPath>,
    /// The values the components around the one being rendered give it (#287), the nearest last.
    given: Gifts,
    /// The attributes the components give the page's `<html>` (#262), when a whole page renders; `None` in an Ajax
    /// update and outside an application.
    html: Option<HtmlAttributes>,
    /// The veil of the page rendered whole, when a component chose it (#462).
    veil: Option<crate::ajax::Veil>,
    /// Whether a component switched the session guard off for the page rendered whole (#793).
    unguarded: bool,
    /// Whether the page writes its head items where its templates say (#1579).
    head_places: bool,
    /// How long the files of a template are not looked at again in [`Mode::Development`] (#255).
    poll: std::time::Duration,
    /// The path of the lazy panel whose content the render loads (#771).
    lazy: Option<ComponentPath>,
    /// The path of the component the Ajax answer renders only for the messages it shows (#1528).
    for_messages: Option<ComponentPath>,
    /// What the debug bar's panel shows of the render (#1394).
    recording: Option<&'r Recording>,
}

/// A form being rendered (#124).
struct FormTag {
    /// Where its start tag ends in the HTML written, before its `>`; `None` when it has an `enctype` of its own, which
    /// it keeps, is inside another form, or wrote no tag.
    end: Option<usize>,
    /// Whether a control in it takes files.
    files: bool,
}

/// The button Enter presses in a form being rendered (#947).
struct DefaultButton {
    /// The button's path.
    path: ComponentPath,
    /// The depth of the form's path.
    form: usize,
    /// Where the form writes the hidden one that stands for it, in the HTML written.
    at: usize,
    /// Whether the component being rendered is the button, which can be pressed.
    rendering: bool,
    /// The attributes of its submit, as its tag has them, once it is written.
    attributes: Option<Vec<(String, Option<String>)>>,
}

/// The forms around a form being rendered, which it puts back as it closes (#142).
#[derive(Clone, Copy)]
pub(crate) struct FormsAround {
    outermost: Option<usize>,
    innermost: Option<usize>,
}

impl FormsAround {
    /// Whether the form is inside another one, which the browser posts: it renders as a `<div>` (#142).
    pub(crate) fn is_some(self) -> bool {
        self.outermost.is_some()
    }
}

/// The depth of the innermost form around a component, and the limits of its events (#1584); `None` when no form around
/// has limits of its own.
pub(crate) type LimitsAround = Option<(usize, FormLimits)>;

/// What `around` is inside a form at `depth` with limits of its own, `own` (#1584): a browser sends what the forms around
/// it hold too, so the larger of each limit holds.
pub(crate) fn limits_within(around: LimitsAround, own: FormLimits, depth: usize) -> LimitsAround {
    let larger = around.map_or(own, |(_, around)| own.or_larger(around));
    (larger != FormLimits::default()).then_some((depth, larger))
}

/// A change to the attributes of the next element opened with [`RenderContext::open_tag`].
struct AttributeChange {
    name: Cow<'static, str>,
    kind: ChangeKind,
    /// A behavior's change, applied after the component's own, so it wins.
    behavior: bool,
    /// A change Bails makes to wire the element: an event's URL, a form control's name (#181). A component listener
    /// may not change it.
    bails: bool,
}

/// What the state makes of an element's tags (#1141).
#[derive(Clone, Copy)]
enum Shape {
    Named(&'static str),
    BodyOnly,
}

/// The elements the state neither renames, nor names another one, nor leaves out (#1141): the void ones, those whose
/// body a browser reads in a way of its own, and those the page or the browser needs where they are.
const FIXED_ELEMENTS: [&str; 34] = [
    "area",
    "base",
    "br",
    "col",
    "embed",
    "hr",
    "img",
    "input",
    "link",
    "meta",
    "param",
    "source",
    "track",
    "wbr",
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
    "plaintext",
    "iframe",
    "noembed",
    "noframes",
    "noscript",
    "template",
    "select",
    "svg",
    "math",
    "form",
    "html",
    "head",
    "body",
    "frame",
    "frameset",
];

/// The attributes of an `<a>` that mean nothing on another element (#1141).
const LINK_ATTRIBUTES: [&str; 7] = [
    "href",
    "target",
    "rel",
    "download",
    "hreflang",
    "ping",
    "referrerpolicy",
];

/// Why the state may not change the tags of an element named `name`, or name one so; `None` when it may.
fn fixed_element(name: &str) -> Option<&'static str> {
    let letters = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if !letters || !name.starts_with(|first: char| first.is_ascii_alphabetic()) {
        return Some("it is no element's name");
    }
    FIXED_ELEMENTS
        .iter()
        .any(|fixed| name.eq_ignore_ascii_case(fixed))
        .then_some("it is void, its body is not read as others are, or the page needs it")
}

pub(crate) enum ChangeKind {
    /// Set the value, escaped already; `None` writes the attribute without a value.
    Set(Option<String>),
    /// Append the value, escaped already, after a separator; set it if the attribute is not there.
    Append(String, &'static str),
    /// Add the classes, not escaped, or take them out (#1139).
    Class(Cow<'static, str>, bool),
    Remove,
}

impl<'r> RenderContext<'r> {
    /// A context that renders the component at `path`: the root for a whole page, or one component for an Ajax
    /// update (#10).
    ///
    /// It has no texts until [`with_texts`](Self::with_texts) gives it the application's.
    pub fn new(path: ComponentPath, mode: Mode, urls: &'r dyn EventUrls) -> Self {
        let scope = Scope::at(path.depth());
        Self {
            path,
            mode,
            urls,
            out: HtmlWriter::new(),
            enabled: true,
            required: false,
            changes: Vec::new(),
            carried: Vec::new(),
            lead: String::new(),
            shape: None,
            shaped: Vec::new(),
            id_needed: Cell::new(false),
            label: None,
            labels: None,
            texts: Texts::none(),
            language: Language::default(),
            scope,
            markup: 0,
            routes: None,
            outside: None,
            xml: false,
            first: None,
            id_wanted: Cell::new(true),
            tag_written: false,
            late_id: Cell::new(false),
            feedback: Feedback::none(),
            panels: None,
            form: None,
            inner_form: None,
            limits: None,
            forms: Vec::new(),
            default_buttons: Vec::new(),
            head: Head::new(),
            shown: Vec::new(),
            page: None,
            style: None,
            nonce: None,
            ajax: Vec::new(),
            listens: Vec::new(),
            listeners: &[],
            components: &[],
            forward_panics: false,
            component: "",
            refused: None,
            enclosed: Vec::new(),
            configured: Default::default(),
            given: Gifts::new(),
            html: None,
            veil: None,
            unguarded: false,
            head_places: false,
            poll: crate::reread::POLL_INTERVAL,
            lazy: None,
            for_messages: None,
            recording: None,
        }
    }

    /// Tells `recording` each component rendered (#1394).
    pub(crate) fn with_recording(mut self, recording: Option<&'r Recording>) -> Self {
        self.recording = recording;
        self
    }

    /// Looks at the files of the templates again at most once per `poll`, in [`Mode::Development`] (#255).
    pub(crate) fn with_poll(mut self, poll: std::time::Duration) -> Self {
        self.poll = poll;
        self
    }

    /// The markup to render for `markup`, the root of a template a component renders: its form in the variation
    /// around it (#452) and the page's style and language (#245); in [`Mode::Development`], the template read again
    /// when its files changed, or an error when its components changed (#255).
    pub(crate) fn template_root(&self, markup: &'static Markup) -> Result<&'static Markup> {
        let markup = markup.pick(|| crate::markup::Choice {
            variation: crate::markup::variation(),
            style: self.style().cloned(),
            tag: Some(self.locale().form_tag()),
        });
        if self.mode == Mode::Development {
            crate::reread::check(markup, self.poll)
        } else {
            Ok(markup)
        }
    }

    /// Starts the HTML's buffer with room for `size` bytes: what the page rendered last (#141).
    pub(crate) fn with_size_hint(mut self, size: usize) -> Self {
        self.out = HtmlWriter::with_capacity(size);
        self
    }

    /// Renders for the request `page` describes, as the application does (#66).
    /// Renders the component at `path` only for the messages it shows (#1528).
    pub(crate) fn with_for_messages(mut self, path: Option<&ComponentPath>) -> Self {
        self.for_messages = path.cloned();
        self
    }

    /// Whether the Ajax answer renders the component only for the messages the event left it, as it asked with
    /// [`EventContext::add_self_for_messages`](crate::EventContext::add_self_for_messages) (#1528), and nothing else
    /// had it, or a component around it, render again: what it shows besides them is on the page already.
    pub fn is_added_for_messages(&self) -> bool {
        self.for_messages.as_ref() == Some(&self.path)
    }

    /// Renders the content of the lazy panel at `path` in place of its placeholder (#771).
    pub(crate) fn with_lazy(mut self, path: Option<&ComponentPath>) -> Self {
        self.lazy = path.cloned();
        self
    }

    /// Whether this render loads the content of the component being rendered, a [`LazyPanel`](crate::LazyPanel)
    /// (#771): its placeholder asked for it.
    pub fn loads_lazily(&self) -> bool {
        self.lazy.as_ref() == Some(&self.path)
    }

    pub(crate) fn with_page(mut self, page: PageContext<'r>) -> Self {
        self.style = page.style();
        self.page = Some(page);
        self
    }

    /// The style of the session's pages (#245): what the forms of templates and assets are chosen in.
    pub fn style(&self) -> Option<&crate::Style> {
        self.style.as_ref()
    }

    /// Renders a whole page whose answer's Content-Security-Policy names `nonce` (#183).
    pub(crate) fn with_nonce(mut self, nonce: Option<&'r str>) -> Self {
        self.nonce = nonce;
        self
    }

    /// Renders a whole page, whose `<html>` takes the attributes the components give it (#262).
    pub(crate) fn whole_page(mut self) -> Self {
        self.html = Some(HtmlAttributes::default());
        self
    }

    /// Marks where the page's `<bails:head-items/>`s are, for the page to write its head items there (#1579).
    pub(crate) fn with_head_places(mut self) -> Self {
        self.head_places = true;
        self
    }

    /// The veil a component chose for the page rendered whole (#462).
    pub(crate) fn take_veil(&mut self) -> Option<crate::ajax::Veil> {
        self.veil.take()
    }

    /// Whether a component switched the session guard off for the page rendered whole (#793).
    pub(crate) fn unguarded(&self) -> bool {
        self.unguarded
    }

    /// The attributes the components rendered so far gave the page's `<html>` (#262).
    pub(crate) fn take_html_attributes(&mut self) -> HtmlAttributes {
        self.html.take().unwrap_or_default()
    }

    /// The nonce of the answer's `Content-Security-Policy` (#183), for a component that writes a `<script>` or a
    /// `<style>` of its own: `nonce="…"` lets it run under the policy, which refuses inline code without it.
    ///
    /// Only for code the component trusts, never for anything read from the request, the state or the database: the
    /// nonce tells the browser that the application wrote the element. A `<script>` of a URL the application controls
    /// is safer than inline code, and a [`Head`] item gets the nonce by itself.
    ///
    /// `None` when the page renders under no policy, in an Ajax update, whose scripts never run and whose page keeps
    /// its own nonce, and outside an application, as in a test of a component alone.
    ///
    /// ```
    /// use bails::{Component, Markup, RenderContext, Result};
    ///
    /// /// The page's theme, chosen before the page draws, so it never flashes.
    /// struct Theme;
    ///
    /// impl<S> Component<S> for Theme {
    ///     fn render(&self, _markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
    ///         let nonce = cx.nonce();
    ///         let out = cx.out();
    ///         out.markup("<script");
    ///         if let Some(nonce) = nonce {
    ///             out.attribute("nonce", nonce);
    ///         }
    ///         out.markup(">document.documentElement.dataset.theme = localStorage.theme ?? 'light';</script>");
    ///         Ok(())
    ///     }
    /// }
    /// ```
    pub fn nonce(&self) -> Option<&'r str> {
        self.nonce
    }

    /// Writes ` nonce="…"`, the answer's nonce, when the page renders under a policy (#183): in the start tag of a
    /// template's plain `<script>` or `<style>`, where the template's `Node::Nonce` is.
    fn write_nonce(out: &mut HtmlWriter, nonce: Option<&str>) {
        if let Some(nonce) = nonce {
            out.attribute("nonce", nonce);
        }
    }

    /// Has `listeners` change the Ajax attributes of every event of the elements rendered (#186), as the application does.
    pub(crate) fn with_listeners(mut self, listeners: &'r [Box<dyn AjaxRequestListener>]) -> Self {
        self.listeners = listeners;
        self
    }

    /// Has `listeners` hear each component rendered, and change its element's start tag (#181), as the application
    /// does; `forward_panics` as its panics go to the hook before Bails' (#156).
    pub(crate) fn with_component_listeners(
        mut self,
        listeners: &'r [Named<dyn ComponentListener>],
        forward_panics: bool,
    ) -> Self {
        self.components = listeners;
        self.forward_panics = forward_panics;
        self
    }

    /// Renders a document outside a page (#1124), in `style`.
    pub(crate) fn with_outside(mut self, outside: &'r Outside<'r>, style: Option<crate::Style>) -> Self {
        self.outside = Some(outside);
        self.style = style;
        self
    }

    /// Renders a document of XML (#1591): from templates of XML alone, with no ids, placeholders or events.
    pub(crate) fn in_xml(mut self) -> Self {
        self.xml = true;
        self.out = HtmlWriter::xml();
        self
    }

    /// Whether what renders is a document of XML (#1591), [`Document::render_xml`](crate::Document::render_xml)'s.
    pub fn is_xml(&self) -> bool {
        self.xml
    }

    /// An error when `component`, at `markup`, wrote markup of its own into a document of XML (#1591).
    fn check_xml(&mut self, component: &'static str, markup: &Markup) -> Result<()> {
        if !self.xml || !self.out.take_refused() {
            return Ok(());
        }
        Err(Error::new(
            ErrorKind::Internal,
            format!(
                "`{}`, a {component} at {}, writes HTML of its own, but it renders in a document of XML",
                self.path,
                markup.location()
            ),
        ))
    }

    /// Checks that the template whose root is `root` can render here (#1591): one of XML in a document of XML, one of
    /// HTML elsewhere, where a `.svg` one goes too.
    fn check_syntax(&self, root: &Markup) -> Result<()> {
        // Told from its name, so a page tells it in development alone.
        if !self.xml && self.mode != Mode::Development {
            return Ok(());
        }
        let Some(template) = root.template() else {
            return Ok(());
        };
        let refused = |why: &str| {
            let message = format!("the template {} {why}", root.template_file());
            Err(Error::new(ErrorKind::Internal, message))
        };
        match template.syntax() {
            Syntax::Html if self.xml => {
                refused("is HTML, but it renders in a document of XML: name it `.xml` or `.svg`")
            }
            Syntax::Xml if !self.xml && !root.template_file().to_ascii_lowercase().ends_with(".svg") => {
                refused("is XML, but it renders in HTML: a resource answers with it, by `ResourceContext::xml`")
            }
            Syntax::Xml
                if self.xml
                    && !self.out.as_str().is_empty()
                    && matches!(root.body().first(), Some(Node::Text(text))
                        if text.starts_with("<?xml ") || text.starts_with("<!DOCTYPE")) =>
            {
                refused("starts with a declaration, but it renders inside another: leave the declaration out")
            }
            _ => Ok(()),
        }
    }

    /// `url`, a page's or a mounted resource's, as it is written where this renders.
    fn mounted_url(&self, url: String) -> String {
        match self.outside {
            Some(outside) => outside.mounted(url),
            None => url,
        }
    }

    /// `url`, an asset's or a path written by hand, as it is written where this renders.
    fn own_url(&self, url: String) -> String {
        match self.outside {
            Some(outside) => outside.full(url),
            None => url,
        }
    }

    /// Writes the URLs of the pages and resources mounted in `routes`, as the application does.
    pub(crate) fn with_routes(mut self, routes: &'r Routes) -> Self {
        self.routes = Some(routes);
        self.head.set_routes(routes);
        self
    }

    /// The context of an Ajax update (#10), which renders one child of the component at the context's path with
    /// [`render_update`](Self::render_update): `scope` holds the templates the child sits in, `parent` is the markup
    /// of the component at the path, and `enabled` whether it and its ancestors are.
    pub(crate) fn at_parent(mut self, scope: Scope, parent: &Markup, enabled: bool) -> Self {
        self.scope = scope;
        self.markup = address(parent);
        self.enabled = enabled;
        self
    }

    /// Whether the component being rendered sits in a form.
    pub(crate) fn within_form(&self) -> bool {
        self.form.is_some()
    }

    /// The component renders within the forms at the depths `outermost`, whose fields are named after their paths
    /// from it (#9), and `innermost`, the same one or a form inside it (#142): for an Ajax update (#10) of a
    /// component inside a form, which renders without the forms.
    pub(crate) fn in_form(mut self, outermost: Option<usize>, innermost: Option<usize>) -> Self {
        self.form = outermost;
        self.inner_form = innermost;
        self
    }

    /// The component renders within forms of these limits (#1584), for an Ajax update, as [`in_form`](Self::in_form).
    pub(crate) fn in_limits(mut self, limits: LimitsAround) -> Self {
        self.limits = limits;
        self
    }

    /// Renders the form at the context's path, of these `limits` (#1584); gives back those around it, for
    /// [`leave_limits`](Self::leave_limits).
    pub(crate) fn enter_limits(&mut self, limits: FormLimits) -> LimitsAround {
        let within = limits_within(self.limits, limits, self.path.depth());
        std::mem::replace(&mut self.limits, within)
    }

    /// The form is rendered: its limits hold no more (#1584).
    pub(crate) fn leave_limits(&mut self, around: LimitsAround) {
        self.limits = around;
    }

    /// `url`, the URL of an event of the component at `path`, with the grant of the limits of the form it is in, when
    /// that is the innermost form around the component being rendered (#1584).
    fn with_limits_of(&self, path: &ComponentPath, url: String) -> String {
        match self.limits {
            Some((depth, limits)) if path.depth() >= depth && path.prefix(depth) == self.path.prefix(depth) => {
                self.with_form_grant(self.path.prefix(depth), limits, url)
            }
            _ => url,
        }
    }

    /// `url` with the grant of `limits` for the form at `form` (#1584).
    fn with_form_grant(&self, form: &str, limits: FormLimits, url: String) -> String {
        match self.urls.form_grant(form, &limits.encode()) {
            Some(grant) => crate::app::routes::with_param(&url, crate::app::routes::LIMITS_PARAM, &grant),
            None => url,
        }
    }

    /// The URL of a submit of the form at `path`, anywhere in the page, whose events may bring `limits` (#1584).
    pub(crate) fn submit_url_of(&self, path: &ComponentPath, limits: FormLimits) -> String {
        let url = self.urls.event_url(path, "submit");
        if limits == FormLimits::default() {
            return url;
        }
        self.with_form_grant(path.as_str(), limits, url)
    }

    /// The component renders with the values `given` by the components around it (#287): for an Ajax update (#10),
    /// which renders without them, and asked them for their values on the way down.
    pub(crate) fn with_given(mut self, given: Gifts) -> Self {
        self.given = given;
        self
    }

    /// The value of type `T` the nearest component around the one being rendered gives it, or the component itself
    /// gives, in [`Component::provide`] (#287): see the [`given`] module. `None` when none does.
    pub fn given<T: std::any::Any>(&self) -> Option<&T> {
        given::nearest(&self.given)
    }

    /// The path of the component that gives the value [`given`](Self::given) finds, as the dialog around a closer.
    pub fn giver<T: std::any::Any>(&self) -> Option<ComponentPath> {
        let depth = given::giver::<T>(&self.given)?;
        self.path.ancestors().find(|path| path.depth() == depth)
    }

    /// Renders the child `id` alone, for an Ajax update (#10): as [`render_child`](Self::render_child) does, but a
    /// hidden child renders its placeholder even when it does not ask for one, since the page may show it, if it has
    /// an id. `holder` and `parent` are the component that holds it and its markup. Gives the HTML, the `id` of the
    /// child's own element, or why there is none (#140), and the head items the child and the components in it asked
    /// for (#60).
    pub(crate) fn render_update<S>(
        mut self,
        id: &str,
        component: &dyn Component<S>,
        markup: &Markup,
        (holder, parent): (&dyn Component<S>, &Markup),
        state: &S,
    ) -> Result<(String, OwnId, Beside)> {
        if let Some(label) = markup.element().and_then(Element::label_for)
            && !std::ptr::eq(parent, markup)
        {
            let mut held = Held::default();
            held.collect(parent.body(), holder, self.path.as_str(), parent, state);
            self.label = self
                .label_id(label, parent, &held, state)?
                .map(|control| (address(markup), control));
        }
        self.labels = Some(BTreeMap::new());
        let depth = self.path.depth() + 1;
        let _chosen = crate::markup::choosing(self.locale(), self.style());
        self.head.set_locale(self.locale().clone(), self.style().cloned());
        self.render_child_with(id, component, markup, state, true)?;
        self.refused.take().map_or(Ok(()), Err)?;
        let own = match self.first.take().filter(|(at, _)| *at == depth) {
            Some((_, Some(id))) => OwnId::Id(id),
            Some((_, None)) => OwnId::None,
            None => OwnId::NoElement,
        };
        let beside = Beside {
            head: std::mem::take(&mut self.head).into_items(),
            labels: self.labels.take().unwrap_or_default(),
        };
        Ok((self.finish(), own, beside))
    }

    /// Renders the page's `root` component: asks it for its head items (#60), as [`render_child`](Self::render_child)
    /// asks each child, and renders it into the empty markup.
    pub(crate) fn render_root<S>(&mut self, root: &dyn Component<S>, state: &S) -> Result<()> {
        // The templates' structs give their forms in the page's language while it renders (#245).
        let _chosen = crate::markup::choosing(self.locale(), self.style());
        self.head.set_locale(self.locale().clone(), self.style().cloned());
        if let Some(recording) = self.recording {
            recording.start("", root.type_name(), "", root.child_ids(Markup::empty()));
        }
        let result = self.render_root_configured(root, state);
        if let Some(recording) = self.recording {
            recording.finish();
        }
        result
    }

    fn render_root_configured<S>(&mut self, root: &dyn Component<S>, state: &S) -> Result<()> {
        let configured = crate::configure::configured_in(Some(&self.configured), root, self.path.as_str(), state);
        self.enabled = self.enabled && configured.is_enabled();
        if let Some(recording) = self.recording {
            recording.configured(configured.is_visible(), self.enabled);
        }
        if !configured.is_visible() {
            return Ok(());
        }
        root.rendering(state, crate::hooks::Stage::Before, self);
        root.head(state, &mut self.head)?;
        let around = self.given.len();
        root.provide(state, &mut Given::new(&mut self.given, 0));
        let rendered = root
            .render(Markup::empty(), state, self)
            .and_then(|()| self.check_xml(root.type_name(), Markup::empty()));
        if rendered.is_ok() {
            root.rendering(state, crate::hooks::Stage::After, self);
        }
        self.given.truncate(around);
        rendered?;
        // A start tag a component listener changed outside any component's render (#181).
        self.refused.take().map_or(Ok(()), Err)
    }

    /// Looks texts up in `texts`, in `language`, as the request layer (#6) does with the application's texts and the
    /// request's language (#11).
    pub fn with_texts(mut self, texts: &'r Texts, language: Language) -> Self {
        self.texts = texts;
        self.language = language;
        self
    }

    /// Renders the messages and the input of `feedback`, as the request layer (#6) does with what the event before
    /// left (#9).
    pub fn with_feedback(mut self, feedback: &'r Feedback) -> Self {
        self.feedback = feedback;
        self
    }

    /// Finds the page's other feedback panels with `panels`, for the [fenced](FeedbackPanel::fenced) ones (#949).
    pub(crate) fn with_panels(mut self, panels: &'r dyn PagePanels) -> Self {
        self.panels = Some(panels);
        self
    }

    /// The page's other feedback panels.
    pub(crate) fn panels(&self) -> Option<&'r dyn PagePanels> {
        self.panels
    }

    /// The feedback the page renders with: every message, which a [`FeedbackPanel`]
    /// shows, and the input a form refused (#9).
    pub fn feedback(&self) -> &Feedback {
        self.feedback
    }

    /// `messages` without those a visible [`FeedbackPanel`] of the page shows, for a component that shows the others
    /// another way (#1211). In an Ajax answer, only the panels the answer renders count, as for a
    /// [fenced](FeedbackPanel::fenced) panel. All of them outside an application.
    pub fn messages_no_panel_shows(
        &self,
        mut messages: Vec<crate::form::Message>,
    ) -> Result<Vec<crate::form::Message>> {
        if !messages.is_empty()
            && let Some(panels) = self.panels
        {
            let kept: Vec<_> = self
                .kept_messages()
                .into_iter()
                .filter_map(|(_, message)| message)
                .collect();
            messages = no_panel_shows(panels.all()?, messages, self.feedback, &kept);
        }
        Ok(messages)
    }

    /// The messages a handler kept for the next page the browser shows, with
    /// [`EventContext::message_on_next_page`](crate::EventContext::message_on_next_page) (#278), oldest first. Reading
    /// them takes them: the session keeps them no longer once the request is done, and every component the request
    /// renders reads them all. None outside a request.
    pub fn next_page_messages(&self) -> Vec<crate::form::Message> {
        crate::form::Message::of_next_page(self.left_for_next_page(crate::form::NEXT_PAGE_MESSAGES))
    }

    /// The messages kept for the next page the browser shows, each with its place among them, `None` for one that does
    /// not read. They stay kept.
    pub(crate) fn kept_messages(&self) -> Vec<(usize, Option<crate::form::Message>)> {
        self.page
            .as_ref()
            .map(|page| page.peek_next_page(crate::form::NEXT_PAGE_MESSAGES))
            .unwrap_or_default()
            .into_iter()
            .map(|kept| crate::form::Message::of_next_page(vec![kept]).pop())
            .enumerate()
            .collect()
    }

    /// Takes the messages at `places` among those kept for the next page.
    pub(crate) fn take_kept_messages(&self, places: &[usize]) {
        if let Some(page) = self.page.as_ref().filter(|_| !places.is_empty()) {
            page.take_next_page(crate::form::NEXT_PAGE_MESSAGES, places);
        }
    }

    /// The values a handler left under `key` for the next page the browser shows, with
    /// [`EventContext::leave_for_next_page`](crate::EventContext::leave_for_next_page) (#278), oldest first. Reading
    /// them takes them, as [`next_page_messages`](Self::next_page_messages). None outside a request.
    pub fn left_for_next_page(&self, key: &str) -> Vec<serde_json::Value> {
        self.page
            .as_ref()
            .map(|page| page.show_next_page(key))
            .unwrap_or_default()
    }

    /// The input the component being rendered shows in place of its value: the values the browser sent under its
    /// name when its form refused them in the event before (#9), none for a check box left unchecked; else those
    /// [`show_input`](Self::show_input) gave it. `None` when there are neither.
    pub fn input(&self) -> Option<&[String]> {
        self.input_of(&self.path)
    }

    /// The [`input`](Self::input) the field at `path` shows, which a radio button of its group asks for (#946).
    pub(crate) fn input_of(&self, path: &ComponentPath) -> Option<&[String]> {
        self.feedback.input(path).or_else(|| {
            self.shown
                .iter()
                .find(|(field, _)| field == path)
                .map(|(_, values)| values.as_slice())
        })
    }

    /// Makes the field at `path` show `values` in place of its value, as it shows the input its form refused, which
    /// comes first (#9): what a component keeps in the page state of what the user typed, without writing it into the
    /// fields' values, and shows again, such as a wizard's step left with Back, whose input is not checked (#65). The
    /// values are those the browser sends under the field's name, none for a check box left unchecked. It holds for
    /// the rest of the rendering; asked again for the same field, the last values win.
    pub fn show_input(&mut self, path: ComponentPath, values: Vec<String>) {
        self.shown.retain(|(field, _)| *field != path);
        self.shown.push((path, values));
    }

    /// Whether the component being rendered has an error message, so a field marks itself invalid (#9); or the
    /// [`FieldPanel`](crate::FieldPanel) around it has, whose value is made of the field's (#948).
    pub fn is_invalid(&self) -> bool {
        let of_panel = |depth| {
            let panel = self.path.ancestors().find(|path| path.depth() == depth);
            panel.is_some_and(|panel| self.feedback.is_invalid(&panel))
        };
        self.feedback.is_invalid(&self.path) || given::givers::<crate::form::AroundParts>(&self.given).any(of_panel)
    }

    /// Whether the component being rendered or one inside it has an error message (#948).
    pub(crate) fn is_invalid_within(&self) -> bool {
        self.is_invalid()
            || self
                .feedback
                .messages()
                .iter()
                .any(|message| message.level() == crate::form::Level::Error && message.path().is_within(&self.path))
    }

    /// The name the component being rendered gives its form control, which the browser sends its value under: its
    /// path from the form it sits in, `name` of `form:name` and `address:street` of `form:address:street`, from the
    /// outermost one in a form inside another, `inner:note` of `form:inner:note`, as the browser posts them together
    /// (#142); its whole path outside a form (#9).
    pub fn field_name(&self) -> String {
        self.name_of(&self.path)
    }

    /// The [name](Self::field_name) of the field at `path`, the component being rendered or one around it (#946).
    pub(crate) fn name_of(&self, path: &ComponentPath) -> String {
        let segments: Vec<&str> = path.segments().skip(self.form.unwrap_or(0)).collect();
        segments.join(":")
    }

    /// Opens the element of the component being rendered, a form, whose fields are named after their paths from it
    /// (#9), or from the outermost form around it; gives back the forms around it, for
    /// [`close_form`](Self::close_form).
    ///
    /// Inside another form it opens a `<div>`, without `action`, `method` or `enctype`, as Wicket does (#142): HTML
    /// has no form inside a form, so a browser would drop its start tag and end the outer form at its end tag.
    pub(crate) fn open_form(&mut self, markup: &Markup) -> FormsAround {
        let around = FormsAround {
            outermost: self.form,
            innermost: self.inner_form,
        };
        let tag = if around.is_some() {
            for name in ["action", "method", "enctype"] {
                self.remove_bails_attribute(name);
            }
            self.write_open_tag_as(markup, Some("div"));
            None
        } else {
            self.write_open_tag(markup)
        };
        self.forms.push(FormTag {
            end: tag.filter(|tag| !tag.enctype).map(|tag| tag.end),
            files: false,
        });
        let depth = self.path.depth();
        self.form.get_or_insert(depth);
        self.inner_form = Some(depth);
        around
    }

    /// Closes the element of the form being rendered, whose fields are named after their paths from the forms
    /// `around` it again. When a control in it takes files, its start tag gets `enctype="multipart/form-data"`, unless
    /// it has an `enctype` of its own or is inside another form, whose tag gets it (#124): a browser without
    /// JavaScript sends the files then, and not only their names.
    pub(crate) fn close_form(&mut self, markup: &Markup, around: FormsAround) {
        self.close_tag_as(markup, around.is_some().then_some("div"));
        self.form = around.outermost;
        self.inner_form = around.innermost;
        if let Some(FormTag {
            end: Some(end),
            files: true,
        }) = self.forms.pop()
        {
            self.out.insert_raw(end, " enctype=\"multipart/form-data\"");
        }
    }

    /// The form being rendered, whose element is `markup`, takes `button`, named by its path from the form or by its
    /// handle (#1375), as its default one, and writes the hidden one here once it found it (#947).
    pub(crate) fn await_default_button(&mut self, button: &Address, markup: &Markup) -> Result<()> {
        let path = match button {
            Address::Path(button) => {
                let mut path = self.path.clone();
                for id in button.split(ComponentPath::SEPARATOR) {
                    path.push(id).map_err(|error| {
                        Error::new(
                            ErrorKind::Internal,
                            format!("the default button of the form at {}: {error}", markup.location()),
                        )
                    })?;
                }
                path
            }
            Address::Handle(handle) => self.path_of(handle)?,
        };
        self.default_buttons.push(DefaultButton {
            path,
            form: self.path.depth(),
            at: self.out.as_str().len(),
            rendering: false,
            attributes: None,
        });
        Ok(())
    }

    /// Writes the hidden button of the form being rendered, whose body is written (#947); an error when the one it
    /// stands for was not.
    pub(crate) fn write_default_button(&mut self, markup: &Markup) -> Result<()> {
        let Some(button) = self.default_buttons.pop() else {
            return Ok(());
        };
        let Some(attributes) = button.attributes else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the default button `{}` of the form at {} is none of its buttons, or is hidden or disabled",
                    button.path,
                    markup.location()
                ),
            ));
        };
        let mut html = format!(
            "<button type=\"submit\" class=\"{}\" tabindex=\"-1\" aria-hidden=\"true\"",
            crate::form::DEFAULT_BUTTON_CLASS
        );
        for (name, value) in attributes {
            html.push(' ');
            html.push_str(&name);
            if let Some(value) = value {
                html.push_str("=\"");
                html.push_str(&value);
                html.push('"');
            }
        }
        html.push_str("></button>");
        self.out.insert_raw(button.at, &html);
        Ok(())
    }

    /// The URL a submit button of the form being rendered posts the page's `<form>` to, its `formaction`, when that
    /// form is inside another one (#142): its own `submit`, as the browser posts the outer `<form>` without the
    /// JavaScript client; `None` in a form of its own. [`render_child`](Self::render_child) sets it on the element of
    /// a button component; a component that writes a submit button itself writes it.
    pub fn inner_form_action(&self) -> Option<String> {
        let (outermost, innermost) = (self.form?, self.inner_form?);
        if innermost == outermost {
            return None;
        }
        let form = self.path.ancestors().find(|path| path.depth() == innermost)?;
        Some(self.event_url_at(&form, "submit"))
    }

    /// The path of the innermost form around the component being rendered.
    pub(crate) fn around_form(&self) -> Option<ComponentPath> {
        let depth = self.inner_form.or(self.form)?;
        self.path.ancestors().find(|path| path.depth() == depth)
    }

    /// The component being rendered writes a control that takes files: an `<input type="file">` it writes itself,
    /// not with [`open_tag`](Self::open_tag), which tells it on its own. The forms around it get
    /// `enctype="multipart/form-data"`, so a browser without JavaScript sends the files (#124); nothing when the
    /// component is disabled, as the browser sends nothing of it.
    ///
    /// A control that only an Ajax update (#10) brings into a form needs nothing more: the JavaScript client sends a
    /// form that holds a file as `multipart/form-data` whatever its `enctype`, and without JavaScript the page is
    /// rendered whole.
    pub fn takes_files(&mut self) {
        if self.enabled {
            for form in &mut self.forms {
                form.files = true;
            }
        }
    }

    /// The language the component is rendered in: the page's (#11), or the one given around it (#247).
    pub fn language(&self) -> &Language {
        match self.given::<crate::text::ComponentLanguage>() {
            Some(own) => &own.0,
            None => &self.language,
        }
    }

    /// The locale the page writes its numbers and dates in (#244): its [language](Self::language), with the region
    /// the user chose or the browser asks for, `es-PA` where the language is `es`; the language alone outside a
    /// request. See [`format`](crate::format).
    pub fn locale(&self) -> &Language {
        if let Some(own) = self.given::<crate::text::ComponentLanguage>() {
            return &own.0;
        }
        match (&self.page, self.outside) {
            (Some(page), _) if page.language() == &self.language => page.locale(),
            (None, Some(outside)) => &outside.locale,
            _ => &self.language,
        }
    }

    /// The text `key` for the component being rendered, in the page's language (#11): a Fluent message, `title`, or
    /// one of its attributes, `email.placeholder`. The [`text`](crate::text) module says where it is looked up.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when there is no such text, or it needs arguments.
    pub fn text(&self, key: &str) -> Result<String> {
        self.find_text(key, None)
    }

    /// The text `key` with its arguments, `{ $count }` in Fluent; see [`text`](Self::text).
    pub fn text_with(&self, key: &str, args: &Args) -> Result<String> {
        self.find_text(key, Some(args))
    }

    /// The text of `message`, for a component that shows feedback messages: the string it was given, or its
    /// [`Text`](crate::Text) in the language of this render (#361), looked up as one of the component whose handler
    /// added it. A missing text is an error, as for [`text`](Self::text).
    pub fn message_text(&self, message: &crate::form::Message) -> Result<String> {
        let (language, locale) = self.texts.of_component(self.given(), &self.language, self.locale());
        crate::form::note_shown(message);
        message.text_in(self.texts, &language, locale)
    }

    /// The text `key`, as [`text`](Self::text); `None` when there is no such text.
    pub(crate) fn try_text(&self, key: &str) -> Result<Option<String>> {
        let (language, locale) = self.texts.of_component(self.given(), &self.language, self.locale());
        self.texts
            .try_find(&language, locale, &self.scope, &self.path, key, None)
    }

    fn find_text(&self, key: &str, args: Option<&Args>) -> Result<String> {
        let (language, locale) = self.texts.of_component(self.given(), &self.language, self.locale());
        self.texts.find(&language, locale, &self.scope, &self.path, key, args)
    }

    /// The scripts and style sheets the components rendered so far asked for in their
    /// [`head`](Component::head) (#60), each URL once, in the order first asked: what the page writes into its
    /// `<head>`, or an Ajax answer brings.
    pub fn head(&self) -> &[HeadItem] {
        self.head.items()
    }

    /// Asks for `item` in the page's `<head>`, as [`Head::add`] does, for one made of what only the render knows, its
    /// texts or its URLs (#1530). It applies when the whole page renders; in an Ajax answer it does nothing.
    pub fn page_head(&mut self, item: HeadItem) {
        if self.html.is_some() {
            self.head.add(item);
        }
    }

    /// The head the components and templates rendered so far asked for: their items and the templates' markup (#36),
    /// for the page to write into its `<head>`.
    pub(crate) fn take_head(&mut self) -> Head<'r> {
        std::mem::take(&mut self.head)
    }

    /// The HTML written so far.
    pub(crate) fn written(&self) -> &str {
        self.out.as_str()
    }

    /// The path of the component being rendered.
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }

    /// The path of the component that carries `handle` (#1376): of several, the one nearest to the component being
    /// rendered, as [`EventContext::add`](crate::EventContext::add) finds it from the component whose event runs. The
    /// whole page is looked through, also when an Ajax answer renders a part of it.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when none carries it, when several are as near, and outside a
    /// page, as for a component rendered alone.
    pub fn path_of(&self, handle: &Handle) -> Result<ComponentPath> {
        handle.one(&self.page_of(&self.path)?.carriers(*handle)?, &self.path)
    }

    /// The id of the element of the component that carries `handle` (#1377), as [`path_of`](Self::path_of) finds it,
    /// for an attribute that names the element, such as `aria-controls`: the template's, or the component's markup id.
    pub fn id_of(&self, handle: &Handle) -> Result<String> {
        let path = self.path_of(handle)?;
        Ok(self.element_id(&path).unwrap_or_else(|| path.markup_id()))
    }

    /// The path of the component that carries `handle`, nearest to the one at `from` in place of the one being rendered
    /// (#1377): for a widget that keeps the handle a handler named with the path of the component whose event ran, as a
    /// popover keeps what it points at. The errors are those of [`path_of`](Self::path_of).
    ///
    /// The component at `from` may be gone by then, as the row of a list, and what is nearest to its place another
    /// row's: [`element_id`](Self::element_id) tells.
    pub fn path_near(&self, handle: &Handle, from: &ComponentPath) -> Result<ComponentPath> {
        handle.one(&self.page_of(from)?.carriers(*handle)?, from)
    }

    /// The id of the element of the component at `path` (#1377): the one its template gives it, or the component's
    /// [markup id](ComponentPath::markup_id). `None` when the page has no component there, and outside a page.
    pub fn element_id(&self, path: &ComponentPath) -> Option<String> {
        self.panels?.element_id(path)
    }

    /// The paths of the components that carry `handle`, nearest to the one at `from`: one at least, or an error, as of
    /// [`path_of`](Self::path_of).
    pub(crate) fn paths_of(&self, handle: &Handle, from: &ComponentPath) -> Result<Vec<ComponentPath>> {
        handle.nearest(&self.page_of(from)?.carriers(*handle)?, from)
    }

    /// The whole page, which holds what the component at `from` names by a handle.
    fn page_of(&self, from: &ComponentPath) -> Result<&'r dyn PagePanels> {
        self.panels.ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                format!("`{from}` names a component by its handle, but renders outside a page, which would hold it"),
            )
        })
    }

    /// How the application runs: whether `bails:` attributes stay in the output.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Where the HTML goes.
    pub fn out(&mut self) -> &mut HtmlWriter {
        &mut self.out
    }

    /// The URL that sends `event` to the component being rendered.
    pub fn event_url(&self, event: &str) -> String {
        self.event_url_at(&self.path, event)
    }

    /// The [event URL](Self::event_url) of `event` of the component at `path`, as one around the one being rendered.
    pub fn event_url_at(&self, path: &ComponentPath, event: &str) -> String {
        self.with_limits_of(path, self.urls.event_url(path, event))
    }

    /// The URL a link follows to send `event` to the component being rendered without the JavaScript client (#131),
    /// for its `href`: a `GET` of the page's URL with the version of its state and the event with a key that lets it go
    /// for this session alone. [`Link`](crate::Link) writes it; the client sends the event to the
    /// [event URL](Self::event_url) instead.
    pub fn link_url(&self, event: &str) -> String {
        self.with_limits_of(&self.path, self.urls.link_url(&self.path, event))
    }

    /// The [link URL](Self::link_url) of `event` of the component at `path`, as one around the one being rendered.
    pub fn link_url_at(&self, path: &ComponentPath, event: &str) -> String {
        self.with_limits_of(path, self.urls.link_url(path, event))
    }

    /// The URL of the resource `name` of the component being rendered (#27), which [`Component::on_resource`]
    /// answers, for the component to write into its markup: `data-rows-url`. It reads the version of the page's state
    /// that is being rendered.
    pub fn resource_url(&self, name: &str) -> String {
        self.urls.resource_url(&self.path, name)
    }

    /// The [resource URL](Self::resource_url) for the `href` of an `<a>`, such as a download's. A state token that holds
    /// the state itself is written once in the page, not in each of its links: the client adds it to the one the
    /// browser is about to follow, and a browser without JavaScript gets the page with links that hold it (#1014).
    pub fn resource_link_url(&self, name: &str) -> String {
        self.urls.resource_link_url(&self.path, name)
    }

    /// The [resource URL](Self::resource_url) of a resource that the client alone asks for, adding the state (#1014).
    pub(crate) fn client_resource_url(&self, name: &str) -> String {
        self.urls.client_resource_url(&self.path, name)
    }

    /// The full URL of `url` (#475), a path such as `url_of` and `url_of_resource` write, with the scheme, the host and
    /// the port the browsers reach the application at, [`AppBuilder::public_origin`](crate::AppBuilder::public_origin)
    /// or the request's: `https://example.com/files/countries.json`, as Wicket's `UrlRenderer.renderFullUrl`. A full
    /// URL already, or anything that is no path, is given as it is; so is a path when the request has no host, or
    /// outside an application.
    pub fn full_url(&self, url: &str) -> String {
        match &self.page {
            Some(page) => page.full_url(url),
            None => self.own_url(url.to_owned()),
        }
    }

    /// The full URL of the path `url` with the application's own origin,
    /// [`AppBuilder::public_origin`](crate::AppBuilder::public_origin), never the request's `Host` (#1530): `None`
    /// without one, outside a page, or when `url` is no path.
    pub fn public_url(&self, url: &str) -> Option<String> {
        crate::origin::public_url(self.page.as_ref()?.extensions(), url)
    }

    /// What the component can see of the request the page renders for (#66): its extensions, such as the store of a
    /// crate built on Bails, its language and the key of its session, as a page's `load` sees them. `None` outside an
    /// application, as in tests of components alone. Rendering reads; what it changes in the session is kept, but a
    /// component has no reason to.
    pub fn page_context(&self) -> Option<&PageContext<'r>> {
        self.page.as_ref()
    }

    /// The token of the version of the page's state being rendered (#63): another one after each event, the same when
    /// the page shows that version again. For a widget whose element the browser is to start anew each time a new
    /// version renders it, as one that shows the messages of the event that made it (#23). `None` outside a page, as
    /// in tests of components.
    pub fn state_token(&self) -> Option<&str> {
        self.urls.state_token()
    }

    /// Whether a component may write the URL of an event (#1529): not in a [stateless](crate::Page::stateless) page, nor
    /// in what is rendered outside a page, as a mail.
    pub fn takes_events(&self) -> bool {
        self.urls.takes_events()
    }

    /// The state token the events of the render being made bring (#176), which the forms write for a post without
    /// the client.
    pub(crate) fn event_state_token(&self) -> Option<&str> {
        self.urls.event_state_token()
    }

    /// The session's request token, which a form writes for a post without the client (#131); `None` outside a page.
    pub(crate) fn request_token(&self) -> Option<&str> {
        self.urls.request_token()
    }

    /// The name of the control of the file field named `name`, which takes files within `limits` (#177):
    /// `<name>~<grant>`, its grant signed for the page and its session; `name` alone outside a page.
    pub(crate) fn file_control_name(&self, name: &str, limits: &crate::form::FileLimits) -> String {
        match self.urls.file_grant_at(&self.path, name, &limits.encode()) {
            Some(grant) => format!("{name}{}{grant}", crate::form::GRANT_SEPARATOR),
            None => name.to_owned(),
        }
    }

    /// The URL of the page being rendered without Bails' own parameters (#65): the URL of the parameters its state
    /// gives ([`Page::params`](crate::Page::params)), or else the one it was opened with, `/settings?tab=profile`.
    /// A link to it opens the page anew, its state made from its parameters: what a component writes, with a parameter
    /// of its own changed, for a link that works without the JavaScript client, as a tab does. Empty outside a page,
    /// as in tests of components.
    pub fn page_url(&self) -> &str {
        self.urls.page_url()
    }

    /// The [URL of the page](Self::page_url) with its query's parameter `name` set to `value`, in place of those it had:
    /// `/settings?tab=billing`. It is sealed as every URL of the page when its URLs are
    /// ([`AppBuilder::seal_urls`](crate::AppBuilder::seal_urls)), which a query written by hand after it is not.
    pub fn page_url_with(&self, name: &str, value: &str) -> String {
        let page = crate::current::answered().and_then(|scope| {
            let target = scope.answering.as_ref()?.target.as_ref()?;
            Some(target.type_id)
        });
        match self.routes {
            Some(routes) => routes.with_query(page, self.page_url(), name, value),
            None => crate::app::routes::with_query(self.page_url(), name, value),
        }
    }

    /// Whether `url`, a URL this context wrote, has the path of the page being rendered, whatever the query of each.
    /// Sealed URLs ([`AppBuilder::seal_urls`](crate::AppBuilder::seal_urls)) are compared by what they seal.
    pub fn is_page_path(&self, url: &str) -> bool {
        let clear = |url| match self.routes {
            Some(routes) => routes.clear(url),
            None => std::borrow::Cow::Borrowed(url),
        };
        let path = |url: &str| url.split(['?', '#']).next().unwrap_or_default().to_owned();
        path(&clear(url)) == path(&clear(self.page_url()))
    }

    /// The token of the page's subscription to `topic` (#13), for the component to write into the
    /// [`PUSH_ATTRIBUTE`](crate::push::PUSH_ATTRIBUTE) of its element, as
    /// [`ComponentExt::subscribe`](crate::ComponentExt::subscribe_to) does: the page gets the pushes to the topic while
    /// the element is on it. `None` outside a page, as in tests of components.
    pub fn push_token(&self, topic: &Topic) -> Option<String> {
        self.urls.push_token_at(&self.path, topic)
    }

    /// The bookmarkable URL of page `P` with `params` (#159), for the component to write into its markup, as a
    /// [`PageLink`](crate::PageLink) does: `<a href="/orders/42">`.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `P` is not mounted, when `params` do not fit its path,
    /// or when the component is rendered outside an application, as by a test of the component alone.
    pub fn url_of<P: DataPage>(&self, params: &P::Params) -> Result<String> {
        self.page_routes()?.url_of::<P>(params).map(|url| self.mounted_url(url))
    }

    /// Whether the page being rendered is `P` with `params` (#159), so a link to it is the current one of its menu: its
    /// [URL](Self::page_url) has the same path, and every query parameter `params` write, with the same value. The page
    /// may have more: `/orders` is the page shown at `/orders?sort=date`. An error as for [`url_of`](Self::url_of).
    pub fn shows<P: DataPage>(&self, params: &P::Params) -> Result<bool> {
        let routes = self.page_routes()?;
        let (route, written) = routes.written_of::<P>(params)?;
        self.current_link(routes, route, written).map(|(_, current)| current)
    }

    /// The URL of page `P` with `params`, and whether the page being rendered is that one, or `P` with any parameters
    /// when `any_params` (#159).
    pub(crate) fn link_to<P: DataPage>(&self, params: &P::Params, any_params: bool) -> Result<(String, bool)> {
        let routes = self.page_routes()?;
        let (route, written) = routes.written_of::<P>(params)?;
        let (url, current) = self.current_link(routes, route, written)?;
        let any = any_params
            && crate::current::request().is_some_and(|request| request.page() == Some(std::any::type_name::<P>()));
        Ok((url, current || any))
    }

    /// Writes the attributes of a template's `bails:page` (#159) into `out`, for a component that writes the nodes of
    /// its markup itself. An error that says where the template wrote it, as for [`url_of`](Self::url_of).
    pub fn write_page_attribute(&self, link: &PageAttribute, out: &mut HtmlWriter) -> Result<()> {
        let (url, current) = self.page_link(link)?;
        link.write(out, &url, current);
        Ok(())
    }

    /// The URL of a template's `bails:page`, and whether the page being rendered is that one (#159).
    fn page_link(&self, link: &PageAttribute) -> Result<(String, bool)> {
        self.page_routes()
            .and_then(|routes| {
                let (route, written) = routes.written_of_name(link.page(), link.query())?;
                self.current_link(routes, route, written)
            })
            .map(|(url, current)| (crate::app::routes::with_fragment(url, link.fragment()), current))
            .map_err(|error| Error::new(error.kind(), format!("at {}: {}", link.location(), error.message())))
    }

    /// The place within the page of the component nearest to this one that carries `handle` (#1385): `#bails-comments`.
    pub(crate) fn url_of_component(&self, handle: crate::Handle) -> Result<String> {
        let id = self.id_of(&handle)?;
        Ok(crate::app::routes::with_fragment(String::new(), &id))
    }

    /// The URL of the page at `route` that writes `written`, and whether the page being rendered is at it.
    fn current_link(&self, routes: &Routes, route: &Route, written: String) -> Result<(String, bool)> {
        let url = routes.mapped(route, written.clone())?;
        let page = routes.clear(self.page_url());
        let mut current = crate::app::routes::is_shown(&written, &routes.clear(&url), &page);
        // The page shown may be at another of its paths (#1121).
        for other in routes.written_elsewhere(route, &written) {
            let mapped = routes.mapped(route, other.clone())?;
            current = current || crate::app::routes::is_shown(&other, &routes.clear(&mapped), &page);
        }
        Ok((self.mounted_url(url), current))
    }

    fn page_routes(&self) -> Result<&'r Routes> {
        self.routes.ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the URLs of pages are known only in an application's pages",
            )
        })
    }

    /// The URL of resource `R` with `params` (#26), for the component to write into its markup:
    /// `<img src="/photos/42">`.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `R` is not mounted, when `params` do not fit its path,
    /// or when the component is rendered outside an application, as by a test of the component alone.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        let routes = self.routes.ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the URLs of resources are known only in an application's pages",
            )
        })?;
        routes.url_of_resource::<R>(params).map(|url| self.mounted_url(url))
    }

    /// The URL of `asset` (#61), for the component to write into its markup, `<img src="…">`: its form's (#245)
    /// [`url`](crate::asset::Asset::url) with the application's [base path](crate::AppBuilder::base_path) in front
    /// (#199), `/shop/_bails/shop/logo-<hash>.svg`, or as it is without one, and outside a page, as in tests of
    /// components. A [head item](crate::HeadItem) of an asset needs no such care: the page writes it with the base
    /// path.
    pub fn url_of_asset(&self, asset: &crate::asset::Asset) -> String {
        let asset = asset.in_form(self.style(), self.locale());
        self.own_url(crate::app::base::join(self.routes.and_then(Routes::base), asset.url()))
    }

    /// The URL of `path`, a path within the application the code writes by hand (#331), as a static file's,
    /// `/favicon.svg`: with the application's [base path](crate::AppBuilder::base_path) in front, `/shop/favicon.svg`,
    /// or as it is without one, and outside a page, as in tests of components. A template writes it with `bails:href`
    /// and the like, a head item with [`HeadItem::in_app`](crate::HeadItem::in_app).
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `path` does not start with one `/`, has a `.` or `..`
    /// segment, or holds a space, a control character or a backslash.
    pub fn url_of_path(&self, path: &str) -> Result<String> {
        crate::app::base::join_path(self.routes.and_then(Routes::base), path)
            .map(|url| self.own_url(url))
            .map_err(|problem| Error::new(ErrorKind::Internal, problem))
    }

    /// The URL of the application's [home page](crate::AppBuilder::home) (#184), as the URL listeners map it (#181),
    /// for a link a component writes, as a site's logo is: `None` when the application has none, or outside a page, as
    /// in tests of components. An error when a URL listener fails.
    pub fn home_url(&self) -> Result<Option<String>> {
        let home = self.routes.map_or(Ok(None), Routes::home_url)?;
        Ok(home.map(|url| self.mounted_url(url)))
    }

    /// Whether the component being rendered and all its ancestors are enabled, so its events may be sent.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Whether a rule of the state [requires](Component::is_required) the component being rendered, a field, which then
    /// marks itself as one that is always required does (#1155).
    pub fn is_required(&self) -> bool {
        self.required
    }

    /// The `id` the element of `markup` gets when the component being rendered writes it: the template's own, else
    /// the markup id of the path. `None` when the markup writes no element.
    ///
    /// A component that asks for its own element's id before it writes its tag, to point at it from another element
    /// or from a script, gets it written on its element (#140). One that asks after it wrote its tag without the id
    /// fails to render in [`Mode::Development`], and logs a warning in [`Mode::Production`]: ask first, or declare it
    /// with [`with_markup_id`](crate::ComponentExt::with_markup_id).
    pub fn markup_id(&self, markup: &Markup) -> Option<String> {
        let element = markup.element().filter(|_| markup.has_tag())?;
        if let Some(id) = element.attribute("id") {
            return Some(id.to_owned());
        }
        if address(markup) == self.markup {
            self.id_needed.set(true);
            if !self.tag_written {
                self.id_wanted.set(true);
            } else if !self.id_wanted.get() {
                self.late_id.set(true);
            }
        }
        Some(self.path.markup_id())
    }

    /// Renders the child `id` into its `markup`: goes down to its path, renders it if it is visible (or a placeholder,
    /// when it asks for one), and comes back up. A visible child is asked for its [`head`](Component::head) items
    /// first (#60).
    ///
    /// A child rendered into the markup of the component that renders it is an item of a repeater, such as a
    /// [`ListView`](crate::ListView)'s row: its id is left out of the keys of texts (#11).
    pub fn render_child<S>(
        &mut self,
        id: &str,
        component: &dyn Component<S>,
        markup: &Markup,
        state: &S,
    ) -> Result<()> {
        self.render_child_with(id, component, markup, state, false)
    }

    /// [`render_child`](Self::render_child); a hidden child renders its placeholder when it asks for one, or when
    /// `placeholder` says so.
    fn render_child_with<S>(
        &mut self,
        id: &str,
        component: &dyn Component<S>,
        markup: &Markup,
        state: &S,
        placeholder: bool,
    ) -> Result<()> {
        self.path
            .push(id)
            .map_err(|error| Error::new(ErrorKind::Internal, format!("at {}: {error}", markup.location())))?;
        self.changes.clear();
        self.carried.clear();
        self.lead.clear();
        self.shape = None;
        let address = address(markup);
        let row = address == self.markup;
        self.scope.push(row);
        let parent = std::mem::replace(&mut self.markup, address);
        if let Some(recording) = self.recording {
            let ids = component.child_ids(markup);
            recording.start(self.path.as_str(), component.type_name(), markup.location(), ids);
        }
        let configured = crate::configure::configured_in(Some(&self.configured), component, self.path.as_str(), state);
        let visible = (!self.enclosed.is_empty() && self.enclosed.contains(&self.path)) || configured.is_visible();
        if let Some(recording) = self.recording {
            recording.configured(visible, self.enabled && configured.is_enabled());
        }
        if !row
            && markup.is_labelled()
            && let Some(labels) = &mut self.labels
        {
            let enabled = self.enabled && configured.is_enabled();
            let rules = given::nearest(&self.given);
            let control = control_of(
                component,
                markup,
                self.path.as_str(),
                state,
                enabled,
                self.feedback,
                rules,
            );
            labels.insert(control.id, control.class);
        }
        // A repeater's row writes its id, whose last segment is its key, so an update's morph follows it (#857).
        let needed = markup.is_labelled()
            || component.has_markup_id()
            || matches!(component.form_part(), Some(FormPart::Form(_) | FormPart::Field(_)));
        let wanted = row || needed;
        let result = if visible {
            let outer_id = (
                self.id_wanted.replace(wanted),
                self.tag_written,
                self.late_id.replace(false),
                self.id_needed.replace(needed),
            );
            self.tag_written = false;
            let enabled = self.enabled;
            self.enabled = enabled && configured.is_enabled();
            let required = component.is_required(state)
                || given::nearest::<FormRules>(&self.given).is_some_and(|rules| rules.require(component, state));
            let required = std::mem::replace(&mut self.required, required);
            if let Some(FormPart::Button(_)) = component.form_part()
                && let Some(action) = self.inner_form_action()
            {
                self.set_bails_attribute("formaction", &action);
            }
            if let Some(default) = self.default_buttons.last_mut()
                && default.path == self.path
            {
                default.rendering = self.enabled
                    && self.inner_form == Some(default.form)
                    && matches!(component.form_part(), Some(FormPart::Button(_)));
            }
            // What it gives holds while it renders (#287); nothing is kept when it gives nothing.
            let around = self.given.len();
            component.provide(state, &mut Given::new(&mut self.given, self.path.depth()));
            component.rendering(state, crate::hooks::Stage::Before, self);
            let result = if self.components.is_empty() {
                component
                    .head(state, &mut self.head)
                    .and_then(|()| component.render(markup, state, self))
            } else {
                self.render_heard(component, markup, state)
            };
            if result.is_ok() {
                component.rendering(state, crate::hooks::Stage::After, self);
            }
            self.given.truncate(around);
            self.enabled = enabled;
            self.required = required;
            let result = result.and_then(|()| self.check_xml(component.type_name(), markup));
            let late = self.late_id.get();
            let unwritten = markup.is_labelled() && !row && !self.tag_written && self.mode == Mode::Development;
            let (id_wanted, tag_written, late_id, id_needed) = outer_id;
            self.id_needed.set(id_needed);
            self.id_wanted.set(id_wanted);
            self.tag_written = tag_written;
            self.late_id.set(late_id);
            match result {
                Ok(()) if late => self.late_markup_id(component.type_name(), markup),
                Ok(()) if unwritten => Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "a bails:for names `{}`, a {} at {}, which writes no element to point at",
                        self.path,
                        component.type_name(),
                        markup.location()
                    ),
                )),
                result => result,
            }
        } else {
            let own_id = markup
                .element()
                .is_some_and(|element| element.attribute("id").is_some());
            if component.placeholder() || (placeholder && (wanted || own_id)) {
                self.write_placeholder(markup);
            } else if placeholder && markup.element().is_some() && markup.has_tag() && self.first.is_none() {
                // An Ajax update of a component the page shows without an id: the answer cannot find it (#140).
                self.first = Some((self.path.depth(), None));
            }
            Ok(())
        };
        if let Some(recording) = self.recording {
            recording.finish();
        }
        self.markup = parent;
        self.scope.pop();
        self.changes.clear();
        self.carried.clear();
        self.lead.clear();
        self.shape = None;
        self.path.pop();
        result
    }

    /// What follows a component's render that asked for its markup id after it wrote its tag without one (#140): an
    /// error in [`Mode::Development`], a warning once for each place in a template in [`Mode::Production`].
    fn late_markup_id(&self, component: &'static str, markup: &Markup) -> Result<()> {
        let problem = format!(
            "`{}`, a {component} at {}, asked for its markup id after it wrote its tag without one, so its element \
             has none: ask for it before `open_tag`, or give the component `.with_markup_id()`",
            self.path,
            markup.location()
        );
        if self.mode == Mode::Development {
            return Err(Error::new(ErrorKind::Internal, problem));
        }
        warn_once("late markup id", markup.location(), || problem);
        Ok(())
    }

    /// Renders `component`, visible, for the component listeners (#181): they hear it start and finish, and a change
    /// they made to a start tag that Bails refused fails it.
    fn render_heard<S>(&mut self, component: &dyn Component<S>, markup: &Markup, state: &S) -> Result<()> {
        let outer = std::mem::replace(&mut self.component, component.type_name());
        self.tell_components(|listener, info| listener.render_started(info));
        let result = component
            .head(state, &mut self.head)
            .and_then(|()| component.render(markup, state, self))
            .and_then(|()| self.refused.take().map_or(Ok(()), Err));
        self.tell_components(|listener, info| listener.render_finished(info));
        self.component = outer;
        result
    }

    /// Tells the component listeners about the component being rendered.
    fn tell_components(&self, tell: impl Fn(&dyn ComponentListener, &ComponentInfo<'_>)) {
        let info = ComponentInfo::new(&self.path, self.component, self.mode);
        tell_components(self.components, self.forward_panics, &info, tell);
    }

    /// Has the component listeners change `attributes`, the start tag of an `element` (#181), but those Bails keeps and
    /// `owned`, which it wrote on the tag. A refused change fails the render in [`Mode::Development`], and is left out
    /// with a warning in [`Mode::Production`]; the changes of a listener that panics are left out.
    fn tell_tag(
        &mut self,
        element: &str,
        attributes: &mut Vec<(Cow<'static, str>, Option<Cow<'static, str>>)>,
        owned: &[Cow<'static, str>],
    ) {
        let listeners = self.components;
        for named in listeners {
            let info = ComponentInfo::new(&self.path, self.component, self.mode);
            let mut tag = ComponentTag::new(element, attributes, owned);
            if let Err(panic) = panics::catch_now(|| named.listener.tag(&info, &mut tag), self.forward_panics) {
                tracing::error!(listener = named.name, "a component listener {panic}");
                continue;
            }
            let (changes, refused) = tag.into_parts();
            for (attribute, reason) in refused {
                let attribute = attribute.escape_debug();
                if self.mode == Mode::Development {
                    self.refused.get_or_insert_with(|| {
                        Error::new(
                            ErrorKind::Internal,
                            format!(
                                "the component listener {} may not change the attribute `{attribute}` of the \
                                 <{element}> of `{}`: {reason}",
                                named.name, self.path
                            ),
                        )
                    });
                } else {
                    tracing::warn!(
                        listener = named.name,
                        attribute = %attribute,
                        element,
                        component = %self.path,
                        "a component listener's change was left out: {reason}"
                    );
                }
            }
            for (name, kind) in changes {
                apply_change(attributes, name, kind);
            }
        }
    }

    /// Renders a body: its static chunks as they are, each `<bails:message>` as its text, and each nested id with its
    /// component from `children`.
    ///
    /// The body of a template's root is the template's: what it renders finds its texts in the template's bundle
    /// (#11). A `<bails:message>` is a text of the component being rendered, the one whose markup holds it.
    ///
    /// The root of a template brings what its `<bails:head>`s, and its layouts', add to the page's head (#36), as a
    /// component's [`head`](Component::head) does: the markup of each once, however many times the template renders.
    pub fn render_body<S>(&mut self, markup: &Markup, children: &dyn Children<S>, state: &S) -> Result<()> {
        let template = markup.element().is_none() && !std::ptr::eq(markup, Markup::empty());
        if !template && children.is_template() {
            self.lost_panel(markup)?;
        }
        if template {
            self.check_syntax(markup)?;
            self.scope.enter(markup);
            if let Some(recording) = self.recording {
                recording.template(markup.location());
            }
        }
        let result = if template {
            self.render_head(markup)
                .and_then(|()| self.render_nodes(markup, markup.body(), children, state))
        } else {
            self.render_nodes(markup, markup.body(), children, state)
        };
        if template {
            self.scope.leave(markup);
        }
        result
    }

    /// What follows a panel given as the children of the element at `markup` (#1850), which renders that element's body
    /// and nothing of the panel: an error in development, a warning in production.
    fn lost_panel(&self, markup: &Markup) -> Result<()> {
        let problem = || {
            format!(
                "the component at `{}` got the struct of a template as its children, at {}, so the template does not \
                 render: put the panel itself there, or at a bails:id inside the element",
                self.path,
                markup.location()
            )
        };
        if self.mode == Mode::Development {
            return Err(Error::new(ErrorKind::Internal, problem()));
        }
        warn_once("panel as children", markup.location(), problem);
        Ok(())
    }

    /// Gives the markup `render` writes, which stays out of the page (#1590): for a component that writes something else
    /// in its place with [`HtmlWriter::trusted`], as [`Transformed`](crate::Transformed) does with its body.
    ///
    /// All but the markup is as if it had been written: what the components rendered ask of the page's head stays. A tag
    /// opened in `render` is closed in it.
    pub fn capture(&mut self, render: impl FnOnce(&mut Self) -> Result<()>) -> Result<TrustedHtml> {
        let whole = self.out.part();
        let rendered = render(self);
        let html = self.out.rejoin(whole);
        rendered.map(|()| html)
    }

    /// Renders the border whose template's root is `root`, its ids among `children`, with `body` writing what goes at its
    /// `<bails:body/>` (#943), which finds its texts as the rest of the template it was written in.
    pub(crate) fn render_border<S>(
        &mut self,
        root: &Markup,
        children: &dyn Children<S>,
        state: &S,
        body: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let nodes = root.body();
        let at = root.border_body().ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                format!("the border {} holds no <bails:body/>", root.location()),
            )
        })?;
        self.check_syntax(root)?;
        self.scope.enter(root);
        let before = self
            .render_head(root)
            .and_then(|()| self.render_nodes(root, &nodes[..at], children, state));
        self.scope.leave(root);
        before?;
        body(self)?;
        self.scope.enter(root);
        let after = self.render_nodes(root, &nodes[at + 1..], children, state);
        self.scope.leave(root);
        after
    }

    /// Renders the body of a component's `markup` as [`render_body`](Self::render_body) does, with the attribute
    /// ` name="value"`, its value escaped, in the start tag of `element`, which [`Markup::static_element`] found in its
    /// static start (#437). The name comes from code, never from input. An element of another markup is an error.
    pub fn render_body_with_attribute<S>(
        &mut self,
        markup: &Markup,
        children: &dyn Children<S>,
        state: &S,
        element: &StaticElement,
        attribute: (&str, &str),
    ) -> Result<()> {
        let body = markup.body();
        let split = element.split(body).filter(|_| markup.element().is_some());
        let Some((node, before, after)) = split else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the element given an attribute is not in the body of the markup at {}",
                    markup.location()
                ),
            ));
        };
        self.render_nodes(markup, &body[..node], children, state)?;
        let in_tag = node > 0 && body[node - 1].is_in_tag();
        self.write_static(before, in_tag);
        self.out.attribute(attribute.0, attribute.1);
        self.write_static(after, true);
        self.render_nodes(markup, &body[node + 1..], children, state)
    }

    /// Asks the head for what the `<bails:head>`s of the template whose root is `markup` add (#36): its style sheets
    /// and modules as items, and its markup, with its texts, those of the template's component.
    fn render_head(&mut self, markup: &Markup) -> Result<()> {
        for part in markup.head() {
            match part {
                HeadPart::Style(url) => {
                    self.head.style(*url);
                }
                HeadPart::Script(url) => {
                    self.head.script(*url);
                }
                HeadPart::StylePath(path) => {
                    self.head.add(HeadItem::style(*path).in_app());
                }
                HeadPart::ScriptPath(path) => {
                    self.head.add(HeadItem::script(*path).in_app());
                }
                HeadPart::StyleAsset(asset) => {
                    let url = asset.in_form(self.style(), self.locale()).url();
                    self.head.style(url);
                }
                HeadPart::ScriptAsset(asset) => {
                    let url = asset.in_form(self.style(), self.locale()).url();
                    self.head.script(url);
                }
                HeadPart::Markup { body, location } => {
                    if self.head.has_markup(location) {
                        continue;
                    }
                    let mut out = HtmlWriter::new();
                    for node in *body {
                        match node {
                            Node::Text(text) => out.markup(text),
                            Node::Nonce => Self::write_nonce(&mut out, self.nonce),
                            Node::Message(message) => {
                                let text = self.text(message.key()).map_err(|error| {
                                    Error::new(error.kind(), format!("at {}: {}", message.location(), error.message()))
                                })?;
                                out.text(&text);
                            }
                            Node::MessageAttribute(attribute) => {
                                out.attribute(attribute.name(), &self.attribute_text(attribute)?);
                            }
                            Node::PathAttribute(attribute) => {
                                out.attribute(attribute.name(), &attribute.value(self)?);
                            }
                            Node::Child(child) => {
                                return Err(Error::new(
                                    ErrorKind::Internal,
                                    format!(
                                        "a <bails:head> holds no bails:id, but `{}` is at {}",
                                        child.id(),
                                        child.location()
                                    ),
                                ));
                            }
                            // The template's reader refuses them in a <bails:head>.
                            Node::PageAttribute(_)
                            | Node::LabelFor(_)
                            | Node::LabelText(_)
                            | Node::LabelName(_)
                            | Node::Body
                            | Node::HeadItems(_) => {}
                            Node::Enclosure(enclosure) => {
                                return Err(Error::new(
                                    ErrorKind::Internal,
                                    format!(
                                        "a <bails:head> holds no enclosure, but one is at {}",
                                        enclosure.location()
                                    ),
                                ));
                            }
                        }
                    }
                    self.head.add_markup(location, out.into_string());
                }
            }
        }
        Ok(())
    }

    /// Marks where `place`, in the body of `markup`, is, for the page to write its head items there (#1579); nothing
    /// but on a page rendered whole. An error in development when the page has the place already, or when it is in the
    /// template of a component of the page, whose updates would take the items away.
    fn mark_head_place(&mut self, place: &HeadPlace, markup: &Markup) -> Result<()> {
        if !self.head_places {
            return Ok(());
        }
        let shown = || crate::head::place_shown(place.name());
        if self.mode == Mode::Development && markup.element().is_none() && !self.path.is_root() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{} at {} is in the template of the component `{}`: it goes in the page's template or its layout",
                    shown(),
                    place.location(),
                    self.path.as_str()
                ),
            ));
        }
        if self.head.add_place(place.name()) {
            crate::head::write_place(&mut self.out, place.name());
        } else if self.mode == Mode::Development {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the page has another {} at {}: it holds at most one",
                    shown(),
                    place.location()
                ),
            ));
        }
        Ok(())
    }

    /// Writes the static HTML `html` of a template, dressed by the [`ClassRules`] given around it (#1202).
    fn write_static(&mut self, html: &'static str, in_tag: bool) {
        let dressed = self
            .given::<ClassRules>()
            .and_then(|rules| rules.dress(self, html, in_tag));
        match dressed {
            Some(html) => self.out.template(&html),
            None => self.out.template(html),
        }
    }

    /// Renders `body`, nodes at the level of `markup`, whose ids are among `children`.
    fn render_nodes<S>(&mut self, markup: &Markup, body: &[Node], children: &dyn Children<S>, state: &S) -> Result<()> {
        let mut index = 0;
        while let Some(node) = body.get(index) {
            index += 1;
            match node {
                Node::Text(text) => {
                    let in_tag = index > 1 && body.get(index - 2).is_some_and(Node::is_in_tag);
                    self.write_static(text, in_tag);
                }
                Node::Nonce => Self::write_nonce(&mut self.out, self.nonce),
                Node::HeadItems(place) => self.mark_head_place(place, markup)?,
                Node::Body => {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!("the <bails:body/> of {} is rendered by a Border", markup.location()),
                    ));
                }
                Node::Child(child) => {
                    let component = children.get(child.id()).ok_or_else(|| {
                        Error::new(
                            ErrorKind::Internal,
                            format!("no component for bails:id `{}` at {}", child.id(), child.location()),
                        )
                    })?;
                    if let Some(label) = child.element().and_then(Element::label_for) {
                        let control = self.label_id(label, markup, children, state)?;
                        let outer =
                            std::mem::replace(&mut self.label, control.map(|control| (address(child), control)));
                        let result = self.render_child(child.id(), component, child, state);
                        self.label = outer;
                        result?;
                    } else {
                        self.render_child(child.id(), component, child, state)?;
                    }
                }
                Node::LabelFor(label) => {
                    let control = self.label_id(label, markup, children, state)?;
                    label.write(&mut self.out, control.as_ref());
                }
                Node::LabelText(label) => {
                    if let Some(text) = self.label_text(label, true, markup, children, state)? {
                        self.out.text(&text);
                    }
                }
                Node::LabelName(name) => match self.label_text(name.field(), false, markup, children, state)? {
                    Some(text) => self.out.text(&text),
                    None => self.render_nodes(markup, name.body(), children, state)?,
                },
                Node::Message(message) if !message.parts().is_empty() => {
                    let end = (index + message.part_nodes()).min(body.len());
                    self.render_placed(message, markup, &body[index..end], children, state)?;
                    index = end;
                }
                Node::Message(message) => {
                    let text = self.text(message.key()).map_err(|error| {
                        Error::new(error.kind(), format!("at {}: {}", message.location(), error.message()))
                    })?;
                    self.out.text(&text);
                }
                Node::MessageAttribute(attribute) => {
                    let text = self.attribute_text(attribute)?;
                    self.out.attribute(attribute.name(), &text);
                }
                Node::PathAttribute(attribute) => {
                    let url = attribute.value(self)?;
                    self.out.attribute(attribute.name(), &url);
                }
                Node::PageAttribute(link) => {
                    let (url, current) = self.page_link(link)?;
                    link.write(&mut self.out, &url, current);
                }
                Node::Enclosure(enclosure) => {
                    self.render_enclosure(enclosure, markup, children, state, None)?;
                }
            }
        }
        Ok(())
    }

    /// Renders `message`, whose children (#263) are the nodes `parts`: its text, escaped, with each child rendered
    /// where the text places it; an error that says where the template wrote it when the text places a child never,
    /// twice, or names one it does not hold.
    fn render_placed<S>(
        &mut self,
        message: &Message,
        markup: &Markup,
        parts: &[Node],
        children: &dyn Children<S>,
        state: &S,
    ) -> Result<()> {
        let at = |error: String| Error::new(ErrorKind::Internal, format!("at {}: {error}", message.location()));
        let text = self
            .text_with(message.key(), &crate::text::part_args(message.parts()))
            .map_err(|error| Error::new(error.kind(), format!("at {}: {}", message.location(), error.message())))?;
        let placed = crate::text::place(&text, message.parts())
            .map_err(|problem| at(format!("the text `{}`: {problem}", message.key())))?;
        let mut starts = Vec::with_capacity(message.parts().len());
        let mut start = 0;
        for part in message.parts() {
            starts.push(start);
            start += part.nodes();
        }
        for piece in placed {
            match piece {
                crate::text::Placed::Text(text) => self.out.text(text),
                crate::text::Placed::Part(index) => {
                    let start = starts[index];
                    let nodes = parts
                        .get(start..start + message.parts()[index].nodes())
                        .ok_or_else(|| at("the nodes of its children are cut short".into()))?;
                    self.render_nodes(markup, nodes, children, state)?;
                }
            }
        }
        Ok(())
    }

    /// The text of the `bails:message-…` attribute `attribute` (#242), a text of the component being rendered, in the
    /// page's language, as a `<bails:message>`'s: an error that says where the template wrote it when there is none.
    fn attribute_text(&self, attribute: &MessageAttribute) -> Result<String> {
        let message = attribute.message();
        self.text(message.key()).map_err(|error| {
            Error::new(
                error.kind(),
                format!(
                    "at {}: the text of `{}`: {}",
                    message.location(),
                    attribute.name(),
                    error.message()
                ),
            )
        })
    }

    /// The text the template gives the attribute `name` of `element`, written or of a `bails:message-…`.
    pub(crate) fn written_text(&self, element: &Element, name: &str) -> Result<Option<String>> {
        if let Some(message) = element.messages().iter().find(|attribute| attribute.name() == name) {
            return self.attribute_text(message).map(Some);
        }
        Ok(element.attribute(name).map(unescape))
    }

    /// Renders `enclosure` (#158), whose ids are among `children`: while its child shows, its element, when it has
    /// one, and what it holds; else nothing, or its element's placeholder. Gives the `id` of its element.
    ///
    /// `shows` is whether its child shows, when the caller found out already.
    fn render_enclosure<S>(
        &mut self,
        enclosure: &Enclosure,
        markup: &Markup,
        children: &dyn Children<S>,
        state: &S,
        shows: Option<bool>,
    ) -> Result<Option<String>> {
        let shows = match shows {
            Some(shows) => shows,
            None => self.enclosure_shows(enclosure, children, state)?,
        };
        let element = enclosure.element();
        let id = element
            .map(|element| self.enclosure_id(enclosure, element))
            .transpose()?;
        if !shows {
            if let Some(recording) = self.recording {
                self.record_hidden(recording, enclosure.body(), children);
            }
            if let Some(id) = &id {
                self.write_enclosure_placeholder(id);
            }
            return Ok(id);
        }
        let mark = self.enclosed.len();
        let mut path = self.path.clone();
        for segment in enclosure.child() {
            path.push(segment)
                .map_err(|error| Error::new(ErrorKind::Internal, format!("at {}: {error}", enclosure.location())))?;
            self.enclosed.push(path.clone());
        }
        if let (Some(element), Some(id)) = (element, &id) {
            let label = match element.label_for() {
                Some(label) => self.label_id(label, markup, children, state)?,
                None => None,
            };
            self.write_enclosure_tag(element, id, label.as_ref())?;
        }
        let result = self.render_nodes(markup, enclosure.body(), children, state);
        if let Some(element) = element
            && element.kind() != ElementKind::Void
        {
            self.out.template("</");
            self.out.template(element.name());
            self.out.template(">");
        }
        self.enclosed.truncate(mark);
        result.map(|()| id)
    }

    /// Tells `recording` the components of `body`, which a hidden enclosure holds, with ids among `children` (#1394).
    fn record_hidden<S>(&self, recording: &Recording, body: &[Node], children: &dyn Children<S>) {
        for node in body {
            match node {
                Node::Child(child) => {
                    if let Some(component) = children.get(child.id()) {
                        let path = below(self.path.as_str(), child.id());
                        let ids = component.child_ids(child);
                        recording.hidden(&path, component.type_name(), child.location(), self.enabled, ids);
                    }
                }
                Node::Enclosure(enclosure) => self.record_hidden(recording, enclosure.body(), children),
                _ => {}
            }
        }
    }

    /// Whether the child of `enclosure`, whose ids are among `children`, shows: it and the components on the way to
    /// it are visible (#158). An error when one of them is not there.
    fn enclosure_shows<S>(&self, enclosure: &Enclosure, children: &dyn Children<S>, state: &S) -> Result<bool> {
        let missing = || {
            Error::new(
                ErrorKind::Internal,
                format!(
                    "the enclosure at {} shows with `{}`, but there is no component there",
                    enclosure.location(),
                    enclosure.child().join(":")
                ),
            )
        };
        let (first, rest) = enclosure.child().split_first().ok_or_else(missing)?;
        let markup = enclosure.find(first).ok_or_else(missing)?;
        let component = children.get(first).ok_or_else(missing)?;
        let path = below(self.path.as_str(), first);
        path_shows(
            Some(&self.configured),
            Child::borrowed(component, markup),
            &path,
            rest,
            state,
        )
        .ok_or_else(missing)
    }

    /// The control `label` names (#316), a component at the level of `markup`, whose ids are among
    /// `children`; `None` while the page shows no element of it, or in production, when there is no component there.
    fn label_id<S>(
        &self,
        label: &LabelFor,
        markup: &Markup,
        children: &dyn Children<S>,
        state: &S,
    ) -> Result<Option<Control>> {
        let find = || {
            let (first, rest) = label.target().split_first()?;
            let found = markup.find(first)?;
            let component = children.get(first)?;
            Some((found, component, first, rest))
        };
        let mut control = None;
        if let Some((found, component, first, rest)) = find() {
            let mut enclosure = found.enclosure();
            while let Some(around) = enclosure {
                if !self.enclosure_shows(around, children, state)? {
                    return Ok(None);
                }
                enclosure = around.outer();
            }
            let path = below(self.path.as_str(), first);
            control = control_at(
                (Some(&self.configured), self.feedback, given::nearest(&self.given)),
                Child::borrowed(component, found),
                &path,
                rest,
                state,
                self.enabled,
            );
        }
        match control {
            Some(control) => Ok(control),
            None if self.mode == Mode::Development => Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the bails:for at {} names `{}`, but there is no component there",
                    label.location(),
                    label.target().join(":")
                ),
            )),
            None => Ok(None),
        }
    }

    /// What names the field `label` names (#1382), a component at the level of `markup`, whose ids are among `children`:
    /// its own [label](Component::field_label), else its text `label`, else, when `written`, the `<bails:label>` that
    /// names it (#1583); `None` when it has none.
    fn label_text<S>(
        &self,
        label: &LabelFor,
        written: bool,
        markup: &Markup,
        children: &dyn Children<S>,
        state: &S,
    ) -> Result<Option<String>> {
        let Some((first, rest)) = label.target().split_first() else {
            return Ok(None);
        };
        let Some((found, component)) = markup.find(first).zip(children.get(first)) else {
            return Ok(None);
        };
        let mut scope = self.scope.clone();
        scope.down(markup, found);
        let at = below(self.path.as_str(), first);
        let Some((own, template)) = own_label(Child::borrowed(component, found), &at, rest, state, &mut scope) else {
            return Ok(None);
        };
        let mut path = self.path.clone();
        for segment in label.target() {
            path.push(segment)
                .map_err(|error| Error::new(ErrorKind::Internal, format!("at {}: {error}", label.location())))?;
        }
        let (language, locale) = self.texts.of_component(self.given(), &self.language, self.locale());
        match own {
            Some(MessageText::Plain(text)) => Ok(Some(text)),
            Some(MessageText::Text(text)) => self
                .texts
                .find(&language, locale, &scope, &path, text.key(), Some(text.args()))
                .map(Some),
            None => match self.texts.try_find(&language, locale, &scope, &path, "label", None)? {
                None if written => self.texts.written_label(&language, locale, &scope, &path, template),
                found => Ok(found),
            },
        }
    }

    /// The `id` of the element of `enclosure`: the template's, when it wrote one, else the markup id of its child's
    /// path followed by `~enclosure`, `bails-person:phone~enclosure`, which no component's can be (#158).
    fn enclosure_id(&self, enclosure: &Enclosure, element: &Element) -> Result<String> {
        if let Some(id) = element.attribute("id") {
            return Ok(unescape(id));
        }
        let mut path = self.path.clone();
        for segment in enclosure.child() {
            path.push(segment)
                .map_err(|error| Error::new(ErrorKind::Internal, format!("at {}: {error}", enclosure.location())))?;
        }
        Ok([&path.markup_id(), ENCLOSURE_ID_SUFFIX].concat())
    }

    /// Writes the start tag of an enclosure's `element`, with its `id` and the texts of its `bails:message-…`s (#242),
    /// those of the component that holds the enclosure.
    fn write_enclosure_tag(&mut self, element: &Element, id: &str, label: Option<&Control>) -> Result<()> {
        let texts = element
            .messages()
            .iter()
            .map(|attribute| self.attribute_text(attribute).map(|text| (attribute.name(), text)))
            .collect::<Result<Vec<_>>>()?;
        let paths = element
            .paths()
            .iter()
            .map(|attribute| attribute.value(self).map(|url| (attribute.name(), url)))
            .collect::<Result<Vec<_>>>()?;
        self.out.template("<");
        self.out.template(element.name());
        let mut has_id = false;
        let mut classed = false;
        for attribute in element.attributes() {
            if self.mode != Mode::Development && is_bails(attribute.name()) {
                continue;
            }
            has_id |= attribute.name().eq_ignore_ascii_case("id");
            self.out.template(" ");
            self.out.template(attribute.name());
            let class = label
                .filter(|_| attribute.name().eq_ignore_ascii_case("class"))
                .map(|label| label.class.as_str());
            classed |= class.is_some();
            let class = class.filter(|class| !class.is_empty());
            if attribute.value().is_some() || class.is_some() {
                self.out.template("=\"");
                self.out.escaped_value(attribute.value().unwrap_or_default());
                if let Some(class) = class {
                    self.out.template(" ");
                    self.out.template(class);
                }
                let added = self
                    .given::<ClassRules>()
                    .filter(|_| attribute.name().eq_ignore_ascii_case("class"))
                    .and_then(|rules| rules.added_to(self, attribute.value().unwrap_or_default()));
                if let Some(added) = added {
                    self.out.template(" ");
                    self.out.template(&added);
                }
                self.out.template("\"");
            }
        }
        for (name, url) in paths {
            self.out.attribute(name, &url);
        }
        for (name, text) in texts {
            self.out.attribute(name, &text);
        }
        if let Some(label) = label {
            if !classed && !label.class.is_empty() {
                self.out.attribute("class", &label.class);
            }
            self.out.attribute("for", &label.id);
        }
        if !has_id && !self.xml {
            self.out.template(" id=\"");
            self.out.text(id);
            self.out.template("\"");
        }
        self.out.template(">");
        Ok(())
    }

    /// Writes the placeholder of a hidden enclosure's element, whose `id` is `id`, which an Ajax answer can replace.
    fn write_enclosure_placeholder(&mut self, id: &str) {
        if self.xml {
            return;
        }
        self.out.push_raw("<template id=\"");
        self.out.text(id);
        self.out.push_raw("\" data-bails-placeholder></template>");
    }

    /// Renders `enclosure`, held by the component at the context's path, `holder`, whose markup is `markup`, alone,
    /// for an Ajax answer that updates its child (#158): its element, or its placeholder when it is hidden. Gives the
    /// HTML, the `id` of its element, and the head items the components in it asked for (#60).
    pub(crate) fn render_enclosure_update<S>(
        mut self,
        enclosure: &Enclosure,
        holder: &dyn Component<S>,
        markup: &Markup,
        state: &S,
    ) -> Result<(String, String, Beside)> {
        self.labels = Some(BTreeMap::new());
        let mut held = Held::default();
        // What a `bails:for` in it names may be outside it (#316).
        let labelled = enclosure.element().is_some_and(|element| element.label_for().is_some());
        let body = if labelled || holds_label(enclosure.body()) {
            markup.body()
        } else {
            enclosure.body()
        };
        held.collect(body, holder, self.path.as_str(), markup, state);
        let shows = shows(holder, self.path.as_str(), markup, enclosure, state);
        let id = self
            .render_enclosure(enclosure, markup, &held, state, Some(shows))?
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!("the enclosure at {} writes no element", enclosure.location()),
                )
            })?;
        self.refused.take().map_or(Ok(()), Err)?;
        let beside = Beside {
            head: std::mem::take(&mut self.head).into_items(),
            labels: self.labels.take().unwrap_or_default(),
        };
        Ok((self.finish(), id, beside))
    }

    /// Renders the element of `markup` with its body, the nested ids filled from `children`: what a component that
    /// holds others renders.
    pub fn render_element<S>(&mut self, markup: &Markup, children: &dyn Children<S>, state: &S) -> Result<()> {
        self.open_tag(markup);
        self.render_body(markup, children, state)?;
        self.close_tag(markup);
        Ok(())
    }

    /// Sets the attribute `name` of the next element opened, to `value`, escaped.
    ///
    /// These changes are the component's own; the behaviors added with [`ComponentExt`](crate::ComponentExt) apply
    /// after them, so they win.
    ///
    /// # URLs
    ///
    /// Escaping does not make a URL safe, so one that runs code is refused (#1673), also when it is
    /// [appended](Self::append_attribute) or set by a behavior: `javascript:` and `vbscript:` in an `href`,
    /// `xlink:href`, `src`, `action`, `formaction` or `data`, and in what an SVG animation writes; `data:` in the `src`
    /// of a `<script>`, and one of HTML or XML in an `<iframe>`, `<frame>`, `<embed>` or `<object>`. It is an error of
    /// kind [`Internal`](crate::ErrorKind::Internal) in [`Mode::Development`]; in production it is logged once and the
    /// attribute left out. Any other URL is written as it is, of another site too: whether a user may link there is the
    /// application's to check. So are the attributes that hold code and no URL, `on…`, `style` and `srcdoc`: give them
    /// nothing that comes from outside.
    pub fn set_attribute(&mut self, name: impl Into<Cow<'static, str>>, value: &str) {
        self.change(name.into(), ChangeKind::Set(Some(escape(value))), false);
    }

    /// Sets the attribute `name` of the next element opened, without a value: `disabled`.
    pub fn set_flag(&mut self, name: impl Into<Cow<'static, str>>) {
        self.change(name.into(), ChangeKind::Set(None), false);
    }

    /// Appends `value`, escaped, to the attribute `name` of the next element opened, after `separator`; sets it when
    /// the element has no such attribute. For classes: `append_attribute("class", "active", " ")`.
    pub fn append_attribute(&mut self, name: impl Into<Cow<'static, str>>, value: &str, separator: &'static str) {
        self.change(name.into(), ChangeKind::Append(escape(value), separator), false);
    }

    /// Removes the attribute `name` from the next element opened.
    pub fn remove_attribute(&mut self, name: impl Into<Cow<'static, str>>) {
        self.change(name.into(), ChangeKind::Remove, false);
    }

    /// Whether `markup`'s element has the attribute `name` once the changes waiting for the next element opened apply,
    /// those of [`ComponentExt::set_attribute`](crate::ComponentExt::set_attribute) too, and takes those changes away
    /// (#1319): for a component that opens a wrapper first, whose template's element is a control inside it.
    pub fn take_presence(&mut self, markup: &Markup, name: &str) -> bool {
        let mut present = markup
            .element()
            .is_some_and(|element| element.attribute(name).is_some());
        let (mut taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.changes)
            .into_iter()
            .partition(|change| change.name.eq_ignore_ascii_case(name));
        self.changes = kept;
        taken.sort_by_key(|change| change.behavior);
        for change in taken {
            match change.kind {
                ChangeKind::Set(_) | ChangeKind::Append(..) => present = true,
                ChangeKind::Remove => present = false,
                ChangeKind::Class(..) => {}
            }
        }
        present
    }

    /// The value `markup`'s element has for the attribute `name`, not escaped, once the changes waiting for the next
    /// element opened apply, and takes those changes away, as [`take_presence`](Self::take_presence) does (#1345):
    /// `Some("")` for an attribute without a value, `None` when the element has none.
    pub fn take_attribute(&mut self, markup: &Markup, name: &'static str) -> Result<Option<String>> {
        let mut attributes = Vec::new();
        if let Some(element) = markup.element() {
            if let Some(value) = element.attribute(name) {
                attributes.push((Cow::Borrowed(name), Some(Cow::Borrowed(value))));
            } else if let Some(message) = element
                .messages()
                .iter()
                .find(|message| message.name().eq_ignore_ascii_case(name))
            {
                let text = escape_owned(self.attribute_text(message)?);
                attributes.push((Cow::Borrowed(name), Some(Cow::Owned(text))));
            }
        }
        let (mut taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.changes)
            .into_iter()
            .partition(|change| change.name.eq_ignore_ascii_case(name));
        self.changes = kept;
        taken.sort_by_key(|change| change.behavior);
        for change in taken {
            apply_change(&mut attributes, change.name, change.kind);
        }
        Ok(attributes
            .pop()
            .map(|(_, value)| value.map_or_else(String::new, |value| unescape(&value))))
    }

    /// Names the next element opened `name` in place of its template's name, as
    /// [`ComponentExt::element_name`](crate::ComponentExt::element_name) does (#1141). Set it before the element opens;
    /// [`close_tag`](Self::close_tag) of the same markup writes the same name.
    pub fn name_element(&mut self, name: &'static str) {
        self.shape = Some(Shape::Named(name));
    }

    /// Leaves out the tags of the next element opened, whose body still renders, as
    /// [`ComponentExt::body_only_when`](crate::ComponentExt::body_only_when) does (#1141).
    pub fn leave_out_element(&mut self) {
        self.shape = Some(Shape::BodyOnly);
    }

    /// Whether the next element opened, `markup`'s, is named `name` as it is written.
    pub(crate) fn writes_element(&self, markup: &Markup, name: &str) -> bool {
        match self.shape {
            Some(Shape::Named(named)) => named.eq_ignore_ascii_case(name),
            _ => markup.element().is_some_and(|element| element.is(name)),
        }
    }

    /// Refuses `shape` for the element of `markup`, which says why.
    fn refuse_shape(&mut self, shape: Shape, markup: &Markup, why: &str) {
        let what = match shape {
            Shape::Named(name) => format!("cannot name its element `{name}`"),
            Shape::BodyOnly => "cannot leave its element out".to_owned(),
        };
        let error = Error::new(
            ErrorKind::Internal,
            format!("the component `{}` at {} {what}: {why}", self.path, markup.location()),
        );
        self.refused.get_or_insert(error);
    }

    /// Writes what `write` writes first in the body of the next element opened, before what the component puts there
    /// (#1028): for a decoration that shows more than attributes, as an icon before a link's text. An element without a
    /// body, as an `<input>`, gets none of it.
    pub fn before_body(&mut self, write: impl FnOnce(&mut HtmlWriter)) {
        let mut out = HtmlWriter::new();
        write(&mut out);
        self.lead.push_str(out.as_str());
    }

    /// Sets the attribute `name` of the page's `<html>` to `value`, escaped (#262): for a component that styles the
    /// whole page, as a theme does, when the page's `<body>` is no component, and a layout cannot make `<html>` one.
    /// When two components set the same name, the last wins, with a warning in [`Mode::Development`].
    ///
    /// It applies when the whole page renders, to that render alone. An Ajax answer never replaces `<html>`, so in one
    /// the call does nothing: a handler whose change the page's `<html>` shows loads the page anew, with
    /// [`EventContext::add_page`](crate::EventContext::add_page).
    ///
    /// `name` is a lowercase ASCII attribute name, letters, digits and hyphens, a letter first: no event handler
    /// (`on…`), whose inline code a page never runs; neither `lang` nor `dir`, which Bails writes from the request's
    /// language (#252); no `xmlns`. A refused name is an error of kind [`Internal`](crate::ErrorKind::Internal) in
    /// [`Mode::Development`]; in production it is logged once and left out.
    ///
    /// ```
    /// use bails::{Component, Markup, RenderContext, Result};
    ///
    /// /// Puts the whole page in the dark colours of its style sheet, wherever it sits on the page; it writes nothing
    /// /// where it sits.
    /// struct Dark;
    ///
    /// impl<S> Component<S> for Dark {
    ///     fn render(&self, _markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
    ///         cx.append_html_attribute("class", "dark", " ")?;
    ///         cx.html_attribute("data-scheme", "dark")
    ///     }
    /// }
    /// ```
    pub fn html_attribute(&mut self, name: &str, value: &str) -> Result<()> {
        if html_attributes::admitted(name, self.mode)?
            && let Some(html) = &mut self.html
        {
            html.set(name, value, self.mode);
        }
        Ok(())
    }

    /// Sets the page's veil while its requests wait or are on their way (#462), in place of the application's
    /// ([`AppBuilder::veil`](crate::AppBuilder::veil)): as Wicket's page that adds a `PageVeilBehavior` or leaves it
    /// out. When two components set it, the last wins. It applies when the whole page renders, to that render alone;
    /// in an Ajax answer the call does nothing.
    pub fn page_veil(&mut self, veil: crate::ajax::Veil) {
        if self.html.is_some() {
            self.veil = Some(veil);
        }
    }

    /// Switches the application's [session guard](crate::AppBuilder::session_guard) off for the page (#793): it
    /// neither watches its session, nor warns before it ends, nor follows the push of its end, as a login page or the
    /// page a session that ended goes to. It applies when the whole page renders; in an Ajax answer it does nothing.
    pub fn session_guard_off(&mut self) {
        if self.html.is_some() {
            self.unguarded = true;
        }
    }

    /// Appends `value` to the attribute `name` of the page's `<html>`, after `separator`, as
    /// [`append_attribute`](Self::append_attribute) does to a component's element (#262): the template's value, then
    /// the words of each call, but those it holds already. For classes: `append_html_attribute("class", "dark", " ")`.
    /// It sets the attribute when the page's `<html>` has none. The separator is ASCII spaces, commas and semicolons,
    /// `" "`, `", "` or `"; "`; each word is escaped alone. Another separator is refused as a refused name is. See
    /// [`html_attribute`](Self::html_attribute) for when it applies and the names it refuses.
    pub fn append_html_attribute(&mut self, name: &str, value: &str, separator: &'static str) -> Result<()> {
        if html_attributes::admitted(name, self.mode)?
            && html_attributes::separator_admitted(separator, self.mode)?
            && let Some(html) = &mut self.html
        {
            html.append(name, value, separator);
        }
        Ok(())
    }

    /// Sets the attributes of the Ajax calls of `event` of the next element opened (#186), over those set for it
    /// before: each that `attributes` sets wins. The element gets them when it has the event's attribute, as a
    /// component's [`set_attribute`](Self::set_attribute) of the [event's URL](Self::event_url) writes it, after the
    /// application's listeners changed them
    /// ([`AjaxRequestListener::update_ajax_attributes`]).
    pub fn set_ajax_attributes(&mut self, event: impl Into<Cow<'static, str>>, attributes: AjaxAttributes) {
        self.ajax.push((event.into(), attributes));
    }

    /// Sets the attributes of the Ajax calls of `event` of the next element opened that a component gives them by
    /// default (#186), as a [validating](crate::Form::validating) form's debounce: under those set for it before and
    /// after, so each that a behavior sets wins.
    pub fn default_ajax_attributes(&mut self, event: impl Into<Cow<'static, str>>, attributes: AjaxAttributes) {
        self.ajax.insert(0, (event.into(), attributes));
    }

    /// The client listens for the browser's `event` at the next element opened (#1605), unless the component writes the
    /// event's attribute itself: its script fires it.
    pub(crate) fn listen(&mut self, event: Cow<'static, str>) {
        if is_heard_by_name(&event) {
            self.listens.push(event);
        }
    }

    /// The component being rendered carries `handles`: its element says so in [`Mode::Development`], for the tester to
    /// find it by them (#1376).
    pub(crate) fn carry(&mut self, handles: &[Handle]) {
        if self.mode == Mode::Development {
            self.carried.extend_from_slice(handles);
        }
    }

    /// A change of a behavior, applied after the component's own. Values are escaped here.
    pub(crate) fn change(&mut self, name: Cow<'static, str>, kind: ChangeKind, behavior: bool) {
        self.changes.push(AttributeChange {
            name,
            kind,
            behavior,
            bails: false,
        });
    }

    /// [`set_attribute`](Self::set_attribute) for an attribute that wires the element, as an event's URL or a form
    /// control's name: a component listener may not change it (#181).
    pub(crate) fn set_bails_attribute(&mut self, name: impl Into<Cow<'static, str>>, value: &str) {
        self.changes.push(AttributeChange {
            name: name.into(),
            kind: ChangeKind::Set(Some(escape(value))),
            behavior: false,
            bails: true,
        });
    }

    /// [`set_flag`](Self::set_flag) for an attribute that wires the element, as the event's attribute of a link whose
    /// URL is its `href`'s (#140): a component listener may not change it (#181).
    pub(crate) fn set_bails_flag(&mut self, name: impl Into<Cow<'static, str>>) {
        self.changes.push(AttributeChange {
            name: name.into(),
            kind: ChangeKind::Set(None),
            behavior: false,
            bails: true,
        });
    }

    /// [`remove_attribute`](Self::remove_attribute) for an attribute that would wire the element: a component
    /// listener may not put it back (#181).
    pub(crate) fn remove_bails_attribute(&mut self, name: impl Into<Cow<'static, str>>) {
        self.changes.push(AttributeChange {
            name: name.into(),
            kind: ChangeKind::Remove,
            behavior: false,
            bails: true,
        });
    }

    /// Escapes `text` for an attribute value.
    pub(crate) fn escape(text: &str) -> String {
        escape(text)
    }

    /// Writes the start tag of `markup`'s element, with the attribute changes asked for since the component started
    /// rendering, and its `id`. Writes nothing for the root of a template or a `<bails:container>`.
    ///
    /// In [`Mode::Production`] the `bails:` attributes are left out; in [`Mode::Development`] they stay, and
    /// `bails:path` is added, and `bails:handle` for a component that carries a [`Handle`].
    ///
    /// An enabled `<input type="file">` makes the forms around it take files ([`takes_files`](Self::takes_files)).
    pub fn open_tag(&mut self, markup: &Markup) {
        self.write_open_tag(markup);
    }

    /// [`open_tag`](Self::open_tag), the element named `name` in place of its own.
    pub(crate) fn open_tag_as(&mut self, markup: &Markup, name: &str) {
        self.write_open_tag_as(markup, Some(name));
    }

    /// [`open_tag`](Self::open_tag); gives where the start tag ends, when it wrote one.
    fn write_open_tag(&mut self, markup: &Markup) -> Option<OpenTag> {
        self.write_open_tag_as(markup, None)
    }

    /// [`write_open_tag`](Self::write_open_tag), the element named `name` in place of its own, when given.
    fn write_open_tag_as(&mut self, markup: &Markup, name: Option<&str>) -> Option<OpenTag> {
        let mut changes = std::mem::take(&mut self.changes);
        let carried = std::mem::take(&mut self.carried);
        let lead = std::mem::take(&mut self.lead);
        changes.sort_by_key(|change| change.behavior);
        let ajax = std::mem::take(&mut self.ajax);
        let mut listens = std::mem::take(&mut self.listens);
        if !listens.is_empty() {
            listens.retain(|event| {
                !changes.iter().any(|change| {
                    !change.behavior && !change.bails && event_of(&change.name).is_some_and(|own| own == event.as_ref())
                })
            });
        }
        let shape = self.shape.take();
        let element = markup.element().filter(|_| markup.has_tag());
        if let Some(shape) = shape {
            let why = match element {
                Some(element) => fixed_element(element.name()).or(match shape {
                    Shape::Named(name) => fixed_element(name),
                    Shape::BodyOnly => None,
                }),
                None => matches!(shape, Shape::Named(_)).then_some("it writes none"),
            };
            if let Some(why) = why {
                self.refuse_shape(shape, markup, why);
            }
        }
        let element = element?;
        if let Some(shape) = shape {
            self.shaped.push((address(markup), self.path.depth(), shape));
        }
        let name = match shape {
            Some(Shape::Named(named)) => Some(named),
            _ => name,
        };
        // What Bails wrote on the tag, which the component listeners may not change (#181).
        let owned: Vec<Cow<'static, str>> = if self.components.is_empty() {
            Vec::new()
        } else {
            changes
                .iter()
                .filter(|change| change.bails)
                .map(|change| change.name.clone())
                .collect()
        };
        // Room for the texts (#242), the changes, the `id` and `bails:path` too, so adding them never grows it (#141).
        let mut attributes: Vec<(Cow<'static, str>, Option<Cow<'static, str>>)> = Vec::with_capacity(
            element.attributes().len() + element.paths().len() + element.messages().len() + changes.len() + 2,
        );
        attributes.extend(
            element
                .attributes()
                .iter()
                .filter(|attribute| self.mode == Mode::Development || !is_bails(attribute.name()))
                .map(|attribute| (Cow::Borrowed(attribute.name()), attribute.value().map(Cow::Borrowed))),
        );
        for attribute in element.paths() {
            match attribute.value(self) {
                Ok(url) => attributes.push((Cow::Borrowed(attribute.name()), Some(Cow::Owned(escape_owned(url))))),
                Err(error) => {
                    self.refused.get_or_insert(error);
                }
            }
        }
        // The texts of its `bails:message-…`s, the component's (#242), as attributes the template wrote; that of its
        // `value`, a caption, kept to check the code left it one.
        let mut caption = None;
        for attribute in element.messages() {
            match self.attribute_text(attribute) {
                Ok(text) => {
                    let text = escape_owned(text);
                    if attribute.name() == "value" {
                        caption = Some((attribute, text.clone()));
                    }
                    attributes.push((Cow::Borrowed(attribute.name()), Some(Cow::Owned(text))));
                }
                Err(error) => {
                    self.refused.get_or_insert(error);
                }
            }
        }
        for change in changes {
            if !change.behavior
                && self.mode == Mode::Development
                && !matches!(change.kind, ChangeKind::Append(..) | ChangeKind::Class(..))
                && let Some(attribute) = element
                    .messages()
                    .iter()
                    .find(|attribute| change.name.eq_ignore_ascii_case(attribute.name()))
            {
                let location = attribute.message().location();
                warn_once("text replaced", location, || {
                    format!(
                        "the component `{}` writes `{}` itself, over the text the template gives it at {location}",
                        self.path, change.name
                    )
                });
            }
            apply_change(&mut attributes, change.name, change.kind);
        }
        if matches!(shape, Some(Shape::BodyOnly)) {
            let behaves = attributes.iter().any(|(name, _)| name.starts_with("data-bails-"));
            if behaves || self.id_needed.get() {
                let why = if behaves {
                    "it has Ajax behaviors, which need it"
                } else {
                    "its markup id is needed, as by a field, by `with_markup_id` or by a label"
                };
                self.refuse_shape(Shape::BodyOnly, markup, why);
            }
            self.out.push_raw(&lead);
            return None;
        }
        if element.is("a") && name.is_some_and(|name| !name.eq_ignore_ascii_case("a")) {
            attributes.retain(|(name, _)| !LINK_ATTRIBUTES.iter().any(|link| name.eq_ignore_ascii_case(link)));
        }
        self.leave_out_code_urls(name.unwrap_or(element.name()), markup, &mut attributes);
        if let Some((_, control)) = self.label.as_ref().filter(|(at, _)| *at == address(markup))
            && !attributes.iter().any(|(name, _)| name.eq_ignore_ascii_case("for"))
        {
            attributes.push((Cow::Borrowed("for"), Some(Cow::Owned(escape(&control.id)))));
            if !control.class.is_empty() {
                let class = ChangeKind::Append(control.class.clone(), " ");
                apply_change(&mut attributes, Cow::Borrowed("class"), class);
            }
        }
        if !(ajax.is_empty() && listens.is_empty() && self.listeners.is_empty())
            && let Err(error) = self.write_ajax_attributes(&mut attributes, &ajax, &listens)
        {
            self.refused.get_or_insert(error);
        }
        if let Some(rules) = self.given::<ClassRules>()
            && let Some((_, Some(class))) = attributes.iter().find(|(name, _)| name.eq_ignore_ascii_case("class"))
            && let Some(added) = rules.added_to(self, class)
        {
            apply_change(&mut attributes, Cow::Borrowed("class"), ChangeKind::Append(added, " "));
        }
        if !self.components.is_empty() {
            self.tell_tag(name.unwrap_or(element.name()), &mut attributes, &owned);
        }
        if let Some((attribute, text)) = caption {
            self.caption_only(element, attribute, &text, &mut attributes);
        }
        if self.xml
            && let Some((name, _)) = attributes.iter().find(|(name, _)| name.starts_with("data-bails-"))
        {
            let problem = format!(
                "`{}`, at {}, writes `{name}`, for the client of a page, but it renders in a document of XML",
                self.path,
                markup.location()
            );
            self.refused
                .get_or_insert_with(|| Error::new(ErrorKind::Internal, problem));
        }
        if self.id_wanted.get() && !self.xml && !attributes.iter().any(|(name, _)| name.eq_ignore_ascii_case("id")) {
            attributes.push((
                Cow::Borrowed("id"),
                Some(Cow::Owned(escape_owned(self.path.markup_id()))),
            ));
        }
        self.tag_written = true;
        if self.first.is_none() {
            let id = attributes
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("id"))
                .and_then(|(_, value)| value.as_deref())
                .map(unescape);
            self.first = Some((self.path.depth(), id));
        }
        if self.mode == Mode::Development {
            attributes.push((
                Cow::Borrowed("bails:path"),
                Some(Cow::Owned(escape(self.path.as_str()))),
            ));
            if !carried.is_empty() {
                let names: Vec<String> = carried.into_iter().map(Handle::name).collect();
                attributes.push((Cow::Borrowed("bails:handle"), Some(Cow::Owned(names.join(" ")))));
            }
        }

        // The value of the attribute `wanted`, `Some(None)` for one without a value; `None` when there is none.
        let value = |wanted: &str| {
            attributes
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| value.as_deref())
        };
        let file_input = element.name().eq_ignore_ascii_case("input")
            && value("type")
                .flatten()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("file"));
        if file_input && value("disabled").is_none() {
            self.takes_files();
        }
        let enctype = value("enctype").is_some();
        if let Some(default) = self.default_buttons.last_mut()
            && default.rendering
            && default.path == self.path
        {
            default.rendering = false;
            if value("disabled").is_none() {
                let submits = attributes.iter().filter(|(name, _)| of_submit(name));
                let owned = submits.map(|(name, value)| (name.to_string(), value.as_deref().map(str::to_owned)));
                default.attributes = Some(owned.collect());
            }
        }

        self.out.template("<");
        self.out.template(name.unwrap_or(element.name()));
        for (name, value) in &attributes {
            self.out.template(" ");
            self.out.template(name);
            // XML has no attribute without a value.
            if let Some(value) = value.as_deref().or(self.xml.then_some("")) {
                self.out.template("=\"");
                self.out.escaped_value(value);
                self.out.template("\"");
            }
        }
        let end = self.out.as_str().len();
        self.out.template(">");
        if element.kind() != ElementKind::Void {
            self.out.push_raw(&lead);
        }
        Some(OpenTag { end, enctype })
    }

    /// Leaves out of `attributes`, the start tag of an `element` of `markup`, those the code gave a URL that runs code
    /// (#1673). It fails the render in [`Mode::Development`], and is logged once in production. What the template alone
    /// wrote stays, as it holds nothing read at runtime.
    fn leave_out_code_urls(
        &mut self,
        element: &str,
        markup: &Markup,
        attributes: &mut Vec<(Cow<'static, str>, Option<Cow<'static, str>>)>,
    ) {
        attributes.retain(|(name, value)| {
            let Some(Cow::Owned(value)) = value else {
                return true;
            };
            if !runs_code(element, name, &unescape(value)) {
                return true;
            }
            let problem = || {
                format!(
                    "the component `{}` writes a URL that runs code, as `javascript:`, into the `{name}` of its \
                     <{element}>, at {}: check a URL that comes from outside, and run code from a listener",
                    self.path,
                    markup.location()
                )
            };
            if self.mode == Mode::Development {
                self.refused
                    .get_or_insert_with(|| Error::new(ErrorKind::Internal, problem()));
            } else {
                warn_once("code URL", markup.location(), problem);
            }
            false
        });
    }

    /// Leaves out of `attributes`, the start tag of `element`, the `value` its `bails:message-value`, `attribute`, wrote,
    /// `text`, unless the tag is still an `<input>` whose `type` makes its value its caption (#242): the template's
    /// reader admits it only on such an `<input>`, but the code may write another `type`, as a field's, whose value is
    /// what it holds and never a text. It fails the render in [`Mode::Development`], and is logged once in production.
    fn caption_only(
        &mut self,
        element: &Element,
        attribute: &MessageAttribute,
        text: &str,
        attributes: &mut Vec<(Cow<'static, str>, Option<Cow<'static, str>>)>,
    ) {
        let kind = attributes
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("type"))
            .and_then(|(_, value)| value.as_deref().map(str::to_owned));
        if kind
            .as_deref()
            .is_some_and(|kind| CAPTION_TYPES.iter().any(|caption| kind.eq_ignore_ascii_case(caption)))
        {
            return;
        }
        let Some(at) = attributes
            .iter()
            .position(|(name, value)| name.eq_ignore_ascii_case("value") && value.as_deref() == Some(text))
        else {
            // The code wrote a value of its own.
            return;
        };
        attributes.remove(at);
        let location = attribute.message().location();
        let problem = format!(
            "the text of `bails:message-value` at {location} is left out: `{}`'s <{}> has the type {}, whose value is \
             not its caption",
            self.path,
            element.name(),
            kind.map_or_else(|| "text, as it has none".to_owned(), |kind| format!("`{kind}`"))
        );
        if self.mode == Mode::Development {
            self.refused
                .get_or_insert_with(|| Error::new(ErrorKind::Internal, problem));
        } else {
            warn_once("value not a caption", location, || problem);
        }
    }

    /// Writes the element's [`AJAX_ATTRIBUTE`] (#186): for each event it sends, the attributes of its calls, `ajax`'s
    /// then the listeners', when they are not the client's default; and its [`LISTENS_ATTRIBUTE`] (#1605), those of
    /// `listens` no script fires. An error when they name an element by a handle the page has no component for.
    fn write_ajax_attributes(
        &self,
        attributes: &mut Vec<(Cow<'static, str>, Option<Cow<'static, str>>)>,
        ajax: &[(Cow<'static, str>, AjaxAttributes)],
        listens: &[Cow<'static, str>],
    ) -> Result<()> {
        let mut json = String::new();
        let mut heard = String::new();
        for (name, _) in attributes.iter() {
            let Some(event) = event_of(name) else {
                continue;
            };
            let mut call = AjaxAttributes::default();
            for (_, own) in ajax.iter().filter(|(own, _)| own == event) {
                call.merge(own);
            }
            let listened = listens.iter().any(|own| own == event);
            if listened && !call.fired_by_script && call.throttle.is_none() && is_frequent(event) {
                call.throttle = Some(Throttle::new(FREQUENT_THROTTLE));
            }
            let cx = AjaxAttributesContext {
                path: &self.path,
                event,
                page: self.page.as_ref(),
            };
            for listener in self.listeners {
                listener.update_ajax_attributes(&cx, &mut call);
            }
            call.find(self)?;
            // For the server alone.
            if !std::mem::take(&mut call.fired_by_script) && listened {
                if !heard.is_empty() {
                    heard.push(' ');
                }
                heard.push_str(event);
            }
            if call.is_default() {
                continue;
            }
            json.push(if json.is_empty() { '{' } else { ',' });
            json.push_str(&serde_json::to_string(event).expect("a name is JSON"));
            json.push(':');
            json.push_str(&serde_json::to_string(&call).expect("Ajax attributes are JSON"));
        }
        attributes.retain(|(name, _)| !name.eq_ignore_ascii_case(AJAX_ATTRIBUTE));
        if !json.is_empty() {
            json.push('}');
            attributes.push((Cow::Borrowed(AJAX_ATTRIBUTE), Some(Cow::Owned(escape_owned(json)))));
        }
        if !heard.is_empty() {
            attributes.push((Cow::Borrowed(LISTENS_ATTRIBUTE), Some(Cow::Owned(escape_owned(heard)))));
        }
        Ok(())
    }

    /// Writes the end tag of `markup`'s element; nothing for void elements, the root of a template or a
    /// `<bails:container>`.
    pub fn close_tag(&mut self, markup: &Markup) {
        self.close_tag_as(markup, None);
    }

    /// [`close_tag`](Self::close_tag), the element named `name` in place of its own, when given.
    fn close_tag_as(&mut self, markup: &Markup, name: Option<&str>) {
        let own = (address(markup), self.path.depth());
        let shape = self.shaped.pop_if(|(address, depth, _)| (*address, *depth) == own);
        let name = match shape {
            Some((.., Shape::BodyOnly)) => return,
            Some((.., Shape::Named(named))) => Some(named),
            None => name,
        };
        if let Some(element) = markup.element().filter(|_| markup.has_tag())
            && element.kind() != ElementKind::Void
        {
            self.out.template("</");
            self.out.template(name.unwrap_or(element.name()));
            self.out.template(">");
        }
    }

    /// The HTML written.
    pub fn finish(self) -> String {
        self.out.into_string()
    }

    fn write_placeholder(&mut self, markup: &Markup) {
        if self.xml {
            return;
        }
        let Some(id) = self.markup_id(markup) else {
            return;
        };
        if self.first.is_none() {
            self.first = Some((self.path.depth(), Some(unescape(&id))));
        }
        self.out.push_raw("<template id=\"");
        self.out.text(&id);
        self.out.push_raw("\" data-bails-placeholder");
        if self.mode == Mode::Development {
            self.out.push_raw(" bails:path=\"");
            self.out.text(self.path.as_str());
            self.out.push_raw("\"");
        }
        self.out.push_raw("></template>");
    }
}

/// The event whose URL the attribute `name` holds; `None` for any other attribute.
fn event_of(name: &str) -> Option<&str> {
    name.get(..EVENT_ATTRIBUTE_PREFIX.len())
        .filter(|prefix| prefix.eq_ignore_ascii_case(EVENT_ATTRIBUTE_PREFIX))
        .map(|_| &name[EVENT_ATTRIBUTE_PREFIX.len()..])
}

/// The classes `written`, escaped, with `names` among them, or without them; `None` when none are left.
pub(crate) fn with_classes(written: Option<&str>, names: &str, on: bool) -> Option<String> {
    let written = written.map(unescape).unwrap_or_default();
    let mut classes: Vec<&str> = written.split_ascii_whitespace().collect();
    for name in names.split_ascii_whitespace() {
        if !on {
            classes.retain(|class| *class != name);
        } else if !classes.contains(&name) {
            classes.push(name);
        }
    }
    (!classes.is_empty()).then(|| escape(&classes.join(" ")))
}

/// Makes the change `kind` to the attribute `name` of `attributes`.
fn apply_change(
    attributes: &mut Vec<(Cow<'static, str>, Option<Cow<'static, str>>)>,
    name: Cow<'static, str>,
    kind: ChangeKind,
) {
    let at = attributes.iter().position(|(own, _)| own.eq_ignore_ascii_case(&name));
    match (kind, at) {
        (ChangeKind::Set(value), Some(at)) => attributes[at].1 = value.map(Cow::Owned),
        (ChangeKind::Set(value), None) => attributes.push((name, value.map(Cow::Owned))),
        (ChangeKind::Append(value, separator), Some(at)) => {
            let joined = match attributes[at].1.take() {
                Some(old) if !old.is_empty() => format!("{old}{separator}{value}"),
                _ => value,
            };
            attributes[at].1 = Some(Cow::Owned(joined));
        }
        (ChangeKind::Append(value, _), None) => attributes.push((name, Some(Cow::Owned(value)))),
        (ChangeKind::Class(names, on), at) => {
            let written = at.and_then(|at| attributes[at].1.as_deref());
            match (with_classes(written, &names, on), at) {
                (Some(classes), Some(at)) => attributes[at].1 = Some(Cow::Owned(classes)),
                (Some(classes), None) => attributes.push((name, Some(Cow::Owned(classes)))),
                (None, Some(at)) => {
                    attributes.remove(at);
                }
                (None, None) => {}
            }
        }
        (ChangeKind::Remove, Some(at)) => {
            attributes.remove(at);
        }
        (ChangeKind::Remove, None) => {}
    }
}

/// A start tag written: where it ends, before its `>`, and whether it has an `enctype`.
struct OpenTag {
    end: usize,
    enctype: bool,
}

/// What follows the markup id of an enclosure's child in the `id` of the enclosure's element (#158): no path holds a
/// `~`, so it is no component's.
pub(crate) const ENCLOSURE_ID_SUFFIX: &str = "~enclosure";

/// What an Ajax answer needs besides the HTML of a component it updates.
pub(crate) struct Beside {
    /// The head items it and the components in it asked for (#60).
    pub(crate) head: Vec<HeadItem>,
    /// The classes of the labels of the controls in it, by the control's id (#1158).
    pub(crate) labels: BTreeMap<String, String>,
}

/// The address of `markup`, to tell whether two components render into the same markup.
/// The `id` of the element of a component an Ajax update rendered (#10), or why it has none.
pub(crate) enum OwnId {
    Id(String),
    /// Its element carries no id (#140).
    None,
    /// It writes no element of its own, as a [`ListView`](crate::ListView), which writes only its rows.
    NoElement,
}

/// Logs `problem` as a warning, the first time only for each `kind` of problem at each `location` of a template
/// (#140): a page that has it would log it at each request.
pub(crate) fn warn_once(kind: &'static str, location: &'static str, problem: impl FnOnce() -> String) {
    static WARNED: Mutex<Vec<(&'static str, &'static str)>> = Mutex::new(Vec::new());
    let mut warned = WARNED.lock().unwrap_or_else(PoisonError::into_inner);
    if !warned.contains(&(kind, location)) {
        warned.push((kind, location));
        drop(warned);
        tracing::warn!("{}", problem());
    }
}

fn address(markup: &Markup) -> usize {
    std::ptr::from_ref(markup).addr()
}

/// Whether the attribute `name` of a button is one of its submit, which the hidden one that stands for it has too
/// (#947): what the browser sends and how, and what the client reads.
fn of_submit(name: &str) -> bool {
    const OF_SUBMIT: [&str; 8] = [
        "name",
        "value",
        "form",
        "formaction",
        "formenctype",
        "formmethod",
        "formnovalidate",
        "formtarget",
    ];
    let name = name.to_ascii_lowercase();
    OF_SUBMIT.contains(&name.as_str()) || name.starts_with("data-bails-")
}

fn is_bails(name: &str) -> bool {
    name.len() > 6 && name[..6].eq_ignore_ascii_case("bails:")
}

/// The text of an attribute value as a template or [`escape`] wrote it: the browser's `id` of an element.
pub(crate) fn unescape(html: &str) -> String {
    if !html.contains('&') {
        return html.to_owned();
    }
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('&') {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = ["&amp;", "&lt;", "&gt;", "&quot;", "&#39;", "&#x27;", "&apos;"]
            .into_iter()
            .find(|entity| rest.starts_with(entity));
        match entity {
            Some(entity) => {
                text.push(match entity {
                    "&amp;" => '&',
                    "&lt;" => '<',
                    "&gt;" => '>',
                    "&quot;" => '"',
                    _ => '\'',
                });
                rest = &rest[entity.len()..];
            }
            None => {
                text.push('&');
                rest = &rest[1..];
            }
        }
    }
    text.push_str(rest);
    text
}

#[cfg(test)]
mod tests {
    /// The names of the methods in the block of `source` that starts with the line `start`, up to its `}` alone.
    fn methods<'s>(source: &'s str, start: &str) -> Vec<&'s str> {
        let block = &source[source.find(start).unwrap_or_else(|| panic!("no `{start}`"))..];
        let block = &block[..block.find("\n}\n").expect("the block's end")];
        block
            .lines()
            .filter_map(|line| line.strip_prefix("    fn "))
            .map(|rest| &rest[..rest.find(['<', '(']).expect("a method's name")])
            .collect()
    }

    /// A method added to `Component` with a default would run its default for a boxed component, instead of the boxed
    /// component's own, unless the impl for `Box<dyn Component<S>>` forwards it too (#157).
    #[test]
    fn a_boxed_component_forwards_every_method_of_component() {
        let source = include_str!("component.rs");
        let trait_methods = methods(source, "\npub trait Component<S>: Send + Sync {");
        let forwarded = methods(source, "\nimpl<S> Component<S> for Box<dyn Component<S> + '_> {");

        assert!(trait_methods.len() >= 11, "{trait_methods:?}");
        assert_eq!(
            forwarded, trait_methods,
            "the impl for Box<dyn Component<S>> forwards them all, in order"
        );
    }
}
