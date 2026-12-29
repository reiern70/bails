//! Pages: a state, the parameters of a bookmarkable URL, the data loaded for each request, and the component tree
//! built from them (#5, #6, #29).
//!
//! A page keeps only its [state](Page::State) between requests: ids and choices, such as customer 42, page 3, sorted
//! by name. What it shows of the database, the customer's name or the rows of page 3, is its
//! [data](DataPage::Data): loaded for each request from the state, never stored, and dropped with the request, as
//! Wicket's `LoadableDetachableModel` is. So the stored state stays small, and the page shows what the database holds
//! now.
//!
//! A page without data implements [`Page`]; a page with data implements [`DataPage`], whose tree is built over
//! [`Loaded`]: the state and its data together. Every `Page` is a `DataPage` that loads nothing, so the application
//! mounts both.

use std::future::{Future, ready};
use std::ops::{Deref, DerefMut};
use std::sync::Mutex;

use http::request::Parts;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::access::{Access, AccessContext};
use crate::app::Exchange;
use crate::app::routes::{Route, Routes};
use crate::client_info::ClientInfo;
use crate::form::{
    FeedbackPanel, Field, FormHandler, FormLimits, FormPart, FormSubmitter, SentTwice, Submitter, ValidationError,
};
use crate::given::Gift;
use crate::headers::PagePolicy;
use crate::session::SessionCell;
use crate::state::InstanceId;
use crate::{
    Announcement, Answer, Binding, BoxFuture, Child, Component, ComponentPath, Computed, Event, EventContext, Head,
    Language, Lens, Markup, Model, Params, RenderContext, ResourceContext, Result, SessionData, SessionGuard,
    WithChildren,
};

/// Whether a page takes events without a session and without a stored state (#1611), as [`Page::stateless_events`] says:
/// a public search, a sign-in or a contact form, whose visit starts no session and stores nothing.
///
/// An event makes the page's state again with [`init`](Page::init), from its URL's parameters, through the page's
/// access, the application's access rule and the page listeners, and runs its handler on it, with what Serde skips in it
/// too: a token of the URL in a `#[serde(skip)]` field is there (#1864). A form that refuses its input, or an event that
/// removes a component, makes the state once more. After an Ajax event the
/// parameters are those [`params`](Page::params) gave for the state it left. When the answer has messages to show, a
/// refused form's among them, the page renders in the answer itself; otherwise the browser goes to the page's URL. A
/// handler that writes to the session starts one.
///
/// No session's token guards the events: the browser must say, in `Sec-Fetch-Site`, `Origin` or `Referer`, that a page of
/// the application sent them, and they bring a token signed for the page, which runs one event, for as long as
/// [`AppBuilder::stateless_events_ttl`](crate::AppBuilder::stateless_events_ttl) says. A link followed without the
/// JavaScript client runs only in the session it was written in, or, written without one, while there is none; else it
/// opens the page anew. A submit sent twice runs once, whatever the form says of it
/// ([`SentTwice`]).
///
/// A component's [resource](crate::Component::on_resource), the content of a [`LazyPanel`](crate::LazyPanel) and a
/// [`Download`](crate::Download) a handler orders are made as an event is (#1652): the page is made again from its URL, and
/// the request is guarded as an event's, but may come more than once, except a download's. So they show nothing that
/// the URL does not keep, and a handler that changes a state the page says is [`Lost`](Self::Lost) cannot order the
/// download of a component's resource: the event fails. Such a resource is read alone: a `POST` to it is answered `405`.
///
/// The page takes no file field nor topic: they need a stored page, and a render with one fails as in a
/// [stateless](Page::stateless) page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatelessEvents {
    /// It takes none.
    #[default]
    Refused,
    /// What an event leaves is kept in the page's URL, by [`params`](Page::params), which must give them for every
    /// state. What they do not hold is lost.
    KeptInUrl,
    /// What an event leaves in the state is shown in its answer, then lost, but for what [`params`](Page::params) gives,
    /// if anything: the next event starts from the page's URL again.
    Lost,
}

/// A page without data, mounted at a URL with [`AppBuilder::mount`](crate::AppBuilder::mount).
///
/// A fresh visit to the page's URL makes its state with [`init`](Self::init), from the URL's parameters alone, so the
/// page is bookmarkable. From then on the state is stored (#5), and each request loads it, builds the tree from it
/// with [`build`](Self::build), sends the event to the component it is for (which may change the state), builds the
/// tree again from the changed state, and renders it (#6).
///
/// A page that shows data loaded for each request, such as rows of a database, implements [`DataPage`] instead.
pub trait Page: Send + Sync + 'static {
    /// The typed parameters of the page's URL, from its path (`/customers/{id}`) and query, through `serde`; `()` for
    /// a page without any.
    type Params: Serialize + DeserializeOwned + Send + 'static;

    /// Everything the page keeps between requests. Only this is stored, never the components.
    type State: Serialize + DeserializeOwned + Send + Sync + 'static;

    /// The state of a fresh visit, from the URL's parameters. An error of kind
    /// [`NotFound`](crate::ErrorKind::NotFound) when they point at nothing. It may send the browser to another page
    /// instead, with [`PageContext::redirect`] (#296).
    fn init(params: Self::Params, cx: &PageContext<'_>) -> impl Future<Output = Result<Self::State>> + Send;

    /// The component tree for `state`. It lives for one request, and may be built twice in one: before an event and
    /// after it has changed the state. It must not keep references into the state; models and lenses read it
    /// when the tree renders.
    fn build(state: &Self::State) -> Box<dyn Component<Self::State>>;

    /// The parameters of the URL that shows `state`, so the address bar follows what the page shows: the tab chosen,
    /// the text searched for. A link to that URL, or a bookmark of it, opens the page so, as [`init`](Self::init)
    /// reads them.
    ///
    /// When it gives them, each version of the page's state has the page's URL with these parameters, and its token
    /// in `s`: the URL an Ajax answer puts into the address bar, the one the browser is sent to after an event, and
    /// the one the URLs of the page's events and resources start with. `None`, the default, keeps the URL the page
    /// was opened with.
    ///
    /// ```
    /// # use bails::{Component, Page, PageContext, Result};
    /// # use serde::{Deserialize, Serialize};
    /// #[derive(Serialize, Deserialize)]
    /// struct Tab {
    ///     tab: Option<String>,
    /// }
    ///
    /// #[derive(Serialize, Deserialize)]
    /// struct Settings {
    ///     tab: String,
    /// }
    ///
    /// struct SettingsPage;
    ///
    /// impl Page for SettingsPage {
    ///     type Params = Tab;
    ///     type State = Settings;
    ///
    ///     async fn init(params: Tab, _cx: &PageContext<'_>) -> Result<Settings> {
    ///         Ok(Settings { tab: params.tab.unwrap_or_default() })
    ///     }
    ///
    ///     fn params(settings: &Settings) -> Option<Tab> {
    ///         Some(Tab { tab: Some(settings.tab.clone()) })
    ///     }
    ///     # fn build(_: &Settings) -> Box<dyn Component<Settings>> { unimplemented!() }
    /// }
    /// ```
    fn params(state: &Self::State) -> Option<Self::Params> {
        let _ = state;
        None
    }

    /// The template of the page's root, whose texts [`PageContext::text`] finds before the application's (#261): see
    /// [`DataPage::template`].
    fn template() -> Option<&'static Markup> {
        None
    }

    /// Whether the request may reach the page (#160), as [`DataPage::access`]: [`Allow`](Access::Allow) by default.
    fn access(params: Option<&Self::Params>, cx: &AccessContext<'_>) -> Access {
        let _ = (params, cx);
        Access::Allow
    }

    /// Whether the page takes no events (#1381), as [`DataPage::stateless`]: `false` by default.
    fn stateless() -> bool {
        false
    }

    /// Whether the page takes events without a session or a stored state (#1611): see [`StatelessEvents`]. A page that
    /// does is [stateless](Self::stateless) besides.
    fn stateless_events() -> StatelessEvents {
        StatelessEvents::Refused
    }

    /// What the page adds to the application's Content Security Policy for itself, and who may frame it (#1592), asked
    /// once, as it is mounted: nothing by default. See [`PagePolicy`].
    fn policy() -> PagePolicy {
        PagePolicy::new()
    }
}

/// A page with data loaded for each request and never stored (#29): the customer whose id the state keeps, the rows of
/// the page of a list the state is on.
///
/// Its requests go as a [`Page`]'s do, with [`load`](Self::load) after the state is there: after [`init`](Self::init)
/// on a fresh visit, and after the stored state is read on the others. On an event the handler can read the data, and
/// once it has changed the state, the data is loaded again before anything renders: with post/redirect/get, by the
/// request that shows the new version. The tree is built over [`Loaded`], the state and the data together: models read
/// both, handlers change the state and read the data, and lenses, through [`InState`], read and write the state alone.
///
/// The data is dropped with the request, so the stored state does not grow with it, and the page shows what the
/// database holds now.
///
/// ```
/// use bails::{
///     Component, DataPage, Error, ErrorKind, InState, Label, Link, Loaded, PageContext, Result, lens, template,
/// };
/// use serde::{Deserialize, Serialize};
///
/// # #[derive(Clone)]
/// # struct Db;
/// # impl Db { async fn customer(&self, _id: u64) -> Option<Customer> { None } }
/// struct Customer {
///     name: String,
/// }
///
/// #[derive(Serialize, Deserialize)]
/// struct Shown {
///     id: u64,
///     visits: u32,
/// }
///
/// #[derive(Serialize, Deserialize)]
/// struct Id {
///     id: u64,
/// }
///
/// // <h1 bails:id="name">Name</h1> <span bails:id="visits">0</span> <a href="#" bails:id="visit">Visit</a>
/// #[template("tests/templates/visits.html")]
/// struct CustomerView;
///
/// type View = Loaded<Shown, Customer>;
///
/// struct CustomerPage;
///
/// impl DataPage for CustomerPage {
///     type Params = Id;
///     type State = Shown;
///     type Data = Customer;
///
///     async fn init(params: Id, _cx: &PageContext<'_>) -> Result<Shown> {
///         Ok(Shown { id: params.id, visits: 0 })
///     }
///
///     async fn load(state: &Shown, cx: &PageContext<'_>) -> Result<Customer> {
///         let db = cx.extension::<Db>().expect("the application adds the database");
///         db.customer(state.id)
///             .await
///             .ok_or_else(|| Error::new(ErrorKind::NotFound, format!("there is no customer {}", state.id)))
///     }
///
///     fn build(_page: &View) -> Box<dyn Component<View>> {
///         Box::new(CustomerView {
///             name: Label::new(|page: &View| page.data().name.clone()),
///             visits: Label::new(InState(lens!(Shown => visits))),
///             visit: Link::new(|page: &mut View, _| page.visits += 1),
///         })
///     }
/// }
/// ```
pub trait DataPage: Send + Sync + 'static {
    /// The typed parameters of the page's URL, as [`Page::Params`].
    type Params: Serialize + DeserializeOwned + Send + 'static;

    /// Everything the page keeps between requests, as [`Page::State`]: the ids of its data, not the data.
    type State: Serialize + DeserializeOwned + Send + Sync + 'static;

    /// What [`load`](Self::load) reads for each request. Never stored.
    type Data: Send + Sync + 'static;

    /// The state of a fresh visit, from the URL's parameters, as [`Page::init`].
    fn init(params: Self::Params, cx: &PageContext<'_>) -> impl Future<Output = Result<Self::State>> + Send;

    /// The data for `state`, read for each request: from a database pool the application put into the request's
    /// [extensions](PageContext::extension), say. An error of kind [`NotFound`](crate::ErrorKind::NotFound) when the
    /// state points at nothing, such as a customer deleted since: the page answers "not found" (404), as for
    /// [`init`](Self::init). When the page is shown, a fresh visit or a version shown again, it may send the browser
    /// to another page instead, with [`PageContext::redirect`] (#296).
    fn load(state: &Self::State, cx: &PageContext<'_>) -> impl Future<Output = Result<Self::Data>> + Send;

    /// The data an event needs before its handler runs, when that is less than [`load`](Self::load) reads (#1655): for
    /// an event sent to the component at `target`, `None`, the default, has `load` read all of it. What the handler
    /// left is always read by `load`, for the answer and for the listeners of what it
    /// [announced](crate::announce); so a page that gives `Some` here saves the first of an Ajax event's two loads.
    /// What was loaded for the listeners of an [`AjaxAnswer`](crate::AjaxAnswer) is the answer's too when they left the
    /// state and the session as they were (#1697), unless the application has a
    /// [`RequestListener`](crate::lifecycle::RequestListener), which may commit what the handler wrote only after them.
    ///
    /// The tree is then built with the data given, to find the component and run its handler: it is to show the
    /// component, enabled or not as with all the data, and nothing the handler reads may be missing.
    /// [`TableRows::load_for_event`](crate::table::TableRows::load_for_event) knows what the links of a
    /// [`DataTable`](crate::table::DataTable) need:
    ///
    /// ```
    /// # use bails::data::{DataProvider, Query};
    /// # use bails::table::{TableRows, TableState};
    /// # use bails::{Component, ComponentPath, DataPage, Keyed, Loaded, PageContext, Result};
    /// # use serde::{Deserialize, Serialize};
    /// # #[derive(Clone)] struct Order { id: u32 }
    /// # impl Keyed for Order { type Key = u32; fn key(&self) -> u32 { self.id } }
    /// # struct Orders;
    /// # impl DataProvider for Orders {
    /// #     type Row = Order;
    /// #     type Filter = String;
    /// #     async fn count(&self, _: &String, _: &PageContext<'_>) -> Result<u64> { Ok(0) }
    /// #     async fn rows(&self, _: &Query<'_, String>, _: &PageContext<'_>) -> Result<Vec<Order>> { Ok(vec![]) }
    /// #     async fn row(&self, _: &u32, _: &PageContext<'_>) -> Result<Option<Order>> { Ok(None) }
    /// # }
    /// # #[derive(Default, Serialize, Deserialize)]
    /// # struct Shown { orders: TableState<String>, search: String }
    /// # struct OrdersPage;
    /// impl DataPage for OrdersPage {
    /// #   type Params = ();
    /// #   type State = Shown;
    ///     type Data = TableRows<Order>;
    ///
    ///     async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<TableRows<Order>> {
    ///         TableRows::load(&Orders, &shown.orders, 20, cx).await
    ///     }
    ///
    ///     async fn load_for_event(
    ///         shown: &Shown,
    ///         target: &ComponentPath,
    ///         cx: &PageContext<'_>,
    ///     ) -> Result<Option<TableRows<Order>>> {
    ///         // The search form, beside the table, sets its filter and reads no rows.
    ///         if target.segments().next() == Some("search") {
    ///             return Ok(Some(TableRows::default()));
    ///         }
    ///         TableRows::load_for_event(&Orders, &shown.orders, 20, "orders", target, cx).await
    ///     }
    /// #   async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> { Ok(Shown::default()) }
    /// #   fn build(_: &Loaded<Shown, Self::Data>) -> Box<dyn Component<Loaded<Shown, Self::Data>>> { unimplemented!() }
    /// }
    /// ```
    ///
    /// The event itself is [`PageContext::event`], for a component whose handler does more than one thing.
    ///
    /// A page whose `load` refuses what the user may not see, with an error of kind
    /// [`Forbidden`](crate::ErrorKind::Forbidden), makes the same check here before it gives `Some`: nothing else makes
    /// it before the handler runs. An event sent by a button outside its form has `load` read everything.
    fn load_for_event(
        state: &Self::State,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> impl Future<Output = Result<Option<Self::Data>>> + Send {
        let _ = (state, target, cx);
        ready(Ok(None))
    }

    /// The component tree for the state and its data, as [`Page::build`]: it lives for one request and must not keep
    /// references into them; models read them when the tree renders.
    fn build(page: &Loaded<Self::State, Self::Data>) -> Box<dyn Component<Loaded<Self::State, Self::Data>>>;

    /// The parameters of the URL that shows `state`, as [`Page::params`]: from the state alone, which is what the page
    /// keeps; `None`, the default, keeps the URL the page was opened with.
    fn params(state: &Self::State) -> Option<Self::Params> {
        let _ = state;
        None
    }

    /// The template of the page's root, whose texts [`PageContext::text`] finds before the application's (#261) in
    /// [`init`](Self::init) and [`load`](Self::load), where the page has no components yet that would name it. A page
    /// that asks for none there needs no `template`; without it, `cx.text` finds the application's texts alone.
    ///
    /// The struct of the template gives its markup, with `()` for each of its components, as the markup needs none:
    ///
    /// ```
    /// use bails::{Markup, Template, template};
    ///
    /// #[template("tests/templates/visits.html")]
    /// struct VisitsView;
    ///
    /// fn template() -> Option<&'static Markup> {
    ///     Some(<VisitsView<(), (), ()> as Template>::markup())
    /// }
    /// # assert!(template().is_some());
    /// ```
    ///
    /// The struct of a template that extends a layout has the layout's struct first, which has its own components: for
    /// a `CalendarView` with two components in a `Layout` with three, `CalendarView<Layout<(), (), ()>, (), ()>`
    /// (#1867). A layout without components takes no place.
    fn template() -> Option<&'static Markup> {
        None
    }

    /// Whether the request may reach the page (#160): what the page needs, asked on every request for it before
    /// anything of it runs, and before the application's [rule](crate::access::AccessRule::page), which a
    /// [`Deny`](Access::Deny) here keeps from being asked. [`Allow`](Access::Allow) by default. See
    /// [`access`](crate::access) for what the answers mean and do.
    ///
    /// It is given the page's parameters when Bails has them: on a fresh visit, the URL's, before
    /// [`init`](Self::init); on a version shown again, an event or a component's resource, those
    /// [`params`](Self::params) gives for the stored state, before [`load`](Self::load), and `None` when it gives none.
    /// Never the URL's there, which the browser can change while it keeps the state token: a page that does not give
    /// its parameters checks its object in `load`, which runs on every request for it, with an error of kind
    /// [`Forbidden`](crate::ErrorKind::Forbidden), and in [`load_for_event`](Self::load_for_event) when it has one.
    ///
    /// ```
    /// # use bails::access::{Access, AccessContext};
    /// # use bails::{Component, DataPage, Loaded, PageContext, Result};
    /// # use serde::{Deserialize, Serialize};
    /// # #[derive(Default, Serialize, Deserialize)]
    /// # struct Visit { user: Option<u64> }
    /// # fn owner_of(_order: u64) -> u64 { 1 }
    /// #[derive(Serialize, Deserialize)]
    /// struct Id {
    ///     id: u64,
    /// }
    ///
    /// struct OrderPage;
    ///
    /// impl DataPage for OrderPage {
    ///     type Params = Id;
    ///     type State = u64;
    ///     type Data = ();
    ///
    ///     // The order is its owner's alone: asked on every request, with the order the stored state is on.
    ///     fn access(params: Option<&Id>, cx: &AccessContext<'_>) -> Access {
    ///         let Ok(visit) = cx.session::<Visit>() else {
    ///             return Access::Deny;
    ///         };
    ///         let Some(id) = params else {
    ///             return Access::Deny;
    ///         };
    ///         Access::for_user(visit.user.is_some(), || visit.user == Some(owner_of(id.id)))
    ///     }
    ///
    ///     fn params(order: &u64) -> Option<Id> {
    ///         Some(Id { id: *order })
    ///     }
    ///
    ///     async fn init(params: Id, _cx: &PageContext<'_>) -> Result<u64> {
    ///         Ok(params.id)
    ///     }
    ///
    ///     async fn load(_order: &u64, _cx: &PageContext<'_>) -> Result<()> {
    ///         Ok(())
    ///     }
    ///     # fn build(_: &Loaded<u64, ()>) -> Box<dyn Component<Loaded<u64, ()>>> { unimplemented!() }
    /// }
    /// ```
    fn access(params: Option<&Self::Params>, cx: &AccessContext<'_>) -> Access {
        let _ = (params, cx);
        Access::Allow
    }

    /// Whether the page takes no events (#1381), as Wicket's `@StatelessComponent` says: `false` by default. A visit then
    /// stores no state, starts no session and writes none of its tokens, and [`PageContext::set_header`] takes a public
    /// `Cache-Control`.
    ///
    /// A render that writes the URL of an event or of a component's resource, or subscribes to a topic, fails in
    /// [`Development`](crate::Mode::Development), naming the component; in production it is logged, and the page is
    /// stored as any other. A page whose [`stateless_events`](Self::stateless_events) says so takes events all the same.
    fn stateless() -> bool {
        false
    }

    /// Whether the page takes events without a session or a stored state (#1611): see [`StatelessEvents`]. A page that
    /// does is [stateless](Self::stateless) besides.
    fn stateless_events() -> StatelessEvents {
        StatelessEvents::Refused
    }

    /// What the page adds to the application's Content Security Policy for itself, and who may frame it (#1592), asked
    /// once, as it is mounted: nothing by default. See [`PagePolicy`].
    fn policy() -> PagePolicy {
        PagePolicy::new()
    }
}

/// A [`Page`] is a [`DataPage`] that loads nothing, whose tree reads the state alone.
impl<P: Page> DataPage for P {
    type Params = P::Params;
    type State = P::State;
    type Data = ();

    fn init(params: P::Params, cx: &PageContext<'_>) -> impl Future<Output = Result<P::State>> + Send {
        P::init(params, cx)
    }

    fn load(_state: &P::State, _cx: &PageContext<'_>) -> impl Future<Output = Result<()>> + Send {
        ready(Ok(()))
    }

    fn build(page: &Loaded<P::State, ()>) -> Box<dyn Component<Loaded<P::State, ()>>> {
        Box::new(InState(Held::new(Child::owned(P::build(&page.state), Markup::empty()))))
    }

    fn params(state: &P::State) -> Option<P::Params> {
        P::params(state)
    }

    fn access(params: Option<&P::Params>, cx: &AccessContext<'_>) -> Access {
        P::access(params, cx)
    }

    fn stateless() -> bool {
        P::stateless()
    }

    fn stateless_events() -> StatelessEvents {
        P::stateless_events()
    }

    fn policy() -> PagePolicy {
        P::policy()
    }

    fn template() -> Option<&'static Markup> {
        P::template()
    }
}

/// A page's state with the data loaded for it in this request: what the tree of a [`DataPage`] reads.
///
/// It dereferences to the state, which handlers change: `page.visits += 1`. The data is read with
/// [`data`](Self::data), and cannot be changed: it is loaded again after a handler, and never stored.
///
/// Models and components written for the state alone, and lenses into it, work in such a tree through [`InState`].
#[derive(Clone, Debug)]
pub struct Loaded<S, D> {
    pub(crate) state: S,
    pub(crate) data: D,
}

impl<S, D> Loaded<S, D> {
    /// A state with its data: what the application makes for each request, and tests of components make by hand.
    pub fn new(state: S, data: D) -> Self {
        Self { state, data }
    }

    /// The data loaded for the state.
    pub fn data(&self) -> &D {
        &self.data
    }

    pub(crate) fn into_data(self) -> D {
        self.data
    }
}

impl<S, D> Deref for Loaded<S, D> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.state
    }
}

impl<S, D> DerefMut for Loaded<S, D> {
    fn deref_mut(&mut self) -> &mut S {
        &mut self.state
    }
}

/// A model, a lens or a component written for a page's state `S`, put to work in the tree of a [`DataPage`], which is
/// built over [`Loaded<S, D>`]: it reads, and writes, the state alone.
///
/// ```
/// # use bails::{InState, Label, Loaded, lens};
/// # struct Shown { visits: u32 }
/// # struct Customer;
/// let visits = Label::new(InState(lens!(Shown => visits)));
/// # fn of<C: bails::Component<Loaded<Shown, Customer>>>(_: C) {}
/// # of(visits);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InState<T>(pub T);

impl<S, D, M: Model<S>> Model<Loaded<S, D>> for InState<M> {
    type Value = M::Value;

    fn get(&self, page: &Loaded<S, D>) -> M::Value {
        self.0.get(&page.state)
    }
}

impl<S, D, L: Lens<S>> Lens<Loaded<S, D>> for InState<L> {
    type Target = L::Target;

    fn get<'s>(&self, page: &'s Loaded<S, D>) -> Option<&'s L::Target> {
        self.0.get(&page.state)
    }

    fn get_mut<'s>(&self, page: &'s mut Loaded<S, D>) -> Option<&'s mut L::Target> {
        self.0.get_mut(&mut page.state)
    }

    fn place(&self, page: &Loaded<S, D>) -> Option<String> {
        self.0.place(&page.state)
    }
}

impl<S, D, B: Binding<S, Computed>> Binding<Loaded<S, D>, Computed> for InState<B> {
    type Value = B::Value;

    fn read<R>(&self, page: &Loaded<S, D>, read: impl FnOnce(&B::Value) -> R) -> Option<R> {
        self.0.read(&page.state, read)
    }

    fn write(&self, page: &mut Loaded<S, D>, value: B::Value) -> bool {
        self.0.write(&mut page.state, value)
    }
}

impl<C: WithChildren> WithChildren for InState<C> {
    type Children = C::Children;
}

impl<S, D, C: Component<S>> crate::hooks::RowPresence<Loaded<S, D>> for InState<C> {
    fn each_row(&self, page: &Loaded<S, D>, row: &mut crate::hooks::EachRow<'_>) -> Result<()> {
        self.0
            .row_presence()
            .map_or(Ok(()), |rows| rows.each_row(&page.state, row))
    }

    fn presence(
        &self,
        page: &Loaded<S, D>,
        row: &crate::hooks::KeptRow,
        presence: crate::hooks::Presence,
        cx: &mut crate::hooks::HookContext<'_>,
    ) {
        if let Some(rows) = self.0.row_presence() {
            rows.presence(&page.state, row, presence, cx);
        }
    }
}

impl<S, D, C: Component<S>> Component<Loaded<S, D>> for InState<C> {
    fn render(&self, markup: &Markup, page: &Loaded<S, D>, cx: &mut RenderContext<'_>) -> Result<()> {
        self.0.render(markup, &page.state, cx)
    }

    fn is_visible(&self, page: &Loaded<S, D>) -> bool {
        self.0.is_visible(&page.state)
    }

    fn is_enabled(&self, page: &Loaded<S, D>) -> bool {
        self.0.is_enabled(&page.state)
    }

    fn is_required(&self, page: &Loaded<S, D>) -> bool {
        self.0.is_required(&page.state)
    }

    fn field_label(&self, page: &Loaded<S, D>) -> Option<crate::form::MessageText> {
        self.0.field_label(&page.state)
    }

    fn form_submitter(&self, event: &str) -> Option<FormSubmitter<'_, Loaded<S, D>>> {
        self.0
            .form_submitter(event)
            .map(|submitter| FormSubmitter::new(SubmitterInState(submitter)))
    }

    fn configure(&self, page: &Loaded<S, D>, configure: &mut crate::configure::Configure) {
        self.0.configure(&page.state, configure);
    }

    fn loaders(&self, page: &Loaded<S, D>, loads: &mut crate::load::Loads<'_>) {
        self.0.loaders(&page.state, loads);
    }

    fn hears_presence(&self) -> bool {
        self.0.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<Loaded<S, D>>> {
        self.0
            .row_presence()
            .map(|_| self as &dyn crate::hooks::RowPresence<Loaded<S, D>>)
    }

    fn deaf() -> bool {
        C::deaf()
    }

    fn is_deaf(&self) -> bool {
        self.0.is_deaf()
    }

    fn loadless() -> bool {
        C::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.0.is_loadless()
    }

    fn handleless() -> bool {
        C::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.0.is_handleless()
    }

    fn presence(&self, page: &Loaded<S, D>, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        self.0.presence(&page.state, presence, cx);
    }

    fn rendering(&self, page: &Loaded<S, D>, stage: crate::hooks::Stage, cx: &mut crate::RenderContext<'_>) {
        self.0.rendering(&page.state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.0.placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.0.is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        self.0.has_markup_id()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.0.carries(handle)
    }

    fn timers(&self) -> usize {
        self.0.timers()
    }

    fn control_id(&self, id: String) -> String {
        self.0.control_id(id)
    }

    fn child<'a>(&'a self, markup: &'a Markup, page: &Loaded<S, D>, id: &str) -> Option<Child<'a, Loaded<S, D>>> {
        let child = self.0.child(markup, &page.state, id)?;
        let markup = child.markup();
        Some(Child::owned(Box::new(InState(Held::new(child))), markup))
    }

    fn find_children<'a>(
        &'a self,
        markup: &'a Markup,
        page: &Loaded<S, D>,
        ids: &[&str],
    ) -> Vec<Option<Child<'a, Loaded<S, D>>>> {
        self.0
            .find_children(markup, &page.state, ids)
            .into_iter()
            .map(|child| {
                let child = child?;
                let markup = child.markup();
                Some(Child::owned(
                    Box::new(InState(Held::new(child))) as Box<dyn Component<_>>,
                    markup,
                ))
            })
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        page: &Loaded<S, D>,
        visit: &mut dyn FnMut(&str, Child<'_, Loaded<S, D>>) -> Result<()>,
    ) -> Result<()> {
        self.0.for_each_child(markup, &page.state, &mut |id, child| {
            let markup = child.markup();
            visit(id, Child::owned(Box::new(InState(Held::new(child))), markup))
        })
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.0.child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        page: &Loaded<S, D>,
        visit: &mut dyn FnMut(&str, Child<'_, Loaded<S, D>>) -> Result<()>,
    ) -> Result<()> {
        self.0.for_each_closed_child(markup, &page.state, &mut |id, child| {
            let markup = child.markup();
            visit(id, Child::owned(Box::new(InState(Held::new(child))), markup))
        })
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        page: &'a mut Loaded<S, D>,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.0.on_event(event, &mut page.state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, Loaded<S, D>>) {
        announcement.within(
            |page: &mut Loaded<S, D>| Some(&mut page.state),
            |inner| self.0.on_announcement(inner),
        );
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        page: &'a mut Loaded<S, D>,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.0.on_resource(name, params, &mut page.state, cx)
    }

    fn resource_body(&self, name: &str) -> crate::ResourceBody {
        self.0.resource_body(name)
    }

    fn head(&self, page: &Loaded<S, D>, head: &mut Head<'_>) -> Result<()> {
        self.0.head(&page.state, head)
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        self.0.feedback_panel()
    }

    fn form_part(&self) -> Option<FormPart<'_, Loaded<S, D>>> {
        Some(match self.0.form_part()? {
            FormPart::Form(_) => FormPart::Form(self),
            FormPart::Field(_) => FormPart::Field(self),
            FormPart::Button(_) => FormPart::Button(self),
        })
    }
    fn type_name(&self) -> &'static str {
        self.0.type_name()
    }

    fn provide(&self, page: &Loaded<S, D>, given: &mut crate::Given<'_>) {
        self.0.provide(&page.state, given);
    }
}

/// A form written for the state, in the tree of a [`DataPage`]: its checks and its handler see the state alone.
impl<S, D, C: Component<S>> FormHandler<Loaded<S, D>> for InState<C> {
    fn validate(&self, page: &Loaded<S, D>, cx: &PageContext<'_>) -> Vec<ValidationError> {
        match self.0.form_part() {
            Some(FormPart::Form(form)) => form.validate(&page.state, cx),
            _ => Vec::new(),
        }
    }

    fn validate_for(&self, button: Option<&str>, page: &Loaded<S, D>, cx: &PageContext<'_>) -> Vec<ValidationError> {
        match self.0.form_part() {
            Some(FormPart::Form(form)) => form.validate_for(button, &page.state, cx),
            _ => Vec::new(),
        }
    }

    fn checks_dependents(&self) -> bool {
        matches!(self.0.form_part(), Some(FormPart::Form(form)) if form.checks_dependents())
    }

    fn submit<'a>(&'a self, page: &'a mut Loaded<S, D>, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.0.form_part() {
            Some(FormPart::Form(form)) => form.submit(&mut page.state, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }

    fn refuse<'a>(&'a self, page: &'a mut Loaded<S, D>, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.0.form_part() {
            Some(FormPart::Form(form)) => form.refuse(&mut page.state, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }

    fn independent(&self) -> bool {
        matches!(self.0.form_part(), Some(FormPart::Form(form)) if form.independent())
    }

    fn takes_inner_submits(&self) -> bool {
        matches!(self.0.form_part(), Some(FormPart::Form(form)) if form.takes_inner_submits())
    }

    fn sent_twice(&self) -> SentTwice {
        match self.0.form_part() {
            Some(FormPart::Form(form)) => form.sent_twice(),
            _ => SentTwice::default(),
        }
    }

    fn limits(&self) -> FormLimits {
        match self.0.form_part() {
            Some(FormPart::Form(form)) => form.limits(),
            _ => FormLimits::default(),
        }
    }

    fn validates_as_typed(&self) -> bool {
        matches!(self.0.form_part(), Some(FormPart::Form(form)) if form.validates_as_typed())
    }

    fn validated<'a>(&'a self, page: &'a mut Loaded<S, D>, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.0.form_part() {
            Some(FormPart::Form(form)) => form.validated(&mut page.state, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }
}

/// A field written for the state, in the tree of a [`DataPage`]: it writes into the state.
impl<S, D, C: Component<S>> Field<Loaded<S, D>> for InState<C> {
    fn always_required(&self) -> bool {
        matches!(self.0.form_part(), Some(FormPart::Field(field)) if field.always_required())
    }

    fn bound_to(&self, page: &Loaded<S, D>) -> Option<String> {
        match self.0.form_part() {
            Some(FormPart::Field(field)) => field.bound_to(&page.state),
            _ => None,
        }
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        page: &'a mut Loaded<S, D>,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        match self.0.form_part() {
            Some(FormPart::Field(field)) => field.update(input, &mut page.state, cx),
            _ => Box::pin(ready(Ok(()))),
        }
    }

    fn takes_files(&self) -> bool {
        matches!(self.0.form_part(), Some(FormPart::Field(field)) if field.takes_files())
    }

    fn max_length(&self) -> Option<usize> {
        match self.0.form_part() {
            Some(FormPart::Field(field)) => field.max_length(),
            _ => None,
        }
    }

    fn keeps_input(&self) -> bool {
        !matches!(self.0.form_part(), Some(FormPart::Field(field)) if !field.keeps_input())
    }
}

/// What a component written for the state submits a form with, in the tree of a [`DataPage`] (#1154).
struct SubmitterInState<'a, S>(FormSubmitter<'a, S>);

impl<S, D> Submitter<Loaded<S, D>> for SubmitterInState<'_, S> {
    fn validates(&self) -> bool {
        self.0.validates()
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        self.0.kept_input()
    }

    fn form(&self) -> Option<String> {
        self.0.form()
    }

    fn form_handle(&self) -> Option<crate::Handle> {
        self.0.form_handle()
    }

    fn submit<'a>(&'a self, state: &'a mut Loaded<S, D>, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        self.0.submit(&mut state.state, cx)
    }

    fn refuse<'a>(&'a self, state: &'a mut Loaded<S, D>, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        self.0.refuse(&mut state.state, cx)
    }
}

/// A button written for the state, in the tree of a [`DataPage`]: its handler changes the state.
impl<S, D, C: Component<S>> Submitter<Loaded<S, D>> for InState<C> {
    fn validates(&self) -> bool {
        match self.0.form_part() {
            Some(FormPart::Button(button)) => button.validates(),
            _ => true,
        }
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        match self.0.form_part() {
            Some(FormPart::Button(button)) => button.kept_input(),
            _ => None,
        }
    }

    fn form(&self) -> Option<String> {
        match self.0.form_part() {
            Some(FormPart::Button(button)) => button.form(),
            _ => None,
        }
    }

    fn form_handle(&self) -> Option<crate::Handle> {
        match self.0.form_part() {
            Some(FormPart::Button(button)) => button.form_handle(),
            _ => None,
        }
    }

    fn submit<'a>(&'a self, page: &'a mut Loaded<S, D>, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.0.form_part() {
            Some(FormPart::Button(button)) => button.submit(&mut page.state, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }

    fn refuse<'a>(&'a self, page: &'a mut Loaded<S, D>, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match self.0.form_part() {
            Some(FormPart::Button(button)) => button.refuse(&mut page.state, cx),
            _ => Box::pin(std::future::ready(())),
        }
    }
}

/// A child, held as a component of its own, so [`InState`] can wrap it, or so that it and those inside it are in the
/// language (#954) or the variation (#452) of a component around it.
pub(crate) struct Held<'a, S> {
    child: Child<'a, S>,
    around: Option<Around>,
}

/// What a component gives those inside it, which their templates' forms are chosen in.
#[derive(Clone)]
enum Around {
    Language(Language),
    Variation(crate::Variation),
    /// In the hidden body of a border (#943): not visible.
    Hidden,
}

impl<'a, S> Held<'a, S> {
    fn new(child: Child<'a, S>) -> Self {
        Self { child, around: None }
    }

    /// `child`, whose templates and those of the components inside it are in their forms in `language` (#954), however
    /// the walk that asked for it goes on from it.
    pub(crate) fn speaking(child: Child<'a, S>, language: Language) -> Child<'a, S> {
        Self::within(child, Around::Language(language))
    }

    /// `child`, whose templates and those of the components inside it are in their forms in `variation` (#452), as
    /// [`speaking`](Self::speaking) has them in a language.
    pub(crate) fn varying(child: Child<'a, S>, variation: crate::Variation) -> Child<'a, S> {
        Self::within(child, Around::Variation(variation))
    }

    /// `child`, hidden with all it holds, as in the hidden body of a border (#943).
    pub(crate) fn hidden(child: Child<'a, S>) -> Child<'a, S> {
        Self::within(child, Around::Hidden)
    }

    fn is_hidden(&self) -> bool {
        matches!(self.around, Some(Around::Hidden))
    }

    fn within(child: Child<'a, S>, around: Around) -> Child<'a, S> {
        let markup = child.markup();
        let held = Self {
            child,
            around: Some(around),
        };
        Child::owned(Box::new(held), markup)
    }

    /// Has the templates give their forms in its language or variation while the guard lives.
    fn choose(&self) -> Option<crate::markup::Chosen> {
        match self.around.as_ref()? {
            Around::Language(language) => Some(crate::markup::speaking(language)),
            Around::Variation(variation) => Some(crate::markup::varying(variation)),
            Around::Hidden => None,
        }
    }
}

impl<S> Component<S> for Held<'_, S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let _chosen = self.choose();
        self.child.component().render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        !self.is_hidden() && self.child.component().is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.child.component().is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.child.component().is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        self.child.component().field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<FormSubmitter<'_, S>> {
        self.child.component().form_submitter(event)
    }

    fn configure(&self, state: &S, configure: &mut crate::configure::Configure) {
        if !self.is_hidden() {
            self.child.component().configure(state, configure);
        }
    }

    fn loaders(&self, state: &S, loads: &mut crate::load::Loads<'_>) {
        self.child.component().loaders(state, loads);
    }

    fn hears_presence(&self) -> bool {
        self.child.component().hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn crate::hooks::RowPresence<S>> {
        self.child.component().row_presence()
    }

    fn is_deaf(&self) -> bool {
        self.child.component().is_deaf()
    }

    fn is_loadless(&self) -> bool {
        self.child.component().is_loadless()
    }

    fn is_handleless(&self) -> bool {
        self.child.component().is_handleless()
    }

    fn presence(&self, state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        self.child.component().presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: crate::hooks::Stage, cx: &mut crate::RenderContext<'_>) {
        self.child.component().rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        !self.is_hidden() && self.child.component().placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.child.component().is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        self.child.component().has_markup_id()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.child.component().carries(handle)
    }

    fn timers(&self) -> usize {
        self.child.component().timers()
    }

    fn control_id(&self, id: String) -> String {
        self.child.component().control_id(id)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let _chosen = self.choose();
        let child = self.child.component().child(markup, state, id)?;
        Some(match &self.around {
            Some(around) => Held::within(child, around.clone()),
            None => child,
        })
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        let _chosen = self.choose();
        let children = self.child.component().find_children(markup, state, ids);
        let Some(around) = &self.around else {
            return children;
        };
        children
            .into_iter()
            .map(|child| Some(Held::within(child?, around.clone())))
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let _chosen = self.choose();
        self.child.component().for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        let _chosen = self.choose();
        self.child.component().child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let _chosen = self.choose();
        self.child.component().for_each_closed_child(markup, state, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.child.component().on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.child.component().on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.child.component().on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> crate::ResourceBody {
        self.child.component().resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.child.component().head(state, head)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.child.component().form_part()
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        self.child.component().feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.child.component().type_name()
    }

    fn provide(&self, state: &S, given: &mut crate::Given<'_>) {
        self.child.component().provide(state, given);
    }
}

/// What a page's [`init`](Page::init) and [`load`](DataPage::load) can see of the request: its headers and
/// extensions, its language, and its session (#28).
///
/// A [`DataProvider`](crate::data::DataProvider) reads with it too, wherever it reads (#62): in a page's `load`, and in
/// a component's resource and an event's handler, whose contexts give it with
/// [`ResourceContext::page_context`] and [`EventContext::page_context`]; a component renders with it too
/// ([`RenderContext::page_context`](crate::RenderContext::page_context), #66).
#[derive(Clone, Copy)]
pub struct PageContext<'r> {
    parts: &'r Parts,
    session: &'r SessionCell,
    language: &'r Language,
    locale: &'r Language,
    /// The path of the field whose input is being read, in [`Field::update`].
    field: Option<&'r crate::ComponentPath>,
    /// The markup of that field, for one that looks at the components inside it (#946).
    field_markup: Option<&'r Markup>,
    /// The parts of the panels around that field, which it writes into (#948).
    reading: Option<crate::form::Reading<'r>>,
    /// Whether a rule of the state requires that field (#1155).
    required: bool,
    /// Where the validators that await leave their checks, while a form asks them (#1151).
    later: Option<&'r crate::form::Later>,
    /// What became of the fields of the form whose validators are asked (#1580).
    checking: Option<&'r crate::form::Checking<'r>>,
    /// What the components around that field give, its own included (#347).
    given: &'r [Gift],
    /// The files the request brought for Bails' file fields (#177), while a field's input is read.
    files: Option<&'r crate::form::UploadedFiles>,
    /// Where a page about to be shown sends the browser instead (#270, #296): from a fresh visit's `init`, and from
    /// `load` on a fresh visit or a version shown again; none elsewhere.
    going: Option<Going<'r>>,
    /// The application's pages, for their URLs (#296); none in a context made outside a request.
    routes: Option<&'r Routes>,
    /// The row of a master panel whose details are read (#888), checked to be one its records give the user.
    master: Option<&'r crate::data::Master>,
    /// The event whose data the page loads before its handler (#1678), in [`DataPage::load_for_event`].
    event: Option<&'r crate::Event>,
    /// The request's texts (#261).
    texts: Option<&'r crate::text::Texts>,
    /// The page's template, whose texts come first (#261).
    template: Option<&'static Markup>,
    /// The page's instance (#1861); none outside a page.
    instance: Option<InstanceId>,
}

/// What a page about to be shown needs to send the browser elsewhere (#270, #296): where to, once it does; the page's
/// URL as the browser asked for it, which a remembered destination never is; the application's base path (#199), which
/// a destination is below; and the page's route and the URL its parameters write, which a redirect never goes to.
#[derive(Clone, Copy)]
pub(crate) struct Going<'r> {
    pub(crate) to: &'r Mutex<Option<String>>,
    /// The page's URL as the browser asks for it, with the base path and the language (#184).
    pub(crate) page_url: &'r str,
    pub(crate) base: Option<&'r crate::app::base::BasePath>,
    /// The page's route.
    pub(crate) route: &'r Route,
    /// The URL the parameters of a fresh visit write, before the URL listeners, the language and the base path; none
    /// on a version shown again, which a redirect to the page itself starts again, and when they write none.
    pub(crate) itself: Option<&'r str>,
    /// The URL of the provider that chose the page (#1811), which would choose it again.
    pub(crate) asked_at: Option<&'r crate::app::provider::AskedAt>,
}

impl Going<'_> {
    /// Sends the browser to `url`, in place of where an earlier call sent it.
    fn send(&self, url: String) {
        *self.to.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(url);
    }
}

impl<'r> PageContext<'r> {
    /// The context of the page `instance`, or of none, in the request of `exchange`.
    pub(crate) fn new(
        exchange: &'r Exchange,
        routes: &'r Routes,
        template: Option<&'static Markup>,
        instance: impl Into<Option<InstanceId>>,
    ) -> Self {
        Self::of(
            &exchange.parts,
            &exchange.session,
            (&exchange.language, &exchange.locale),
        )
        .with_routes(routes)
        .with_texts(&exchange.texts, template)
        .of_page(instance.into())
    }

    /// The same context, of the page `instance`.
    pub(crate) fn of_page(self, instance: Option<InstanceId>) -> Self {
        Self { instance, ..self }
    }

    /// Lets the page set any `Cache-Control`, as it is stateless (#1381).
    pub(crate) fn allow_shared(&self) {
        self.session.page_answer().allow_shared();
    }

    /// The style of the session's pages (#245); `None` while a handler holds the session's guard.
    pub fn style(&self) -> Option<crate::Style> {
        self.session.borrow().ok().and_then(|session| session.style().cloned())
    }

    /// The values kept under `key` for the next page the browser shows (#278), which the request shows, so they are
    /// not kept past it; none while a handler holds the session's guard.
    pub(crate) fn show_next_page(&self, key: &str) -> Vec<serde_json::Value> {
        self.session
            .borrow()
            .map(|mut session| session.show_next_page(key))
            .unwrap_or_default()
    }

    /// Takes the values at `places` among those kept under `key` for the next page the browser shows, as the request
    /// shows them.
    pub(crate) fn take_next_page(&self, key: &str, places: &[usize]) {
        if let Ok(mut session) = self.session.borrow() {
            session.take_next_page(key, places);
        }
    }

    /// The values kept under `key` for the next page the browser shows (#278), which stay kept; none while a handler
    /// holds the session's guard.
    pub(crate) fn peek_next_page(&self, key: &str) -> Vec<serde_json::Value> {
        self.session
            .borrow()
            .map(|session| session.peek_next_page(key))
            .unwrap_or_default()
    }

    /// How the server slows the session down (#419); none while a handler holds the session's guard.
    pub fn slowdown(&self) -> crate::slowdown::Slowdown {
        self.session
            .borrow()
            .map(|session| session.slowdown())
            .unwrap_or_default()
    }

    /// The context of the request of `parts`, with its `session`, `language` and `locale`.
    pub(crate) fn of(
        parts: &'r Parts,
        session: &'r SessionCell,
        (language, locale): (&'r Language, &'r Language),
    ) -> Self {
        Self {
            parts,
            session,
            language,
            locale,
            field: None,
            field_markup: None,
            reading: None,
            required: false,
            later: None,
            checking: None,
            given: &[],
            files: None,
            going: None,
            routes: None,
            master: None,
            event: None,
            texts: None,
            template: None,
            instance: None,
        }
    }

    /// The same context, with texts and the page's template (#261).
    pub(crate) fn with_texts(self, texts: &'r crate::text::Texts, template: Option<&'static Markup>) -> Self {
        Self {
            texts: Some(texts),
            template,
            ..self
        }
    }

    /// The text `key` in the request's language, as a component at the page's [template](Page::template)'s root finds it (#261).
    pub fn text(&self, key: &str) -> Result<String> {
        self.find_text(key, None)
    }

    /// The text `key` with its arguments; see [`text`](Self::text).
    pub fn text_with(&self, key: &str, args: &crate::text::Args) -> Result<String> {
        self.find_text(key, Some(args))
    }

    /// The text of `message` in the request's language (#361).
    pub(crate) fn message_text(&self, message: &crate::form::Message) -> Result<String> {
        crate::form::note_shown(message);
        match (self.texts, message.text().plain()) {
            (Some(texts), _) => message.text_in(texts, self.language, self.locale),
            (None, Some(text)) => Ok(text.to_owned()),
            (None, None) => Err(crate::Error::new(
                crate::ErrorKind::Internal,
                "no text of a message: the context was made outside a request, without the application's texts",
            )),
        }
    }

    fn find_text(&self, key: &str, args: Option<&crate::text::Args>) -> Result<String> {
        let texts = self.texts.ok_or_else(|| {
            crate::Error::new(
                crate::ErrorKind::Internal,
                format!("no text `{key}`: the context was made outside a request, without the application's texts"),
            )
        })?;
        let mut scope = crate::text::Scope::default();
        if let Some(template) = self.template {
            scope.enter(template);
        }
        let path = crate::ComponentPath::root();
        let found = texts.find(self.language, self.locale, &scope, &path, key, args);
        match found {
            // It may be a text of the page's template (#1867).
            Err(error) if self.template.is_none() && self.instance.is_some() => Err(crate::Error::new(
                error.kind(),
                format!(
                    "{}. The texts of the page's template are found in `init` and `load` when the page implements \
                     `DataPage::template`",
                    error.message()
                ),
            )),
            found => found,
        }
    }

    /// The same context, which writes the URLs of the application's pages with `routes` (#296).
    pub(crate) fn with_routes(self, routes: &'r Routes) -> Self {
        Self {
            routes: Some(routes),
            ..self
        }
    }

    /// The same context, for a page about to be shown, a fresh visit's `init` and the `load` of a page shown, which
    /// may send the browser elsewhere with [`redirect`](Self::redirect), [`redirect_home`](Self::redirect_home) or
    /// [`continue_to_destination`](Self::continue_to_destination): where to, it puts in `going` (#270, #296).
    pub(crate) fn showing<'p>(self, going: Going<'p>) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            going: Some(going),
            ..self
        }
    }

    /// The same context, for the field at `path` whose input is being read, with `files`, those the request brought
    /// for Bails' file fields (#177).
    pub(crate) fn for_field<'p>(
        self,
        path: &'p crate::ComponentPath,
        files: &'p crate::form::UploadedFiles,
    ) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            field: Some(path),
            files: Some(files),
            ..self
        }
    }

    /// The same context, for a field whose element is `markup` (#946).
    pub(crate) fn in_markup<'p>(self, markup: &'p Markup) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            field_markup: Some(markup),
            ..self
        }
    }

    /// The same context, for a field that finds the panels around it in `reading` (#948).
    pub(crate) fn with_reading<'p>(self, reading: crate::form::Reading<'p>) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            reading: Some(reading),
            ..self
        }
    }

    /// The same context, for a field around which the components give `given` (#347).
    pub(crate) fn with_given<'p>(self, given: &'p [Gift]) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext { given, ..self }
    }

    pub(crate) fn with_later<'p>(self, later: &'p crate::form::Later) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            later: Some(later),
            ..self
        }
    }

    pub(crate) fn with_checking<'p>(self, checking: &'p crate::form::Checking<'p>) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            checking: Some(checking),
            ..self
        }
    }

    pub(crate) fn checking(&self) -> Option<&'r crate::form::Checking<'r>> {
        self.checking
    }

    /// Whether every field of the form whose [checks](crate::form::FormHandler::validate) are asked passed its own
    /// (#1580): `false` only for a form that [checks dependents](crate::form::FormHandler::checks_dependents).
    pub fn fields_passed(&self) -> bool {
        self.checking.is_none_or(|checking| checking.all_passed())
    }

    /// The same context, for a field a rule of the state requires (#1155).
    pub(crate) fn requiring(self) -> Self {
        PageContext { required: true, ..self }
    }

    /// Whether a rule of the state [requires](crate::Component::is_required) the field whose input is being read, which
    /// then refuses input that is missing, as one that is always required does (#1155).
    pub fn is_required(&self) -> bool {
        self.required
    }

    pub(crate) fn later(&self) -> Option<&'r crate::form::Later> {
        self.later
    }

    pub(crate) fn reading(&self) -> Option<crate::form::Reading<'r>> {
        self.reading
    }

    /// The markup of the field whose input is being read (#946).
    pub(crate) fn field_markup(&self) -> Option<&'r Markup> {
        self.field_markup
    }

    /// The same context, in which the records of a detail read their master's row from `master` (#888).
    pub(crate) fn with_master<'p>(self, master: &'p crate::data::Master) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            master: Some(master),
            ..self
        }
    }

    /// The rows the request's providers counted (#1822).
    pub(crate) fn counts(&self) -> &crate::data::Counts {
        self.session.counts()
    }

    /// The master's row the records of a detail are read for (#888), if they are.
    pub(crate) fn master(&self) -> Option<&'r crate::data::Master> {
        self.master
    }

    /// The same context, for the data `event` needs before its handler (#1678).
    pub(crate) fn with_event<'p>(self, event: &'p crate::Event) -> PageContext<'p>
    where
        'r: 'p,
    {
        PageContext {
            event: Some(event),
            ..self
        }
    }

    /// The event about to be handled, in [`DataPage::load_for_event`] (#1678): a component that takes several actions
    /// by one event tells them by its fields. `None` elsewhere.
    pub fn event(&self) -> Option<&'r crate::Event> {
        self.event
    }

    /// The file of id `id` the request brought for a file field (#177), in [`Field::update`]: Bails keeps each file of
    /// a [`FileField`](crate::form::FileField) for the request, and gives the field its id as its input, a random one,
    /// so an id the browser made up names none. `None` elsewhere.
    pub fn uploaded_file(&self, id: &str) -> Option<crate::form::UploadedFile> {
        self.files?.get(id).cloned()
    }

    /// The path of the field whose input is being read, in [`Field::update`]: a field that takes only values made for
    /// it, as the uploads it started (#66), tells them by it. `None` elsewhere.
    pub fn field_path(&self) -> Option<&'r crate::ComponentPath> {
        self.field
    }

    /// The value of type `T` the nearest component around the field whose input is being read gives, or the field
    /// itself, in [`Component::provide`], in [`Field::update`] and
    /// [`Validator::validate_in`](crate::form::Validator::validate_in) (#347): as the submit came, before any field
    /// took its input. In a form's own checks, those around the form (#1085). `None` when none does, and elsewhere. See the [`given`](crate::given#in-fields) module.
    pub fn given<T: std::any::Any>(&self) -> Option<&'r T> {
        crate::given::nearest(self.given)
    }

    /// The language the request is answered in: the one the user chose, kept in the session, or else the one its
    /// `Accept-Language` asks for (#11, #28). The page's data can be loaded in it.
    pub fn language(&self) -> &'r Language {
        self.language
    }

    /// The locale the request writes its numbers and dates in (#244): its [language](Self::language), with the region
    /// the user chose or the browser asks for, `es-PA` where the language is `es`. See [`format`](crate::format).
    pub fn locale(&self) -> &'r Language {
        self.locale
    }

    /// What the browser told of itself, its time zone, languages and screen (#186), kept in the session since a page
    /// asked with [`ComponentExt::on_client_info`](crate::ComponentExt::on_client_info); `None` until one did. A
    /// component reads it while it renders through [`RenderContext::page_context`](crate::RenderContext::page_context).
    /// See [`client_info`](crate::client_info).
    pub fn client_info(&self) -> Option<ClientInfo> {
        self.session.lock().client_info().cloned()
    }

    /// The session's data, to read and to change: the user's own, kept across the pages of the visit (#28). `S` is
    /// the type given with [`AppBuilder::session`](crate::AppBuilder::session); a session starts with its default.
    ///
    /// ```
    /// # use bails::{PageContext, Result};
    /// # #[derive(Default, serde::Serialize, serde::Deserialize)]
    /// # struct Visit { user: Option<String> }
    /// # fn user(cx: &PageContext<'_>) -> Result<Option<String>> {
    /// let user = cx.session::<Visit>()?.user.clone();
    /// # Ok(user)
    /// # }
    /// ```
    ///
    /// The guard holds the session while it lives, so it cannot be kept across an `.await`. An error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the application's session data is not an `S`, or the guard of
    /// an earlier call lives still.
    pub fn session<S: SessionData>(&self) -> Result<SessionGuard<'_, S>> {
        self.session.data()
    }

    /// Sends the browser to page `P` with `params` instead of showing this page (#296), as Wicket's
    /// `RestartResponseException` does: a fresh visit to `P`'s bookmarkable URL, which the URL listeners map (#181), as
    /// every URL Bails writes. Bails answers with a `303 See Other`, or the Ajax answer that says so, and this page is
    /// neither rendered nor kept, whatever its `init` or `load` gives: a page that finds its order paid already sends the
    /// browser to the receipt, and a page of something deleted since to the list. See
    /// [redirects](crate::lifecycle#a-page-sends-the-browser-elsewhere).
    ///
    /// ```
    /// # use bails::{PageContext, Result};
    /// # #[derive(serde::Serialize, serde::Deserialize)]
    /// # struct OrderId { id: u32 }
    /// # #[derive(serde::Serialize, serde::Deserialize)]
    /// # struct Order { id: u32, paid: bool }
    /// # async fn find(id: u32) -> Result<Order> { Ok(Order { id, paid: true }) }
    /// # struct ReceiptPage;
    /// # impl bails::Page for ReceiptPage {
    /// #     type Params = OrderId;
    /// #     type State = ();
    /// #     async fn init(_: OrderId, _: &PageContext<'_>) -> Result<()> { Ok(()) }
    /// #     fn build(_: &()) -> Box<dyn bails::Component<()>> { unimplemented!() }
    /// # }
    /// async fn init(params: OrderId, cx: &PageContext<'_>) -> Result<Order> {
    ///     let order = find(params.id).await?;
    ///     if order.paid {
    ///         cx.redirect::<ReceiptPage>(OrderId { id: order.id })?;
    ///     }
    ///     Ok(order)
    /// }
    /// ```
    ///
    /// It goes from a page about to be shown: a fresh visit's [`init`](DataPage::init), where nothing of the page is
    /// loaded, kept or rendered, and [`load`](DataPage::load) on a fresh visit, where its state is not kept, and on a
    /// version shown again, by a reload or the back button, which stays stored as it was, its render not made. What the
    /// page changed in the session, and the cookies it set, are kept, as for an event's
    /// [`redirect`](crate::EventContext::redirect). The last call that sends the browser somewhere wins, this one,
    /// [`redirect_home`](Self::redirect_home), [`redirect_to_site`](Self::redirect_to_site) or
    /// [`continue_to_destination`](Self::continue_to_destination); an error `init` or `load` gives after it wins over
    /// all.
    ///
    /// `false`, with nothing done, where it does not go: in `load` before an event's handler, a component's resource or
    /// a part of the page rendered again, where the handler sends the browser elsewhere with
    /// [`EventContext::redirect`](crate::EventContext::redirect), and in a context made outside a request. `false` too
    /// for this page with parameters that write the URL of this fresh visit, so a page never sends the browser to
    /// itself, over and over: with others, it goes. A page that does not look at the answer renders as it would
    /// have, there.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when `P` is not mounted or `params` do not fit its
    /// path, and the URL listener's error when one fails.
    #[must_use = "`false` means the browser does not go there, and the page renders"]
    pub fn redirect<P: DataPage>(&self, params: P::Params) -> Result<bool> {
        let Some(routes) = self.routes else {
            return Ok(false);
        };
        let (route, url) = routes.written_of::<P>(&params)?;
        self.go(routes, route, url, "")
    }

    /// Sends the browser to page `P` as [`redirect`](Self::redirect) does, to the place within it that `fragment` names
    /// (#1385), as the `id` of an element: `payment` for `/orders/7#payment`. It is percent-encoded here; an empty one
    /// is none. This page with the parameters of its visit is itself whatever the fragment, which no request brings:
    /// `false`.
    #[must_use = "`false` means the browser does not go there, and the page renders"]
    pub fn redirect_to_fragment<P: DataPage>(&self, params: P::Params, fragment: &str) -> Result<bool> {
        let Some(routes) = self.routes else {
            return Ok(false);
        };
        let (route, url) = routes.written_of::<P>(&params)?;
        self.go(routes, route, url, fragment)
    }

    /// Sends the browser to the application's [home page](crate::AppBuilder::home) instead of showing this page (#184,
    /// #296), as [`redirect`](Self::redirect) does, from where it does. `false`, with nothing done, when the
    /// application has none, where `redirect` does nothing, and when the home page is this fresh visit's page with the
    /// same parameters, or the [provider](crate::PageProvider) that chose this page for the visit (#1811).
    ///
    /// The URL listener's error when one fails while it maps the home page's URL.
    #[must_use = "`false` means the browser does not go there, and the page renders"]
    pub fn redirect_home(&self) -> Result<bool> {
        let Some(routes) = self.routes else {
            return Ok(false);
        };
        let Some((route, url)) = routes.home_written() else {
            return Ok(false);
        };
        self.go(routes, route, url.to_owned(), "")
    }

    /// Sends the browser to `url`, another site's, instead of showing this page (#372), as Wicket's
    /// `RedirectToUrlException` from a page's constructor: a page that finds its order needs paying sends the browser
    /// to the payment provider's form. As [`redirect`](Self::redirect) does, from where it does, Bails answers with a
    /// `303 See Other`, or the Ajax answer that says so, and this page is neither rendered nor kept; the last call that
    /// sends the browser somewhere wins. The other site gets no `Referer`, so this page's URL stays here.
    ///
    /// ```
    /// # use bails::{PageContext, Result};
    /// # #[derive(serde::Serialize, serde::Deserialize)]
    /// # struct OrderId { id: u32 }
    /// # #[derive(serde::Serialize, serde::Deserialize)]
    /// # struct Order { id: u32, checkout: Option<String> }
    /// # async fn find(id: u32) -> Result<Order> { Ok(Order { id, checkout: None }) }
    /// async fn init(params: OrderId, cx: &PageContext<'_>) -> Result<Order> {
    ///     let order = find(params.id).await?;
    ///     if let Some(checkout) = &order.checkout {
    ///         cx.redirect_to_site(checkout)?;
    ///     }
    ///     Ok(order)
    /// }
    /// ```
    ///
    /// Its origin is one the application allows with
    /// [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins), and the URL is checked as
    /// [`EventContext::redirect_to_site`](crate::EventContext::redirect_to_site) checks it, wherever it is called: an
    /// error of kind [`Internal`](crate::ErrorKind::Internal), and the browser goes nowhere, for a relative URL, `//…`,
    /// one of another scheme than `https` (`http` too in development), one with credentials, one of another origin, or
    /// one too long. `false`, with nothing done, where [`redirect`](Self::redirect) does nothing.
    #[must_use = "`false` means the browser does not go there, and the page renders"]
    pub fn redirect_to_site(&self, url: &str) -> Result<bool> {
        let Some(routes) = self.routes else {
            return Ok(false);
        };
        let url = routes.site(url)?;
        let Some(going) = self.going else {
            tracing::debug!(
                "a redirect from a page's `load` that does not show it, or from outside a request, does nothing"
            );
            return Ok(false);
        };
        tracing::debug!(from = going.route.pattern(), "a page sends the browser to another site");
        going.send(url);
        Ok(true)
    }

    /// Sends the browser to `url`, written by `route` without the URL listeners, the language and the base path, from a
    /// page about to be shown, but to the page itself; to the place `fragment` names, when it is not empty.
    fn go(&self, routes: &Routes, route: &Route, url: String, fragment: &str) -> Result<bool> {
        let Some(going) = self.going else {
            tracing::debug!(
                to = route.pattern(),
                "a redirect from a page's `load` that does not show it, or from outside a request, does nothing"
            );
            return Ok(false);
        };
        if std::ptr::eq(route, going.route) && going.itself == Some(url.as_str()) {
            tracing::debug!(
                to = route.pattern(),
                "a page's redirect to itself, with the parameters of its visit, is dropped"
            );
            return Ok(false);
        }
        if going.asked_at.is_some_and(|asked| asked.written == url) {
            tracing::debug!(
                to = route.pattern(),
                "a page's redirect to the URL whose provider chose it is dropped"
            );
            return Ok(false);
        }
        let url = crate::app::routes::with_fragment(routes.mapped(route, url)?, fragment);
        tracing::debug!(
            from = going.route.pattern(),
            to = route.pattern(),
            "a page sends the browser elsewhere"
        );
        going.send(url);
        Ok(true)
    }

    /// The URL of the application's [home page](crate::AppBuilder::home) (#184, #296), as the URL listeners map it
    /// (#181), with the language and the base path, as [`EventContext::home_url`](crate::EventContext::home_url) gives
    /// it; `None` when the application has none, or in a context made outside a request. An error when a URL listener
    /// fails.
    pub fn home_url(&self) -> Result<Option<String>> {
        self.routes.map_or(Ok(None), Routes::home_url)
    }

    /// Sends the browser on to where it was going when an intercept sent it to this page (#270), and forgets it: Bails
    /// then answers with a redirect there, and the page is neither rendered nor kept, whatever its `init` or `load`
    /// gives, as with [`redirect`](Self::redirect), from where that goes (#296). A login page does so from its
    /// [`init`](crate::Page::init) for a user who signed in already. `false`, with nothing done, when nothing is
    /// remembered, or where `redirect` does nothing, and the destination stays. See
    /// [intercepts](crate::lifecycle#intercepts).
    ///
    /// ```
    /// # use bails::{PageContext, Result};
    /// # #[derive(Default, serde::Serialize, serde::Deserialize)]
    /// # struct Visit { user: Option<String> }
    /// # #[derive(Default)]
    /// # struct Login;
    /// async fn init(_params: (), cx: &PageContext<'_>) -> Result<Login> {
    ///     let signed_in = cx.session::<Visit>()?.user.is_some();
    ///     if signed_in && !cx.continue_to_destination()? {
    ///         cx.redirect_home()?;
    ///     }
    ///     Ok(Login::default())
    /// }
    /// ```
    ///
    /// What the session remembers is checked again before it is followed, and dropped when it is not a path of the
    /// application's, or when it is this page, so a page never sends the browser on to itself. An error of kind
    /// [`Internal`](crate::ErrorKind::Internal) while a guard of the [session](Self::session) lives.
    #[must_use = "`false` means the browser does not go on, and the page renders"]
    pub fn continue_to_destination(&self) -> Result<bool> {
        let Some(going) = self.going else {
            return Ok(false);
        };
        let Some(destination) = self.session.borrow()?.take_destination(going.base) else {
            return Ok(false);
        };
        let path_of = crate::app::security::path_of;
        let provider = going.asked_at.map(|asked| path_of(&asked.url));
        if [Some(path_of(going.page_url)), provider].contains(&Some(path_of(&destination))) {
            tracing::debug!("the destination is the page that would send the browser on to it, so it is dropped");
            return Ok(false);
        }
        going.send(destination);
        Ok(true)
    }

    /// Forgets where the browser was going when an intercept sent it here (#270), as a login page does when the user
    /// left it; kept as any change to the session, should the request succeed. See
    /// [intercepts](crate::lifecycle#intercepts). An error of kind [`Internal`](crate::ErrorKind::Internal) while a
    /// guard of the [session](Self::session) lives.
    pub fn clear_destination(&self) -> Result<()> {
        self.session.borrow()?.clear_destination();
        Ok(())
    }

    /// The key of the request's session (#66), which names it without being its id; another once a login renewed the
    /// id. `None` when the request brings no session and makes none, as a resource's. See
    /// [`SessionKey`](crate::SessionKey).
    pub fn session_key(&self) -> Option<crate::SessionKey> {
        self.session.key()
    }

    /// The key of the page (#1861), one tab's: the same in its `init`, its `load` and its render, in the events sent to
    /// it, as [`EventContext::page_key`](crate::EventContext::page_key) gives it, and in what a
    /// [`ConnectionListener`](crate::lifecycle::ConnectionListener) hears of it. So a page marks its own row among the
    /// pages connected. Another one once a login renewed the session's id.
    ///
    /// `None` when there is no [`session_key`](Self::session_key), and outside a page, as in a mounted resource.
    ///
    /// ```
    /// # use bails::{PageContext, push::PageKey};
    /// # fn own(connected: &[PageKey], cx: &PageContext<'_>) -> Option<usize> {
    /// let own = cx.page_key()?;
    /// connected.iter().position(|page| *page == own)
    /// # }
    /// ```
    pub fn page_key(&self) -> Option<crate::push::PageKey> {
        let instance = self.instance?;
        self.session.key().map(|_| self.session.page_key(instance))
    }

    /// The values a handler left under `key` for the next page the browser shows, with
    /// [`EventContext::leave_for_next_page`](crate::EventContext::leave_for_next_page) (#1861), oldest first: for a
    /// [`load`](DataPage::load) that puts them into the page's data, where its components and conditions find them, such
    /// as recovery codes shown once in a [`ListView`](crate::ListView).
    ///
    /// The answer that shows the page, or updates its components, takes them: the next request finds none. One that
    /// sends the browser elsewhere leaves them for the page it shows next. None while a guard of the
    /// [session](Self::session) lives.
    pub fn left_for_next_page(&self, key: &str) -> Vec<serde_json::Value> {
        self.session
            .borrow()
            .map(|mut session| session.read_next_page(key))
            .unwrap_or_default()
    }

    /// Sets `cookie` on the answer, should the request succeed or redirect (#239); in place of one of the same name,
    /// domain and path the request set before. See [`cookie`](crate::cookie) for its defaults and its rules.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when the cookie breaks one of the rules, or the answer
    /// sets [`MAX_COOKIES`](crate::cookie::MAX_COOKIES) already.
    pub fn set_cookie(&self, cookie: crate::cookie::Cookie) -> Result<()> {
        self.session.cookies().set(&cookie)
    }

    /// Removes the cookie `name` of the whole site, or of the application's base path (#199), the host's own;
    /// [`set_cookie`](Self::set_cookie) with a [`Cookie::removal`](crate::cookie::Cookie::removal) removes one set with
    /// a path or a domain.
    pub fn remove_cookie(&self, name: &str) -> Result<()> {
        self.set_cookie(crate::cookie::Cookie::removal(name))
    }

    /// Answers with `status` where the page is shown (#1122), as Wicket's `WebResponse.setStatus`: `410 Gone` for a
    /// product no longer sold, with the page's own markup. The page is kept and takes events, as with a `200`. Set in
    /// [`load`](DataPage::load) it holds for each time the page is shown; in `init`, for the first alone. An Ajax
    /// answer keeps its own, and so does a page shown for an [error](Self::error_page).
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) for a status that carries no page, a redirect's among
    /// them: see [`redirect`](Self::redirect).
    pub fn set_status(&self, status: http::StatusCode) -> Result<()> {
        self.session.page_answer().set_status(status)
    }

    /// Sets the header `name` of the page's answer, in place of the value it had (#1122), as Wicket's
    /// `WebPage.setHeaders`: `X-Robots-Tag: noindex`; from where [`set_status`](Self::set_status) does.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) for a header Bails answers for, as `Set-Cookie`,
    /// `Location`, `Content-Type`, the [security headers](crate::headers) and `Access-Control-…`, and for a
    /// `Cache-Control` without `private` or `no-store`, or with `public` or `s-maxage`: a page holds its session's
    /// tokens.
    ///
    /// A [stateless](DataPage::stateless) page takes any `Cache-Control` (#1381). The answer still goes as `no-store`
    /// when it reads the session, its access rule does, it sets a cookie, or the request brings a session the store
    /// keeps, a chosen language or an `Authorization`; else it varies by `Accept-Language` and `Cookie`.
    pub fn set_header(&self, name: http::HeaderName, value: http::HeaderValue) -> Result<()> {
        self.session.page_answer().set_header(name, value)
    }

    /// The value of the cookie `name` the request brings; the first, when it brings several
    /// ([`cookie::values`](crate::cookie::values)).
    pub fn cookie(&self, name: &str) -> Option<&'r str> {
        crate::cookie::value(&self.parts.headers, name)
    }

    /// The error the page is made for (#1029), as [`AppBuilder::error_page`](crate::AppBuilder::error_page) named it for
    /// its kind; `None` on any other request, the page's own events included: what it shows later, its state keeps.
    pub fn error_page(&self) -> Option<crate::ErrorPage<'r>> {
        crate::app::ShownError::of(self.parts)
    }

    /// The request's headers.
    pub fn headers(&self) -> &'r http::HeaderMap {
        &self.parts.headers
    }

    /// The full URL of `url` (#475), a path such as `url_of` and `url_of_resource` write, with the scheme, the host and
    /// the port the browsers reach the application at, [`AppBuilder::public_origin`](crate::AppBuilder::public_origin)
    /// or the request's: `https://example.com/files/countries.json`, as Wicket's `UrlRenderer.renderFullUrl`. A full
    /// URL already, or anything that is no path, is given as it is; so is a path when the request has no host.
    pub fn full_url(&self, url: &str) -> String {
        crate::origin::full_url(&self.parts.extensions, url)
    }

    pub(crate) fn extensions(&self) -> &'r http::Extensions {
        &self.parts.extensions
    }

    /// A value the application put into the request's extensions, such as a database pool added with a `tower`
    /// layer; `None` when there is none of type `T`.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'r T> {
        self.parts.extensions.get::<T>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Elsewhere;

    impl Page for Elsewhere {
        type Params = ();
        type State = ();

        async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
            Ok(())
        }

        fn build(_state: &()) -> Box<dyn Component<()>> {
            unimplemented!("never shown")
        }
    }

    #[test]
    fn a_context_made_outside_a_request_sends_the_browser_nowhere() {
        let (parts, ()) = http::Request::new(()).into_parts();
        let session = crate::session::for_tests::<()>();
        let language = Language::default();
        let cx = PageContext::of(&parts, &session, (&language, &language));

        assert!(!cx.redirect::<Elsewhere>(()).unwrap());
        assert!(!cx.redirect_home().unwrap());
        assert_eq!(cx.home_url().unwrap(), None);
        assert!(!cx.continue_to_destination().unwrap());
    }
}
